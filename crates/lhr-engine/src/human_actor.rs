//! Typed owners for the C_human constructor plus copy/persist
//! (DuplicateFrom/SaveData) source-admission domain.
//! Game.exe SHA256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
//! PC40e010 corresponds to the actual PS2 C_animations_machine_de_luxe
//! constructor through its Reset/StopAnims call pattern, not shared layout.
//! GAME 0x47aed0/0x47b020 (RVA 0x7aed0/0x7b020) construct/reset the embedded
//! G_Inventory aggregate. Rust
//! member names below are descriptive; unknown item/parameter bits have no
//! invented gameplay meaning. The contiguous Human GameInit prefix through
//! CreatePose/SetPose is owned by game_init_through_pose_setup; it stops
//! immediately before CreateDynColls. The historical disconnected GameInit
//! slice remains separate and is not used by that orchestrator. The
//! Intern_UseCar/Intern_FromCar seat-placement core (seat latch plus the
//! car/using_car/action writers of this slice only), the Can_EnterToCar
//! owned-car guard and the Do_StopAnim stop core (STAND plus the alive-gated
//! anim-id reset and PersonAnim handoff) are owned here; the GameInit suffix
//! plus animation selection, AI and Update stay DEFERRED, as do every
//! collision, animation-machine, frame, camera, indicator, inventory, weapon
//! and police effect of the three car-function bodies. TestMoveColl's capsule
//! descent (TestPanak2) has no owner; its collision-independent leaves live
//! as a guarded prefix in human_move_coll.
//! The on-foot micro-state (Do_Breath, Go_Front/Back/Left/Right plus the
//! diagonal Go_FrontLeft/FrontRight/BackLeft/BackRight blends, Do_Aimed,
//! the Do_Crouched latch slice, Turn_Turn, the Do_CornerBreath/View selects,
//! Do_ShockUp/Stumble, the Do_DeadBodyDrop anim slice, Force_CanWorking and
//! InventoryTruncate) is owned here as marker-only leaves over the velocity,
//! turn_speed, dir, crouch/box/dead-body latches, aim/guard/change latches,
//! note-fire/reload/displaced/effects, sniper/ground/drown/backswing/strike/
//! tilt and limiter/bonus latches and carried-weapon ammo words staged in
//! this file; the PersonAnim,
//! ChangeWeaponModel and DelExtendedAnim invocations inside them are recorded
//! as call markers, and collision, animation-machine, frame, tick, table and
//! car/seat owner-lifecycle effects stay DEFERRED.
//! The dtor animation-stop device effect (GAME 0x56f210) and the Init frame
//! effects (GAME 0x56f350, owned by ActorWorld::init_human_owner) stay with the
//! frame owner; detector/police owners do not exist yet and are DEFERRED. AI
//! ghost staging only is owned here (ghost_colls @0x698 push/empty plus the
//! next_coll_owners @0x6a8 merge leaf); the C_entity ai_ghost @0x1268 refresh
//! and the pedestrian AI Tick (GAME 0x508150) stay DEFERRED.
//! The collision-set selects (ActivateColls/DeactivateColls), the shock-step
//! fill (Do_ShockDown), the dead-body anim select (ChangeDeadAnim), the
//! fire-word reset (ResetWeaponEffects), the stroke-target scan
//! (Can_SpecialStroke), the scream gate (NewScream), the cutscene-link
//! staging (SetCutsceneLink) and the walk-speed publish (GetActorSpeed) are
//! owned here as pure selects and staged-word leaves; the PoseValidate,
//! Can_DropOut*, SoundsChange and force-feedback bodies are explicit
//! unsupported stubs (frame/collision/sound/device owners DEFERRED).
#![forbid(unsafe_code)]

use crate::animation_controller::PoseId;
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::DynamicCollisionObject;
use crate::mission_options::OPTION_HIGH;
use crate::model_loading::ModelKey;
use crate::original_program::ProgramReader;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

#[path = "human_actor_game_init.rs"]
mod game_init;
pub use game_init::{
    change_weapon_model, create_dyn_colls, erase_dyn_colls,
    game_init_through_lower_collision_setup, game_init_through_pose_setup, pose_validate,
    pose_validate_blend, ChangeWeaponModelBackend, ChangeWeaponModelContext,
    ChangeWeaponModelReport, HumanAnimationPlayback, HumanCarriedFrame, HumanCollisionFrameSlots,
    HumanDynCollsSetupBackend, HumanDynCollsStorageError, HumanDynamicCollision,
    HumanDynamicCollisionHandle, HumanDynamicCollisionSlots, HumanDynamicCollisions,
    HumanGameInitBackend, HumanGameInitBoundary, HumanGameInitError, HumanGameInitFields,
    HumanGameInitReport, HumanGameInitStage, HumanGameInitStatus, HumanGameInitValue,
    HumanNullReference, HumanPoseValidateBackend, HumanWeaponItemSpec, HUMAN_LOWER_COLL_RADIUS,
    HUMAN_UPPER_COLL_RADIUS, POSE_VALIDATE_TICK_MS,
};

/// The machine constructor leaves its middle DWORD untouched. This explicit
/// allocation seed does not supply a model, owner, Init or Reset defaults.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HumanAnimationMachineSeed {
    pub untouched_word: u32,
}
#[derive(Debug)]
pub struct HumanAnimationMachine {
    owner: Option<ActorReferenceId>,
    model: Option<FrameReferenceId>,
    untouched_word: u32,
    playback: Option<HumanAnimationPlayback>,
}
impl HumanAnimationMachine {
    pub(crate) fn construct(seed: HumanAnimationMachineSeed) -> Self {
        Self {
            owner: None,
            model: None,
            untouched_word: seed.untouched_word,
            playback: None,
        }
    }
    pub fn owner(&self) -> Option<ActorReferenceId> {
        self.owner
    }
    pub fn model(&self) -> Option<FrameReferenceId> {
        self.model
    }
    pub fn untouched_constructor_word(&self) -> u32 {
        self.untouched_word
    }
    pub fn playback(&self) -> Option<&HumanAnimationPlayback> {
        self.playback.as_ref()
    }
    /// Actual PC4aabe0 is RET. It does not implicitly execute StopAnims,
    /// GameDone, Reset, reference release or model destruction.
    pub(crate) fn destruct(&mut self) {}
}

/// Actual PS2 S_GameItem correspondence; the PC constructor clears four DWORDs.
/// These are uninterpreted representation bits, not guessed item properties.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HumanInventoryItem {
    bits: [u32; 4],
}
impl HumanInventoryItem {
    pub(crate) fn construct() -> Self {
        Self { bits: [0; 4] }
    }

    /// Provisional weapon record from an ADDWEAPON command, following the
    /// evidenced upstream field order (id, loaded, spare) with a zeroed tail:
    /// S_GameItem carries ushort id plus pad at +0x0, ints at +0x4/+0x8 and a
    /// pointer at +0xc from a memset-0 constructor. The u16 id mirrors the
    /// native `(ushort)` conversion at the command site (padding stays zero).
    /// Slot-placement and capacity rules, ChangeWeaponModel and WeaponChoose
    /// stay open; no shipped MISE01 line reads these records back.
    pub(crate) fn from_weapon_parts(id: u16, loaded: i32, spare: i32) -> Self {
        Self {
            bits: [u32::from(id), loaded as u32, spare as u32, 0],
        }
    }
    pub fn representation_bits(&self) -> &[u32; 4] {
        &self.bits
    }
    /// Item-table index (mafia-re 113b5b6 game/actors/g_inventory.h:16:
    /// ushort id at +0x0; stored widened, the low 16 bits carry the value).
    pub fn item_id(&self) -> u16 {
        self.bits[0] as u16
    }
    /// Magazine-out latch (mafia-re c894500 game/actors/g_inventory.h:17:
    /// ushort clip_out at +0x2, stored in the high 16 bits of word 0).
    pub fn clip_out(&self) -> u16 {
        (self.bits[0] >> 16) as u16
    }
    /// Set the magazine-out latch at +0x2 without modifying the item id.
    pub fn set_clip_out(&mut self, clip_out: u16) {
        self.bits[0] = (self.bits[0] & 0xffff) | (u32::from(clip_out) << 16);
    }
    /// Loaded ammunition (mafia-re 113b5b6 game/actors/g_inventory.h:22:
    /// int ammo_loaded at +0x4).
    pub fn ammo_loaded(&self) -> i32 {
        self.bits[1] as i32
    }
    /// Reserve ammunition (mafia-re 113b5b6 game/actors/g_inventory.h:23:
    /// int ammo_spare at +0x8).
    pub fn ammo_spare(&self) -> i32 {
        self.bits[2] as i32
    }
    /// Test/host setter for the ammunition words (the table-clamp writer is
    /// the truncate core; the using-object word stays untouched).
    pub fn set_ammo(&mut self, loaded: i32, spare: i32) {
        self.bits[1] = loaded as u32;
        self.bits[2] = spare as u32;
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HumanInventorySeed {
    /// An untouched native temporary is copied into the allocator tag.
    pub allocator_tag: u8,
}
/// One genuine empty inventory/vector owner. No API populates these collections
/// before the inventory's gameplay operations have their own closed contracts.
#[derive(Debug)]
pub struct HumanInventory {
    allocator_tag: u8,
    items: Vec<HumanInventoryItem>,
    cycle_state: u32,
    cycle_words: [u32; 2],
    cycle_mask: u32,
    first_parameters: [u32; 4],
    first_slots: [HumanInventoryItem; 5],
    second_parameters: [u32; 4],
    second_slots: [HumanInventoryItem; 4],
    last_parameters: [u32; 4],
    cycle_flag: u8,
    /// Marker-only staging of the carried weapons the truncate core clamps
    /// (mafia-re 113b5b6 game/actors/g_inventory.h:142-144: right_hand 0x20,
    /// pockets[INVENTORY_POCKETS] 0x30, big_weapon 0x80). G_Inventory
    /// Select/Holster/Insert/SetInCar placement plus the gameItemTable owner
    /// stay DEFERRED; the truncate caller supplies the table maxima per id.
    right_hand: HumanInventoryItem,
    big_weapon: HumanInventoryItem,
    pockets: [HumanInventoryItem; INVENTORY_POCKETS],
}
impl HumanInventory {
    pub(crate) fn construct(seed: HumanInventorySeed) -> Self {
        let mut inventory = Self {
            allocator_tag: seed.allocator_tag,
            items: Vec::new(),
            cycle_state: 0,
            cycle_words: [0; 2],
            cycle_mask: 0,
            first_parameters: [0; 4],
            first_slots: [HumanInventoryItem::construct(); 5],
            second_parameters: [0; 4],
            second_slots: [HumanInventoryItem::construct(); 4],
            last_parameters: [0; 4],
            cycle_flag: 0,
            right_hand: HumanInventoryItem::construct(),
            big_weapon: HumanInventoryItem::construct(),
            pockets: [HumanInventoryItem::construct(); INVENTORY_POCKETS],
        };
        inventory.reset();
        inventory
    }
    /// PC47b020: reset the aggregate and vector end, preserving allocation and
    /// allocator tag. Construction reaches this with a genuinely empty vector.
    fn reset(&mut self) {
        self.cycle_state = 1;
        self.cycle_words = [0; 2];
        self.cycle_mask = 0x00ff_ffff;
        self.first_parameters = [0; 4];
        self.first_slots = [HumanInventoryItem::construct(); 5];
        self.second_parameters = [0; 4];
        self.second_slots = [HumanInventoryItem::construct(); 4];
        self.last_parameters = [0; 4];
        self.items.clear();
        self.cycle_flag = 0;
        self.right_hand = HumanInventoryItem::construct();
        self.big_weapon = HumanInventoryItem::construct();
        self.pockets = [HumanInventoryItem::construct(); INVENTORY_POCKETS];
    }
    /// GAME 0x47b020 (RVA 0x7b020) `G_Inventory::Clear` (mafia-re c894500
    /// `game/actors/g_inventory.h:172-185`): reset all inventory slots,
    /// `can_have_big_weapon = 1`, `in_car = 0`, `num_items = 0`,
    /// `cycle_id = 0xffffff`, `messages = false`, and clear the cycle vector.
    pub fn reset_for_game_init(&mut self) {
        self.reset();
    }
    /// GAME 0x609920 (RVA 0x209920) `G_Inventory::SetCanHaveBigWeapon(true, NULL)`
    /// (mafia-re c894500 `game/ui/g_loadsave.cpp:1842-1851`): allow carrying a
    /// big weapon (`can_have_big_weapon = 1`; the `true` path never drops).
    pub fn set_can_have_big_weapon_true(&mut self) {
        self.cycle_state = 1;
    }
    /// Set `can_have_big_weapon` (+0x0) to `enabled` (`1` or `0`), used by
    /// `CMD_HUMAN_SET8SLOT` (`99`).
    pub fn set_can_have_big_weapon(&mut self, enabled: bool) {
        self.cycle_state = u32::from(enabled);
    }
    /// Whether `can_have_big_weapon` (+0x0) is enabled.
    pub fn can_have_big_weapon(&self) -> bool {
        self.cycle_state != 0
    }
    /// GAME 0x607b80 (RVA 0x207b80) `G_Inventory::GetWeaponInRightHand`
    /// (mafia-re c894500 `game/ui/g_loadsave.cpp:1271-1276`): returns the
    /// `gameItemTable` index for `right_hand.id` when `< num_game_items`,
    /// otherwise `0` (`&gameItemTable[0]`).
    pub fn get_weapon_in_right_hand(&self, num_game_items: usize) -> usize {
        let id = usize::from(self.right_hand.item_id());
        if id < num_game_items {
            id
        } else {
            0
        }
    }
    /// GAME 0x607bb0 (RVA 0x207bb0) `G_Inventory::GetWeaponInLeftHand`
    /// (mafia-re c894500 `game/ui/g_loadsave.cpp:1279-1282`): always returns
    /// `0` (`&gameItemTable[0]`).
    pub fn get_weapon_in_left_hand(&self) -> usize {
        0
    }
    /// GAME 0x609d20 (RVA 0x209d20) `G_Inventory::GetAmmo` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:1898-1911`): returns `(loaded, spare)` for the
    /// right-hand weapon, or `(0, 0)` when `right_hand.id == 0`.
    pub fn get_ammo(&self) -> (u32, i32) {
        if self.right_hand.item_id() == 0 {
            (0, 0)
        } else {
            (
                self.right_hand.ammo_loaded() as u32,
                self.right_hand.ammo_spare(),
            )
        }
    }
    /// `G_Inventory::SetMessages(bool)` (mafia-re c894500
    /// `game/actors/g_inventory.h:225-228`, byte +0xe0): enable/disable
    /// HUD inventory console messages (enabled by `C_player::GameInit`).
    pub fn set_messages(&mut self, enabled: bool) {
        self.cycle_flag = u8::from(enabled);
    }
    /// Whether inventory console messages (+0xe0) are enabled.
    pub fn messages(&self) -> bool {
        self.cycle_flag != 0
    }
    pub fn allocator_tag(&self) -> u8 {
        self.allocator_tag
    }
    pub fn items(&self) -> &[HumanInventoryItem] {
        &self.items
    }
    /// Push a weapon record without slot-placement rules: capacity checks,
    /// slot assignment, ChangeWeaponModel and WeaponChoose stay open.
    pub(crate) fn push_weapon(&mut self, item: HumanInventoryItem) {
        self.items.push(item);
    }
    pub fn cycle_state(&self) -> u32 {
        self.cycle_state
    }
    pub fn cycle_words(&self) -> &[u32; 2] {
        &self.cycle_words
    }
    pub fn cycle_mask(&self) -> u32 {
        self.cycle_mask
    }
    pub fn cycle_flag(&self) -> u8 {
        self.cycle_flag
    }
    pub fn slots(&self) -> (&[HumanInventoryItem; 5], &[HumanInventoryItem; 4]) {
        (&self.first_slots, &self.second_slots)
    }
    pub fn parameter_records(&self) -> [&[u32; 4]; 3] {
        [
            &self.first_parameters,
            &self.second_parameters,
            &self.last_parameters,
        ]
    }
    /// Carried right-hand weapon staging for the truncate core (mafia-re
    /// 113b5b6 game/actors/g_inventory.h:142: right_hand 0x20).
    pub fn right_hand(&self) -> &HumanInventoryItem {
        &self.right_hand
    }
    /// Carried big-weapon staging for the truncate core (mafia-re 113b5b6
    /// game/actors/g_inventory.h:144: big_weapon 0x80).
    pub fn big_weapon(&self) -> &HumanInventoryItem {
        &self.big_weapon
    }
    /// Carried pocket-weapon staging for the truncate core (mafia-re 113b5b6
    /// game/actors/g_inventory.h:143: pockets[INVENTORY_POCKETS] 0x30).
    pub fn pockets(&self) -> &[HumanInventoryItem; INVENTORY_POCKETS] {
        &self.pockets
    }
    /// Test/host setter for the right-hand staging (placement writers stay
    /// DEFERRED).
    pub fn set_right_hand(&mut self, item: HumanInventoryItem) {
        self.right_hand = item;
    }
    /// Mutable right-hand item staging (used by `StartWeaponEffect` to latch
    /// `clip_out = 1`).
    pub fn right_hand_mut(&mut self) -> &mut HumanInventoryItem {
        &mut self.right_hand
    }
    /// Test/host setter for the big-weapon staging (placement writers stay
    /// DEFERRED).
    pub fn set_big_weapon(&mut self, item: HumanInventoryItem) {
        self.big_weapon = item;
    }
    /// Mutable pocket staging for the truncate core and test/host setup.
    pub fn pocket_mut(&mut self, index: usize) -> &mut HumanInventoryItem {
        &mut self.pockets[index]
    }
    /// GAME 0x57f9a0 (RVA 0x17f9a0) C_human::InventoryTruncate (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:6133-6140): clamp right_hand,
    /// big_weapon and every pocket through the TruncateAmmo leaf
    /// (C_human.cpp:6121-6131). `num_game_items` is `numOfGameItems` and
    /// `ammo_limits` the `gameItemTable` (ammo_max, spare_max) lookup by id;
    /// out-of-range ids and missing table entries are left untouched.
    /// SCOPE: ammunition clamp only. DEFERRED with explicit markers, no new
    /// owner here: the material-table owner, collision, tick, and every
    /// Select/Holster/Insert/SetInCar placement writer.
    pub fn apply_inventory_truncate(
        &mut self,
        num_game_items: u32,
        ammo_limits: &dyn Fn(u16) -> Option<(u32, u32)>,
    ) {
        Self::truncate_slot(&mut self.right_hand, num_game_items, ammo_limits);
        Self::truncate_slot(&mut self.big_weapon, num_game_items, ammo_limits);
        for pocket in self.pockets.iter_mut() {
            Self::truncate_slot(pocket, num_game_items, ammo_limits);
        }
    }
    fn truncate_slot(
        item: &mut HumanInventoryItem,
        num_game_items: u32,
        ammo_limits: &dyn Fn(u16) -> Option<(u32, u32)>,
    ) {
        let id = item.item_id();
        if id > 1 && u32::from(id) < num_game_items {
            if let Some((ammo_max, spare_max)) = ammo_limits(id) {
                truncate_item_ammo(item, ammo_max, spare_max);
            }
        }
    }
}

/// GAME 0x57f9a0 (RVA 0x17f9a0) TruncateAmmo clamp leaf (mafia-re 113b5b6
/// game/actors/C_human.cpp:6120-6131, `static inline` ahead of
/// C_human::InventoryTruncate): unsigned compare of each ammunition word
/// against its table maximum (`(uint)loaded > ammo_max`, `(uint)spare >
/// spare_max`), clamping down only. The id-range gate (`id > 1 && id <
/// numOfGameItems`, C_human.cpp:6123 with `numOfGameItems` and `gameItemTable`
/// from mafia-re 113b5b6 game/g_material.h:203-224 and .cpp:16,40) and the
/// table lookup live with the material-table owner (DEFERRED); the caller
/// supplies the looked-up maxima. The using-object word stays untouched.
pub(crate) fn truncate_item_ammo(item: &mut HumanInventoryItem, ammo_max: u32, spare_max: u32) {
    if item.bits[1] > ammo_max {
        item.bits[1] = ammo_max;
    }
    if item.bits[2] > spare_max {
        item.bits[2] = spare_max;
    }
}

/// GAME 0x58d270 (RVA 0x18d270) C_human::BezZasobnikuWeaponEffect (mafia-re
/// 113b5b6 game/actors/C_human.h:667, game/actors/C_human.cpp:9658-9667;
/// `BezZasobniku` is the upstream working name for the magazine-less effect,
/// NOT original): hide the weapon's "clip" frame when an effect step with id
/// 9 or 10 runs on a visual clip. The 9..=10 gate is the original literal.
/// The caller stages `clip_present` (the FindChildFrame("clip") hit) and
/// `clip_is_visual` (the FRAME_VISUAL type gate) because the model/frame
/// owner stays DEFERRED. Returns whether the clip is hidden by this leaf.
pub fn clip_hidden_without_mag(item_id: i32, clip_present: bool, clip_is_visual: bool) -> bool {
    (9..=10).contains(&item_id) && clip_present && clip_is_visual
}

/// Original Colt 1911 game-item id (mafia-re 113b5b6 game/g_material.h:127:
/// GAMEITEM_COLT_1911 9, "Colt 1911").
pub const GAMEITEM_COLT_1911: i32 = 9;

/// Slide travel of the Colt 1911 dry-fire effect (mafia-re 113b5b6
/// game/actors/C_human.cpp:10068: `z->SetPos(0.0f, 0.0f, -.04f)`).
pub const COLT_SLIDE_RECOIL_OFFSET_Z: f32 = -0.04;

/// GAME 0x58e210 (RVA 0x18e210) C_human::FakeWeaponEffect (mafia-re 113b5b6
/// game/actors/C_human.h:671, game/actors/C_human.cpp:10059-10071): for a
/// Colt 1911 the leaf slides the "zaver1" child back and updates it; any
/// other item id leaves the frame alone, and the trailing bool is unread.
/// The caller stages `slide_present` (the FindChildFrame("zaver1",
/// ENUMF_ALL) hit) because the model/frame owner stays DEFERRED. Returns the
/// new local slide position when the leaf applies, None otherwise.
pub fn colt_slide_recoil_shift(item_id: i32, slide_present: bool) -> Option<[f32; 3]> {
    if item_id == GAMEITEM_COLT_1911 && slide_present {
        Some([0.0, 0.0, COLT_SLIDE_RECOIL_OFFSET_Z])
    } else {
        None
    }
}

/// Door-placement geometry of C_human::Do_ThrowCocotFromCar (mafia-re 113b5b6
/// game/actors/C_human.h:631): the normalized side vector plus the selected
/// door offset, both in car-local space before the frame matrix runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CocotDoorPlacement {
    pub side: [f32; 3],
    pub offset: [f32; 3],
}

/// GAME 0x587d70 (RVA 0x187d70) C_human::Do_ThrowCocotFromCar door-placement
/// core (mafia-re 113b5b6 game/actors/C_human.cpp:8199-8228): the side vector
/// from the car's world direction, negated on the seat-side flag and
/// normalized, plus the door offset selected by the door flag and the seat.
/// `seat_left_flag` (b1) and `door_flag` (b2) ride the car seat-property
/// owner, and the matrix/frame/animation/police/entity effects after the
/// placement stay DEFERRED; this leaf is pure caller-staged geometry.
pub fn throw_cocot_door_placement(
    car_dir: [f32; 3],
    seat_left_flag: bool,
    door_flag: bool,
    seat: i32,
) -> CocotDoorPlacement {
    let mut side = [car_dir[2], 0.0, -car_dir[0]];
    if seat_left_flag {
        side = [-side[0], -side[1], -side[2]];
    }
    let offset = match (door_flag, seat) {
        (true, 1) | (true, 3) => [1.581, 0.0, 0.251],
        (true, _) => [-1.2517, 0.0, -0.6723],
        (false, 1) | (false, 3) => [1.343, 0.0, 1.148],
        (false, _) => [-1.364, 0.0, 0.231],
    };
    CocotDoorPlacement {
        side: normalize_strafe_vector(side),
        offset,
    }
}

/// Caller-staged bridge projection for the high-bridge scan: the world
/// position plus the kind word (mafia-re 113b5b6
/// game/actors/C_human.cpp:6271: `unknown_144`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeCandidate {
    pub position: [f32; 3],
    pub kind: i32,
}

/// Squared search radius of the high-bridge scan (mafia-re 113b5b6
/// game/actors/C_human.cpp:6271: `d.x * d.x + d.y * d.y + d.z * d.z < 10000.0f`,
/// i.e. 100 world units).
pub const HIGH_BRIDGE_RANGE_SQUARED: f32 = 10000.0;
/// Accepted bridge-kind window of the high-bridge scan (mafia-re 113b5b6
/// game/actors/C_human.cpp:6271: `unknown_144 >= 3 && unknown_144 <= 5`).
pub const HIGH_BRIDGE_KIND_MIN: i32 = 3;
/// Accepted bridge-kind window upper bound (see [`HIGH_BRIDGE_KIND_MIN`]).
pub const HIGH_BRIDGE_KIND_MAX: i32 = 5;

/// GAME 0x5801f0 (RVA 0x1801f0) high-bridge scan (mafia-re 113b5b6
/// game/actors/C_human.h:584, game/actors/C_human.cpp:6259-6277; the
/// upstream working name `TozNaselJsemTenNejvyssiMost` is a researcher joke,
/// NOT original): while seated in the target car, return the reverse-scan
/// first bridge within range whose kind sits in 3..=5. The in-car and
/// car-type gates arrive staged as `in_target_car`, and the global-actor type
/// filter as the pre-filtered `candidates` (frame/matrix owners stay
/// DEFERRED). Returns the winning candidate index in slice order.
pub fn find_nearby_high_bridge(
    own_pos: [f32; 3],
    in_target_car: bool,
    candidates: &[BridgeCandidate],
) -> Option<usize> {
    if !in_target_car {
        return None;
    }
    candidates
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, candidate)| {
            let dx = own_pos[0] - candidate.position[0];
            let dy = own_pos[1] - candidate.position[1];
            let dz = own_pos[2] - candidate.position[2];
            let in_range = dx * dx + dy * dy + dz * dz < HIGH_BRIDGE_RANGE_SQUARED;
            let kind_ok = (HIGH_BRIDGE_KIND_MIN..=HIGH_BRIDGE_KIND_MAX).contains(&candidate.kind);
            if in_range && kind_ok {
                Some(index)
            } else {
                None
            }
        })
}

/// One staged move-animation slot for [`replace_move_anim`]: the table id
/// plus the replacement name (mafia-re 113b5b6 game/actors/C_human.h:696:
/// the `anims` vector of `S_anim_info` at 0x7c).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveAnimSlot {
    pub id: i32,
    pub name: String,
}

/// GAME 0x57dd00 (RVA 0x17dd00) C_human::ChangeAnim (mafia-re 113b5b6
/// game/actors/C_human.h:565, game/actors/C_human.cpp:5509-5537): look the
/// table id up by case-insensitive name (ASCII, like `_strcmpi`), swap-remove
/// the staged slot carrying that id, stage the replacement name under the
/// same id, and zero the current animation id. The global animation-info
/// table arrives as `table`; the animation-cache/model owners stay DEFERRED.
pub fn replace_move_anim(
    table: &[(i32, &str)],
    slots: &mut Vec<MoveAnimSlot>,
    old_name: &str,
    new_name: Option<&str>,
    anim_id: &mut i32,
) {
    if let Some((id, _)) = table
        .iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(old_name))
    {
        let id = *id;
        if let Some(position) = slots.iter().position(|slot| slot.id == id) {
            slots.swap_remove(position);
        }
        if let Some(new_name) = new_name {
            slots.push(MoveAnimSlot {
                id,
                name: new_name.to_string(),
            });
        }
    }
    *anim_id = 0;
}

/// Guard verdict of the C_human::RepairWeaponPosition prefix (mafia-re 113b5b6
/// game/actors/C_human.h:573).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepairWeaponGate {
    LoadingShells,
    FireBusy,
    Settled,
    Proceed,
}

/// GAME 0x57e980 (RVA 0x17e980) C_human::RepairWeaponPosition guard chain
/// (mafia-re 113b5b6 game/actors/C_human.cpp:5719-5731): while shells load,
/// while the fire table runs past its end off the ready/aimed/on-off tables,
/// or while the weapon sits undisplaced, the leaf returns before touching the
/// model. The caller stages `fire_settled` for the table gate; the surviving
/// arm clears the displaced latch and continues into the rifle/smg/hand/frame
/// owners, which stay DEFERRED. This leaf only reports the selected arm.
pub fn repair_weapon_position_gate(
    loading_shells: bool,
    fire_settled: bool,
    weapon_displaced: bool,
) -> RepairWeaponGate {
    if loading_shells {
        RepairWeaponGate::LoadingShells
    } else if !fire_settled {
        RepairWeaponGate::FireBusy
    } else if !weapon_displaced {
        RepairWeaponGate::Settled
    } else {
        RepairWeaponGate::Proceed
    }
}

/// Selected arm of the C_human::Do_WeaponDrop carry gate (mafia-re 113b5b6
/// game/actors/C_human.cpp:7583-7592).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeaponDropCarry {
    CarryBoxDrop,
    CarryDeadBodyDrop,
    Inventory,
}

/// Selected arm of the C_human::Do_FuckingBoxDrop cancel gate (mafia-re
/// 113b5b6 game/actors/C_human.cpp:9245-9250).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoxDropNext {
    NoBox,
    Cancelled,
    StageSceneDrop,
}

/// Replication of S_vector::Normalize for the diagonal Go_* strafe blends
/// (mafia-re 113b5b6 ls3df/I3D/I3d_math.h:153-171, inlined at the call sites
/// with no out-of-line copy, so it carries no GAME address of its own):
/// near-unit vectors (|sq - 1| < MRG_ZERO, 1e-8 per ls3df/ls3df.h:48) pass
/// through; near-zero vectors (sq < MRG_ZERO) become the unit vector along
/// the first nonzero axis (x, else z, else y-by-sign with 0.0 counting as
/// positive); otherwise the vector scales by 1/sqrt(sq). All arithmetic is
/// f32, matching the original.
fn normalize_strafe_vector(vector: [f32; 3]) -> [f32; 3] {
    const MRG_ZERO: f32 = 1e-8;
    let square = vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2];
    if (square - 1.0).abs() < MRG_ZERO {
        return vector;
    }
    if square < MRG_ZERO {
        if vector[0] != 0.0 {
            return [if vector[0] < 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0];
        }
        if vector[2] != 0.0 {
            return [0.0, 0.0, if vector[2] < 0.0 { -1.0 } else { 1.0 }];
        }
        return [0.0, if vector[1] < 0.0 { -1.0 } else { 1.0 }, 0.0];
    }
    let factor = 1.0 / square.sqrt();
    [vector[0] * factor, vector[1] * factor, vector[2] * factor]
}

/// Staged S_vector::AngleTo for the Can_SpecialStroke scan (LS3DF native;
/// the vector owner stays DEFERRED): the angle between two vectors through
/// the clamped normalized dot product. A zero-length side yields NaN, which
/// fails both of the scan's angle gates exactly like a missed probe.
fn vector_angle(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let len_a = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let len_b = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
    if len_a == 0.0 || len_b == 0.0 {
        return f32::NAN;
    }
    (dot / (len_a * len_b)).clamp(-1.0, 1.0).acos()
}

/// Original property-name table supplies the first fifteen labels. The
/// sixteenth value remains unnamed; no gameplay meaning is assigned to it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HumanProperties {
    /// The exact64-byte serialized property record, separate from actor layout.
    bytes: [u8; 64],
}
impl HumanProperties {
    pub fn from_record(bytes: [u8; 64]) -> Self {
        Self { bytes }
    }
    pub fn record(&self) -> &[u8; 64] {
        &self.bytes
    }
    pub fn component_bits(&self) -> [u32; 16] {
        std::array::from_fn(|index| {
            u32::from_le_bytes(self.bytes[index * 4..index * 4 + 4].try_into().unwrap())
        })
    }
    fn constructor() -> Self {
        let bits = [
            0x3f333333u32,
            0x42c80000,
            0x41a00000,
            0x41a00000,
            0x41a00000,
            0x41a00000,
            0x3f333333,
            0x3f800000,
            0x3f19999a,
            0x3f4ccccd,
            0x3f333333,
            0x3f800000,
            0x3f800000,
            0x3f4ccccd,
            0x42a00000,
            0x3f000000,
        ];
        Self {
            bytes: std::array::from_fn(|index| bits[index / 4].to_le_bytes()[index % 4]),
        }
    }
    pub(crate) fn set_component_bits(&mut self, component: usize, bits: u32) {
        self.bytes[component * 4..component * 4 + 4].copy_from_slice(&bits.to_le_bytes());
    }
    /// Live float view of one property component (little-endian f32 words,
    /// matching the constructor's bit patterns). The Go_* walk cores read
    /// index HUMAN_PROPERTY_SPEED through here (mafia-re 113b5b6
    /// game/actors/C_human.h:92); like the original there is no bounds
    /// concept, so an out-of-range index panics instead of reading adjacent
    /// memory.
    pub fn float_component(&self, component: usize) -> f32 {
        f32::from_le_bytes(
            self.bytes[component * 4..component * 4 + 4]
                .try_into()
                .unwrap(),
        )
    }
    /// Live "Speed" multiplier for the Go_* walk cores (mafia-re 113b5b6
    /// game/actors/C_human.h:92 HUMAN_PROPERTY_SPEED 7; read at
    /// game/actors/C_human.cpp:5395 and its Go_* siblings).
    pub fn speed_factor(&self) -> f32 {
        self.float_component(HUMAN_PROPERTY_SPEED)
    }
}

/// An empty constructor-domain resource owner. Its unresolved element type
/// cannot be populated through this API; destruction still reaches free(NULL).
#[derive(Debug)]
pub(crate) struct EmptyHumanCollection {
    pub(crate) allocator_tag: u8,
    elements: Vec<std::convert::Infallible>,
}
impl EmptyHumanCollection {
    pub(crate) fn construct(allocator_tag: u8) -> Self {
        Self {
            allocator_tag,
            elements: Vec::new(),
        }
    }
    pub(crate) fn clear(&mut self) {
        self.elements.clear();
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HumanResourceSlot {
    LastAuxiliary,
    SecondAuxiliary,
    FirstAuxiliary,
    Inventory,
    CustomAnimations,
    Player,
}

/// Only untouched parts of each sparse constructor record are supplied here.
/// No weapon, movement or other gameplay interpretation is invented.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HumanAuxiliarySeed {
    pub untouched_word: u32,
    pub padding: [u8; 3],
    pub untouched_tail: [u8; 16],
}
#[derive(Debug)]
pub struct HumanAuxiliaryRecord {
    pub(crate) zero_words: [u32; 8],
    pub(crate) zero_byte: u8,
    pub(crate) untouched: HumanAuxiliarySeed,
}
impl HumanAuxiliaryRecord {
    fn construct(seed: HumanAuxiliarySeed) -> Self {
        Self {
            zero_words: [0; 8],
            zero_byte: 0,
            untouched: seed,
        }
    }
    pub fn constructor_words(&self) -> &[u32; 8] {
        &self.zero_words
    }
    pub fn constructor_byte(&self) -> u8 {
        self.zero_byte
    }
    pub fn untouched_seed(&self) -> &HumanAuxiliarySeed {
        &self.untouched
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HumanSeed {
    pub allocator_tag: u8,
    pub animation_machine: HumanAnimationMachineSeed,
    pub previous_animation_code: u32,
    pub requested_animation_code: u32,
    pub human_type_mask: u32,
    pub current_properties: HumanProperties,
    pub target_e: Option<FrameReferenceId>,
    pub target_n: Option<FrameReferenceId>,
    pub base_frame: Option<FrameReferenceId>,
    pub auxiliary: [HumanAuxiliarySeed; 2],
}
/// Original on-foot idle action value (mafia-re 113b5b6
/// game/actors/C_human.h:137 HUMAN_ACTION_STAND; the live word is `int`
/// action_state per C_human.h:824-826, save-packed as ushort per the
/// S_human_savegame 0x6d field, so the Rust owner keeps the PC 32-bit signed
/// width as i32). WALK, FALL and JUMP are owned below by the Movement slice;
/// the remaining HUMAN_ACTION_* values are written by the DEFERRED Update and
/// car AI, so they take no constants here.
pub const HUMAN_ACTION_STAND: i32 = 1;
/// Original walking action value (mafia-re 113b5b6
/// game/actors/C_human.h:138 HUMAN_ACTION_WALK; same PC 32-bit signed word
/// as HUMAN_ACTION_STAND). Read by the Movement dispatch writer of STAND/FALL
/// transitions; the Go_*/Update writers stay DEFERRED.
pub const HUMAN_ACTION_WALK: i32 = 2;
/// Original falling action value (mafia-re 113b5b6 game/actors/C_human.h:139
/// HUMAN_ACTION_FALL; same PC 32-bit signed word). Written by MovementIntern
/// (landing clears it to STAND) and by the Movement fall entry; the landing
/// Hit/PersonAnim/particle/sound effects stay DEFERRED.
pub const HUMAN_ACTION_FALL: i32 = 3;
/// Original jump action value (mafia-re 113b5b6 game/actors/C_human.h:147
/// HUMAN_ACTION_JUMP; same PC 32-bit signed word). Read by MovementIntern
/// (slope projection skipped, landing converts it to STAND); the Do_Jump
/// writer stays DEFERRED.
pub const HUMAN_ACTION_JUMP: i32 = 11;
/// Original seated-in-car action value (mafia-re 113b5b6
/// game/actors/C_human.h:145 HUMAN_ACTION_CAR; same PC 32-bit signed word
/// as HUMAN_ACTION_STAND). Written here only by the Intern_UseCar seat core;
/// the Movement and car-function writers of the remaining HUMAN_ACTION_*
/// values stay DEFERRED.
pub const HUMAN_ACTION_CAR: i32 = 9;
/// Original stealing-car action value (mafia-re c894500
/// `game/actors/C_human.h:152 HUMAN_ACTION_STEAL`).
pub const HUMAN_ACTION_STEAL: i32 = 10;
/// `C_human::human_flags` bit 0 (mafia-re c894500 `game/actors/C_human.h:54`).
pub const HUMANF_WALK_HALF: u32 = 0x1;
/// `C_human::human_flags` bit 1 (mafia-re c894500 `game/actors/C_human.h:55`):
/// set by `C_entity::GameInit` when the entity program handles
/// `EVENT_HIT_FROM_PLAYER`.
pub const HUMANF_EVENT_HIT_FROM_PLAYER: u32 = 0x2;
/// `C_human::pose_flags` bit masks (mafia-re c894500 `game/actors/C_human.h:430-433`,
/// verified at `Game.exe 0x57a560`).
pub const HUMAN_POSEF_NEW: u32 = 0x1;
pub const HUMAN_POSEF_AIMED: u32 = 0x2;
pub const HUMAN_POSEF_NULL_ROTATE: u32 = 0x4;
pub const HUMAN_POSEF_FORCE_RECORD: u32 = 0x8;
/// `S_item_def::flags` scope bit (mafia-re c894500 `game/g_material.h:133`).
pub const ITEMF_SCOPE: u32 = 0x4000;
/// `gameItemTable` weapon ids referenced by `ChangeWeaponModel` (mafia-re
/// c894500 `game/g_material.h:149-156`).
pub const GAMEITEM_SW_MAGNUM: u16 = 7;
pub const GAMEITEM_SAWED_OFF: u16 = 12;
pub const GAMEITEM_SPRINGFIELD: u16 = 13;
pub const GAMEITEM_MOSIN_NAGANT: u16 = 14;
/// Sound table indices for pump/bolt weapons in `ChangeWeaponModel` (mafia-re
/// c894500 `game/actors/C_human.h:67-68`).
pub const SOUND_SHOTGUN_PUMP: u32 = 0xd7;
pub const SOUND_RIFLE_BOLT: u32 = 0xbe;
/// Hit-part ids for `C_ShotSkeleton` (`vzoroveKosti`, mafia-re c894500
/// `game/actors/C_human.h:29-34`, verified against `Game.exe 0x637fd8`).
pub const HIT_PART_HAND_R: u32 = 1;
pub const HIT_PART_HAND_L: u32 = 2;
pub const HIT_PART_LEG_R: u32 = 3;
pub const HIT_PART_LEG_L: u32 = 4;
pub const HIT_PART_BODY: u32 = 5;

/// `C_ShotSkeleton` joint and bone counts (`g_shot.h:23, 37`).
pub const SHOT_JOINT_COUNT: usize = 16;
pub const SHOT_BONE_COUNT: usize = 10;

/// Joint indices into `SHOT_JOINT_NAMES` / `ShotSkeleton::joints` (`g_shot.h:7-22`).
pub const SHOT_JOINT_R_HAND: usize = 0;
pub const SHOT_JOINT_R_ELBOW: usize = 1;
pub const SHOT_JOINT_R_ARM: usize = 2;
pub const SHOT_JOINT_R_FOOT: usize = 3;
pub const SHOT_JOINT_R_SHIN: usize = 4;
pub const SHOT_JOINT_R_THIGH: usize = 5;
pub const SHOT_JOINT_L_HAND: usize = 6;
pub const SHOT_JOINT_L_ELBOW: usize = 7;
pub const SHOT_JOINT_L_ARM: usize = 8;
pub const SHOT_JOINT_L_FOOT: usize = 9;
pub const SHOT_JOINT_L_SHIN: usize = 10;
pub const SHOT_JOINT_L_THIGH: usize = 11;
pub const SHOT_JOINT_BASE: usize = 12;
pub const SHOT_JOINT_BACK1: usize = 13;
pub const SHOT_JOINT_BACK3: usize = 14;
pub const SHOT_JOINT_NECK: usize = 15;

/// Exact 16 `jointName` strings from `Game.exe 0x637f98` (mafia-re c894500
/// `game/actors/g_shot.cpp:9-27`).
pub const SHOT_JOINT_NAMES: [&str; SHOT_JOINT_COUNT] = [
    "r_hand", "r_elbow", "r_arm", "r_foot", "r_shin", "r_thigh", "l_hand", "l_elbow", "l_arm",
    "l_foot", "l_shin", "l_thigh", "base", "back1", "back3", "neck",
];

/// One `S_shot_bone` descriptor (`g_shot.h:27-34`, 0x18 bytes in `Game.exe`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShotBone {
    pub joint0: usize,
    pub joint1: usize,
    pub start: f32,
    pub end: f32,
    pub radius: f32,
    pub part: u32,
}

/// Exact 10 `vzoroveKosti` bone descriptors from `Game.exe 0x637fd8` (mafia-re
/// c894500 `game/actors/g_shot.cpp:31-42`, IEEE-754 bits verified against
/// pinned `Game.exe`).
pub const SHOT_MODEL_BONES: [ShotBone; SHOT_BONE_COUNT] = [
    ShotBone {
        joint0: SHOT_JOINT_R_HAND,
        joint1: SHOT_JOINT_R_ELBOW,
        start: -0.5,
        end: 1.2,
        radius: 0.06,
        part: HIT_PART_HAND_R,
    },
    ShotBone {
        joint0: SHOT_JOINT_L_HAND,
        joint1: SHOT_JOINT_L_ELBOW,
        start: -0.5,
        end: 1.2,
        radius: 0.06,
        part: HIT_PART_HAND_L,
    },
    ShotBone {
        joint0: SHOT_JOINT_R_ELBOW,
        joint1: SHOT_JOINT_R_ARM,
        start: 0.0,
        end: 1.3,
        radius: 0.08,
        part: HIT_PART_HAND_R,
    },
    ShotBone {
        joint0: SHOT_JOINT_L_ELBOW,
        joint1: SHOT_JOINT_L_ARM,
        start: 0.0,
        end: 1.3,
        radius: 0.08,
        part: HIT_PART_HAND_L,
    },
    ShotBone {
        joint0: SHOT_JOINT_R_FOOT,
        joint1: SHOT_JOINT_R_SHIN,
        start: -0.3,
        end: 1.1,
        radius: 0.1,
        part: HIT_PART_LEG_R,
    },
    ShotBone {
        joint0: SHOT_JOINT_L_FOOT,
        joint1: SHOT_JOINT_L_SHIN,
        start: -0.3,
        end: 1.1,
        radius: 0.1,
        part: HIT_PART_LEG_L,
    },
    ShotBone {
        joint0: SHOT_JOINT_R_SHIN,
        joint1: SHOT_JOINT_R_THIGH,
        start: 0.1,
        end: 1.2,
        radius: 0.12,
        part: HIT_PART_LEG_R,
    },
    ShotBone {
        joint0: SHOT_JOINT_L_SHIN,
        joint1: SHOT_JOINT_L_THIGH,
        start: 0.1,
        end: 1.2,
        radius: 0.12,
        part: HIT_PART_LEG_L,
    },
    ShotBone {
        joint0: SHOT_JOINT_BACK1,
        joint1: SHOT_JOINT_BACK3,
        start: -0.5,
        end: 1.2,
        radius: 0.17,
        part: HIT_PART_BODY,
    },
    ShotBone {
        joint0: SHOT_JOINT_BACK3,
        joint1: SHOT_JOINT_NECK,
        start: 0.5,
        end: 3.0,
        radius: 0.12,
        part: HIT_PART_HEAD,
    },
];

/// `C_ShotSkeleton` (`g_shot.h:41-59`, `g_shot.cpp:45-52`, GAME `0x5d6f80`):
/// 16 model joint frame handles plus the 10 `vzoroveKosti` hit-bone segments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShotSkeleton {
    pub joints: [Option<FrameKey>; SHOT_JOINT_COUNT],
    pub bones: [ShotBone; SHOT_BONE_COUNT],
}

impl ShotSkeleton {
    /// GAME `0x5d6f80` (RVA `0x1d6f80`) `C_ShotSkeleton::Init(I3D_frame *frm)`:
    /// looks up each of the 16 `SHOT_JOINT_NAMES` via `find_child` (`ENUMF_ALL`)
    /// and copies the 10 `SHOT_MODEL_BONES` descriptors. Returns how many joint
    /// frames were found.
    pub fn init(&mut self, mut find_child: impl FnMut(&str) -> Option<FrameKey>) -> usize {
        let mut found = 0;
        for (slot, name) in self.joints.iter_mut().zip(SHOT_JOINT_NAMES.iter()) {
            *slot = find_child(name);
            if slot.is_some() {
                found += 1;
            }
        }
        self.bones = SHOT_MODEL_BONES;
        found
    }

    /// Clear all resolved joint handles (e.g. on `GameDone` or model unload).
    pub fn clear(&mut self) {
        self.joints = [None; SHOT_JOINT_COUNT];
    }

    /// Number of currently resolved joint frames.
    pub fn resolved_joint_count(&self) -> usize {
        self.joints.iter().filter(|j| j.is_some()).count()
    }
}

/// Live session handles and runtime state established by `C_human::GameInit`
/// (GAME `0x574bd0`, mafia-re `c894500` `game/actors/C_human.cpp:3188-3429`)
/// and torn down by `C_human::GameDone` (GAME `0x5757c0`).
#[derive(Debug, Default)]
pub struct HumanGameInitRuntime {
    pub game_init_entered: bool,
    pub scene_detached: bool,
    pub base_frame_key: Option<FrameKey>,
    pub coll_objects: [Option<DynamicCollisionObject>; 2],
    pub coll_frames: [Option<FrameKey>; 2],
    pub colls_active: bool,
    /// `[back1, back2, neck]` pose handles from `CreatePose` / `SetPose`.
    pub poses: [Option<PoseId>; 3],
    pub pose_back1_dir: [f32; 3],
    pub pose_back2_dir: [f32; 3],
    pub pose_neck_dir: [f32; 3],
    pub pose_flags: u32,
    pub pose_moving: bool,
    pub pose_pos: [f32; 3],
    pub step_sound: Option<SoundKey>,
    pub weapon_sound: Option<SoundKey>,
    pub reload_sound: Option<SoundKey>,
    pub pump_sound: Option<SoundKey>,
    pub voice: Option<SoundKey>,
    pub notify_frame: Option<FrameKey>,
    pub shadow_frame: Option<FrameKey>,
    pub weapon_model: Option<ModelKey>,
    pub weapon_model2: Option<ModelKey>,
    pub right_hand: Option<FrameKey>,
    pub left_hand: Option<FrameKey>,
    pub left_hand_target: Option<FrameKey>,
    pub right_hand_target: Option<FrameKey>,
    pub cartridge_frame: Option<FrameKey>,
    pub shot_frame: Option<FrameKey>,
    pub strike_frames: [Option<FrameKey>; 4],
    pub num_strike_frames: usize,
    pub muzzle: i32,
    pub shot_skeleton: ShotSkeleton,
    pub cutscene_channel_0: bool,
    pub cutscene_blending: bool,
    pub cutscene_blend: f32,
    pub tck_time: u32,
    pub tck_on: bool,
    pub ground_material: u8,
    pub tilt: f32,
    pub dead: bool,
    pub rendered: bool,
    pub act_state: i32,
    pub pos: [f32; 3],
    pub move_pos: [f32; 3],
    pub last_velocity: [f32; 3],
    pub velocity_ramp: f32,
    pub fall: f32,
    pub action_time: i32,
    pub idle_time: i32,
    pub breath_time: i32,
    pub throw_swung: bool,
    pub striking: bool,
    pub dead_time: i32,
    pub last_fire_time: u32,
    pub track_test: u32,
    pub bleed_count: i32,
    pub human_flags: u32,
    pub move_time: u32,
    pub move_ratio: f32,
    pub step_time: u32,
    pub move_coll: i32,
    pub anim_set: i32,
    pub anim_left: bool,
    pub car_stance: i32,
    pub car_stance_time: i32,
    pub car_anim_index: i32,
    pub car_anim_length: i32,
    pub car_aim: f32,
    pub last_hit_time: u32,
    pub shots: f32,
    pub hits: f32,
    pub prev_shots: f32,
    pub prev_hits: f32,
    pub last_hit_render: u32,
    pub dead_body_human: u32,
    pub dead_body_time: i32,
    pub lower_coll_off: bool,
    pub death_pos_set: bool,
    pub stealing_car: Option<ActorReferenceId>,
    pub freeze_time: i32,
    pub effect_step: i32,
    pub effect_pos: f32,
    pub effect_speed: f32,
    pub effect_frame: Option<FrameKey>,
    pub pump_time: i32,
    pub hand_clip: Option<FrameKey>,
    pub killer: Option<ActorReferenceId>,
    pub scream_areas: u16,
    pub no_fuel_car: u32,
    pub next_car_action: i32,
    pub car_action_time: i32,
    pub temp_driver: bool,
    pub last_car: Option<ActorReferenceId>,
    pub ab_created: bool,
    pub strike_time: u32,
    pub locked_car: Option<ActorReferenceId>,
    pub locked_vehicle: Option<ActorReferenceId>,
    pub orig_model: Option<String>,
    pub move_anims: Vec<MoveAnimSlot>,
    pub using_objects: [Option<HumanDeadBodyUsingObject>; 2],
    pub loc: Option<AiLoc>,
    pub loc_segs: Vec<AiSegStat>,
    pub blob_log: AiBlobLog,
    pub cutscene_step: i32,
    pub act_flags: u32,
    pub actor_type: u32,
    pub actor_subtype: u32,
    pub throw_dir: [f32; 3],
    pub throw_time: i32,
    pub ground_normal: [f32; 3],
    pub track_test_pos: [f32; 3],
    pub bleed_time: i32,
    pub hit_ratio: f32,
    pub ratio_time: i32,
    pub steal_sound: i32,
    pub strike_pos: [[f32; 3]; 4],
    pub climb_scale: f32,
    pub climb_reach: f32,
    pub death_pos: [f32; 3],
    pub death_move: [f32; 3],
    pub death_time: i32,
    pub death_length: i32,
    pub net_direct: bool,
    pub box_index: i32,
    pub traffic_frame: bool,
    pub traffic_element: Option<u32>,
    pub cutscene_records: HumanCutsceneRecordStore,
}

/// Staged dead-body `using_objects[0..2]` record built by `C_human::ChangeState`
/// (`ACTSTATE_NONE` while `dead`, `C_human.cpp:3146-3171`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HumanDeadBodyUsingObject {
    pub pos: [f32; 3],
    pub radius_sq: f32,
    pub flags: u32,
    pub item_id: u16,
    pub ammo_loaded: u32,
}

/// Collision exclusion mask skipping dynamic objects (`g_colls.h:39`).
pub const COLF_ALL: u32 = 0xffff_ffff;
/// Human dynamic-collision flag (`g_colls.h:84`).
pub const DYNCOLLF_HUMAN: u32 = 0x100;
/// Dropped-item dynamic-collision flag (`g_colls.h:103`).
pub const DYNCOLLF_DROPPED: u32 = 0x80000;
/// Dynamic-collision sphere height offsets above `coll_frames[0..2]` (`C_human.cpp:3688`).
pub const DYN_COLLS_OFFSET: [f32; 2] = [0.8, -0.3];

/// `I3D_frame::m_FrmFlags` bits modified by `SettleOnGround` (`I3d_common.h:266-293`).
pub const FRMFLAGS_ROT_VALID: u32 = 0x4;
pub const FRMFLAGS_QUAT_VALID: u32 = 0x8;
pub const FRMFLAGS_MAT_VALID: u32 = 0x10;
pub const FRMFLAGS_WMAT_VALID: u32 = 0x20;
pub const FRMFLAGS_HR_BOUND_W_VALID: u32 = 0x100;
pub const FRMFLAGS_UPDATE: u32 = 0x4000_0000;

/// Force-feedback effect type enum values (`ijoy.h:133-144`).
pub const FF_CONSTANT_FORCE: u32 = 0;
pub const FF_RAMP_FORCE: u32 = 1;
pub const FF_SINE: u32 = 3;

/// Actor states (`C_actor.h:66-68`).
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

/// Actor types used by `Use_Actor` / `UpdateDynColl` (`C_actor.h:21-43`).
pub const ACTOR_DOOR: u32 = 6;
pub const ACTOR_RAILWAY: u32 = 8;
pub const ACTOR_TURNOUT: u32 = 0x18;

/// Door states (`C_door.h:50-53`).
pub const DOOR_STATE_OPEN: i32 = 0;
pub const DOOR_STATE_CLOSED: i32 = 1;
pub const DOOR_STATE_OPENING: i32 = 2;
pub const DOOR_STATE_CLOSING: i32 = 3;

/// Human vehicle action selectors (`C_human.h:158-163`).
pub const HUMAN_VEHICLE_CAR_IN: i32 = 1;
pub const HUMAN_VEHICLE_CAR_OUT: i32 = 2;
pub const HUMAN_VEHICLE_RAILWAY_IN: i32 = 3;
pub const HUMAN_VEHICLE_RAILWAY_OUT: i32 = 4;
pub const HUMAN_VEHICLE_CAR_THROWN_OUT: i32 = 5;
pub const HUMAN_VEHICLE_SEAT_CHANGE: i32 = 6;

/// Deferred car action selectors (`C_human.h:168-170`).
pub const HUMAN_CAR_ACTION_CLIMB_OVER: i32 = 1;
pub const HUMAN_CAR_ACTION_GET_OUT: i32 = 2;
pub const HUMAN_CAR_ACTION_DUE: i32 = 100;

/// Car stances (`C_human.h:325-327`).
pub const HUMAN_CARSTANCE_SEATED: i32 = 0;
pub const HUMAN_CARSTANCE_STEERING: i32 = 1;
pub const HUMAN_CARSTANCE_AIMED: i32 = 2;

/// `Use_Actor` direction selectors (`C_human.h:335-336`).
pub const HUMAN_USE_IN: i32 = 1;
pub const HUMAN_USE_OUT: i32 = 2;

/// Dead action state (`C_human.h:150`).
pub const HUMAN_ACTION_DEAD: i32 = 8;

/// Mass property index (`C_human.h:88`).
pub const HUMAN_PROPERTY_MASS: usize = 14;

/// Animation note for skipping car-door opening (`C_human.h:1497`).
pub const NOTE_SKIP_DOOR: i32 = 0x56;

/// Medium effects option threshold (`settings.h:23`).
pub const OPTION_MEDIUM: u32 = 1;

/// Weapon effect selectors (`C_human.h:210-216`).
pub const WEAPON_EFFECT_OPEN: i32 = 0x49;
pub const WEAPON_EFFECT_CLOSE: i32 = 0x4a;
pub const WEAPON_EFFECT_PUMP: i32 = 0x4b;
pub const WEAPON_EFFECT_SHELLS: i32 = 0x4c;
pub const WEAPON_EFFECT_NEW_CLIP: i32 = 0x4d;
pub const WEAPON_EFFECT_SHOT: i32 = 0x50;
pub const WEAPON_EFFECT_LAST_SHOT: i32 = 0x51;

/// Dropped-item hit sound indices (`C_human.cpp:6180-6186`).
pub const HITSOUND_GRENADE: i32 = 0;
pub const HITSOUND_BUCKET: i32 = 3;
pub const HITSOUND_FLASHLIGHT: i32 = 8;
pub const HITSOUND_PISTOL: i32 = 9;
pub const HITSOUND_WOODEN: i32 = 10;
pub const HITSOUND_MELEE: i32 = 11;
pub const HITSOUND_LONG_GUN: i32 = 12;

/// Game item IDs referenced by `DropOutItems` / `StartWeaponEffect` / `ChangeState` (`g_material.h:144-174`).
pub const GAMEITEM_SPECIAL_ACTION: u16 = 1;
pub const GAMEITEM_KNUCKLEDUSTER: u16 = 2;
pub const GAMEITEM_KNIFE: u16 = 3;
pub const GAMEITEM_BASEBALL_BAT: u16 = 4;
pub const GAMEITEM_COLT_DETECTIVE: u16 = 6;
pub const GAMEITEM_SW_MP: u16 = 8;
pub const GAMEITEM_THOMPSON: u16 = 10;
pub const GAMEITEM_BUCKET: u16 = 17;
pub const GAMEITEM_FLASHLIGHT: u16 = 18;
pub const GAMEITEM_BAR: u16 = 20;
pub const GAMEITEM_CROWBAR: u16 = 25;
pub const GAMEITEM_BOARD: u16 = 28;
pub const GAMEITEM_BOTTLE: u16 = 29;
pub const GAMEITEM_SWORD: u16 = 31;

/// HUD indicator bitmasks cleared on car entry/exit/item drop (`g_indicators.h:36-59`).
pub const INDF_TACHOMETR: u32 = 0x2;
pub const INDF_CROSSHAIR: u32 = 0x20;
pub const INDF_SPEED_LIMITER: u32 = 0x100;
pub const INDF_THIEF: u32 = 0x1000;
pub const INDF_MAP: u32 = 0x2000;
pub const INDF_CAR_DAMAGE: u32 = 0x10000;
pub const INDF_RADAR: u32 = 0x80000;

/// Car death / wreck-exit / throw-out / rail animation IDs (`C_actor.h:766-789`).
pub const ANIM_SMRT_AUTO_RIDIC01: i32 = 0x10a;
pub const ANIM_SMRT_AUTO_SPOL_IN01: i32 = 0x10b;
pub const ANIM_SMRT_AUTO_SPOL_IN02: i32 = 0x10c;
pub const ANIM_SMRT_AUTO_SPOL_OUTL: i32 = 0x10d;
pub const ANIM_SMRT_AUTO_SPOL_OUTR: i32 = 0x10e;
pub const ANIM_AUTO_LEZENI_Z_VRAKU: i32 = 0x12f;
pub const ANIM_VYHOZ_FRONT_L: i32 = 0x134;
pub const ANIM_VYHOZ_FRONT_R: i32 = 0x135;
pub const ANIM_VYHOZ_BACK_L: i32 = 0x136;
pub const ANIM_VYHOZ_BACK_R: i32 = 0x137;
pub const ANIM_VYHOZ_MRT_FRONT_L: i32 = 0x138;
pub const ANIM_VYHOZ_MRT_FRONT_R: i32 = 0x139;
pub const ANIM_VYHOZ_MRT_BACK_L: i32 = 0x13a;
pub const ANIM_VYHOZ_MRT_BACK_R: i32 = 0x13b;
pub const ANIM_SALINA_NASTUP: i32 = 0x140;
pub const ANIM_SALINA_VYSTUP: i32 = 0x141;

/// `GetAnimIDForUseCar` bit offsets (`C_human.cpp:5574-5577`).
const USECAR_ANIM_RIGHT: i32 = 0x1;
const USECAR_ANIM_BACK: i32 = 0x2;
const USECAR_ANIM_BIG: i32 = 0x4;
const USECAR_ANIM_OUT: i32 = 0x10;

/// Safe 3D math helpers mirroring LS3DF `S_vector` / `S_matrix` / `S_quat`.
const MATH_MRG_ZERO: f32 = 1e-8;

#[inline]
fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn vec3_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[inline]
fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn vec3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn vec3_square(v: [f32; 3]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

#[inline]
fn vec3_magnitude(v: [f32; 3]) -> f32 {
    let sq = vec3_square(v);
    if !sq.is_finite() || sq < MATH_MRG_ZERO {
        return 0.0;
    }
    if (sq - 1.0).abs() < MATH_MRG_ZERO {
        return 1.0;
    }
    sq.sqrt()
}

#[inline]
fn vec3_normalize(v: [f32; 3]) -> [f32; 3] {
    let sq = vec3_square(v);
    if !sq.is_finite() {
        return [0.0, 1.0, 0.0];
    }
    if (sq - 1.0).abs() < MATH_MRG_ZERO {
        return v;
    }
    if sq < MATH_MRG_ZERO {
        if v[0] != 0.0 {
            return [if v[0] < 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0];
        }
        if v[2] != 0.0 {
            return [0.0, 0.0, if v[2] < 0.0 { -1.0 } else { 1.0 }];
        }
        return [0.0, if v[1] < 0.0 { -1.0 } else { 1.0 }, 0.0];
    }
    let inv = 1.0 / sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

#[inline]
fn vec3_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let len_a = vec3_magnitude(a);
    let len_b = vec3_magnitude(b);
    let denom = len_a * len_b;
    if denom <= 0.0 || !denom.is_finite() {
        return f32::NAN;
    }
    let cos = vec3_dot(a, b) / denom;
    if !cos.is_finite() {
        return f32::NAN;
    }
    cos.clamp(-1.0, 1.0).acos()
}

#[inline]
fn mat4_identity() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

#[inline]
fn mat4_mul_point(v: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0] + m[3][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1] + m[3][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2] + m[3][2],
    ]
}

#[inline]
fn mat4_mul_dir(v: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2],
    ]
}

fn mat4_inverse(mat: &[[f32; 4]; 4]) -> Option<[[f32; 4]; 4]> {
    let m00 = mat[1][1] * mat[2][2] - mat[2][1] * mat[1][2];
    let m10 = mat[2][2] * mat[1][0] - mat[2][0] * mat[1][2];
    let m20 = mat[2][1] * mat[1][0] - mat[1][1] * mat[2][0];
    let det = mat[0][0] * m00 - m10 * mat[0][1] + m20 * mat[0][2];
    if !det.is_finite() || det.abs() < MATH_MRG_ZERO {
        return None;
    }
    let inv_det = 1.0 / det;
    let r00 = m00 * inv_det;
    let r01 = -(mat[2][2] * mat[0][1] - mat[2][1] * mat[0][2]) * inv_det;
    let r02 = (mat[1][2] * mat[0][1] - mat[0][2] * mat[1][1]) * inv_det;
    let r10 = -m10 * inv_det;
    let r11 = (mat[2][2] * mat[0][0] - mat[2][0] * mat[0][2]) * inv_det;
    let r12 = -(mat[1][2] * mat[0][0] - mat[0][2] * mat[1][0]) * inv_det;
    let r20 = m20 * inv_det;
    let r21 = -(mat[2][1] * mat[0][0] - mat[2][0] * mat[0][1]) * inv_det;
    let r22 = (mat[1][1] * mat[0][0] - mat[1][0] * mat[0][1]) * inv_det;
    let t0 = -(mat[3][0] * r00 + mat[3][1] * r10 + mat[3][2] * r20);
    let t1 = -(mat[3][0] * r01 + mat[3][1] * r11 + mat[3][2] * r21);
    let t2 = -(mat[3][0] * r02 + mat[3][1] * r12 + mat[3][2] * r22);
    Some([
        [r00, r01, r02, 0.0],
        [r10, r11, r12, 0.0],
        [r20, r21, r22, 0.0],
        [t0, t1, t2, 1.0],
    ])
}

/// LS3DF `S_matrix::SetDir3(dir, up)` (`I3d_math.cpp:654-668`).
fn mat4_set_dir3(m: &mut [[f32; 4]; 4], dir: [f32; 3], up: [f32; 3]) {
    let z = vec3_normalize(dir);
    let mut u = vec3_sub(up, vec3_scale(z, vec3_dot(up, z)));
    if vec3_dot(u, u) < MATH_MRG_ZERO {
        u = vec3_sub([0.0, 0.0, 1.0], vec3_scale(z, z[2]));
        if vec3_dot(u, u) < MATH_MRG_ZERO {
            u = vec3_sub([0.0, 1.0, 0.0], vec3_scale(z, z[1]));
            if vec3_dot(u, u) < MATH_MRG_ZERO {
                u = [0.0, 1.0, 0.0];
            }
        }
    }
    let y = vec3_normalize(u);
    let x = vec3_normalize(vec3_cross(u, dir));
    m[0][0] = x[0];
    m[0][1] = x[1];
    m[0][2] = x[2];
    m[1][0] = y[0];
    m[1][1] = y[1];
    m[1][2] = y[2];
    m[2][0] = z[0];
    m[2][1] = z[1];
    m[2][2] = z[2];
}

/// LS3DF `S_quat::Make(axis, angle)` returning `[s, x, y, z]` (`I3d_math.cpp:1020-1035`).
fn quat_make_axis_angle(axis: [f32; 3], angle: f32) -> [f32; 4] {
    if !angle.is_finite() {
        return [1.0, 0.0, 0.0, 0.0];
    }
    let half = angle * 0.5;
    let s = half.cos();
    let sin_h = half.sin();
    let x = axis[0] * sin_h;
    let y = axis[1] * sin_h;
    let z = axis[2] * sin_h;
    let sq = x * x + y * y + z * z + s * s;
    if !sq.is_finite() || sq < MATH_MRG_ZERO {
        return [1.0, 0.0, 0.0, 0.0];
    }
    if (sq - 1.0).abs() < MATH_MRG_ZERO {
        return [s, x, y, z];
    }
    let inv = 1.0 / sq.sqrt();
    [s * inv, x * inv, y * inv, z * inv]
}

/// LS3DF `S_quat::RotationMatrix()(2)` (`I3d_math.cpp:960-997`), quaternion `[s, x, y, z]`.
fn quat_rotation_matrix_z(q: [f32; 4]) -> [f32; 3] {
    let [s, vx, vy, vz] = q;
    if !s.is_finite() || s.abs() >= 1.0 {
        return [0.0, 0.0, 1.0];
    }
    let x2 = vx + vx;
    let y2 = vy + vy;
    let z2 = vz + vz;
    let xx = vx * x2;
    let xz = vx * z2;
    let yy = vy * y2;
    let yz = vy * z2;
    let wx = s * x2;
    let wy = s * y2;
    [xz - wy, yz + wx, 1.0 - (xx + yy)]
}

/// LS3DF `S_matrix::SetRot(const S_quat &q)` (`I3d_math.cpp:686-729`), quaternion `[s, x, y, z]`.
fn mat4_set_rot(q: [f32; 4]) -> [[f32; 4]; 4] {
    const QUAT_ONE_LIMIT: f32 = 1.0 - MATH_MRG_ZERO;
    let [s, vx, vy, vz] = q;
    if !s.is_finite() || !vx.is_finite() || !vy.is_finite() || !vz.is_finite() {
        return mat4_identity();
    }
    if s.abs() >= QUAT_ONE_LIMIT {
        return mat4_identity();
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

/// LS3DF `S_matrix::SetDir(const S_vector &dir)` (`I3d_math.cpp:631-649`).
fn mat4_set_dir(dir: [f32; 3]) -> [[f32; 4]; 4] {
    let mut m = mat4_identity();
    let z = vec3_normalize(dir);
    m[2][0] = z[0];
    m[2][1] = z[1];
    m[2][2] = z[2];
    let sq = dir[2] * dir[2] + dir[0] * dir[0];
    if sq.is_finite() && sq > MATH_MRG_ZERO {
        if (sq - 1.0).abs() < MATH_MRG_ZERO {
            m[0][0] = dir[2];
            m[0][2] = -dir[0];
        } else {
            let f = 1.0 / sq.sqrt();
            m[0][0] = dir[2] * f;
            m[0][2] = -(dir[0] * f);
        }
    }
    if dir[2].abs() + dir[0].abs() > MATH_MRG_ZERO {
        let x = vec3_normalize([dir[2], 0.0, -dir[0]]);
        m[0][0] = x[0];
        m[0][1] = x[1];
        m[0][2] = x[2];
    }
    let y = vec3_cross([m[0][0], m[0][1], m[0][2]], dir);
    m[1][0] = -y[0];
    m[1][1] = -y[1];
    m[1][2] = -y[2];
    m
}

/// LS3DF `S_quat::operator*` (`[s, x, y, z]`).
fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [sa, ax, ay, az] = a;
    let [sb, bx, by, bz] = b;
    let s = sa * sb - (ax * bx + ay * by + az * bz);
    let x = sa * bx + sb * ax + (ay * bz - az * by);
    let y = sa * by + sb * ay + (az * bx - ax * bz);
    let z = sa * bz + sb * az + (ax * by - ay * bx);
    [s, x, y, z]
}

/// LS3DF `S_quat::Make(const S_matrix &m)` (`I3d_math.cpp:1054-1157`), safe against NaN/Inf.
fn quat_make_from_mat4(m: &[[f32; 4]; 4]) -> [f32; 4] {
    const QUAT_ONE_LIMIT: f32 = 1.0 - MATH_MRG_ZERO;
    let sx = vec3_magnitude([m[0][0], m[0][1], m[0][2]]);
    let sy = vec3_magnitude([m[1][0], m[1][1], m[1][2]]);
    let sz = vec3_magnitude([m[2][0], m[2][1], m[2][2]]);
    if !sx.is_finite() || !sy.is_finite() || !sz.is_finite() || sx + sy + sz < MATH_MRG_ZERO {
        return [1.0, 0.0, 0.0, 0.0];
    }
    let (mm, sx, sy, _sz) = if sx * sy * sz < MATH_MRG_ZERO {
        let mut mm = *m;
        let mut sx = sx;
        let mut sy = sy;
        let mut sz = sz;
        if sx < MATH_MRG_ZERO {
            let c = vec3_cross([m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]);
            let mag = vec3_magnitude(c);
            if mag < MATH_MRG_ZERO {
                mm[0][0] = 1.0;
                mm[0][1] = 0.0;
                mm[0][2] = 0.0;
                sx = 1.0;
            } else {
                mm[0][0] = c[0];
                mm[0][1] = c[1];
                mm[0][2] = c[2];
                sx = mag;
            }
        }
        if sy < MATH_MRG_ZERO {
            let c = vec3_cross([m[0][0], m[0][1], m[0][2]], [m[2][0], m[2][1], m[2][2]]);
            let mag = vec3_magnitude(c);
            if mag < MATH_MRG_ZERO {
                mm[1][0] = 0.0;
                mm[1][1] = 1.0;
                mm[1][2] = 0.0;
                sy = 1.0;
            } else {
                mm[1][0] = c[0];
                mm[1][1] = c[1];
                mm[1][2] = c[2];
                sy = mag;
            }
        }
        if sz < MATH_MRG_ZERO {
            let c = vec3_cross([m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]]);
            let mag = vec3_magnitude(c);
            if mag < MATH_MRG_ZERO {
                mm[2][0] = 0.0;
                mm[2][1] = 0.0;
                mm[2][2] = 1.0;
                sz = 1.0;
            } else {
                mm[2][0] = c[0];
                mm[2][1] = c[1];
                mm[2][2] = c[2];
                sz = mag;
            }
        }
        if sx * sy * sz < MATH_MRG_ZERO {
            return [1.0, 0.0, 0.0, 0.0];
        }
        (mm, sx, sy, sz)
    } else {
        (*m, sx, sy, sz)
    };
    let inv_x = 1.0 / sx;
    let inv_y = 1.0 / sy;
    let y_axis = [mm[1][0] * inv_y, mm[1][1] * inv_y, mm[1][2] * inv_y];
    let diag = [
        y_axis[0] + mm[0][0] * inv_x,
        y_axis[1] + mm[0][1] * inv_x,
        y_axis[2] + mm[0][2] * inv_x,
    ];
    let q1 = if y_axis[1].abs() >= QUAT_ONE_LIMIT {
        if y_axis[1] > 0.0 {
            [1.0, 0.0, 0.0, 0.0]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        }
    } else {
        let axis = vec3_normalize([y_axis[2], 0.0, -y_axis[0]]);
        quat_make_axis_angle(
            [-axis[0], -axis[1], -axis[2]],
            y_axis[1].clamp(-1.0, 1.0).acos(),
        )
    };
    let rot = if q1[0].abs() >= 1.0 {
        [1.0, 1.0, 0.0]
    } else {
        let m1 = mat4_set_rot(q1);
        [
            m1[0][0] + m1[1][0],
            m1[0][1] + m1[1][1],
            m1[0][2] + m1[1][2],
        ]
    };
    let d1 = vec3_sub(rot, y_axis);
    let d2 = vec3_sub(diag, y_axis);
    let d = vec3_dot(d1, d2);
    let q2 = if d.abs() >= QUAT_ONE_LIMIT {
        let normal = vec3_cross(y_axis, d1);
        let ang = if d > 0.0 { 0.0 } else { std::f32::consts::PI };
        if vec3_dot(normal, diag) > 0.0 {
            quat_make_axis_angle([-y_axis[0], -y_axis[1], -y_axis[2]], ang)
        } else {
            quat_make_axis_angle(y_axis, ang)
        }
    } else {
        let axis = vec3_normalize(vec3_cross(d1, d2));
        quat_make_axis_angle([-axis[0], -axis[1], -axis[2]], d.clamp(-1.0, 1.0).acos())
    };
    quat_mul(q1, q2)
}

/// LS3DF `S_quat::SetDir(const S_vector &dir, float roll)` (`I3d_math.cpp:1162-1169`).
fn quat_set_dir(dir: [f32; 3], roll: f32) -> [f32; 4] {
    let mut m = mat4_set_dir(dir);
    if roll.is_finite() && roll.abs() > MATH_MRG_ZERO {
        let c = roll.cos();
        let s = roll.sin();
        let rz = [
            [c, s, 0.0, 0.0],
            [-s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let mut prod = mat4_identity();
        for r in 0..3 {
            for col in 0..3 {
                prod[r][col] = rz[r][0] * m[0][col] + rz[r][1] * m[1][col] + rz[r][2] * m[2][col];
            }
        }
        m = prod;
    }
    quat_make_from_mat4(&m)
}

/// LS3DF `S_quat::Slerp(q, t, true)` (`I3d_math.cpp:1188-1221`), clamping `acos` input.
fn quat_slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    const DELTA: f32 = 0.0001;
    let mut cosom = a[1] * b[1] + a[2] * b[2] + a[3] * b[3] + a[0] * b[0];
    let to1 = if cosom < 0.0 {
        cosom = -cosom;
        [-b[0], -b[1], -b[2], -b[3]]
    } else {
        b
    };
    let (scale0, scale1) = if (1.0 - cosom) > DELTA {
        let omega = cosom.clamp(-1.0, 1.0).acos();
        let sinom = omega.sin();
        if sinom.abs() < MATH_MRG_ZERO {
            (1.0 - t, t)
        } else {
            (((1.0 - t) * omega).sin() / sinom, (t * omega).sin() / sinom)
        }
    } else {
        (1.0 - t, t)
    };
    [
        scale0 * a[0] + scale1 * to1[0],
        scale0 * a[1] + scale1 * to1[1],
        scale0 * a[2] + scale1 * to1[2],
        scale0 * a[3] + scale1 * to1[3],
    ]
}

/// Y-axis rotation matching `C_human::Update` (`C_human.cpp:2420-2426`).
fn rotate_dir_y(dir: [f32; 3], angle: f32) -> [f32; 3] {
    if !angle.is_finite() {
        return dir;
    }
    let c = angle.cos();
    let s = angle.sin();
    [dir[0] * c - dir[2] * s, dir[1], dir[0] * s + dir[2] * c]
}

/// Pure `C_human::GetAnimIDForUseCar` (`C_human.cpp:5580-5601`).
fn compute_anim_id_for_use_car(
    right: bool,
    front: bool,
    big: bool,
    _door_open: bool,
    leaving: bool,
    formula: bool,
) -> i32 {
    if formula {
        let mut id = if leaving {
            ANIM_FORMULE_VYSTUP_L
        } else {
            ANIM_FORMULE_NASTUP_L
        };
        if right {
            id += 2;
        }
        return id;
    }
    let mut id = 0;
    if right {
        id = USECAR_ANIM_RIGHT;
    }
    if !front {
        id |= USECAR_ANIM_BACK;
    }
    if big {
        id |= USECAR_ANIM_BIG;
    }
    if leaving {
        id |= USECAR_ANIM_OUT;
    }
    id + ANIM_AUTO_SM_NAS_FL
}

/// Pure `DropOutItems` item-id to hit-sound switch (`C_human.cpp:6236-6276`).
pub fn dropped_item_hit_sound(item_id: u16) -> i32 {
    match item_id {
        GAMEITEM_KNUCKLEDUSTER
        | GAMEITEM_KNIFE
        | GAMEITEM_BAR
        | GAMEITEM_CROWBAR
        | GAMEITEM_BOTTLE
        | GAMEITEM_SWORD => HITSOUND_MELEE,
        GAMEITEM_BASEBALL_BAT | GAMEITEM_BOARD => HITSOUND_WOODEN,
        GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MAGNUM | GAMEITEM_SW_MP => HITSOUND_PISTOL,
        id if i32::from(id) == GAMEITEM_COLT_1911 => HITSOUND_PISTOL,
        GAMEITEM_THOMPSON | GAMEITEM_SAWED_OFF | GAMEITEM_SPRINGFIELD | GAMEITEM_MOSIN_NAGANT => {
            HITSOUND_LONG_GUN
        }
        id if i32::from(id) == GAMEITEM_MOLOTOV || i32::from(id) == GAMEITEM_SHOTGUN => {
            HITSOUND_LONG_GUN
        }
        id if i32::from(id) == GAMEITEM_GRENADE => HITSOUND_GRENADE,
        GAMEITEM_BUCKET => HITSOUND_BUCKET,
        GAMEITEM_FLASHLIGHT => HITSOUND_FLASHLIGHT,
        _ => -1,
    }
}

/// Replace extension with `.tck` matching `strrchr(name, '.')` + `strcat(name, ".tck")`.
fn anim_name_to_tck(anim_name: &str) -> String {
    match anim_name.rfind('.') {
        Some(idx) => format!("{}.tck", &anim_name[..idx]),
        None => format!("{anim_name}.tck"),
    }
}

/// Collision line probe result used by `ground_delta*_y`, `settle_on_ground`,
/// `push_out_of_walls`, `slide_off_edge`, `can_drop_out_from_car*`, and car exits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionLineHit {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub material: u8,
}

/// Safe collision query boundary mirroring `gifCollision` vertical/horizontal line
/// and sphere-sweep probes plus dynamic-collision owner exclusion.
pub trait HumanCollisionProbe {
    fn test_line_v(
        &mut self,
        from: [f32; 3],
        dir: [f32; 3],
        dyn_flags: u32,
        flags2: u32,
    ) -> Option<CollisionLineHit>;

    fn test_line_h(
        &mut self,
        _from: [f32; 3],
        _dir: [f32; 3],
        _dyn_flags: u32,
        _flags2: u32,
    ) -> Option<CollisionLineHit> {
        None
    }

    fn test_sphere_b(
        &mut self,
        _from: [f32; 3],
        _dir: [f32; 3],
        _radius: f32,
        _dyn_flags: u32,
        _flags2: u32,
    ) -> bool {
        false
    }

    fn set_next_coll_owners(&mut self, _owners: &[HumanDynCollId]) {}

    fn clear_next_coll_owner(&mut self) {}
}

/// Frame transform state mutated by `SettleOnGround`, `PushOutOfWalls`, and `SlideOffEdge`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeathFrameState {
    pub pos: [f32; 3],
    pub world_pos: [f32; 3],
    pub dir: [f32; 3],
    pub world_matrix: [[f32; 4]; 4],
    pub parent_matrix: [[f32; 4]; 4],
    pub local_matrix: [[f32; 4]; 4],
    pub frm_flags: u32,
    pub updated: bool,
}

impl Default for DeathFrameState {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            world_pos: [0.0; 3],
            dir: [0.0, 0.0, 1.0],
            world_matrix: mat4_identity(),
            parent_matrix: mat4_identity(),
            local_matrix: mat4_identity(),
            frm_flags: 0,
            updated: false,
        }
    }
}

/// Sound-control backend for `C_human::SoundsChange` (GAME `0x5706a0`).
pub trait HumanSoundControlBackend {
    fn set_sound_on(&mut self, key: SoundKey, on: bool, immediately: bool);
}

/// Force-feedback effect handle set created by `InitFFEffects` and freed by `DoneFFEffects`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HumanForceFeedbackHandles {
    pub shot: i32,
    pub jump: i32,
    pub hit: i32,
    pub fall: i32,
}

/// Force-feedback backend for `C_human::InitFFEffects` / `DoneFFEffects`.
pub trait HumanForceFeedbackBackend {
    fn create_effect(
        &mut self,
        effect_type: u32,
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
    ) -> i32;
    fn set_constant_force(&mut self, handle: i32, magnitude: f32);
    fn set_periodic_force(
        &mut self,
        handle: i32,
        magnitude: f32,
        offset: f32,
        phase: u32,
        period: u32,
    );
    fn set_ramp_force(&mut self, handle: i32, start: f32, end: f32);
    fn delete_effect(&mut self, handle: i32);
}

/// Pose-frame backend for `C_human::PoseInterpolate` (GAME `0x578ee0`).
pub trait HumanPoseInterpolateBackend {
    /// Current `GetRot1()` quaternion `[s, x, y, z]` for pose slot (`0=back1, 1=back2, 2=neck`).
    fn pose_rot1(&self, slot: usize) -> Option<[f32; 4]>;
    fn set_pose_dir(&mut self, slot: usize, dir: [f32; 3], roll: f32);
    fn detach_pose(&mut self, bone_name: &str);
}

/// Frame/car context for `C_human::PoseSetPoseNormal` and `PoseSetPoseAimed`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HumanPoseTargetContext {
    pub car_is_car: bool,
    pub neck_world_pos: Option<[f32; 3]>,
    pub frame_world_dir: [f32; 3],
    pub frame_matrix: [[f32; 4]; 4],
}

/// Car context for `C_human::Can_DropOutFromCar_Free` (GAME `0x5802f0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarDropOutFreeContext {
    pub seat_valid: bool,
    pub seat_right: bool,
    pub car_matrix: [[f32; 4]; 4],
    pub car_dyn_coll: HumanDynCollId,
    pub seat_local_pos: [f32; 3],
}

/// Car/frame context for `C_human::Can_DropOutFromCar` (GAME `0x5805c0`).
#[derive(Clone, Debug, PartialEq)]
pub struct CarDropOutContext<'a> {
    pub seat_right_for_seat: &'a [Option<bool>],
    pub frame_matrix: [[f32; 4]; 4],
    pub frame_world_pos: [f32; 3],
    pub human_colls: &'a [HumanDynCollId],
    pub car_dyn_coll: HumanDynCollId,
}

/// Backend for `C_human::ShiftAnimation` (GAME `0x5747d0`).
pub trait HumanShiftAnimationBackend {
    fn lookup_anim_name(&self, anim_id: i32) -> Option<String>;
    fn note_keys_for_anim(
        &mut self,
        resolved_name: &str,
        link_name: &str,
    ) -> Option<Vec<(i32, i16)>>;
    fn tick_anim_machine_and_frame(&mut self, time: i32);
}

/// Backend for `C_human::ChangeState` (GAME `0x5748f0`).
pub trait HumanChangeStateBackend {
    fn is_entity(&self) -> bool;
    fn has_event_use_ab(&self) -> bool;
    fn activate_colls(&mut self, mode: i32);
    fn deactivate_colls(&mut self, keep_upper: bool);
    fn add_entity_using_object(&mut self);
    fn del_entity_using_object(&mut self);
    fn add_human_shadow(&mut self) -> Option<FrameKey>;
    fn del_human_shadow(&mut self);
    /// `(end_time, anim_time, blend)` for model animation channel `0` or `1`.
    fn channel_anim_state(&self, channel: usize) -> Option<(u32, u32, f32)>;
    fn tick_frame(&mut self, delta_ms: u32);
    fn find_back1_world_pos(&self) -> Option<[f32; 3]>;
    fn add_dead_body_using_object(&mut self, obj: HumanDeadBodyUsingObject);
    fn pose_validate(&mut self, valid: bool);
}

/// One dynamic collision sphere slot updated by `C_human::UpdateDynColl` (GAME `0x576040`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynCollUpdateSlot {
    pub flags: u32,
    pub frame_world_pos: [f32; 3],
    pub sphere_pos: [f32; 3],
}

/// Spawn specification emitted for each dropped item by `C_human::DropOutItems` (GAME `0x57faa0`).
#[derive(Clone, Debug, PartialEq)]
pub struct DroppedWeaponSpawn {
    pub model_name: String,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub scale: [f32; 3],
    pub hit_sound: i32,
    pub weight: f32,
    pub velocity: [f32; 3],
    pub friction: f32,
    pub item: HumanInventoryItem,
    pub fake_weapon_effect: bool,
    pub bez_zasobniku_effect: bool,
}

/// Backend for `C_human::DropOutItems` (GAME `0x57faa0`).
pub trait HumanDropOutItemsBackend {
    fn rnd(&mut self, max: u32) -> u32;
    fn is_player(&self) -> bool;
    fn clear_indicator_flags(&mut self, mask: u32);
    fn right_hand_world_pos(&self) -> [f32; 3];
    fn frame_world_pos(&self) -> [f32; 3];
    fn item_model_name(&self, item_id: u16) -> Option<String>;
    fn item_ammo_limits(&self, item_id: u16) -> Option<(u32, u32)>;
    fn num_game_items(&self) -> u32;
    fn spawn_dropped_weapon(&mut self, spawn: DroppedWeaponSpawn) -> bool;
}

/// Car/world context for `ZasrateLezeniZAuta_ve2rano` and `ZasrateVybliknutiZAuta_ve3rano`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarEmergencyExitContext {
    pub is_car: bool,
    pub car_matrix: [[f32; 4]; 4],
    pub car_world_pos: [f32; 3],
    pub car_world_dir: [f32; 3],
    pub ai_front: [f32; 3],
    pub ai_back: [f32; 3],
    pub seat_local_pos: [f32; 3],
    pub seat_left: bool,
    pub shvestky_active: bool,
    pub game_initialized: bool,
    pub is_player: bool,
}

/// Backend for `ZasrateLezeniZAuta_ve2rano` (GAME `0x580ca0`) and `ZasrateVybliknutiZAuta_ve3rano` (GAME `0x581220`).
pub trait HumanCarEmergencyExitBackend {
    fn set_car_engine_on(&mut self, on: bool, immediate: bool);
    fn shvestky_drive_car_none(&mut self);
    fn police_human_car_exit(&mut self, car: Option<ActorReferenceId>);
    fn set_frame_pos_dir_update(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn link_frame_to_primary_sector(&mut self, flags: u32);
    fn set_frame_sector_pos_from_base(&mut self);
    fn set_car_owner_none(&mut self, seat: i32, mass: f32);
    fn activate_colls(&mut self, mode: i32);
    fn add_human_shadow(&mut self) -> Option<FrameKey>;
    fn indicator_set_aimed(&mut self);
    fn clear_indicator_flags(&mut self, mask: u32);
    fn camera_push_mode_and_look_to_frame(&mut self);
    fn camera_set_car_none(&mut self);
    fn inventory_set_in_car_false_dropped(&mut self) -> Vec<HumanInventoryItem>;
    fn drop_out_items(&mut self, items: &[HumanInventoryItem]);
    fn change_weapon_model(&mut self);
    fn set_weapon_model_on(&mut self, key: ModelKey, on: bool);
    fn set_stage_blending_dir(&mut self);
    fn active_anim_length(&self) -> u32;
}

/// Backend for `C_human::_intern_ForceDeath` (GAME `0x5878d0`).
pub trait HumanForceDeathBackend {
    fn rnd(&mut self, max: u32) -> u32;
    fn rnd_float(&mut self) -> f32;
    fn lookup_anim_name(&self, anim_id: i32) -> Option<String>;
    fn play_anim_to_last_frame(&mut self, anim_name: &str);
    fn set_anim_machine_disabled(&mut self, disabled: bool);
    fn call_death(&mut self);
    fn set_act_state(&mut self, state: i32);
    fn pose_validate(&mut self, valid: bool);
    fn inventory_truncate(&mut self);
    fn do_weapon_drop(&mut self);
    fn frame_world_pos(&self) -> [f32; 3];
    fn game_effects_level(&self) -> u32;
    fn add_blood(&mut self, pos: [f32; 3], dir: [f32; 3], size: f32, kind: i32, flag: bool);
}

/// Context for `C_human::_intern_ThrowMeFromCar` (GAME `0x588b40`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowFromCarContext {
    pub is_car: bool,
    pub seat_valid: bool,
    pub seat_right: bool,
    pub seat_front: bool,
    pub car_matrix: [[f32; 4]; 4],
    pub frame_local_pos: [f32; 3],
    pub frame_local_dir: [f32; 3],
    pub frame_world_matrix_after: [[f32; 4]; 4],
    pub shvestky_active: bool,
    pub game_initialized: bool,
    pub is_player: bool,
}

/// Backend for `C_human::_intern_ThrowMeFromCar` (GAME `0x588b40`).
pub trait HumanThrowFromCarBackend {
    fn set_car_power(&mut self, power: f32, flag: bool);
    fn set_car_brake(&mut self, brake: f32);
    fn shvestky_drive_car_none(&mut self);
    fn set_car_owner_none(&mut self, seat: i32, mass: f32);
    fn set_car_door_lock_time(&mut self, time_ms: u32);
    fn set_frame_pos_dir_update(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn link_frame_to_primary_sector(&mut self, flags: u32);
    fn set_frame_sector_pos_from_base(&mut self);
    fn activate_colls(&mut self, mode: i32);
    fn add_dead_human_for_tick(&mut self);
    fn lookup_anim_name(&self, anim_id: i32) -> Option<String>;
    fn get_tck_end_point(&self, tck_name: &str, start_pos: [f32; 3]) -> [f32; 3];
    fn set_land_height(&mut self, height: f32);
    fn clear_indicator_flags(&mut self, mask: u32);
    fn camera_set_car_none(&mut self);
    fn set_car_free_look(&mut self, on: bool);
    fn camera_enable_free_look(&mut self, enable: bool, flag: bool);
    fn police_human_car_exit(&mut self, car: Option<ActorReferenceId>);
    fn inventory_set_in_car_false_dropped(&mut self) -> Vec<HumanInventoryItem>;
    fn drop_out_items(&mut self, items: &[HumanInventoryItem]);
    fn change_weapon_model(&mut self);
}

/// Backend for `C_human::Activate` (GAME `0x58ac90`).
pub trait HumanActivateBackend {
    fn actor_id(&self) -> u32;
    fn set_frame_on(&mut self, on: bool);
    fn frame_pos(&self) -> [f32; 3];
    fn frame_dir(&self) -> [f32; 3];
    fn init_anim_machine(&mut self);
    fn create_dyn_colls(&mut self) -> Vec<HumanDynCollId>;
    fn add_human_shadow(&mut self) -> Option<FrameKey>;
    fn change_weapon_model(&mut self);
    fn pose_validate(&mut self, valid: bool);
    fn lightness_add(&mut self, dir: [f32; 3]);
}

/// Backend for `C_human::Deactivate` (GAME `0x58b330`).
pub trait HumanDeactivateBackend {
    fn set_frame_on(&mut self, on: bool);
    fn del_using_object(&mut self, slot: usize);
    fn restore_orig_model(&mut self, orig_model: &str);
    fn lightness_del(&mut self);
    fn del_human_shadow(&mut self);
    fn stop_anims(&mut self);
    fn erase_dyn_colls(&mut self);
    fn reset_weapon_effects(&mut self);
    fn unlink_and_release_hand_clip(&mut self, clip: FrameKey);
}

/// Backend for `C_human::FreeHand` (GAME `0x58d020`).
pub trait HumanFreeHandBackend {
    fn do_holster(&mut self, requires_carry_drop: bool);
    /// Direct child model frames of `child_name` (`"r_hand"` or `"l_hand"`), in forward child order.
    fn hand_child_models(&self, child_name: &str) -> Vec<FrameKey>;
    fn add_frame_placement(&mut self, frame: FrameKey);
    fn link_to_primary_sector(&mut self, frame: FrameKey, flags: u32);
    fn set_frame_sector(&mut self, frame: FrameKey);
    fn init_public_physics(
        &mut self,
        frame: FrameKey,
        weight: f32,
        friction: f32,
        velocity: [f32; 3],
        coll_flags: u32,
    ) -> bool;
    fn set_frame_on(&mut self, frame: FrameKey, on: bool);
}

/// Clip drop physics descriptor emitted by `C_human::StartWeaponEffect` (`WEAPON_EFFECT_OPEN`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponClipDropSpec {
    pub clip_frame: FrameKey,
    pub hit_sound: i32,
    pub weight: f32,
    pub friction: f32,
    pub velocity: [f32; 3],
    pub unknown_6d: bool,
    pub coll_flags: u32,
}

/// Left-hand replacement clip placement emitted by `C_human::StartWeaponEffect` (`WEAPON_EFFECT_NEW_CLIP`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NewHandClipPose {
    Thompson {
        pos: [f32; 3],
        rot: [f32; 4],
    },
    Colt1911 {
        pos: [f32; 3],
        dir: [f32; 3],
        roll: f32,
    },
}

/// Backend for `C_human::StartWeaponEffect` (GAME `0x58d2c0`).
pub trait HumanStartWeaponEffectBackend {
    fn find_weapon_child(&self, name: &str) -> Option<(FrameKey, bool)>;
    fn set_frame_on(&mut self, frame: FrameKey, on: bool);
    fn spawn_dropped_clip(&mut self, spec: WeaponClipDropSpec) -> bool;
    fn unlink_and_release_hand_clip(&mut self, clip: FrameKey);
    fn set_sound_on(&mut self, sound: SoundKey, on: bool);
    fn frame_matrix_row1(&self, frame: FrameKey) -> [f32; 3];
    fn new_cartridge(&mut self, frame: FrameKey, dir: [f32; 3], flag1: bool, flag2: bool);
    fn create_left_hand_clip(
        &mut self,
        source_clip: FrameKey,
        left_hand: Option<FrameKey>,
        pose: NewHandClipPose,
    ) -> Option<FrameKey>;
}

/// Backend for `C_human::TickWeaponEffect` (GAME `0x58da70`).
pub trait HumanTickWeaponEffectBackend {
    fn set_frame_rot_and_update(&mut self, frame: FrameKey, rot: [f32; 4]);
    fn set_frame_pos_and_update(&mut self, frame: FrameKey, pos: [f32; 3]);
}

/// Context for `C_human::EineMeineKleineAutoInLuft` (GAME `0x58a5a0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarExplosionContext {
    pub in_car_is_car: bool,
    pub wreck_actor: ActorReferenceId,
    pub wreck_has_frame: bool,
    pub seat_left: bool,
    pub is_player: bool,
}

/// Backend for `C_human::EineMeineKleineAutoInLuft` (GAME `0x58a5a0`).
pub trait HumanCarExplosionBackend {
    fn link_frame_to_wreck(&mut self, wreck: ActorReferenceId);
    fn death_human_talk(&mut self);
    fn intern_change_model(&mut self, model_name: &str, restore: bool);
    fn set_anim_machine_disabled(&mut self, disabled: bool);
    fn call_death(&mut self);
    fn set_act_state(&mut self, state: i32);
    fn player_set_wingman_lives(&mut self, wingman: i32, lives: i32);
    fn lookup_anim_name(&self, anim_id: i32) -> Option<String>;
    fn play_anim_to_last_frame(&mut self, anim_name: &str);
    fn player_set_lives(&mut self, lives: i32);
}

/// Backend for `C_human::_intern_ChangeModel` (GAME `0x587190`).
pub trait HumanChangeModelBackend {
    fn has_frame(&self) -> bool;
    fn frame_is_model(&self) -> bool;
    fn current_model_filename(&self) -> String;
    fn is_player(&self) -> bool;
    fn is_entity(&self) -> bool;
    fn invalidate_actor(&mut self, flag: bool);
    fn restore_player_pointer(&mut self);
    fn del_human_shadow(&mut self);
    fn stop_anims(&mut self);
    fn erase_dyn_colls(&mut self);
    fn detach_and_release_pose(&mut self, bone_name: &str, pose: PoseId);
    fn find_child_frame(&self, name: &str) -> Option<FrameKey>;
    fn clear_notify_callback(&mut self, notify: FrameKey);
    fn install_notify_callback(&mut self, notify: FrameKey);
    fn release_frame(&mut self, frame: FrameKey);
    fn disable_and_link_target(&mut self, target: FrameReferenceId);
    fn stop_model_animation_0(&mut self);
    fn lightness_del(&mut self);
    fn invalidate_frame(&mut self);
    fn open_model(&mut self, name: &str) -> bool;
    fn player_intern_change_model(&mut self);
    fn entity_invalidate_self(&mut self);
    fn find_target_frame(&self, name: &str) -> Option<FrameReferenceId>;
    fn set_target_frame_on(&mut self, target: FrameReferenceId, on: bool);
    fn clear_projector_flags_on_visual_children(&mut self);
    fn init_anim_machine(&mut self);
    fn create_and_set_pose(&mut self, bone_name: &str) -> Option<PoseId>;
    fn create_dyn_colls(&mut self);
    fn add_human_shadow(&mut self) -> Option<FrameKey>;
    fn create_hand_target(&mut self, hand: FrameKey) -> Option<FrameKey>;
    fn lightness_add(&mut self, dir: [f32; 3]);
    fn change_weapon_model(&mut self);
}

/// Target actor description passed to `C_human::Use_Actor` (GAME `0x582180`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UseActorTarget {
    Door {
        state: i32,
    },
    Turnout,
    Car {
        actor: Option<ActorReferenceId>,
        current_car_is_car: bool,
    },
    Railway {
        actor: ActorReferenceId,
        is_metro: bool,
    },
}

/// Seat properties returned by `C_car::GetSeatProperty`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CarSeatProperties {
    pub right: bool,
    pub front: bool,
    pub big: bool,
    pub door_open: bool,
}

/// Backend for `C_human::Use_Actor` (GAME `0x582180`).
pub trait HumanUseActorBackend {
    fn is_player(&self) -> bool;
    fn is_entity(&self) -> bool;
    fn game_initialized(&self) -> bool;
    fn shvestky_active(&self) -> bool;
    fn player_is_manual_gearing(&self) -> bool;
    fn set_door_state(&mut self, state: i32, flag1: bool, flag2: bool);
    fn turnout_start(&mut self);
    fn player_set_sniper_mode(&mut self, on: bool);
    fn clear_indicator_flags(&mut self, mask: u32);
    fn can_enter_to_car(&mut self, car: ActorReferenceId, seat: i32) -> bool;
    fn get_seat_property(&self, car: ActorReferenceId, seat: i32) -> Option<CarSeatProperties>;
    fn claim_traffic_car(&mut self, car: ActorReferenceId) -> Option<ActorReferenceId>;
    fn open_car_door(&mut self, car: ActorReferenceId, seat: i32, ratio: f32, flag: bool);
    fn shvestky_dezo_car(&mut self, car: ActorReferenceId);
    fn shvestky_rename_police_car(&mut self, car: ActorReferenceId);
    fn car_is_formula(&self, car: ActorReferenceId) -> bool;
    fn get_placement_from_tck(
        &self,
        car: ActorReferenceId,
        seat: i32,
        anim_id: i32,
    ) -> Option<([f32; 3], [f32; 3])>;
    fn player_in_taxi(&mut self, car: Option<ActorReferenceId>);
    fn console_add_car_name(&mut self, car: ActorReferenceId, color: u32);
    fn traffic_vyfun(&mut self, car: ActorReferenceId);
    fn pose_interpolate_1000(&mut self);
    fn deactivate_colls(&mut self, keep_upper: bool);
    fn set_frame_pos_dir_update(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn shift_animation_skip_door(&mut self, note: i32);
    fn set_land_height(&mut self, height: f32, snap: bool);
    fn set_car_owner(&mut self, car: ActorReferenceId, seat: i32, occupied: bool, mass: f32);
    fn lock_vehicle(&mut self, car: ActorReferenceId, locked: bool);
    fn set_enter_protect1(&mut self, car: ActorReferenceId, seat: i32, protect: bool);
    fn del_human_shadow(&mut self);
    fn player_enter_car_hooks(&mut self, car: ActorReferenceId);
    fn inventory_set_in_car(&mut self, in_car: bool);
    fn car_is_seat_left(&self, car: ActorReferenceId, seat: i32) -> bool;
    fn change_weapon_model(&mut self);
    fn set_weapon_model_on(&mut self, key: ModelKey, on: bool);
    fn set_auto_gearing(&mut self, car: ActorReferenceId, auto: bool);
    fn shvestky_drive_car(&mut self, car: Option<ActorReferenceId>);
    fn on_high_bridge(&self) -> bool;
    fn set_car_free_look(&mut self, on: bool);
    fn camera_enable_free_look(&mut self, enable: bool, flag: bool);
    fn try_zasrate_lezeni(&mut self) -> bool;
    fn can_drop_out_from_car(&mut self, seat_override: i32) -> bool;
    fn set_car_engine_on(&mut self, car: ActorReferenceId, on: bool, immediate: bool);
    fn set_car_door_lock_time(&mut self, car: ActorReferenceId, time_ms: u32);
    fn police_human_car_exit(&mut self, car: ActorReferenceId);
    fn car_matrix(&self, car: ActorReferenceId) -> [[f32; 4]; 4];
    fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]);
    fn frame_world_matrix(&self) -> [[f32; 4]; 4];
    fn link_frame_to_primary_sector(&mut self, flags: u32);
    fn set_frame_sector_pos_from_base(&mut self);
    fn activate_colls(&mut self, mode: i32);
    fn lookup_anim_name(&self, anim_id: i32) -> Option<String>;
    fn get_tck_end_point(&self, tck_name: &str, start_pos: [f32; 3]) -> [f32; 3];
    fn camera_leze_do_toyoty(&mut self, on: bool);
    fn car_num_seats(&self, car: ActorReferenceId) -> i32;
    fn car_seat_occupied(&self, car: ActorReferenceId, seat: i32) -> bool;
    fn do_climb_in_car_lr(&mut self);
    fn call_zasrate_vybliknuti(&mut self);
    fn railway_get_entry(&self, rail: ActorReferenceId) -> Option<([f32; 3], [f32; 3], i32)>;
    fn railway_lock(&mut self, rail: ActorReferenceId);
}

/// Cutscene record constants (`C_human.h:436-468`).
pub const HUMAN_REC_ANIM: u32 = 0x7ff;
pub const HUMAN_REC_ANIM_FLAGS: u32 = 0xf800;
pub const HUMAN_REC_ANIM_BASE: u32 = 0x800;
pub const HUMAN_REC_ANIM_TCK: u32 = 0x1000;
pub const HUMAN_REC_ANIM_LOOP: u32 = 0x2000;
pub const HUMAN_REC_ANIM_RESET: u32 = 0x4000;
pub const HUMAN_REC_ANIM_NO_BLEND: u32 = 0x8000;
pub const HUMAN_REC_ANIM_CUTSCENE: i32 = 0x400;
pub const HUMAN_REC_LINK_ID_SHIFT: u32 = 16;
pub const HUMAN_REC_LINK_NONE: u32 = 0xff;
pub const HUMAN_REC_LINK_KIND_SHIFT: u32 = 24;
pub const HUMAN_REC_LINK_ID_MASK: u32 = 0xff;
pub const HUMAN_REC_LINK_KIND_MASK: u32 = 0xf;
pub const HUMAN_REC_POSE_SHIFT: u32 = 28;
pub const HUMAN_REC_TYPE_PLAIN: i32 = 1;
pub const HUMAN_REC_TYPE_TIMED: i32 = 2;
pub const HUMAN_REC_TYPE_POSED: i32 = 3;
pub const HUMAN_REC_ANIM_POS_MASK: u32 = 0xfff;
pub const HUMAN_REC_ANIM_POS_UNIT: u32 = 40;
pub const HUMAN_REC_SIZE_PLAIN: usize = 0x28;
pub const HUMAN_REC_SIZE_TIMED: usize = 0x2c;
pub const HUMAN_REC_SIZE_POSED: usize = 0x38;
/// Anti-OOM cap on stored cutscene records per human.
pub const MAX_CUTSCENE_RECORDS: usize = 1_000_000;

/// Animation-note identifiers (`C_human.h:1492-1514`).
pub const NOTE_STEP_R: u32 = 1;
pub const NOTE_STEP_L: u32 = 2;
pub const NOTE_FALL_LOWER: u32 = 8;
pub const NOTE_DOOR_OPEN: u32 = 0x16;
pub const NOTE_DOOR_CLOSE: u32 = 0x18;
pub const NOTE_FIRE_HOLD: u32 = 0x1a;
pub const NOTE_FIRE_RELEASE: u32 = 0x1b;
pub const NOTE_WEAPON_TO_TARGET: u32 = 0x1e;
pub const NOTE_WEAPON_FROM_TARGET: u32 = 0x1f;
pub const NOTE_WEAPON_TO_LEFT_HAND: u32 = 0x20;
pub const NOTE_WEAPON_TO_RIGHT_HAND: u32 = 0x21;
pub const NOTE_CHANGE_WEAPON: u32 = 0x24;
pub const NOTE_WEAPON_SOUND: u32 = 0x28;
pub const NOTE_THROW: u32 = 0x29;
pub const NOTE_STAGE_BLEND_END: u32 = 0x35;
pub const NOTE_CAR_SIT: u32 = 0x50;
pub const NOTE_FALL_UPPER: u32 = 0x52;
pub const NOTE_POLICE_SCREAM_1: u32 = 0x5f;
pub const NOTE_POLICE_SCREAM_2: u32 = 0x60;
pub const NOTE_POLICE_SCREAM_3: u32 = 0x61;
pub const NOTE_SCREAM_88: u32 = 0x62;

/// Sound, voice, particle, camera, actor, material, hit, fire-action and savegame constants.
pub const SOUND_STRIKE_BAT: i32 = 0x16;
pub const SOUND_STRIKE_CAR: i32 = 0x17;
pub const SOUND_STRIKE_PUNCH: i32 = 0x93;
pub const SOUND_RUN_OVER: u32 = 0xb8;
pub const SOUND_CAR_SIT: u32 = 0xb9;
pub const SOUND_FALL_UPPER: u32 = 0xbb;
pub const SOUND_FALL_LOWER: u32 = 0xbc;
pub const SOUND_STRIKE_KNIFE: i32 = 0xc4;
pub const SOUND_SPORTCAR_SIT: u32 = 0xed;
pub const SOUND_STRIKE_BACK: i32 = 0xf0;
pub const PARTICLE_LANDING: u32 = 0x4b;
pub const HITPARTICLE_AIRPLANE: u32 = 0x28;
pub const SHOTPARTICLE_BODY: u32 = 0;
pub const VOICE_HIT_LEG: u32 = 0x54;
pub const VOICE_HIT: u32 = 0x55;
pub const VOICE_DEATH: u32 = 0x5c;
pub const VOICE_AGONY: u32 = 0x5e;
pub const VOICE_UNKNOWN_88: u32 = 0x88;
pub const VOICE_POLICE_SCREAM1_OFFENCES1: u32 = 0x98;
pub const VOICE_POLICE_SCREAM2_OFFENCES1: u32 = 0x99;
pub const VOICE_POLICE_SCREAM3_OFFENCES1: u32 = 0x9a;
pub const VOICE_POLICE_SCREAM1_OFFENCES2: u32 = 0x9b;
pub const VOICE_POLICE_SCREAM2_OFFENCES2: u32 = 0x9c;
pub const VOICE_POLICE_SCREAM3_OFFENCES2: u32 = 0x9d;
pub const VOICE_POLICE_SCREAM1_OFFENCES3: u32 = 0xa2;
pub const VOICE_POLICE_SCREAM3_OFFENCES3: u32 = 0xa3;
pub const HUMAN_VOICE_DEFAULT: u32 = 0xc;
pub const HUMAN_DATA_VERSION: u8 = 6;
pub const HUMAN_SAVEGAME_VERSION: u8 = 6;
pub const HUMAN_SAVEGAME_STRUCT_SIZE: usize = 0x17e;
pub const HUMAN_TYPE_POLICE: u32 = 4;
pub const ACTOR_HUMAN: u32 = 3;
pub const ACTOR_DROP_OUT: u32 = 0x11;
pub const ACTOR_DON_OCAS: u32 = 0x13;
pub const ACTOR_AIRPLANE: u32 = 0x16;
pub const ACTOR_CRASH_OBJ: u32 = 0x1a;
pub const ACTOR_WAGON: u32 = 0x1e;
pub const ACTOR_PUBLIC_PHYSICS: u32 = 0x20;
pub const ACTOR_BOX_NEW: u32 = 0x23;
pub const ACTORSUB_HUMAN: u32 = 2;
pub const ACTORSUB_CAR_EX: u32 = 3;
pub const ACTF_CUTSCENE_PLAYED: u32 = 0x1;
pub const ACTF_CUTSCENE_PLAY: u32 = 0x4;
pub const ACTF_CUTSCENE: u32 = 0x10;
pub const AILOC_UPDATED: u32 = 0x1;
pub const AILOC_NODE: u32 = 0x2;
pub const AILOC_CONN: u32 = 0x10;
pub const I3DLINK_UPDMATRIX: u32 = 0x1;
pub const CAMERA_DEATH: i32 = 6;
pub const CAMERA_P_BEHIND_TRUCK: i32 = 23;
pub const INDF_WINGMAN1: u32 = 0x1000_0000;
pub const INDF_WINGMAN2: u32 = 0x2000_0000;
pub const INDF_WINGMAN3: u32 = 0x4000_0000;
pub const INDF_WINGMAN4: u32 = 0x8000_0000;
pub const GAMEF_INVULNERABLE: u32 = 0x1;
pub const GAMEF_GRENADE_GUN: u32 = 0x4;
pub const GAMEF_INFINITE_AMMO: u32 = 0x100;
pub const ITEMF_CLOSE_RANGE: u32 = 0x2;
pub const MAT_GLASS: u8 = 24;
pub const MAT_CRASH: u8 = 41;
pub const MAT_MASLOVKA: u8 = 43;
pub const COLLHF_DISABLED: u32 = 0x20;
pub const COLLHF_DYNAMIC: u32 = 0x40;
pub const FIRE_ACTION_NONE: i32 = 0;
pub const FIRE_ACTION_CARTRIDGE: i32 = 2;
pub const FIRE_ACTION_RESTART: i32 = 4;
pub const EXT_ID_SHOTGUN_RELOAD: i32 = 0xc;
pub const ANIMTICK_END: u32 = 1;
pub const NUM_SHOOT_SOUNDS: usize = 10;
pub const NEWGRENADE_GRENADE: i32 = 0;
pub const NEWGRENADE_SHOT: i32 = 1;
pub const NEWGRENADE_MOLOTOV: i32 = 3;
pub const GUN_ANIM_RIFLE: i32 = 3;
pub const GUN_ANIM_SAWED_OFF: i32 = 7;
pub const GUN_ANIM_SHOTGUN: i32 = 8;
pub const HUMAN_PROPERTY_ENERGY_HAND_L: usize = 2;
pub const HUMAN_PROPERTY_ENERGY_HAND_R: usize = 3;
pub const HUMAN_PROPERTY_ENERGY_LEG_L: usize = 4;
pub const HUMAN_PROPERTY_ENERGY_LEG_R: usize = 5;
pub const HUMAN_PROPERTY_SHOOTING: usize = 10;
pub const HUMAN_ACTION_AGONY: i32 = 7;
pub const HUMAN_STEP_AGONY: i32 = 2;
pub const HUMAN_STEPF_ONCE: i32 = 0x1;
pub const HUMAN_STEPF_WAIT: i32 = 0x2;
pub const HUMAN_ANIMSET_CALM: i32 = 1;
pub const HUMAN_ANIMSET_2: i32 = 2;
pub const HUMAN_ANIMSET_PANIC: i32 = 3;
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;
pub const HIT_FIRE: i32 = 3;
pub const HIT_DOG_BITE: i32 = 4;
pub const HIT_IN_CAR: i32 = 5;
pub const HIT_LANDING: i32 = 6;
pub const HIT_AIRPLANE: i32 = 7;
pub const HIT_CAR: i32 = 8;
pub const HIT_UNKNOWN_9: i32 = 9;
pub const AGONY_STAND_BELLY: i32 = 0;
pub const AGONY_STAND_BACK: i32 = 4;
pub const AGONY_CROUCH_BELLY: i32 = 8;
pub const AGONY_CROUCH_BACK: i32 = 12;

/// Additional animation IDs used by `PersonAnim`, `Update`, `Hit`, `Intern_UseCar`.
pub const ANIM_SET_PISTOL: i32 = 0x200;
pub const ANIM_SET_RIFLE: i32 = 0x400;
pub const ANIM_SET_SMG: i32 = 0x800;
pub const ANIM_SET_TWO_HANDED: i32 = 0x1000;
pub const ANIM_SET_CROUCH: i32 = 0x2000;
pub const ANIM_SET_CROUCH_PISTOL: i32 = 0x4000;
pub const ANIM_SET_CROUCH_RIFLE: i32 = 0x8000;
pub const ANIM_SET_LAST: i32 = 0x5d;
pub const ANIM_ENM_KLID_STAT_A: i32 = 0x15;
pub const ANIM_ENM_KLID_STAT_B: i32 = 0x16;
pub const ANIM_ENM_KLID_STAT_C: i32 = 0x17;
pub const ANIM_ENM_KLID_WALK: i32 = 0x18;
pub const ANIM_ENM_KLID_BACK: i32 = 0x19;
pub const ANIM_ENM_KLID_LEFT: i32 = 0x1a;
pub const ANIM_ENM_KLID_RIGHT: i32 = 0x1b;
pub const ANIM_ENM_KLID_STRAFL: i32 = 0x1c;
pub const ANIM_ENM_KLID_STRAFR: i32 = 0x1d;
pub const ANIM_ENM_KLID_WALKL: i32 = 0x1e;
pub const ANIM_ENM_KLID_WALKR: i32 = 0x1f;
pub const ANIM_ENM_KLID_BACKL: i32 = 0x20;
pub const ANIM_ENM_KLID_BACKR: i32 = 0x21;
pub const ANIM_ENM_STREH_STAT_A: i32 = 0x22;
pub const ANIM_ENM_STREH_STAT_B: i32 = 0x23;
pub const ANIM_ENM_STREH_STAT_C: i32 = 0x24;
pub const ANIM_ENM_STREH_WALK: i32 = 0x25;
pub const ANIM_ENM_STREH_BACK: i32 = 0x26;
pub const ANIM_ENM_STREH_LEFT: i32 = 0x27;
pub const ANIM_ENM_STREH_RIGHT: i32 = 0x28;
pub const ANIM_ENM_STREH_STRAFL: i32 = 0x29;
pub const ANIM_ENM_STREH_STRAFR: i32 = 0x2a;
pub const ANIM_ENM_STREH_WALKL: i32 = 0x2b;
pub const ANIM_ENM_STREH_WALKR: i32 = 0x2c;
pub const ANIM_ENM_STREH_BACKL: i32 = 0x2d;
pub const ANIM_ENM_STREH_BACKR: i32 = 0x2e;
pub const ANIM_X_PANIKA_NA4_DOLU: i32 = 0x40;
pub const ANIM_X_PANIKA_LEH_DOLU: i32 = 0x43;
pub const ANIM_X_PANIKA_LEH_NAHORU: i32 = 0x45;
pub const ANIM_DOSKOK: i32 = 0x67;
pub const ANIM_SMRT_PAD_DOZADU: i32 = 0x6a;
pub const ANIM_SMRT_PAD_VLEVO: i32 = 0x6b;
pub const ANIM_SMRT_PAD_VPRAVO: i32 = 0x6c;
pub const ANIM_SMRT_PAD_END_A: i32 = 0x6d;
pub const ANIM_SMRT_PAD_END_B: i32 = 0x6e;
pub const ANIM_SMRT_PAD_END_VSTAVANI: i32 = 0x6f;
pub const ANIM_SMRT_PAD_DOPREDU_A: i32 = 0x70;
pub const ANIM_SMRT_PAD_DOPREDU_B: i32 = 0x71;
pub const ANIM_SMRT_PAD_DOPREDU_C: i32 = 0x72;
pub const ANIM_SMRT_STOJ_BRICHO_T_PAD: i32 = 0x93;
pub const ANIM_SMRT_STOJ_BRICHO_T_END: i32 = 0x96;
pub const ANIM_SMRT_DREP_ZADA_T_END: i32 = 0xa2;
pub const ANIM_ZASAH_SM_RAMENO_FR: i32 = 0xc4;
pub const ANIM_ZASAH_SM_RAMENO_BR: i32 = 0xc5;
pub const ANIM_ZASAH_SM_RAMENO_FL: i32 = 0xc6;
pub const ANIM_ZASAH_SM_RAMENO_BL: i32 = 0xc7;
pub const ANIM_ZASAH_SM_NOHA_R: i32 = 0xc8;
pub const ANIM_ZASAH_SM_NOHA_L: i32 = 0xc9;
pub const ANIM_ZASAH_SM_BRICHO: i32 = 0xca;
pub const ANIM_ZASAH_SM_ZADA: i32 = 0xcb;
pub const ANIM_ZASAH_SM_HLAVA_F: i32 = 0xcc;
pub const ANIM_ZASAH_SM_HLAVA_B: i32 = 0xcd;
pub const ANIM_ZASAH_LG_RAMENO_FR: i32 = 0xce;
pub const ANIM_ZASAH_LG_RAMENO_BR: i32 = 0xcf;
pub const ANIM_ZASAH_LG_RAMENO_FL: i32 = 0xd0;
pub const ANIM_ZASAH_LG_RAMENO_BL: i32 = 0xd1;
pub const ANIM_ZASAH_LG_NOHA_R: i32 = 0xd2;
pub const ANIM_ZASAH_LG_NOHA_L: i32 = 0xd3;
pub const ANIM_ZASAH_LG_HLAVA_F: i32 = 0xd4;
pub const ANIM_ZASAH_LG_HLAVA_B: i32 = 0xd5;
pub const ANIM_ZASAH_DREP_RAMENO_FR: i32 = 0xd6;
pub const ANIM_ZASAH_DREP_RAMENO_BR: i32 = 0xd7;
pub const ANIM_ZASAH_DREP_RAMENO_FL: i32 = 0xd8;
pub const ANIM_ZASAH_DREP_RAMENO_BL: i32 = 0xd9;
pub const ANIM_ZASAH_DREP_NOHA_R: i32 = 0xda;
pub const ANIM_ZASAH_DREP_NOHA_L: i32 = 0xdb;
pub const ANIM_ZASAH_DREP_BRICHO: i32 = 0xdc;
pub const ANIM_ZASAH_DREP_ZADA: i32 = 0xdd;
pub const ANIM_ZASAH_SM_DREP_HLAVA_F: i32 = 0xde;
pub const ANIM_ZASAH_SM_DREP_HLAVA_B: i32 = 0xdf;
pub const ANIM_ZASAH_LG_DREP_HLAVA_F: i32 = 0xe0;
pub const ANIM_ZASAH_LG_DREP_HLAVA_B: i32 = 0xe1;
pub const ANIM_ZASAH_HPT_NOGUNF: i32 = 0xe2;
pub const ANIM_ZASAH_HPT_PISTOL1F: i32 = 0xe4;
pub const ANIM_ZASAH_HPT_PUSKA1F: i32 = 0xe6;
pub const ANIM_ZASAH_HPT_SAPIKF: i32 = 0xe8;
pub const ANIM_ZASAH_HPT_PUSKA2F: i32 = 0xea;
pub const ANIM_BOJ_ZASAH_HL_D: i32 = 0xec;
pub const ANIM_BOJ_ZASAH_HL_L: i32 = 0xed;
pub const ANIM_BOJ_ZASAH_HL_R: i32 = 0xee;
pub const ANIM_BOJ_ZASAH_BR_L: i32 = 0xef;
pub const ANIM_BOJ_ZASAH_BR_R: i32 = 0xf0;
pub const ANIM_AUTO_RIDIC_STATIV: i32 = 0xf6;
pub const ANIM_FORMULE_STATIV: i32 = 0xf7;
pub const ANIM_AUTO_SPOL_STATIV: i32 = 0xf8;
pub const ANIM_AUTO_FIRE01_L: i32 = 0xfd;
pub const ANIM_AUTO_FIRE03_L: i32 = 0x109;
pub const ANIM_AUTO_PRELEZ_R_TO_L: i32 = 0x131;
pub const ANIM_VYHOZ_MAN_FRONT_L: i32 = 0x132;
pub const ANIM_FORMULE_VYSTUP_R: i32 = 0x13f;

/// 3D vector return alias for `get_record_pos` (avoids array `;` in return type).
pub type HumanVec3 = [f32; 3];
/// Quaternion `[s, x, y, z]` return alias for `get_record_rot` (avoids array `;` in return type).
pub type HumanQuat = [f32; 4];

/// One human cutscene record (`S_human_record`, `C_human.h:414-425`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HumanRecord {
    pub time: i32,
    pub rec_type: i32,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub anim: u32,
    pub anim_pos: u32,
    pub pose_pos: [f32; 3],
}

/// Owned cutscene record stream mirroring `C_recorder` per-actor records.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HumanCutsceneRecordStore {
    pub records: Vec<HumanRecord>,
    pub cur: Option<usize>,
    pub last_key_time: i32,
}

impl HumanCutsceneRecordStore {
    pub fn push_checked(&mut self, record: HumanRecord) -> bool {
        if self.records.len() >= MAX_CUTSCENE_RECORDS {
            return false;
        }
        if self.records.try_reserve(1).is_err() {
            return false;
        }
        self.last_key_time = record.time;
        let idx = self.records.len();
        self.records.push(record);
        self.cur = Some(idx);
        true
    }

    pub fn current(&self) -> Option<&HumanRecord> {
        self.cur.and_then(|idx| self.records.get(idx))
    }

    pub fn next_or_current(&self) -> Option<&HumanRecord> {
        let idx = self.cur?;
        self.records.get(idx + 1).or_else(|| self.records.get(idx))
    }
}

/// Cutscene `.tck` trajectory sample table (`S_cutscene_tck`).
#[derive(Clone, Debug, PartialEq)]
pub struct HumanCutsceneTck {
    pub length: u32,
    pub key_time: u32,
    pub positions: Vec<[f32; 3]>,
    pub directions: Vec<[f32; 3]>,
    pub has_directions: bool,
}

impl HumanCutsceneTck {
    /// Sample `(offset, optional_dir)` safely at `tck_time`, guarding `key_time == 0`
    /// and out-of-bounds indices.
    fn sample(&self, tck_time: u32, zero_origin_shortcut: bool) -> ([f32; 3], Option<[f32; 3]>) {
        if self.positions.is_empty() {
            let dir = if self.has_directions {
                Some([0.0, 0.0, 1.0])
            } else {
                None
            };
            return ([0.0, 0.0, 0.0], dir);
        }
        if tck_time >= self.length || self.key_time == 0 {
            let last_pos = self.positions[self.positions.len() - 1];
            let dir = if self.has_directions {
                let d_idx = (self.positions.len() - 1).min(self.directions.len().saturating_sub(1));
                self.directions
                    .get(d_idx)
                    .copied()
                    .or(Some([0.0, 0.0, 1.0]))
            } else {
                None
            };
            return (last_pos, dir);
        }
        let key = (tck_time / self.key_time) as usize;
        let rest = tck_time % self.key_time;
        if zero_origin_shortcut && key == 0 && rest == 0 {
            let dir = if self.has_directions {
                Some([0.0, 0.0, 1.0])
            } else {
                None
            };
            return ([0.0, 0.0, 0.0], dir);
        }
        let f = rest as f32 / self.key_time as f32;
        let p0 = self
            .positions
            .get(key)
            .copied()
            .unwrap_or_else(|| self.positions[self.positions.len() - 1]);
        let p1 = self.positions.get(key + 1).copied().unwrap_or(p0);
        let offset = [
            (p1[0] - p0[0]) * f + p0[0],
            (p1[1] - p0[1]) * f + p0[1],
            (p1[2] - p0[2]) * f + p0[2],
        ];
        let dir = if self.has_directions {
            if self.directions.is_empty() {
                Some([0.0, 0.0, 1.0])
            } else {
                let d0 = self
                    .directions
                    .get(key)
                    .copied()
                    .unwrap_or_else(|| self.directions[self.directions.len() - 1]);
                let d1 = self.directions.get(key + 1).copied().unwrap_or(d0);
                Some([
                    (d1[0] - d0[0]) * f + d0[0],
                    (d1[1] - d0[1]) * f + d0[1],
                    (d1[2] - d0[2]) * f + d0[2],
                ])
            }
        } else {
            None
        };
        (offset, dir)
    }
}

/// Cutscene animation entry (`S_cutscene_anim`).
#[derive(Clone, Debug, PartialEq)]
pub struct HumanCutsceneAnim {
    pub anim_set_id: u32,
    pub end_time: u32,
    pub tck: Option<HumanCutsceneTck>,
}

/// Formatted dump produced by `C_human::DumpRecords` (GAME `0x56c6e0`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HumanRecordsDump {
    pub filename: String,
    pub content: String,
}

/// Backend for `C_human::RecordKey` (GAME `0x56b1a0`).
pub trait HumanRecordKeyBackend {
    fn frame_pos(&self) -> [f32; 3];
    fn frame_rot(&self) -> [f32; 4];
    fn cutscene_add_anim_name(&mut self, name: &str) -> i32;
}

/// Backend for `C_human::PlayRecord` (GAME `0x56b670`).
pub trait HumanPlayRecordBackend {
    fn anim_machine_reset(&mut self);
    fn call_person_anim(&mut self, start: f32, stance: bool, once: bool);
    fn cutscene_get_anim_by_index(&self, index: usize) -> Option<HumanCutsceneAnim>;
    fn model_set_animation(&mut self, anim_set_id: u32, channel: u32, blend: f32, looping: bool);
    fn model_set_anim_time(&mut self, channel: u32, time_ms: u32);
    fn model_clear_base_interpolators(&mut self, other_channel: u32);
}

/// Backend for `C_human::PlayStep` (GAME `0x56b8d0`).
pub trait HumanPlayStepBackend {
    fn cutscene_scaled_time(&self) -> i32;
    fn call_person_anim(&mut self, start: f32, stance: bool, once: bool);
    fn cutscene_get_anim_by_index(&self, index: usize) -> Option<HumanCutsceneAnim>;
    fn model_stop_animation(&mut self, channel: u32);
    fn model_set_anim_blend(&mut self, channel: u32, blend: f32);
    fn model_tick(&mut self, dt_ms: i32);
    fn model_update(&mut self);
    fn frame_set_pos_rot_update(&mut self, pos: [f32; 3], rot: [f32; 4]);
    fn frame_world_pos(&self) -> [f32; 3];
    fn base_frame_world_pos(&self) -> Option<[f32; 3]>;
    fn scene_set_frame_sector_pos(&mut self, pos: [f32; 3]);
}

/// Backend for `C_human::PlaceAtTime` (GAME `0x56bec0`).
pub trait HumanPlaceAtTimeBackend {
    fn cutscene_get_anim_by_index(&self, index: usize) -> Option<HumanCutsceneAnim>;
    fn model_stop_animation(&mut self, channel: u32);
    fn model_set_animation(&mut self, anim_set_id: u32, channel: u32, blend: f32, flags: u32);
    fn model_set_anim_time(&mut self, channel: u32, time_ms: i32);
    fn model_tick(&mut self, dt_ms: i32);
    fn model_update(&mut self);
    fn frame_set_pos_rot_update(&mut self, pos: [f32; 3], rot: [f32; 4]);
    fn frame_world_pos(&self) -> [f32; 3];
    fn base_frame_world_pos(&self) -> Option<[f32; 3]>;
    fn scene_set_frame_sector_pos(&mut self, pos: [f32; 3]);
    fn resolve_cutscene_link_actor(&mut self, anim_id: i32) -> Option<ActorReferenceId>;
    fn set_cutscene_link(&mut self, actor: Option<ActorReferenceId>, kind: i32);
    fn pose_set_pose_normal(&mut self, pos: [f32; 3]);
    fn pose_set_pose_aimed(&mut self, pos: [f32; 3]);
}

/// Backend for `human_notify_callback` (GAME `0x56d130`).
pub trait HumanNotifyBackend {
    fn has_frame(&self) -> bool;
    fn actor_type(&self) -> u32;
    fn game_time(&self) -> u32;
    fn game_sounds_option(&self) -> u32;
    fn particles_option(&self) -> u32;
    fn camera_world_pos(&self) -> [f32; 3];
    fn frame_world_pos(&self) -> [f32; 3];
    fn frame_world_dir(&self) -> [f32; 3];
    fn notify_frame_world_pos(&self) -> [f32; 3];
    fn material_step_sound(&self, material: u8) -> u32;
    fn sound_is_playing(&self, sound: SoundKey) -> bool;
    fn sound_set_on(&mut self, sound: SoundKey, on: bool, restart: bool);
    fn sound_construct(&mut self, sound: SoundKey, sound_id: u32) -> bool;
    fn sound_set_volume(&mut self, sound: SoundKey, volume: f32);
    fn sound_set_pos_and_update(&mut self, sound: SoundKey, pos: [f32; 3]);
    fn sound_arena_emit(&mut self, pos: [f32; 3], radius: f32, duration: f32, kind: i32);
    fn child_world_pos(&self, name: &str) -> Option<[f32; 3]>;
    fn create_track_effect(
        &mut self,
        pos: [f32; 3],
        normal: [f32; 3],
        dir: [f32; 3],
        size: [f32; 3],
        texture: u8,
        alpha: f32,
    );
    fn play_3d_sound(&mut self, sound_id: u32, pos: [f32; 3], volume: f32);
    fn do_snd_car_door(&self) -> bool;
    fn actor_is_car(&self, actor: ActorReferenceId) -> bool;
    fn car_is_formula(&self, actor: ActorReferenceId) -> bool;
    fn open_car_door(&mut self, car: ActorReferenceId, seat: i32, ratio: f32, instant: bool);
    fn target_add_weapon(&mut self, target: FrameKey, weapon: Option<ModelKey>);
    fn target_delete_weapon(&mut self, target: FrameKey, weapon: Option<ModelKey>);
    fn link_weapon_to_left_hand(
        &mut self,
        weapon: ModelKey,
        left_hand: Option<FrameKey>,
        flags: u32,
    );
    fn reset_and_link_weapon_to_right_hand(
        &mut self,
        weapon: ModelKey,
        right_hand: Option<FrameKey>,
    );
    fn change_weapon_model(&mut self);
    fn strike_frame_world_pos(&self, index: usize) -> [f32; 3];
    fn right_hand_weapon_sound_id(&self) -> u32;
    fn weapon_model_world_pos(&self, weapon: ModelKey) -> [f32; 3];
    fn spawn_thrown_grenade(&mut self, kind: i32, pos: [f32; 3], dir: [f32; 3]);
    fn remove_right_hand_item(&mut self);
    fn anim_machine_stage_blending(&self) -> (bool, f32);
    fn anim_machine_set_blend(&mut self, blend: f32);
    fn start_weapon_effect(&mut self, effect: i32);
    fn create_particle(&mut self, particle_id: u32, pos: [f32; 3], dir: [f32; 3]);
    fn police_offence_count(&self) -> i32;
    fn new_scream(&mut self, voice_id: u32);
}

/// Backend for `ai_loc::Update` (GAME `0x56e3b0`).
pub trait HumanAiLocUpdateBackend {
    fn web_path_num_nodes(&self) -> usize;
    fn frame_world_pos(&self) -> [f32; 3];
    fn game_time(&self) -> u32;
    fn wayfind_get_position(&mut self, pos: [f32; 3], max_steps: u32) -> (u32, u32);
    fn node_num_conns(&self, node: u32) -> usize;
    fn node_conn_other(&self, node: u32, conn_idx: usize) -> u32;
    fn is_in_connection(&self, node: u32, conn_idx: usize, pos: [f32; 3]) -> bool;
    fn num_segments(&self) -> usize;
    fn segment_num_indexes(&self, seg_idx: usize) -> usize;
    fn segment_exist_index(&self, seg_idx: usize, node: u32) -> bool;
    fn segment_num_specials(&self, seg_idx: usize) -> usize;
    fn segment_get_special(&self, seg_idx: usize, spec_idx: usize) -> (u32, u32);
    fn segment_is_in_special(&self, seg_idx: usize, pos: [f32; 3]) -> bool;
}

/// Backend for `C_human::Init` (GAME `0x56f350`).
pub trait HumanInitBackend {
    fn actor_init(&mut self) -> bool;
    fn find_child_target(&self, name: &str) -> Option<FrameReferenceId>;
    fn find_child_frame(&self, name: &str) -> Option<FrameReferenceId>;
    fn set_frame_on(&mut self, frame: FrameReferenceId, on: bool);
}

/// Backend for `C_human::SaveGameSave` (GAME `0x56fa20`).
pub trait HumanSaveGameSaveBackend {
    fn actor_save_game_save(&mut self, out: &mut Vec<u8>) -> bool;
    fn save_actor_ref(&mut self, out: &mut Vec<u8>, actor: Option<ActorReferenceId>);
    fn save_inventory(&mut self, out: &mut Vec<u8>, inventory: &HumanInventory);
}

/// Backend for `C_human::SaveGameLoad` (GAME `0x56fd30`).
pub trait HumanSaveGameLoadBackend {
    fn actor_save_game_load(&mut self, data: &[u8], cursor: &mut usize) -> bool;
    fn is_player(&self) -> bool;
    fn actor_type(&self, actor: ActorReferenceId) -> u32;
    fn do_aimed(&mut self, aim: bool);
    fn set_car_free_look(&mut self, on: bool);
    fn camera_enable_free_look(&mut self, enable: bool, flag: bool);
    fn camera_leze_do_toyoty(&mut self, on: bool);
    fn camera_set_car_none(&mut self);
    fn camera_link(&mut self, frame: Option<FrameKey>);
    fn frame_link_to_primary_sector(&mut self, flags: u32);
    fn load_actor_ref(&mut self, data: &[u8], cursor: &mut usize) -> Option<ActorReferenceId>;
    fn frame_set_pos_dir_update(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn frame_set_pos_update(&mut self, pos: [f32; 3]);
    fn person_anim(&mut self, start: f32, stance: bool, once: bool);
    fn intern_use_car(&mut self, car: ActorReferenceId, seat: i32);
    fn car_speed_limit(&self, car: ActorReferenceId) -> f32;
    fn set_indicator_flag(&mut self, mask: u32, set: bool);
    fn intern_use_railway(&mut self, entering: bool);
    fn car_lock_vehicle(&mut self, car: ActorReferenceId, locked: bool);
    fn car_open_door(&mut self, car: ActorReferenceId, seat: i32, ratio: f32, instant: bool);
    fn car_rot_matrix(&self, car: ActorReferenceId) -> [[f32; 4]; 4];
    fn car_is_seat_left(&self, car: ActorReferenceId, seat: i32) -> bool;
    fn load_inventory(&mut self, data: &[u8], cursor: &mut usize, inventory: &mut HumanInventory);
    fn change_weapon_model(&mut self);
    fn player_set_wingman_name(&mut self, wingman: i32, name: u32);
    fn player_set_wingman_lives(&mut self, wingman: i32, lives: i32);
    fn intern_force_death(&mut self);
    fn activate_colls(&mut self, mode: i32);
    fn deactivate_colls(&mut self, keep_upper: bool);
    fn car_is_stolen(&mut self, car: ActorReferenceId);
}

/// Backend for `C_human::Death` (GAME `0x570570`).
pub trait HumanDeathBackend {
    fn del_human_shadow(&mut self);
    fn deactivate_colls(&mut self, keep_upper: bool);
    fn del_extended_anim(&mut self, blend: f32);
    fn shvestky_del_person(&mut self);
    fn is_player(&self) -> bool;
    fn camera_set_mode(&mut self, mode: i32, immediate: bool);
    fn lightness_del(&mut self);
    fn unlock_car(&mut self, car: ActorReferenceId);
    fn unlock_vehicle(&mut self, car: ActorReferenceId);
}

/// Backend for `C_human::Extern_AI_Update` (GAME `0x570660`).
pub trait HumanExternAiUpdateBackend {
    fn anim_machine_is_active(&self) -> bool;
    fn anim_machine_tick(&mut self, time_ms: u32);
    fn frame_tick(&mut self, time_ms: u32);
    fn update_dyn_coll(&mut self);
}

/// One step of a weapon fire-action table (`S_fire_action`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FireActionStep {
    pub action: i32,
    pub time_ms: i32,
}

/// Strike ray-test hit descriptor for `C_human::AI`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrikeRayHit {
    pub is_dynamic: bool,
    pub hit_pos: [f32; 3],
    pub normal: [f32; 3],
    pub material: u8,
    pub owner: Option<ActorReferenceId>,
    pub owner_type: u32,
    pub owner_material: i32,
    pub owner_human_type: u32,
    pub owner_angry_focus: bool,
    pub owner_world_pos: [f32; 3],
    pub owner_world_dir: [f32; 3],
    pub owner_energy: f32,
    pub frame: Option<FrameKey>,
}

/// Backend for `C_human::AI` (GAME `0x570740`).
pub trait HumanAiBackend {
    fn is_player(&self) -> bool;
    fn actor_is_car(&self, actor: ActorReferenceId) -> bool;
    fn do_climb_in_car_lr(&mut self);
    fn use_actor_out(&mut self, car: ActorReferenceId);
    fn anim_machine_ext_id(&self) -> i32;
    fn anim_machine_del_extended_anim(&mut self, blend: f32);
    fn fire_step_info(&self, table: FireActionTable, step: i32) -> FireActionStep;
    fn clear_indicator_flags(&mut self, mask: u32);
    fn set_weapon_model_on(&mut self, key: ModelKey, on: bool);
    fn stop_3d_sound(&mut self, sound: i32, fade: bool, speed: f32);
    fn shvestky_car_steal(&mut self, flag1: bool, flag2: bool);
    fn camera_enable_free_look(&mut self, enable: bool, flag: bool);
    fn rnd(&mut self, max: u32) -> u32;
    fn sound_set_on(&mut self, sound: SoundKey, on: bool);
    fn right_hand_gun_anim(&self) -> i32;
    fn right_hand_is_close_range(&self) -> bool;
    fn play_reload_extended_anim(&mut self, name: &str, is_shotgun: bool);
    fn new_cartridge(&mut self, frame: FrameKey, dir: [f32; 3], close_range: bool, flag: bool);
    fn game_cheats(&self) -> u32;
    fn inventory_nabij_jeden(&mut self, inventory: &mut HumanInventory);
    fn inventory_nabij(&mut self, inventory: &mut HumanInventory);
    fn inventory_muze_nabit_jeden(&self, inventory: &HumanInventory) -> bool;
    fn player_set_ammo(&mut self, loaded: u32, spare: i32);
    fn do_reload(&mut self);
    fn strike_frame_world_pos(&self, index: usize) -> [f32; 3];
    fn world_pos(&self) -> [f32; 3];
    fn world_dir(&self) -> [f32; 3];
    fn set_next_coll_owners(&mut self);
    fn clear_next_coll_owner(&mut self);
    fn test_line_v_inner_dyn(&mut self, from: [f32; 3], dir: [f32; 3]) -> Option<StrikeRayHit>;
    fn test_shot_collision(
        &mut self,
        target: ActorReferenceId,
        from: [f32; 3],
        dir: [f32; 3],
    ) -> bool;
    fn player_set_car_damage(&mut self, car: ActorReferenceId);
    fn material_shot_sound(&self, mat: i32) -> i32;
    fn material_strike_sound(&self, mat: u8, slot: usize) -> i32;
    fn particles_option(&self) -> u32;
    fn create_particle(&mut self, id: u32, pos: [f32; 3], normal: [f32; 3]);
    fn hit_actor(
        &mut self,
        target: ActorReferenceId,
        hit_type: i32,
        dir: [f32; 3],
        hit_pos: [f32; 3],
        normal: [f32; 3],
        damage: f32,
        part: u32,
        frame: Option<FrameKey>,
    );
    fn shvestky_active(&self) -> bool;
    fn shvestky_human_boxing(&mut self);
    fn create_crash_model(
        &mut self,
        frame: Option<FrameKey>,
        pos: [f32; 3],
        dir: [f32; 3],
        power: f32,
    );
    fn break_glass(&mut self, frame: Option<FrameKey>, dir: [f32; 3], sound: &str, flag: bool);
    fn generate_debris(&mut self, pos: [f32; 3], count: i32, min: f32, max: f32, scale: f32);
    fn play_shoot_sound(&mut self, sound_id: i32, pos: [f32; 3]);
}

/// Backend for `C_human::Intern_UseCar(bool)` (GAME `0x5716d0`).
pub trait HumanInternUseCarFlagBackend {
    fn is_player(&self) -> bool;
    fn game_initialized(&self) -> bool;
    fn car_is_formula(&self, car: ActorReferenceId) -> bool;
    fn car_seat_pos(&self, car: ActorReferenceId, seat: i32) -> [f32; 3];
    fn person_anim(&mut self, start: f32, stance: bool, once: bool);
    fn car_enable_sounds(&mut self, car: ActorReferenceId, on: bool);
    fn car_set_engine_on(&mut self, car: ActorReferenceId, on: bool, immediate: bool);
    fn car_set_speed_limit(&mut self, car: ActorReferenceId, limit: i32);
    fn car_lock_vehicle(&mut self, car: ActorReferenceId, locked: bool);
    fn car_set_enter_protect1(&mut self, car: ActorReferenceId, seat: i32, protect: bool);
    fn frame_set_pos_dir_update_and_link(
        &mut self,
        pos: [f32; 3],
        dir: [f32; 3],
        car: ActorReferenceId,
    );
    fn player_enter_car_setup(&mut self, car: ActorReferenceId, seat: i32, speed_limiter: bool);
    fn police_move_person(&mut self, old_vehicle: Option<ActorReferenceId>);
    fn hide_legs(&mut self, hide: bool);
    fn add_human_shadow(&mut self) -> Option<FrameKey>;
    fn player_exit_car_cleanup(&mut self);
    fn inventory_set_in_car_false_dropped(
        &mut self,
        inventory: &mut HumanInventory,
    ) -> Vec<HumanInventoryItem>;
    fn drop_out_items(&mut self, items: &[HumanInventoryItem]);
    fn change_weapon_model(&mut self);
    fn set_weapon_model_on(&mut self, key: ModelKey, on: bool);
}

/// Backend for `C_human::Intern_UseRailway` (GAME `0x571b90`).
pub trait HumanInternUseRailwayBackend {
    fn is_player(&self) -> bool;
    fn game_initialized(&self) -> bool;
    fn wagon_matrix(&self, rail: ActorReferenceId, wagon: i32) -> [[f32; 4]; 4];
    fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]);
    fn frame_link_to_wagon(&mut self, rail: ActorReferenceId, wagon: i32);
    fn frame_link_to_primary_sector(&mut self);
    fn frame_set_pos_dir_update(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn base_frame_world_pos(&self) -> Option<[f32; 3]>;
    fn scene_set_frame_sector_pos(&mut self, pos: [f32; 3]);
    fn dyn_get_in_railway(&mut self, slot: usize, rail: ActorReferenceId, wagon: i32);
    fn dyn_get_out_railway(&mut self, slot: usize, rail: ActorReferenceId, wagon: i32);
    fn anim_machine_recompile_matrix(&mut self, matrix: &[[f32; 4]; 4]);
    fn camera_link_wagon(&mut self, rail: ActorReferenceId, wagon: i32);
    fn camera_unlink(&mut self);
    fn camera_is_inside_view(&self) -> bool;
    fn frame_set_on(&mut self, on: bool);
    fn rail_swap_entries(&mut self, rail: ActorReferenceId, entering: bool);
    fn rail_unlock(&mut self, rail: ActorReferenceId);
    fn police_move_person(&mut self, old_rail: Option<ActorReferenceId>);
    fn rail_set_rain_dummy(&mut self, rail: ActorReferenceId, wagon: i32, on: bool);
    fn add_human_shadow(&mut self) -> Option<FrameKey>;
}

/// Backend for `C_human::_intern_UseCarTruck` (GAME `0x5721b0`).
pub trait HumanInternUseCarTruckBackend: HumanCollisionProbe {
    fn is_player(&self) -> bool;
    fn game_initialized(&self) -> bool;
    fn can_use_truck(&self, truck: ActorReferenceId) -> bool;
    fn truck_pos_dir(&self, truck: ActorReferenceId) -> ([f32; 3], [f32; 3]);
    fn truck_matrix(&self, truck: ActorReferenceId) -> [[f32; 4]; 4];
    fn truck_world_dir(&self, truck: ActorReferenceId) -> [f32; 3];
    fn truck_nav_exit_pos(&self, truck: ActorReferenceId, margin: f32) -> [f32; 3];
    fn frame_link_to_truck(&mut self, truck: ActorReferenceId);
    fn frame_link_to_primary_sector(&mut self);
    fn frame_set_pos_dir_update(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn truck_dc_add_person(&mut self, truck: ActorReferenceId);
    fn truck_dc_del_person(&mut self, truck: ActorReferenceId);
    fn dyn_get_in_truck(&mut self, slot: usize, truck: ActorReferenceId);
    fn dyn_get_out_truck(&mut self, slot: usize, truck: ActorReferenceId);
    fn del_human_shadow(&mut self);
    fn add_human_shadow(&mut self) -> Option<FrameKey>;
    fn anim_machine_reset(&mut self);
    fn camera_link_truck(&mut self, truck: ActorReferenceId);
    fn camera_set_mode(&mut self, mode: i32, immediate: bool);
    fn camera_unlink(&mut self);
    fn police_move_person(&mut self, old_truck: Option<ActorReferenceId>);
}

/// Backend for `C_human::ThrowFromCarTruck` (GAME `0x572530`).
pub trait HumanThrowFromCarTruckBackend {
    fn is_player(&self) -> bool;
    fn game_initialized(&self) -> bool;
    fn actor_is_car(&self, actor: ActorReferenceId) -> bool;
    fn frame_link_to_primary_sector_upd(&mut self);
    fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]);
    fn frame_set_dir_update(&mut self, dir: [f32; 3]);
    fn truck_dc_del_person(&mut self, truck: ActorReferenceId);
    fn dyn_get_out_truck(&mut self, slot: usize, truck: ActorReferenceId);
    fn add_human_shadow(&mut self) -> Option<FrameKey>;
    fn camera_unlink(&mut self);
    fn police_move_person(&mut self, old_truck: Option<ActorReferenceId>);
    fn death_human_talk(&mut self);
    fn do_weapon_drop(&mut self);
    fn free_hand(&mut self);
    fn rnd(&mut self, max: u32) -> u32;
    fn movement_1(&mut self);
    fn new_scream(&mut self, voice_id: u32);
}

/// Backend for `C_human::GameDone` (GAME `0x5757c0`).
pub trait HumanGameDoneBackend {
    fn car_is_truck(&self, car: ActorReferenceId) -> bool;
    fn dyn_get_out_truck(&mut self, slot: usize, car: ActorReferenceId);
    fn intern_change_model(&mut self, orig_model: &str, restore: bool);
    fn hide_legs(&mut self, hide: bool);
    fn unlink_and_release_frame(&mut self, frame: FrameKey);
    fn del_using_object(&mut self, slot: usize);
    fn actor_game_done(&mut self);
    fn lightness_del(&mut self);
    fn del_human_shadow(&mut self);
    fn anim_machine_stop_anims(&mut self);
    fn has_frame(&self) -> bool;
    fn frame_set_on(&mut self, on: bool);
    fn scene_add_frame(&mut self);
    fn release_main_frame(&mut self);
    fn detach_and_release_pose(&mut self, bone_name: &str, pose: PoseId);
    fn erase_dyn_colls(&mut self);
    fn stop_and_release_sound(&mut self, sound: SoundKey);
    fn clear_notify_callback(&mut self);
    fn unlink_and_release_model(&mut self, model: ModelKey);
    fn relink_target_to_frame(&mut self, target: FrameReferenceId);
    fn is_game_done(&self) -> bool;
    fn restore_traffic_element(&mut self, element: u32, pos: [f32; 3], dir: [f32; 3]);
}

/// Backend for `C_human::Update` (GAME `0x572b80`).
pub trait HumanUpdateBackend {
    fn is_player(&self) -> bool;
    fn call_ai(&mut self, time_ms: u32);
    fn call_shooting(&mut self);
    fn call_movement(&mut self, time_ms: u32);
    fn call_tick_weapon_effect(&mut self, time_ms: u32);
    fn call_person_anim(&mut self, start: f32, stance: bool, once: bool);
    fn call_intern_use_car(&mut self, entering: bool);
    fn call_intern_use_railway(&mut self, entering: bool);
    fn call_pose_set_pose_normal(&mut self, target_pos: [f32; 3]);
    fn call_pose_interpolate(&mut self, time_ms: u32);
    fn call_update_dyn_coll(&mut self);
    fn call_process_death_pos(&mut self, time_ms: u32);
    fn call_recompile_death_pos(&mut self);
    fn dead_body_extern_ai_update(&mut self, human_id: u32, time_ms: u32);
    fn game_time(&self) -> u32;
    fn ai_loc_update(&mut self);
    fn actor_is_car(&self, actor: ActorReferenceId) -> bool;
    fn car_is_formula(&self, car: ActorReferenceId) -> bool;
    fn car_is_seat_left(&self, car: ActorReferenceId, seat: i32) -> bool;
    fn car_seat_pos(&self, car: ActorReferenceId, seat: i32) -> [f32; 3];
    fn car_seat_change_apply(&mut self, car: ActorReferenceId, seat: i32, speed_limiter: bool);
    fn play_extended_anim(
        &mut self,
        name: &str,
        blend_in: f32,
        blend_speed: f32,
        once: bool,
    ) -> bool;
    fn anim_machine_is_active(&self) -> bool;
    fn anim_machine_is_blocking(&self) -> bool;
    fn anim_machine_is_ext_on(&self) -> bool;
    fn anim_machine_tick(&mut self, time_ms: u32) -> u32;
    fn anim_machine_active_anim_time(&self) -> (u32, u32);
    fn anim_machine_anim_index(&self) -> i32;
    fn anim_machine_tracks(&self) -> (i32, i32, bool);
    fn anim_machine_add_track_offset(&mut self, offset: [f32; 3]);
    fn shvestky_active(&self) -> bool;
    fn shvestky_car_steal(&mut self, flag1: bool, flag2: bool);
    fn frame_tick(&mut self, time_ms: u32);
    fn frame_world_pos(&self) -> [f32; 3];
    fn frame_world_dir(&self) -> [f32; 3];
    fn base_frame_world_pos(&self) -> Option<[f32; 3]>;
    fn scene_set_frame_sector_pos(&mut self, pos: [f32; 3]);
    fn frame_set_pos_dir_update(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn frame_set_pos_update(&mut self, pos: [f32; 3]);
    fn set_weapon_model_on(&mut self, key: ModelKey, on: bool);
    fn rnd(&mut self, max: u32) -> u32;
    fn game_effects_option(&self) -> u32;
    fn add_blood(&mut self, pos: [f32; 3], dir: [f32; 3], size: f32, kind: i32, flag: bool);
    fn look_frame_world_pos(&self, frame: FrameReferenceId) -> [f32; 3];
    fn test_move_coll(&mut self, from: [f32; 3], dir: [f32; 3], in_owner: bool)
        -> (bool, [f32; 3]);
}

/// Backend for `C_human::PersonAnim` (GAME `0x573e50`).
pub trait HumanPersonAnimBackend: HumanCollisionProbe {
    fn is_player(&self) -> bool;
    fn rnd(&mut self, max: u32) -> u32;
    fn repair_weapon_position(&mut self);
    fn camera_pop_mode_and_clear_car(&mut self);
    fn activate_colls(&mut self, mode: i32);
    fn change_dead_anim(&mut self);
    fn lookup_anim_name(&self, anim_id: i32) -> Option<String>;
    fn anim_machine_set_anim(
        &mut self,
        name: &str,
        once: bool,
        start: f32,
        scale: Option<[f32; 3]>,
        anim_id_param: u32,
    ) -> i32;
    fn anim_machine_del_extended_anim(&mut self, blend: f32);
    fn anim_machine_set_land_height(&mut self, height: f32);
    fn anim_machine_active_anim_time(&self) -> (u32, u32);
    fn get_placement_from_tck(&self, tck_name: &str) -> Option<([f32; 3], [f32; 3])>;
    fn frame_world_matrix(&self) -> [[f32; 4]; 4];
}

/// Backend for `C_human::HitInCar` (GAME `0x578290`).
pub trait HumanHitInCarBackend {
    fn actor_is_entity(&self, actor: ActorReferenceId) -> bool;
    fn actor_cb_hit_info(&mut self, actor: ActorReferenceId, hit_type: i32, damage: f32);
    fn car_set_driver_killed(&mut self, car: ActorReferenceId, killed: bool);
    fn car_is_seat_left(&self, car: ActorReferenceId, seat: i32) -> bool;
    fn person_anim(&mut self, start: f32, stance: bool, once: bool);
    fn anim_machine_active_anim_time(&self) -> (u32, u32);
    fn is_score_on(&self) -> bool;
    fn is_hit_by_player(&self, actor: ActorReferenceId) -> bool;
    fn add_score(&mut self, delta: i32);
    fn inventory_truncate(&mut self);
    fn rnd(&mut self, max: u32) -> u32;
    fn new_scream(&mut self, voice_id: u32);
    fn player_set_wingman_lives(&mut self, wingman: i32, lives: i32);
}

/// Backend for `C_human::Hit` (GAME `0x5762a0`).
pub trait HumanHitBackend: HumanHitInCarBackend {
    fn is_self(&self, actor: ActorReferenceId) -> bool;
    fn is_player(&self) -> bool;
    fn is_entity(&self) -> bool;
    fn racing_damage_enabled(&self) -> bool;
    fn game_cheats(&self) -> u32;
    fn actor_is_player(&self, actor: ActorReferenceId) -> bool;
    fn actor_is_car(&self, actor: ActorReferenceId) -> bool;
    fn actor_is_railway(&self, actor: ActorReferenceId) -> bool;
    fn entity_set_event_hit_from_player(&mut self);
    fn call_death(&mut self);
    fn clear_indicator_flags(&mut self, mask: u32);
    fn do_fucking_box_drop(&mut self);
    fn do_dead_body_drop(&mut self);
    fn anim_machine_del_extended_anim(&mut self, blend: f32);
    fn reset_weapon_effects(&mut self);
    fn change_weapon_model(&mut self);
    fn set_weapon_model_on(&mut self, key: ModelKey, on: bool);
    fn stop_3d_sound(&mut self, sound: i32, fade: bool, speed: f32);
    fn shvestky_car_steal(&mut self, flag1: bool, flag2: bool);
    fn camera_enable_free_look(&mut self, enable: bool, flag: bool);
    fn anim_machine_track(&self) -> i32;
    fn anim_machine_tick(&mut self, dt_ms: u32);
    fn frame_set_pos_dir_update(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn frame_set_dir_update(&mut self, dir: [f32; 3]);
    fn call_intern_use_car(&mut self, entering: bool);
    fn call_intern_use_railway(&mut self, entering: bool);
    fn particles_option(&self) -> u32;
    fn game_effects_option(&self) -> u32;
    fn create_particle(&mut self, id: u32, pos: [f32; 3], dir: [f32; 3], on_frame: bool);
    fn attacker_weapon_close_range(&self, actor: ActorReferenceId) -> bool;
    fn frame_world_pos(&self) -> [f32; 3];
    fn frame_world_dir(&self) -> [f32; 3];
    fn actor_world_pos(&self, actor: ActorReferenceId) -> [f32; 3];
    fn add_blood_splash(&mut self, x: i32, y: i32, size: i32);
    fn rnd_float(&mut self) -> f32;
    fn add_blood(&mut self, pos: [f32; 3], dir: [f32; 3], size: f32, kind: i32, flag: bool);
    fn actor_inc_hits(&mut self, actor: ActorReferenceId);
    fn death_human_talk(&mut self);
    fn do_weapon_drop(&mut self);
    fn free_hand(&mut self);
    fn ff_hit(&mut self, gain: f32, angle: f32);
    fn tick_count(&self) -> u32;
    fn render_number(&self) -> u32;
    fn call_recompile_death_pos(&mut self);
    fn call_movement(&mut self, time_ms: u32);
    fn play_hpt_extended_anim(&mut self, anim_id: i32);
    fn model_set_active_anim_time(&mut self, time_ms: u32);
}

/// Backend for `C_human::Collision` (GAME `0x5784a0`).
pub trait HumanCollisionBackend: HumanCollisionProbe {
    fn anim_machine_track(&self) -> i32;
    fn frame_world_pos(&self) -> [f32; 3];
    fn actor_world_pos(&self, actor: ActorReferenceId) -> [f32; 3];
    fn test_col_hierarchy(
        &mut self,
        from: [f32; 3],
        dir: [f32; 3],
        actor: ActorReferenceId,
    ) -> Option<f32>;
    fn frame_set_pos_update(&mut self, pos: [f32; 3]);
    fn call_hit(
        &mut self,
        hit_type: i32,
        dir: [f32; 3],
        pos: [f32; 3],
        v3: [f32; 3],
        damage: f32,
        actor: ActorReferenceId,
    );
    fn do_side_jump(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn game_sounds_option(&self) -> u32;
    fn play_3d_sound(&mut self, sound_id: u32, pos: [f32; 3]);
    fn shvestky_active(&self) -> bool;
    fn car_driver(&self, car: ActorReferenceId) -> Option<ActorReferenceId>;
    fn shvestky_next_na_sracky(&mut self, driver: Option<ActorReferenceId>);
}

/// Weapon properties staged for `C_human::Shooting` (GAME `0x584620`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShootingWeaponDef {
    pub accuracy: f32,
    pub range: f32,
    pub power: f32,
    pub flags: u32,
    pub fire_anim: i32,
    pub fire_table: FireActionTable,
}

/// Backend for `C_human::Shooting` (GAME `0x584620`).
pub trait HumanShootingBackend {
    fn is_player(&self) -> bool;
    fn fire_step_is_end(&self, table: FireActionTable, step: i32) -> bool;
    fn change_weapon_model(&mut self);
    fn do_reload(&mut self);
    fn actor_is_car(&self, actor: ActorReferenceId) -> bool;
    fn actor_is_railway(&self, actor: ActorReferenceId) -> bool;
    fn car_is_seat_left(&self, car: ActorReferenceId, seat: i32) -> bool;
    fn repair_weapon_position(&mut self);
    fn rnd(&mut self, max: u32) -> u32;
    fn rnd_float(&mut self) -> f32;
    fn game_cheats(&self) -> u32;
    fn game_time(&self) -> u32;
    fn game_effects_option(&self) -> u32;
    fn weapon_def(&self) -> ShootingWeaponDef;
    fn shot_frame_world_pos(&self) -> [f32; 3];
    fn frame_world_dir(&self) -> [f32; 3];
    fn fire_target_world_pos(&self, target: FrameReferenceId) -> [f32; 3];
    fn active_camera_world_pos(&self) -> [f32; 3];
    fn spawn_grenade_shot(&mut self, pos: [f32; 3], dir: [f32; 3]);
    fn shvestky_active(&self) -> bool;
    fn shvestky_firing(&mut self);
    fn player_recoil(&self) -> f32;
    fn player_shoot_de_aimed(&mut self);
    fn railway_hit_wagon(
        &mut self,
        rail: ActorReferenceId,
        wagon: i32,
        shot_dir: [f32; 3],
        from_pos: [f32; 3],
        power: f32,
    ) -> bool;
    fn new_shoot(&mut self, from_pos: [f32; 3], dir: [f32; 3], power: f32, muzzle: i32, count: i32);
    fn add_shoot_light(&mut self, pos: [f32; 3], radius: f32, time_ms: u32, flags: u32);
    fn inventory_vystrel(&mut self, inventory: &mut HumanInventory);
    fn inventory_muze_nabit_jeden(&self, inventory: &HumanInventory) -> bool;
    fn start_weapon_effect(&mut self, effect: i32);
    fn ff_shot(&mut self);
    fn weapon_sound_fire(&mut self, sound: SoundKey, pos: [f32; 3], in_car: bool);
    fn play_fire_extended_anim(&mut self, name: &str);
}

/// Backend for `C_human::RecompileDeathPos` (GAME `0x58b8d0`).
pub trait HumanRecompileDeathPosBackend: HumanCollisionProbe {
    fn lookup_anim_name(&self, anim_id: i32) -> Option<String>;
    fn load_and_pose_last_frame(&mut self, name: &str) -> Option<u32>;
    fn stop_last_frame_channel(&mut self);
    fn child_world_pos(&self, name: &str) -> Option<[f32; 3]>;
    fn frame_pos(&self) -> [f32; 3];
    fn frame_rot(&self) -> [f32; 4];
    fn frame_dir(&self) -> [f32; 3];
    fn frame_world_matrix(&self) -> [[f32; 4]; 4];
    fn frame_parent_matrix(&self) -> [[f32; 4]; 4];
    fn frame_set_rot_update(&mut self, rot: [f32; 4]);
    fn frame_set_pos_update(&mut self, pos: [f32; 3]);
}
/// No-seat sentinel for the seat latch (descriptive working name: the
/// upstream field name `seat` is itself a guess per mafia-re 113b5b6
/// game/actors/C_human.h:718-719). Evidenced by the Intern_FromCar guard
/// `seat == -1` (C_human.cpp:5658), the truck-back `seat = -1`
/// (C_human.cpp:2242) and the `seat != -1` in-car tests throughout
/// C_human.cpp; the GameInit body (:3162-3407) writes no seat word.
pub const HUMAN_SEAT_NONE: i32 = -1;
/// The idle breath animation id (mafia-re 113b5b6 game/actors/C_actor.h:548:
/// 0x1, "breath01a.i3d"). The numeric id is original; the symbolic name
/// follows upstream, derived from the animation file name. Written by the
/// Do_StopAnim core of this slice; the PersonAnim stance/anim-set remap of
/// the id stays DEFERRED to the PersonAnim owner.
pub const ANIM_BREATH01A: i32 = 1;
/// Original idle-breath animation id, second variant (mafia-re 113b5b6
/// game/actors/C_actor.h:549: 0x2, "breath01b.i3d"). Read by the Do_Jump
/// stance-arm select of this slice; the animation owner stays DEFERRED.
pub const ANIM_BREATH01B: i32 = 2;
/// Original idle-breath animation id, third variant (mafia-re 113b5b6
/// game/actors/C_actor.h:550: 0x3, "breath01c.i3d"). Read by the Do_Jump
/// stance-arm select of this slice; the animation owner stays DEFERRED.
pub const ANIM_BREATH01C: i32 = 3;
/// Original idle-breath animation id, fourth variant (mafia-re 113b5b6
/// game/actors/C_actor.h:551: 0x4, "breath01d.i3d"). Upper bound of the
/// Do_Jump stance-arm range; the animation owner stays DEFERRED.
pub const ANIM_BREATH01D: i32 = 4;
/// Original "Speed" property index (mafia-re 113b5b6
/// game/actors/C_human.h:92 HUMAN_PROPERTY_SPEED 7): the multiplier the Go_*
/// walk cores scale their base speeds by. Read from the live bank
/// (`current_properties`); the maximum bank only feeds GameInit's copy.
pub const HUMAN_PROPERTY_SPEED: usize = 7;
/// Original run animation id (mafia-re 113b5b6 game/actors/C_actor.h:552:
/// 0x5, "run1.i3d"). Written by the Go_Front core of this slice; the
/// PersonAnim stance/anim-set remap of the id stays DEFERRED.
pub const ANIM_RUN1: i32 = 5;
/// Original walk animation id (mafia-re 113b5b6 game/actors/C_actor.h:553:
/// 0x6, "walk1.i3d"). Written by the Go_Front core of this slice; the
/// PersonAnim stance/anim-set remap of the id stays DEFERRED.
pub const ANIM_WALK1: i32 = 6;
/// Original back-walk animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:554: 0x7, "back1.i3d"). Written by the Go_Back core
/// of this slice; the PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_BACK1: i32 = 7;
/// Original left-strafe walk animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:558: 0xb, "strafL1.i3d"). Written by the Go_Left
/// core of this slice; the PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_STRAFL1: i32 = 0xb;
/// Original right-strafe walk animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:559: 0xc, "strafR1.i3d"). Written by the Go_Right
/// core of this slice; the PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_STRAFR1: i32 = 0xc;
/// Original left-strafe run animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:560: 0xd, "strafRL1.i3d"). Written by the Go_Left
/// core of this slice; the PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_STRAFRL1: i32 = 0xd;
/// Original right-strafe run animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:561: 0xe, "strafRR1.i3d"). Written by the Go_Right
/// core of this slice; the PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_STRAFRR1: i32 = 0xe;
/// Original front-left run animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:562: 0xf, "runL1.i3d"). Written by the Go_FrontLeft
/// core of this slice; the PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_RUNL1: i32 = 0xf;
/// Original front-right run animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:563: 0x10, "runR1.i3d"). Written by the
/// Go_FrontRight core of this slice; the PersonAnim stance/anim-set remap
/// stays DEFERRED.
pub const ANIM_RUNR1: i32 = 0x10;
/// Original front-left walk animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:564: 0x11, "walkL1.i3d"). Written by the
/// Go_FrontLeft core of this slice; the PersonAnim stance/anim-set remap
/// stays DEFERRED.
pub const ANIM_WALKL1: i32 = 0x11;
/// Original front-right walk animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:565: 0x12, "walkR1.i3d"). Written by the
/// Go_FrontRight core of this slice; the PersonAnim stance/anim-set remap
/// stays DEFERRED.
pub const ANIM_WALKR1: i32 = 0x12;
/// Original back-left walk animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:566: 0x13, "backL1.i3d"). Written by the Go_BackLeft
/// core of this slice; the PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_BACKL1: i32 = 0x13;
/// Original back-right walk animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:567: 0x14, "backR1.i3d"). Written by the
/// Go_BackRight core of this slice; the PersonAnim stance/anim-set remap
/// stays DEFERRED.
pub const ANIM_BACKR1: i32 = 0x14;
/// Original turn animation id (mafia-re 113b5b6 game/actors/C_actor.h:557:
/// 0xa, "turn1.i3d"). Written by the Turn_Turn core of this slice; the
/// PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_TURN1: i32 = 0xa;
/// Original panic-crouch-down stativ animation ids (mafia-re 113b5b6
/// game/actors/C_actor.h:597-601: 0x3d "x panika drep dolu.i3d", 0x3e
/// "x panika drep stativ.i3d", 0x40 "x panika na4 dolu.i3d", 0x41
/// "x panika na4 stativ.i3d", 0x43 "x panika leh dolu.i3d", 0x44
/// "x panika leh stativ.i3d"). Read by the Do_ShockUp core of this slice,
/// which advances a matching stativ by one; the PersonAnim remap stays
/// DEFERRED.
pub const ANIM_X_PANIKA_DREP_STATIV: i32 = 0x3e;
/// Original panic-on-all-fours stativ animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:599: 0x41). Read by the Do_ShockUp core.
pub const ANIM_X_PANIKA_NA4_STATIV: i32 = 0x41;
/// Original panic-lying stativ animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:601: 0x44). Read by the Do_ShockUp core.
pub const ANIM_X_PANIKA_LEH_STATIV: i32 = 0x44;
/// Original panic-run animation ids (mafia-re 113b5b6
/// game/actors/C_actor.h:603-605: 0x46 "panika run01a.i3d", 0x48
/// "panika run03a.i3d", 0x4a "panika run02a.i3d"). Read by the
/// Do_ShockStumble core of this slice, which advances a matching run by one;
/// the PersonAnim remap stays DEFERRED.
pub const ANIM_PANIKA_RUN01A: i32 = 0x46;
/// Original panic-run animation id, second variant (mafia-re 113b5b6
/// game/actors/C_actor.h:604: 0x48). Read by the Do_ShockStumble core.
pub const ANIM_PANIKA_RUN03A: i32 = 0x48;
/// Original panic-run animation id, third variant (mafia-re 113b5b6
/// game/actors/C_actor.h:605: 0x4a). Read by the Do_ShockStumble core.
pub const ANIM_PANIKA_RUN02A: i32 = 0x4a;
/// Original corner-stand breath animation ids (mafia-re 113b5b6
/// game/actors/C_actor.h:606-607: 0x4e "enm roh stoj stat L.i3d", 0x4f
/// "enm roh stoj stat R.i3d"). Written by the Do_CornerBreath core of this
/// slice; the PersonAnim stance/anim-set remap stays DEFERRED.
pub const ANIM_ENM_ROH_STOJ_STAT_L: i32 = 0x4e;
/// Original right corner-stand breath animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:607: 0x4f). Written by the Do_CornerBreath core.
pub const ANIM_ENM_ROH_STOJ_STAT_R: i32 = 0x4f;
/// Original corner-stand peek animation ids (mafia-re 113b5b6
/// game/actors/C_actor.h:608-610: 0x50 "enm roh stoj nahl L.i3d", 0x51
/// "enm roh stoj nahl R.i3d", 0x52 "enm roh drep nahl T.i3d"). Written by the
/// Do_CornerView core of this slice; the PersonAnim/SetWaitAnim remap stays
/// DEFERRED.
pub const ANIM_ENM_ROH_STOJ_NAHL_L: i32 = 0x50;
/// Original right corner-stand peek animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:609: 0x51). Written by the Do_CornerView core.
pub const ANIM_ENM_ROH_STOJ_NAHL_R: i32 = 0x51;
/// Original crouched corner peek animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:610: 0x52, crouched only). Written by the
/// Do_CornerView core on the crouched CORNER_2 path.
pub const ANIM_ENM_ROH_DREP_NAHL_T: i32 = 0x52;
/// Original dead-body-drop animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:658: 0xa8, "NoseniMrtvolyTomShozeni.i3d"). Written
/// by the Do_DeadBodyDrop core of this slice; the PersonAnim/SetWaitAnim
/// remap stays DEFERRED.
pub const ANIM_NOSENI_MRTVOLY_TOM_SHOZENI: i32 = 0xa8;
/// Original "Strength" property index (mafia-re 113b5b6
/// game/actors/C_human.h:38 HUMAN_PROPERTY_STRENGTH 0): read from the live
/// bank by the Do_Castrate/Do_HardHead strike cores.
pub const HUMAN_PROPERTY_STRENGTH: usize = 0;
/// Original "Energy" property index (mafia-re 113b5b6
/// game/actors/C_human.h:39 HUMAN_PROPERTY_ENERGY 1, the health): read and
/// written on the live bank by the Do_Castrate/Do_HardHead strike cores.
pub const HUMAN_PROPERTY_ENERGY: usize = 1;
/// Original player actor kind (mafia-re 113b5b6 game/actors/C_actor.h:19
/// ACTOR_PLAYER 2): scanned by the IsThisCarStealing claimant loop.
pub const ACTOR_PLAYER: u32 = 2;
/// Original entity actor kind (mafia-re 113b5b6 game/actors/C_actor.h:41
/// ACTOR_ENTITY 0x1b): scanned by the IsThisCarStealing claimant loop.
pub const ACTOR_ENTITY: u32 = 0x1b;
/// Original empty-hands weapon kind (mafia-re 113b5b6 game/g_material.h:170
/// WEAPON_KIND_FISTS 0): the corner-fire guard refuses rifles and fists.
pub const WEAPON_KIND_FISTS: u32 = 0;
/// Original rifle weapon kind (mafia-re 113b5b6 game/g_material.h:172
/// WEAPON_KIND_RIFLE 2, the Springfield and the Mosin-Nagant): refused by
/// the corner-fire guard.
pub const WEAPON_KIND_RIFLE: u32 = 2;
/// Original Thompson fire-animation number (mafia-re 113b5b6
/// game/g_material.h:183 GUN_ANIM_THOMPSON 4): the corner fire selects its
/// own SAP animation for it when standing.
pub const GUN_ANIM_THOMPSON: u32 = 4;
/// Original head hit-part value (mafia-re 113b5b6 game/actors/C_human.h:53
/// HIT_PART_HEAD 6): selects the head branch of GetAnimIDForDeath.
pub const HIT_PART_HEAD: u32 = 6;
/// Original friend human type (mafia-re 113b5b6 game/actors/C_human.h:58
/// HUMAN_TYPE_FRIEND 2): the strike cheat gate spares friends.
pub const HUMAN_TYPE_FRIEND: u32 = 2;
/// Original Formula get-in animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:744: 0x13c, "FormuleNastupL.i3d"). Read by the
/// GetAnimIDForUseCar select; the animation owner stays DEFERRED.
pub const ANIM_FORMULE_NASTUP_L: i32 = 0x13c;
/// Original Formula get-out animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:745: 0x13d, "FormuleVystupL.i3d"). Read by the
/// GetAnimIDForUseCar select; the animation owner stays DEFERRED.
pub const ANIM_FORMULE_VYSTUP_L: i32 = 0x13d;
/// Original car get-in base animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:730: 0x10f, "AutoSmNas FL.i3d"). Base of the
/// GetAnimIDForUseCar bit-built select; the animation owner stays DEFERRED.
pub const ANIM_AUTO_SM_NAS_FL: i32 = 0x10f;
/// Original car seat-climb animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:732: 0x130, "AutoPrelezLtoR.i3d"). ORed with the
/// seat parity by C_human::Do_ClimbInCarLR; the animation owner stays
/// DEFERRED.
pub const ANIM_AUTO_PRELEZ_L_TO_R: i32 = 0x130;
/// Original crouched death-from-behind animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:647: 0x8c, "smrt drep zada A.I3D"). Read by the
/// GetAnimIDForDeath select; the animation owner stays DEFERRED.
pub const ANIM_SMRT_DREP_ZADA_A: i32 = 0x8c;
/// Original crouched death-from-front animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:648: 0x8e, "smrt drep bricho A.I3D"). Read by the
/// GetAnimIDForDeath select; the animation owner stays DEFERRED.
pub const ANIM_SMRT_DREP_BRICHO_A: i32 = 0x8e;
/// Original crouched head-death-from-behind animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:649: 0x90, "smrt drep hlava zezadu.I3D"). Read by
/// the GetAnimIDForDeath select; the animation owner stays DEFERRED.
pub const ANIM_SMRT_DREP_HLAVA_ZEZADU: i32 = 0x90;
/// Original crouched head-death-from-front animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:650: 0x91, "smrt drep hlava zepredu.I3D"). Read by
/// the GetAnimIDForDeath select; the animation owner stays DEFERRED.
pub const ANIM_SMRT_DREP_HLAVA_ZEPREDU: i32 = 0x91;
/// Original standing death-from-behind animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:643: 0x83, "smrt stoj zada A.I3D"). Read by the
/// GetAnimIDForDeath select; the animation owner stays DEFERRED.
pub const ANIM_SMRT_STOJ_ZADA_A: i32 = 0x83;
/// Original standing death-from-front animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:644: 0x86, "smrt stoj bricho A.i3d"). Read by the
/// GetAnimIDForDeath select; the animation owner stays DEFERRED.
pub const ANIM_SMRT_STOJ_BRICHO_A: i32 = 0x86;
/// Original standing head-death-from-behind animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:645: 0x89, "smrt stoj hlava zezadu.i3d"). Read by
/// the GetAnimIDForDeath select; the animation owner stays DEFERRED.
pub const ANIM_SMRT_STOJ_HLAVA_ZEZADU: i32 = 0x89;
/// Original standing head-death-from-front animation base (mafia-re 113b5b6
/// game/actors/C_actor.h:646: 0x8a, "smrt stoj hlava zepredu.I3D"). Read by
/// the GetAnimIDForDeath select; the animation owner stays DEFERRED.
pub const ANIM_SMRT_STOJ_HLAVA_ZEPREDU: i32 = 0x8a;
/// Original groin-strike animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:710: 0xf1, "boj box rozkrok.i3d"). Written by the
/// Do_Castrate core; the PersonAnim remap stays DEFERRED.
pub const ANIM_BOJ_BOX_ROZKROK: i32 = 0xf1;
/// Original groin-strike victim animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:711: 0xf2, "boj zasah rozkrok sm.i3d"). Written by
/// the Do_Castrate core on the target; the PersonAnim remap stays DEFERRED.
pub const ANIM_BOJ_ZASAH_ROZKROK_SM: i32 = 0xf2;
/// Original headbutt animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:712: 0xf3, "boj box hlavicka.i3d"). Written by the
/// Do_HardHead core; the PersonAnim remap stays DEFERRED.
pub const ANIM_BOJ_BOX_HLAVICKA: i32 = 0xf3;
/// Original headbutt victim animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:713: 0xf4, "boj zasah hlavicka.i3d"). Written by
/// the Do_HardHead core on the target; the PersonAnim remap stays DEFERRED.
pub const ANIM_BOJ_ZASAH_HLAVICKA: i32 = 0xf4;
/// Original startle animation id, first variant (mafia-re 113b5b6
/// game/actors/C_actor.h:594: 0x2f, "panika leknuti01L.i3d"). Written by the
/// Do_ShockStart core on a nonzero draw; the PersonAnim remap stays
/// DEFERRED.
pub const ANIM_PANIKA_LEKNUTI01L: i32 = 0x2f;
/// Original startle animation id, second variant (mafia-re 113b5b6
/// game/actors/C_actor.h:595: 0x33, "panika leknuti02L.i3d"). Written by the
/// Do_ShockStart core on a zero draw; the PersonAnim remap stays DEFERRED.
pub const ANIM_PANIKA_LEKNUTI02L: i32 = 0x33;
/// Original standing left corner-fire animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:611: 0x53, "enm roh pis stoj fire01 L.i3d").
/// Written by the Do_CornerFire core; the PersonAnim/SetWaitAnim remap
/// stays DEFERRED.
pub const ANIM_ENM_ROH_FIRE01_L: i32 = 0x53;
/// Original standing left Thompson corner-fire animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:612: 0x54, "enm roh sap stoj fire01 L.i3d").
/// Written by the Do_CornerFire core for the Thompson while standing.
pub const ANIM_ENM_ROH_SAP_STOJ_FIRE01_L: i32 = 0x54;
/// Original standing right corner-fire animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:613: 0x55, "enm roh pis stoj fire01 R.i3d").
/// Written by the Do_CornerFire core; the PersonAnim/SetWaitAnim remap
/// stays DEFERRED.
pub const ANIM_ENM_ROH_FIRE01_R: i32 = 0x55;
/// Original standing right Thompson corner-fire animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:614: 0x56, "enm roh sap stoj fire01 R.i3d").
/// Written by the Do_CornerFire core for the Thompson while standing.
pub const ANIM_ENM_ROH_SAP_STOJ_FIRE01_R: i32 = 0x56;
/// Original crouched corner-fire animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:615: 0x57, "enm roh pis drep fire01 T.i3d").
/// Written by the Do_CornerFire core on the crouched CORNER_2 path.
pub const ANIM_ENM_ROH_DREP_FIRE01_T: i32 = 0x57;
/// Original standing left aimed corner-fire animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:616: 0x58, "enm roh pis stoj fire02 L.i3d").
/// Written by the Do_CornerFireAimed core; the PersonAnim remap stays
/// DEFERRED.
pub const ANIM_ENM_ROH_FIRE02_L: i32 = 0x58;
/// Original standing left Thompson aimed corner-fire animation id (mafia-re
/// 113b5b6 game/actors/C_actor.h:617: 0x59, "enm roh sap stoj fire02
/// L.i3d"). Written by the Do_CornerFireAimed core for the Thompson while
/// standing.
pub const ANIM_ENM_ROH_SAP_STOJ_FIRE02_L: i32 = 0x59;
/// Original standing right aimed corner-fire animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:618: 0x5a, "enm roh pis stoj fire02 R.i3d").
/// Written by the Do_CornerFireAimed core; the PersonAnim remap stays
/// DEFERRED.
pub const ANIM_ENM_ROH_FIRE02_R: i32 = 0x5a;
/// Original standing right Thompson aimed corner-fire animation id (mafia-re
/// 113b5b6 game/actors/C_actor.h:619: 0x5b, "enm roh sap stoj fire02
/// R.i3d"). Written by the Do_CornerFireAimed core for the Thompson while
/// standing.
pub const ANIM_ENM_ROH_SAP_STOJ_FIRE02_R: i32 = 0x5b;
/// Original crouched aimed corner-fire animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:620: 0x5c, "enm roh pis drep fire02 T.i3d").
/// Written by the Do_CornerFireAimed core on the crouched CORNER_2 path.
pub const ANIM_ENM_ROH_DREP_FIRE02_T: i32 = 0x5c;
/// Pocket count the truncate core iterates (mafia-re 113b5b6
/// game/actors/g_inventory.h:41 INVENTORY_POCKETS 5, iterated at
/// game/actors/C_human.cpp:6138).
pub const INVENTORY_POCKETS: usize = 5;
/// Bloody-footprint track texture index (mafia-re 113b5b6
/// game/mission/game.h:92-94: TRACK_TEXTURE_BFOOTPRINT 6, the
/// C_game::track_textures index of "2bfootprint.bmp", given to the steps of
/// a human through blood by cbCollTester).
pub const TRACK_TEXTURE_BFOOTPRINT: u8 = 6;
/// Original standing stills action value for the animation-step player
/// (mafia-re 113b5b6 game/actors/C_human.h:142 HUMAN_ACTION_STEPS 6):
/// the Do_ShockDown core selects it after filling the steps.
pub const HUMAN_ACTION_STEPS: i32 = 6;
/// Original animation-step kinds (mafia-re 113b5b6
/// game/actors/C_human.h:168-171 HUMAN_STEP_WAIT 0, HUMAN_STEP_ANIM 1,
/// HUMAN_STEP_AGONY 2, HUMAN_STEP_END 3): the Do_ShockDown core writes ANIM
/// and END steps.
pub const HUMAN_STEP_WAIT: i32 = 0;
/// Original play-animation step kind (mafia-re 113b5b6
/// game/actors/C_human.h:169 HUMAN_STEP_ANIM 1).
pub const HUMAN_STEP_ANIM: i32 = 1;
/// Original end-of-steps kind (mafia-re 113b5b6
/// game/actors/C_human.h:171 HUMAN_STEP_END 3).
pub const HUMAN_STEP_END: i32 = 3;
/// Original animation-id low-bits mask (mafia-re 113b5b6
/// game/actors/C_actor.h:535 ANIM_BASE 0x1ff): the ChangeDeadAnim select
/// masks the carrier's next id with it.
pub const ANIM_BASE: i32 = 0x1ff;
/// Original left-step animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:555: 0x8, "left1.i3d"). Read by the ChangeDeadAnim
/// select; the animation owner stays DEFERRED.
pub const ANIM_LEFT1: i32 = 0x8;
/// Original right-step animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:556: 0x9, "right1.i3d"). Read by the ChangeDeadAnim
/// select; the animation owner stays DEFERRED.
pub const ANIM_RIGHT1: i32 = 0x9;
/// Original panic-crouch-down animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:597: 0x3d, "x panika drep dolu.i3d"). Base of the
/// Do_ShockDown select (`i * 3 +` it); the PersonAnim remap stays DEFERRED.
pub const ANIM_X_PANIKA_DREP_DOLU: i32 = 0x3d;
/// Original carried-dead pickup animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:657: 0xa7, "NoseniMrtvolyTomNahozeni.i3d"). Read
/// by the ChangeDeadAnim select; the animation owner stays DEFERRED.
pub const ANIM_NOSENI_MRTVOLY_TOM_NAHOZENI: i32 = 0xa7;
/// Original active collision set selector (mafia-re 113b5b6
/// game/actors/C_human.h:308-310 HUMAN_COLLS_ALL 0, HUMAN_COLLS_UPPER 1,
/// HUMAN_COLLS_LOWER 2): the ActivateColls mode.
pub const HUMAN_COLLS_ALL: i32 = 0;
/// Original upper-collisions-only selector (mafia-re 113b5b6
/// game/actors/C_human.h:309 HUMAN_COLLS_UPPER 1).
pub const HUMAN_COLLS_UPPER: i32 = 1;
/// Original lower-collisions-only selector (mafia-re 113b5b6
/// game/actors/C_human.h:310 HUMAN_COLLS_LOWER 2).
pub const HUMAN_COLLS_LOWER: i32 = 2;
/// Original lower-sphere collision flag (mafia-re 113b5b6
/// game/collision/g_colls.h:49 DYNCOLLF_LOWER 0x1): the ActivateColls LOWER
/// arm and the DeactivateColls keep-upper arm test it.
pub const DYNCOLLF_LOWER: u32 = 0x1;
/// Original upper-sphere collision flag (mafia-re 113b5b6
/// game/collision/g_colls.h:50 DYNCOLLF_UPPER 0x2): the ActivateColls ALL and
/// UPPER arms and the DeactivateColls keep-upper arm test it.
pub const DYNCOLLF_UPPER: u32 = 0x2;
/// Original cutscene-recorded actor flag (mafia-re 113b5b6
/// game/actors/C_actor.h:82 ACTF_CUTSCENE_RECORDED 0x2): the SetCutsceneLink
/// gate. The act_flags word stays with the actor owner (DEFERRED); the
/// caller stages the verdict.
pub const ACTF_CUTSCENE_RECORDED: i32 = 0x2;
/// Cutscene link name capacity (mafia-re 113b5b6
/// game/actors/C_actor.h:97: `char name[0x24]` in S_cutscene_link).
pub const CUTSCENE_LINK_NAME_LEN: usize = 0x24;

/// Opaque identity of one dynamic collision object (`tDynamicCollObject *`).
/// Working name and representation (NOT original): the native value is a host
/// pointer, which never crosses this boundary. Only opaque identity flows here;
/// the collision manager owns exclusion. Zero is a valid test identity, never
/// a null pointer on this path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HumanDynCollId(pub u32);

impl HumanDynCollId {
    /// Wrap an opaque test/capture identity without host-address meaning.
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// The opaque identity back for capture comparison only.
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// GAME 0x52f920 (RVA 0x12f920): `C_entity` publishes one AI-ghost collision
/// into `C_human::ghost_colls` (0x698) whenever the ghosts change (mafia-re
/// 113b5b6 game/actors/C_human.h:970-973). Body DEFERRED to the entity owner;
/// [`HumanState::push_ghost_coll`] is the typed staging leaf only.
pub const GHOST_COLLS_PUSH_VA: u32 = 0x52f920;
/// GAME 0x507b50 (RVA 0x107b50): helper emptying `C_human::ghost_colls`
/// (0x698), called from `C_entity::GameInit` (mafia-re 113b5b6
/// game/actors/C_human.h:970-973). [`HumanState::empty_ghost_colls`] owns the
/// emptying leaf; the entity `GameInit` body stays DEFERRED.
pub const GHOST_COLLS_EMPTY_VA: u32 = 0x507b50;
/// GAME 0x57cfe0 (RVA 0x17cfe0): `C_human::DynSetNextCollOwnerMult` inline
/// (mafia-re 113b5b6 game/actors/C_human.cpp:5308-5322). The merge itself is
/// owned here via [`HumanState::rebuild_next_coll_owners`]; the
/// `g_collision::DynSetNextCollOwnerMult` call stays with the collision
/// manager (DEFERRED).
pub const DYN_SET_NEXT_COLL_OWNER_MULT_RVA: u32 = 0x17cfe0;
/// Pending PersonAnim invocation recorded by the Do_StopAnim core (descriptive
/// working name and field names; the original call is synchronous with no
/// latch). The future PersonAnim owner consumes it via
/// take_person_anim_request; no frame or animation-machine effect happens here.
/// Parameter meanings per mafia-re 113b5b6 game/actors/C_human.h:185 (first
/// bool: stance, in the weapon's and the crouch's stance) and :172-174
/// (second bool: once, the animation plays once, not looped, on to
/// C_animations_machine_de_luxe::SetAnim); the float is the blend passed on
/// to SetAnim (C_human.cpp:2965-2971).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HumanPersonAnimRequest {
    pub blend: f32,
    pub stance: bool,
    pub play_once: bool,
}

/// Corners a human looks, fires and breathes around (mafia-re 113b5b6
/// game/actors/C_human.h:464-470: PS2 C_human::E_corner_view, CORNER_0,
/// CORNER_1, CORNER_2 with the crouched-only note; the upstream values are
/// not evidenced beyond the declaration order, so the plain 0/1/2 order is
/// the working representation). Read by the Do_CornerBreath/Do_CornerView/
/// Do_CornerFire/Do_CornerFireAimed cores of this slice.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CornerView {
    Corner0 = 0,
    Corner1 = 1,
    Corner2 = 2,
}

/// Caller-supplied projection of one active actor for the IsThisCarStealing
/// claimant scan (mafia-re 113b5b6 game/actors/C_human.cpp:9597-9606):
/// the actor kind (ACTOR_PLAYER/ACTOR_ENTITY pass the gate) plus the three
/// car latches the scan compares (`stealing_car`, `car`, `using_car`; None
/// for NULL). The active-actor list owner stays DEFERRED.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CarTheftClaimant {
    pub actor_type: u32,
    pub stealing_car: Option<ActorReferenceId>,
    pub car: Option<ActorReferenceId>,
    pub using_car: Option<ActorReferenceId>,
}

/// One staged C_human animation step (mafia-re 113b5b6
/// game/actors/C_human.h:179 struct S_anim_step, 0x14 bytes; the field
/// names are ours): the kind (`type`), the played id, the wait time in ms,
/// the PersonAnim stance and the step flags. Do_ShockDown fills the first
/// two slots and ends the third; the Movement HUMAN_ACTION_STEPS player
/// stays DEFERRED.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HumanAnimStep {
    pub step_type: i32,
    pub anim_id: i32,
    pub wait_ms: i32,
    pub stance: bool,
    pub flags: i32,
}

impl HumanAnimStep {
    /// Deterministic idle step (working default; the native constructor
    /// leaves the words untouched): a WAIT of nothing.
    pub(crate) fn idle() -> Self {
        Self {
            step_type: HUMAN_STEP_WAIT,
            anim_id: 0,
            wait_ms: 0,
            stance: false,
            flags: 0,
        }
    }
}

/// Staged identity of the C_human fire-action table (mafia-re 113b5b6
/// game/actors/C_human.h:744-747: `const S_fire_action *fire_action` @0x1f0
/// with `fire_step` @0x1f4 and `fire_time` @0x1f8; the table contents live
/// with the weapon owner). Only the tables ResetWeaponEffects and
/// RepairWeaponPosition compare against are named; any other table stages
/// as Custom (no invented table contents).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FireActionTable {
    Ready,
    Aimed,
    OnOff,
    Custom,
}

/// Staged C_human cutscene link (mafia-re 113b5b6
/// game/actors/C_actor.h:93-100 struct S_cutscene_link: `is_new` @0x0,
/// `kind` @0x4, `name` @0x8, `pos` @0x2c, `rot` @0x38; the field names are
/// ours). SetCutsceneLink allocates and fills one while the human is
/// recorded; RecordKey consumes `is_new`. The frame placement and the
/// linked actor's frame name arrive from the caller because both frame
/// owners stay DEFERRED.
#[derive(Clone, Debug, PartialEq)]
pub struct HumanCutsceneLink {
    pub is_new: bool,
    pub kind: i32,
    pub name: [u8; CUTSCENE_LINK_NAME_LEN],
    pub pos: [f32; 3],
    pub rot: [f32; 4],
}

/// Caller-supplied projection of one actor for the Can_SpecialStroke scan
/// (mafia-re 113b5b6 game/actors/C_human.cpp:7190): the actor kind
/// (ACTOR_PLAYER/ACTOR_ENTITY pass the gate), whether its state is active
/// (stages `!act_state`, ACTSTATE_ACTIVE 0), its crouch latch, the IsReady
/// inputs (alive, action word, animation-machine blocking verdict) and the
/// property words the strike gate compares (`properties` strength on the
/// searcher side, `properties` energy here), plus the world position and
/// facing the distance/angle gates read. The global-actor list, the frames
/// and the random-free IsReady machine stay DEFERRED.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpecialStrokeCandidate {
    pub actor_type: u32,
    pub active_state: bool,
    pub crouching: bool,
    pub alive: bool,
    pub action_state: i32,
    pub anim_blocking: bool,
    pub energy: f32,
    pub position: [f32; 3],
    pub facing: [f32; 3],
}

#[derive(Debug)]
pub struct HumanState {
    pub(crate) previous_animation_code: u32,
    pub(crate) requested_animation_code: u32,
    pub(crate) human_type_mask: u32,
    pub(crate) voice_index: u32,
    pub(crate) properties: HumanProperties,
    pub(crate) current_properties: HumanProperties,
    pub(crate) target_e: Option<FrameReferenceId>,
    pub(crate) target_n: Option<FrameReferenceId>,
    pub(crate) base_frame: Option<FrameReferenceId>,
    pub(crate) animation_machine: HumanAnimationMachine,
    pub(crate) inventory: HumanInventory,
    pub(crate) custom_animations: EmptyHumanCollection,
    pub(crate) first_auxiliary: EmptyHumanCollection,
    pub(crate) second_auxiliary: EmptyHumanCollection,
    pub(crate) last_auxiliary: EmptyHumanCollection,
    pub(crate) auxiliary: [HumanAuxiliaryRecord; 2],
    game_init_fields: HumanGameInitFields,
    game_init_status: HumanGameInitStatus,
    dynamic_collisions: HumanDynamicCollisions,
    /// Live session handles and runtime state owned across `GameInit`..`GameDone`.
    pub runtime: HumanGameInitRuntime,
    /// Script-visible car latch for HUMAN_GETOWNER (mafia-re 113b5b6
    /// game/actors/C_human.h:1120 GetCar GAME 0x47b7b0). Populated by the
    /// Intern_UseCar seat core and cleared by the Intern_FromCar placement
    /// core of this slice; the Use_Actor/Movement enter-car AI (seat/
    /// action_state gating per game/mission/C_program.cpp:4325) stays
    /// DEFERRED. Starts at no car.
    /// No overlay entry; rides Process 0x6d3b0.
    car: Option<ActorReferenceId>,
    /// Script-visible car the human is getting into or was thrown out of
    /// (mafia-re 113b5b6 game/actors/C_human.h:707-713: 0x9c C_car *using_car;
    /// the name is ours per the upstream comment). Cleared by the
    /// Intern_FromCar placement core of this slice; the Use_Actor writer
    /// that populates it stays DEFERRED. Starts at no car and the GameInit
    /// prefix re-clears it (C_human.cpp:3175). No invented boarding
    /// semantics beyond the latch.
    using_car: Option<ActorReferenceId>,
    /// Live HUMAN_ACTION_* word (mafia-re 113b5b6 game/actors/C_human.h:824
    /// -826: 0x40c int action_state; the name is ours). STAND is produced by
    /// the GameInit prefix, STAND and CAR by the FromCar/UseCar seat cores
    /// of this slice; the Movement and remaining car-function writers of the
    /// other values stay DEFERRED, so no meaning beyond STAND/CAR is
    /// assigned. Starts at STAND; the GameInit prefix re-affirms it
    /// (C_human.cpp:3176).
    action_state: i32,
    /// Seat index in the car (mafia-re 113b5b6 game/actors/C_human.h:718-719:
    /// 0xac, PS2 0x238; the field name is itself an upstream guess),
    /// HUMAN_SEAT_NONE for none. Written by the Intern_UseCar seat core and
    /// read by the Intern_FromCar and enter guards; notably NOT cleared by
    /// Intern_FromCar (C_human.cpp:5656-5717 carries no seat write). Starts
    /// at none; the GameInit body (:3162-3407) writes no seat word, so the
    /// GameInit prefix leaves it alone. No overlay entry of its own; rides
    /// the 0x17e020/0x17e500/0x1808c0 seat-placement entries.
    seat: i32,
    /// Liveness word (mafia-re 113b5b6 game/actors/C_actor.h:355-358: 0x5d
    /// bool alive, true from GameInit till the end; the name is ours). Read
    /// by the Do_StopAnim core of this slice; the GameInit writer that sets
    /// it and the death writer that clears it (C_human.cpp:2326) stay
    /// DEFERRED. Starts at not alive (working deterministic default for the
    /// pre-GameInit seed; the native C_actor ctor leaves it true).
    /// No overlay entry of its own, rides the 0x17d2e0 stop entry.
    alive: bool,
    /// Current animation id (mafia-re 113b5b6 game/actors/C_human.h:690:
    /// 0x70 int anim_id, PS2 0x200; the name is ours). Written by the
    /// Do_StopAnim core of this slice; the PersonAnim/Update/Movement writers
    /// stay DEFERRED. Starts at the cleared value 0 (the constructor leaves
    /// the word untouched; 0 is what Do_StopAnim and SaveGameLoad write).
    /// No overlay entry of its own; rides the 0x17d2e0 stop entry.
    anim_id: i32,
    /// Next animation id PersonAnim plays (mafia-re 113b5b6
    /// game/actors/C_human.h:691-692: 0x74 int next_anim_id, PS2 0x204; the
    /// name is ours). Written by the Do_StopAnim core of this slice; the
    /// PersonAnim/Update/Movement/GameInit writers stay DEFERRED. Starts at
    /// 0 (no selection yet). No overlay entry of its own; rides the
    /// 0x17d2e0 stop entry.
    next_anim_id: i32,
    /// Pending PersonAnim handoff for the future animation owner (see
    /// HumanPersonAnimRequest). The Do_StopAnim core records
    /// PersonAnim(0.0, true, false) here on the alive path only; the dead
    /// path leaves a previous request untouched, exactly matching the
    /// original's call placement (C_human.cpp:5362-5371).
    person_anim_request: Option<HumanPersonAnimRequest>,
    /// Marker-only staging of C_human::ghost_colls @0x698 (mafia-re 113b5b6
    /// game/actors/C_human.h:970-973): the AI ghosts' collisions the move
    /// tests leave out besides colls. Filled by push_ghost_coll (GAME 0x52f920
    /// push) and emptied by empty_ghost_colls (GAME 0x507b50 empty, called from
    /// C_entity::GameInit whose body stays DEFERRED). Pedestrian C_entity AI
    /// Tick (GAME 0x508150) that refreshes the source ai_ghost vector stays
    /// DEFERRED; this is staging only, never refreshed here.
    ghost_colls: Vec<HumanDynCollId>,
    /// Marker-only staging of C_human::next_coll_owners @0x6a8 (mafia-re
    /// 113b5b6 game/actors/C_human.h:974-976): the merged list
    /// g_collision::DynSetNextCollOwnerMult takes (colls plus ghost_colls).
    /// Rebuilt by rebuild_next_coll_owners (GAME 0x57cfe0); the collision call
    /// itself stays with the collision manager (DEFERRED).
    next_coll_owners: Vec<HumanDynCollId>,
    /// The steps that leave a track, the count they started from (which fades
    /// them) and the track texture index (mafia-re 113b5b6
    /// game/actors/C_human.h:1000-1005: track_steps_max @0x6ec,
    /// track_steps @0x6ee, track_texture @0x6f0). Written by cb_coll_tester
    /// (GAME 0x587d30) of this slice; the GameInit/constructor writers that
    /// zero track_steps now include game_init_through_pose_setup; the
    /// constructor's later writer and track-tick consumer stay DEFERRED.
    track_steps_max: i16,
    track_steps: i16,
    track_texture: u8,
    /// Walk velocity per second (mafia-re 113b5b6 game/actors/C_human.h:839
    /// -841: 0x420 S_vector velocity, PS2 0xc0; C_human.cpp:5395 scales the
    /// facing dir by the Go_* base speeds). Written by the Do_Breath/Go_*
    /// cores of this slice; MovementIntern/Update motion effects stay
    /// DEFERRED.
    velocity: [f32; 3],
    /// Facing direction the Go_* cores scale (the frame direction; the frame
    /// owner stays DEFERRED, so callers stage it via `set_dir`). Deterministic
    /// working default zero; no original default is evidenced on this path.
    dir: [f32; 3],
    /// Turn speed in radians per second (mafia-re 113b5b6
    /// game/actors/C_human.h:842-844: 0x42c turn_speed; C_human.cpp:5417,
    /// :5426, :5381 stop it). Cleared by Do_Breath/Go_Left/Go_Right; Update's
    /// dir integration stays DEFERRED.
    turn_speed: f32,
    /// Crouch latch (mafia-re 113b5b6 game/actors/C_human.h:728: 0x1e4
    /// crouching). Forces the walk variants of Go_Front/Left/Right
    /// (C_human.cpp:5392,5414,5431); the Do_Crouched writer stays DEFERRED,
    /// callers stage it via `set_crouching`.
    crouching: bool,
    /// Actual carried-frame slot; legacy boolean staging is explicit and does
    /// not fabricate a frame. GameInit clears this same slot, not a mirror.
    carried_box: HumanCarriedFrame,
    carried_dead_body: HumanCarriedFrame,
    /// Aim latch (mafia-re 113b5b6 game/actors/C_human.h:729-731: 0x1e5
    /// aimed). Written by the Do_Aimed core of this slice; the Do_Shoot,
    /// reload and weapon-change writers stay DEFERRED.
    aimed: bool,
    /// Melee-guard latch (mafia-re 113b5b6 game/actors/C_human.h:780-783:
    /// 0x22c guarding, ended by Do_Aimed(false) at C_human.cpp:6090-6094).
    /// Cleared here through the DelExtendedAnim marker; the Update and
    /// SetFreeBoxingAnim writers stay DEFERRED.
    guarding: bool,
    /// Weapon-change-in-progress latch (mafia-re 113b5b6
    /// game/actors/C_human.h:794-796: 0x230 changing_weapon). Read by the
    /// Do_Aimed core for the ChangeWeaponModel marker (C_human.cpp:6087); the
    /// Do_ChangeWeapon and NOTE_CHANGE_WEAPON writers stay DEFERRED.
    changing_weapon: bool,
    /// Marker-only ChangeWeaponModel call count (mafia-re 113b5b6
    /// game/actors/C_human.h:574; C_human.cpp:6087-6088). The weapon model,
    /// sound and kind effects stay with the weapon owner (DEFERRED).
    change_weapon_model_calls: u32,
    /// Marker-only DelExtendedAnim call count (Do_Aimed passes 4.0f;
    /// mafia-re 113b5b6 game/actors/C_human.cpp:6092). The animation effect
    /// stays with the animation owner (DEFERRED).
    del_extended_anim_calls: u32,
    /// Blend of the last staged DelExtendedAnim marker (4.0f per
    /// C_human.cpp:6092), None before the first staged call.
    del_extended_anim_blend: Option<f32>,
    /// Look-frame latch (mafia-re 113b5b6 game/actors/C_human.h:822:
    /// 0x2d8 I3D_frame *look_frame; SetLookFrame GAME 0x47b7a0 writes it).
    /// The camera/frame readers stay DEFERRED. Starts at none.
    look_frame: Option<FrameReferenceId>,
    /// HUD wingman indicator words (mafia-re 113b5b6
    /// game/actors/C_human.h:993-995: 0x6d8 int wingman, -1 for none, and
    /// 0x6dc uint wingman_name, 0 to 7; SetWingman GAME 0x47b7c0 writes
    /// both). The indicator consumer stays DEFERRED. Starts at none/0.
    wingman: i32,
    wingman_name: u32,
    /// Script fire-target latch (mafia-re 113b5b6 game/actors/C_human.h:996:
    /// 0x6e0 I3D_frame *fire_target, HUMAN_SETFIRETARGET's, NULL for none;
    /// SetFireTarget GAME 0x47b7e0 writes it). The fire writer stays
    /// DEFERRED. Starts at none.
    fire_target: Option<FrameReferenceId>,
    /// No-anim-hit latch (mafia-re 113b5b6 game/actors/C_human.h:1022:
    /// 0x720 no_anim_hit; SetNoAnimHit GAME 0x47b7f0 writes it). The hit
    /// animation gate stays DEFERRED. Starts clear.
    no_anim_hit: bool,
    /// Idle-animation latch (mafia-re 113b5b6 game/actors/C_human.h:926:
    /// 0x598 idle_anims; SetIdleAnims GAME 0x47b800 writes it). The Update
    /// idle-animation producer stays DEFERRED. Starts clear.
    idle_anims: bool,
    /// Shut-up latch (mafia-re 113b5b6 game/actors/C_human.h:963: 0x684
    /// shut_up, HUMAN_SHUTUP's; SetShutUp GAME 0x47b850 writes it). The
    /// NewScream gate stays DEFERRED. Starts clear.
    shut_up: bool,
    /// Held-shot latch (mafia-re 113b5b6 game/actors/C_human.h:737: 0x1ec,
    /// the shot or strike held; Do_Shoot sets it on the press and clears it
    /// on the release). Cleared by the ResetActions core of this slice; the
    /// Do_Shoot writers and the INDF_THIEF indicator effect stay DEFERRED.
    /// Starts clear.
    fire_held: bool,
    /// Active-collision latch (mafia-re 113b5b6 game/actors/C_human.h:968:
    /// 0x694 colls_active; ActivateColls sets it). Written by the
    /// ActivateColls/DeactivateColls select slices of this slice; the
    /// colls/colls[i] array and every DynInsert/DynErase/InvalidateColl
    /// effect stay DEFERRED with the collision owner. Starts clear (working
    /// deterministic default; the native constructor leaves it untouched).
    colls_active: bool,
    /// Animation-step staging (mafia-re 113b5b6 game/actors/C_human.h:806:
    /// `S_anim_step anim_steps[5]` @0x23c, played by Movement under
    /// HUMAN_ACTION_STEPS). Do_ShockDown fills the first two slots and ends
    /// the third; the Movement player stays DEFERRED. Starts idle (working
    /// deterministic default; the native constructor leaves the words
    /// untouched).
    anim_steps: [HumanAnimStep; 5],
    /// Current step index into the staged steps (mafia-re 113b5b6
    /// game/actors/C_human.h:807: 0x2a0 int anim_step). Written by the
    /// Do_ShockDown core of this slice; the Movement advance stays
    /// DEFERRED. Starts at 0.
    anim_step: i32,
    /// Fire-action table identity (mafia-re 113b5b6
    /// game/actors/C_human.h:744-747: `const S_fire_action *fire_action`
    /// @0x1f0 with `fire_step` @0x1f4 and `fire_time` @0x1f8). The
    /// ResetWeaponEffects core of this slice selects Ready and clears the
    /// step and the time; the table contents, the weapon-model frame
    /// effects and every Shooting/Do_Reload writer stay DEFERRED with the
    /// weapon owner. Starts at Custom (working deterministic default
    /// meaning "no known table claimed"; the native constructor leaves the
    /// pointer untouched).
    fire_action: FireActionTable,
    /// Current fire-action step (mafia-re 113b5b6
    /// game/actors/C_human.h:746: 0x1f4 int fire_step). Cleared by the
    /// ResetWeaponEffects core of this slice; the fire writers stay
    /// DEFERRED. Starts at 0.
    fire_step: i32,
    /// Fire-action step time (mafia-re 113b5b6 game/actors/C_human.h:747:
    /// 0x1f8 int fire_time). Cleared by the ResetWeaponEffects core of this
    /// slice; the fire writers stay DEFERRED. Starts at 0.
    fire_time: i32,
    /// Voice priority word (mafia-re 113b5b6 game/actors/C_human.h:991:
    /// 0x6d0 int voice_priority, -1 for none). Written by the NewScream
    /// gate of this slice; the voice/sound-cache owners stay DEFERRED.
    /// Starts at -1 (none).
    voice_priority: i32,
    /// Cutscene-recorded staging of the act_flags ACTF_CUTSCENE_RECORDED bit
    /// (mafia-re 113b5b6 game/actors/C_actor.h:82; the act_flags word stays
    /// with the actor owner, DEFERRED). Gates the SetCutsceneLink core of
    /// this slice. Starts clear.
    cutscene_recorded: bool,
    /// Staged cutscene link (mafia-re 113b5b6 game/actors/C_actor.h:93-100
    /// struct S_cutscene_link). Written by the SetCutsceneLink core of this
    /// slice while recorded; the RecordKey consumer stays DEFERRED. Starts
    /// at none.
    cutscene_link: Option<HumanCutsceneLink>,
    /// Weapon-kind word (mafia-re 113b5b6 game/g_material.h:167-177:
    /// S_item_def kind, WEAPON_KIND_*). Read by the Do_CornerFire and
    /// Do_CornerFireAimed guards of this slice; the GameInit writer (FISTS)
    /// and every ChangeWeaponModel/inventory writer stay DEFERRED. Starts at
    /// FISTS (working deterministic default matching the GameInit write;
    /// the native constructor leaves the word untouched).
    weapon_kind: u32,
    /// Staged fire-animation number of the right-hand weapon (mafia-re 113b5b6
    /// game/actors/g_material.h:194-196: S_item_def fire_anim, GUN_ANIM_*;
    /// read as inventory.GetWeaponInRightHand()->fire_anim). Read by the
    /// corner-fire Thompson selects of this slice; the inventory Select/
    /// Holster/Insert placement writers stay DEFERRED. Starts at 0 (no
    /// Thompson select).
    right_hand_fire_anim: u32,
    /// Note-held fire latch (mafia-re 113b5b6 game/actors/C_human.h:739-741:
    /// 0x1ed note_fire; the field name is ours per the upstream comment).
    /// Working name, no RVA claimed: the word has no standalone FUNCTION
    /// copy and is set/cleared inline at the animation-note call sites
    /// (NOTE_UNKNOWN_1A/1B); Shooting reads it inline. The note and shot
    /// owners stay DEFERRED. Starts clear.
    note_fire: bool,
    /// Reload-under-way latch (mafia-re 113b5b6 game/actors/C_human.h:748
    /// -750: 0x1fc reloading; the name is ours). Working name, no RVA
    /// claimed: the word has no standalone FUNCTION copy and is set/cleared
    /// inline by the AI fire-step and fire-end paths. Those owners stay
    /// DEFERRED. Starts clear.
    reloading: bool,
    /// Forced-reload latch (mafia-re 113b5b6 game/actors/C_human.h:751-753:
    /// 0x1fd reload_forced; the name is ours). Working name, no RVA
    /// claimed: the word has no standalone FUNCTION copy and is set inline
    /// by Do_Reload and cleared inline at the fire end and by a shot. Those
    /// owners stay DEFERRED. Starts clear.
    reload_forced: bool,
    /// Shell-by-shell load latch (mafia-re 113b5b6
    /// game/actors/C_human.h:754-757: 0x1fe loading_shells; the name is
    /// ours). Working name, no RVA claimed: the word has no standalone
    /// FUNCTION copy and is set inline by Do_Reload/Shooting with the AI
    /// re-aim loop reading it. Those owners stay DEFERRED. Starts clear.
    loading_shells: bool,
    /// Displaced-weapon latch (mafia-re 113b5b6 game/actors/C_human.h:800
    /// -803: 0x580 weapon_displaced; the name is ours). Working name, no
    /// RVA claimed: the word has no standalone FUNCTION copy and is set
    /// inline by the reload notes with RepairWeaponPosition reading it. The
    /// weapon-frame owners stay DEFERRED. Starts clear (weapon seated).
    weapon_displaced: bool,
    /// Reload-effects latch (mafia-re 113b5b6 game/actors/C_human.h:905-908:
    /// 0x581 reload_effects; the name is ours). Working name, no RVA
    /// claimed: the word has no standalone FUNCTION copy and is set inline
    /// by Do_Reload/Shooting with the reload-effect notes reading it. The
    /// effect owners stay DEFERRED. Starts clear.
    reload_effects: bool,
    /// Sniper-mode latch (mafia-re 113b5b6 game/actors/C_human.h:784-786:
    /// 0x22d sniper_mode; the name is ours). Working name, no RVA claimed:
    /// the word has no standalone FUNCTION copy and is written inline by
    /// C_player::SetSniperMode with Shooting reading it. Those owners stay
    /// DEFERRED. Starts clear. Distinct from the C_player set-alpha/
    /// indicator stubs, which stage no human word.
    sniper_mode: bool,
    /// Ground-retest latch (mafia-re 113b5b6 game/actors/C_human.h:787-790:
    /// 0x22e test_ground, PS2 0x3ce; the name is ours). Working name, no
    /// RVA claimed: the word has no standalone FUNCTION copy and is
    /// set/cleared inline by the MovementIntern ground probes with Update
    /// and GameInit writing it. Those owners stay DEFERRED. Starts clear.
    test_ground: bool,
    /// Drowned latch (mafia-re 113b5b6 game/actors/C_human.h:791-793: 0x22f
    /// drowned, PS2 0x3cf; the name is ours). Working name, no RVA claimed:
    /// the word has no standalone FUNCTION copy and is set inline by the
    /// MovementIntern water-death path with GameInit clearing it. Those
    /// owners stay DEFERRED. Starts clear.
    drowned: bool,
    /// Bat-backswing latch (mafia-re 113b5b6 game/actors/C_human.h:773-775:
    /// 0x224 backswing; the name is ours). Working name, no RVA claimed:
    /// the word has no standalone FUNCTION copy and is set inline by
    /// Do_Shoot past the 200 ms hold with the strike path reading it. Those
    /// owners stay DEFERRED. Starts clear.
    backswing: bool,
    /// Strike-series index (mafia-re 113b5b6 game/actors/C_human.h:777-779:
    /// 0x228 strike_index, 0 to 3 with -1 past the series; the name is
    /// ours). Working name, no RVA claimed: the word has no standalone
    /// FUNCTION copy and is written inline by the Do_Shoot strike series
    /// with the AI damage-doubling read. Those owners stay DEFERRED. Starts
    /// at 0 (working deterministic default; the native constructor leaves
    /// the word untouched).
    strike_index: i32,
    /// Look tilt (mafia-re 113b5b6 game/actors/C_human.h:801-803: 0x238
    /// tilt, PS2 0x3d8; the name is ours, after the camera's). Working name,
    /// no RVA claimed: the word has no standalone FUNCTION copy and is moved
    /// inline by the player walk/AI paths with the camera tilt read. Those
    /// owners stay DEFERRED. Starts at 0.0.
    tilt: f32,
    /// Car speed-limiter latch (mafia-re 113b5b6
    /// game/actors/C_human.h:1077-1078: 0xa78 speed_limiter; the name is
    /// ours). Working name, no RVA claimed: the word has no standalone
    /// FUNCTION copy and selects the 16/1000 limit inline at the seat path.
    /// The car owner stays DEFERRED. Starts clear (no limit).
    speed_limiter: bool,
    /// Score-bonus latch (mafia-re 113b5b6 game/actors/C_human.h:1080-1081:
    /// 0xa79 score_bonus; the name is a guess per the upstream comment).
    /// Working name, no RVA claimed: the word has no standalone FUNCTION
    /// copy and gates the +500 player-kill score inline at the Hit/HitInCar
    /// death paths. Those owners stay DEFERRED. Starts clear.
    score_bonus: bool,
    /// Strike-animation time left (mafia-re 113b5b6
    /// game/actors/C_human.h:798-800: 0x234 strike_anim_time; the name is
    /// ours). Working name, no RVA claimed: the word has no standalone
    /// FUNCTION copy and is written inline by SetFreeBoxingAnim
    /// (game/actors/C_human.cpp:7269) with Update counting it down while it
    /// stays at or above zero (:2345-2346). Those owners stay DEFERRED.
    /// Starts at -1 (none), matching the GameInit clear (:3238).
    strike_anim_time: i32,
    /// Agony-animation selector (mafia-re 113b5b6 game/actors/C_human.h:863-
    /// 865: 0x458 agony_anim, 0 to 12 by 4, -1 for none; the name is ours).
    /// Working name, no RVA claimed: the word has no standalone FUNCTION
    /// copy and is written inline by HitAgony (game/actors/C_human.cpp:4099-
    /// 4105) with Hit reading it back (:3747). Those owners stay DEFERRED.
    /// Starts at -1 (none), matching the GameInit clear (:3194).
    agony_anim: i32,
    /// Agonies remaining after this one (mafia-re 113b5b6
    /// game/actors/C_human.h:866-868: 0x45c agony_count; the name is ours).
    /// Working name, no RVA claimed: the word has no standalone FUNCTION
    /// copy; HitAgony writes 5 to 12 (game/actors/C_human.cpp:4099) and
    /// Movement plays another while it counts down. Those owners stay
    /// DEFERRED. Starts at 0 (working deterministic default; the native
    /// constructor leaves the word untouched).
    agony_count: i32,
    /// Jump-fall latch (mafia-re 113b5b6 game/actors/C_human.h:835-837: 0x41c
    /// jump_fall; the name is ours). Working name, no RVA claimed: the word
    /// has no standalone FUNCTION copy; MovementIntern writes whether the
    /// fall started in a jump (:5261) and the landing-damage gate reads it
    /// (:5193-5194). Those owners stay DEFERRED. Starts clear.
    jump_fall: bool,
    /// Vehicle-use selector (mafia-re 113b5b6 game/actors/C_human.h:827-829:
    /// 0x410 vehicle_action, HUMAN_VEHICLE_*; the name is ours). Working
    /// name, no RVA claimed: the word has no standalone FUNCTION copy;
    /// Update and the car-function writers set it with Update dispatching on
    /// it (game/actors/C_human.cpp:2443, :3793). Those owners stay DEFERRED.
    /// Starts at 0 (nothing), matching the GameInit clear (:3177).
    vehicle_action: i32,
    /// Shot-death latch (mafia-re 113b5b6 game/actors/C_human.h:861: 0x454
    /// killed_by_shot; the name is ours). Working name, no RVA claimed: the
    /// word has no standalone FUNCTION copy; Hit sets it for a HIT_SHOT
    /// death (game/actors/C_human.cpp:3987-3988) and Movement reads it for
    /// the death-camera path (:4840). Those owners stay DEFERRED. Starts
    /// clear, matching the GameInit/Activate clears (:3223, :9113).
    killed_by_shot: bool,
    /// Rail-wagon selector (mafia-re 113b5b6 game/actors/C_human.h:909-913:
    /// 0x584 wagon, from 1, 0 for the vehicle itself; the name is ours).
    /// Working name, no RVA claimed: the word has no standalone FUNCTION
    /// copy; Intern_UseRailway reads it to pick the wagon frame
    /// (game/actors/C_human.cpp:2166, :2172) while the Use_Actor rail writer
    /// stays DEFERRED. The savegame persists it (:1471, :1565). Starts at 0
    /// (the vehicle itself).
    wagon: i32,
}
impl HumanState {
    pub(crate) fn construct(seed: HumanSeed) -> Self {
        Self {
            previous_animation_code: seed.previous_animation_code,
            requested_animation_code: seed.requested_animation_code,
            human_type_mask: seed.human_type_mask,
            voice_index: 12,
            properties: HumanProperties::constructor(),
            current_properties: seed.current_properties,
            target_e: seed.target_e,
            target_n: seed.target_n,
            base_frame: seed.base_frame,
            animation_machine: HumanAnimationMachine::construct(seed.animation_machine),
            inventory: HumanInventory::construct(HumanInventorySeed {
                allocator_tag: seed.allocator_tag,
            }),
            custom_animations: EmptyHumanCollection::construct(seed.allocator_tag),
            first_auxiliary: EmptyHumanCollection::construct(seed.allocator_tag),
            second_auxiliary: EmptyHumanCollection::construct(seed.allocator_tag),
            last_auxiliary: EmptyHumanCollection::construct(seed.allocator_tag),
            auxiliary: seed.auxiliary.map(HumanAuxiliaryRecord::construct),
            game_init_fields: HumanGameInitFields::default(),
            game_init_status: HumanGameInitStatus::NotStarted,
            dynamic_collisions: HumanDynamicCollisions::default(),
            runtime: HumanGameInitRuntime::default(),
            car: None,
            using_car: None,
            action_state: HUMAN_ACTION_STAND,
            seat: HUMAN_SEAT_NONE,
            alive: false,
            anim_id: 0,
            next_anim_id: 0,
            person_anim_request: None,
            ghost_colls: Vec::new(),
            next_coll_owners: Vec::new(),
            track_steps_max: 0,
            track_steps: 0,
            track_texture: 0,
            velocity: [0.0; 3],
            dir: [0.0; 3],
            turn_speed: 0.0,
            crouching: false,
            carried_box: HumanCarriedFrame::Absent,
            carried_dead_body: HumanCarriedFrame::Absent,
            aimed: false,
            guarding: false,
            changing_weapon: false,
            change_weapon_model_calls: 0,
            del_extended_anim_calls: 0,
            del_extended_anim_blend: None,
            look_frame: None,
            wingman: -1,
            wingman_name: 0,
            fire_target: None,
            no_anim_hit: false,
            idle_anims: false,
            shut_up: false,
            fire_held: false,
            colls_active: false,
            anim_steps: [HumanAnimStep::idle(); 5],
            anim_step: 0,
            fire_action: FireActionTable::Custom,
            fire_step: 0,
            fire_time: 0,
            voice_priority: -1,
            cutscene_recorded: false,
            cutscene_link: None,
            weapon_kind: WEAPON_KIND_FISTS,
            right_hand_fire_anim: 0,
            note_fire: false,
            reloading: false,
            reload_forced: false,
            loading_shells: false,
            weapon_displaced: false,
            reload_effects: false,
            sniper_mode: false,
            test_ground: false,
            drowned: false,
            backswing: false,
            strike_index: 0,
            tilt: 0.0,
            speed_limiter: false,
            score_bonus: false,
            strike_anim_time: -1,
            agony_anim: -1,
            agony_count: 0,
            jump_fall: false,
            vehicle_action: 0,
            killed_by_shot: false,
            wagon: 0,
        }
    }
    pub fn human_type_mask(&self) -> u32 {
        self.human_type_mask
    }
    pub fn voice_index(&self) -> u32 {
        self.voice_index
    }
    /// Serialized maximum-property bank. The GameInit prefix copies it over
    /// the current bank (apply_game_init_prefix, C_human.cpp:3180).
    pub fn properties(&self) -> &HumanProperties {
        &self.properties
    }
    pub fn current_properties(&self) -> &HumanProperties {
        &self.current_properties
    }
    pub fn target_e(&self) -> Option<FrameReferenceId> {
        self.target_e
    }
    pub fn target_n(&self) -> Option<FrameReferenceId> {
        self.target_n
    }
    pub fn base_frame(&self) -> Option<FrameReferenceId> {
        self.base_frame
    }
    pub fn animation_machine(&self) -> &HumanAnimationMachine {
        &self.animation_machine
    }
    pub fn game_init_fields(&self) -> &HumanGameInitFields {
        &self.game_init_fields
    }
    pub fn game_init_fields_mut(&mut self) -> &mut HumanGameInitFields {
        &mut self.game_init_fields
    }
    pub fn game_init_status(&self) -> HumanGameInitStatus {
        self.game_init_status
    }
    pub fn dynamic_collisions(&self) -> &HumanDynamicCollisions {
        &self.dynamic_collisions
    }
    pub fn dynamic_collisions_mut(&mut self) -> &mut HumanDynamicCollisions {
        &mut self.dynamic_collisions
    }
    pub fn inventory(&self) -> &HumanInventory {
        &self.inventory
    }
    pub fn inventory_mut(&mut self) -> &mut HumanInventory {
        &mut self.inventory
    }
    /// GAME `0x57a560` (RVA `0x17a560`) `C_human::PoseNullRotate` (mafia-re
    /// `c894500` `game/actors/C_human.cpp:4735-4742`, verified against
    /// `Game.exe 0x57a560`): resets the three pose direction vectors to
    /// `[0.0, 0.0, 1.0]`, clears `look_frame`, sets `pose_moving = true`, and
    /// updates `pose_flags = (pose_flags & !0x2) | 0x5`.
    pub fn pose_null_rotate(&mut self) {
        self.runtime.pose_back1_dir = [0.0, 0.0, 1.0];
        self.runtime.pose_back2_dir = [0.0, 0.0, 1.0];
        self.runtime.pose_neck_dir = [0.0, 0.0, 1.0];
        self.look_frame = None;
        self.game_init_fields.pose_moving = Some(true);
        self.runtime.pose_flags = (self.runtime.pose_flags & !HUMAN_POSEF_AIMED)
            | (HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW);
    }
    /// Whether this human holds any live `GameInit` runtime handle or latch
    /// that `GameDone` must release before the actor is destroyed.
    pub fn holds_game_init_state(&self) -> bool {
        let r = &self.runtime;
        r.game_init_entered
            || r.scene_detached
            || r.base_frame_key.is_some()
            || r.coll_objects.iter().any(Option::is_some)
            || r.coll_frames.iter().any(Option::is_some)
            || r.colls_active
            || r.poses.iter().any(Option::is_some)
            || r.step_sound.is_some()
            || r.weapon_sound.is_some()
            || r.reload_sound.is_some()
            || r.pump_sound.is_some()
            || r.voice.is_some()
            || r.notify_frame.is_some()
            || r.shadow_frame.is_some()
            || r.weapon_model.is_some()
            || r.weapon_model2.is_some()
            || r.right_hand.is_some()
            || r.left_hand.is_some()
            || r.left_hand_target.is_some()
            || r.right_hand_target.is_some()
            || r.cartridge_frame.is_some()
            || r.shot_frame.is_some()
            || r.strike_frames.iter().any(Option::is_some)
            || r.shot_skeleton.joints.iter().any(Option::is_some)
    }
    /// Set bit(s) in `C_human::human_flags` (e.g. `HUMANF_EVENT_HIT_FROM_PLAYER`).
    pub fn set_human_flag(&mut self, flag: u32) {
        let current = self.game_init_fields.human_flags.unwrap_or(0);
        self.game_init_fields.human_flags = Some(current | flag);
    }
    pub fn previous_animation_code(&self) -> u32 {
        self.previous_animation_code
    }
    pub fn requested_animation_code(&self) -> u32 {
        self.requested_animation_code
    }
    pub fn auxiliary_records(&self) -> &[HumanAuxiliaryRecord; 2] {
        &self.auxiliary
    }
    /// Script-visible car for HUMAN_GETOWNER reads.
    pub fn car(&self) -> Option<ActorReferenceId> {
        self.car
    }
    /// Test/host setter for the enter-car latch (AI population deferred).
    pub fn set_car(&mut self, car: Option<ActorReferenceId>) {
        self.car = car;
    }
    /// Script-visible using-car latch for the car-function door notes.
    pub fn using_car(&self) -> Option<ActorReferenceId> {
        self.using_car
    }
    /// Test/host setter for the using-car latch (car-function writers deferred).
    pub fn set_using_car(&mut self, car: Option<ActorReferenceId>) {
        self.using_car = car;
    }
    /// Test/host setter for the liveness word (GameInit/death writers deferred).
    pub fn set_alive(&mut self, alive: bool) {
        self.alive = alive;
    }
    /// Live HUMAN_ACTION_* word; STAND and CAR are produced by this owner so far.
    pub fn action_state(&self) -> i32 {
        self.action_state
    }
    /// Liveness word (C_actor 0x5d); the Do_StopAnim core reads it.
    pub fn alive(&self) -> bool {
        self.alive
    }
    /// Current animation id; the Do_StopAnim core clears it on the alive path.
    pub fn anim_id(&self) -> i32 {
        self.anim_id
    }
    /// Next animation id; the Do_StopAnim core selects the breath on the alive path.
    pub fn next_anim_id(&self) -> i32 {
        self.next_anim_id
    }
    /// Pending PersonAnim handoff for the future animation owner, if any.
    pub fn person_anim_request(&self) -> Option<HumanPersonAnimRequest> {
        self.person_anim_request
    }
    /// Take the pending PersonAnim handoff (future PersonAnim owner consumes it).
    #[allow(dead_code)] // Handoff for the future PersonAnim owner; no consumer wired yet.
    pub(crate) fn take_person_anim_request(&mut self) -> Option<HumanPersonAnimRequest> {
        self.person_anim_request.take()
    }
    /// Seat index in the car, HUMAN_SEAT_NONE for none.
    pub fn seat(&self) -> i32 {
        self.seat
    }
    /// Walk velocity per second staged by the Do_Breath/Go_* cores.
    pub fn velocity(&self) -> [f32; 3] {
        self.velocity
    }
    /// Facing direction staged for the Go_* cores (frame owner DEFERRED).
    pub fn dir(&self) -> [f32; 3] {
        self.dir
    }
    /// Test/host setter for the facing direction (frame owner DEFERRED).
    pub fn set_dir(&mut self, dir: [f32; 3]) {
        self.dir = dir;
    }
    /// Turn speed in radians per second.
    pub fn turn_speed(&self) -> f32 {
        self.turn_speed
    }
    /// Crouch latch forcing the Go_* walk variants.
    pub fn crouching(&self) -> bool {
        self.crouching
    }
    /// Test/host setter for the crouch latch (Do_Crouched writer DEFERRED).
    pub fn set_crouching(&mut self, crouching: bool) {
        self.crouching = crouching;
    }
    /// Presence view of the single authoritative carried-box slot.
    pub fn carrying_box(&self) -> bool {
        self.carried_box.is_present()
    }
    /// Legacy host staging; true explicitly leaves frame identity unresolved.
    pub fn set_carrying_box(&mut self, carrying: bool) {
        self.carried_box = if carrying {
            HumanCarriedFrame::UnresolvedPresence
        } else {
            HumanCarriedFrame::Absent
        };
    }
    pub fn carried_box(&self) -> HumanCarriedFrame {
        self.carried_box
    }
    pub fn set_carried_box_frame(&mut self, frame: Option<FrameReferenceId>) {
        self.carried_box = frame.map_or(HumanCarriedFrame::Absent, HumanCarriedFrame::Frame);
    }
    /// Presence view of the single authoritative carried-body slot.
    pub fn carrying_dead_body(&self) -> bool {
        self.carried_dead_body.is_present()
    }
    /// Legacy host staging; true explicitly leaves frame identity unresolved.
    pub fn set_carrying_dead_body(&mut self, carrying: bool) {
        self.carried_dead_body = if carrying {
            HumanCarriedFrame::UnresolvedPresence
        } else {
            HumanCarriedFrame::Absent
        };
    }
    pub fn carried_dead_body(&self) -> HumanCarriedFrame {
        self.carried_dead_body
    }
    pub fn set_carried_dead_body_frame(&mut self, frame: Option<FrameReferenceId>) {
        self.carried_dead_body = frame.map_or(HumanCarriedFrame::Absent, HumanCarriedFrame::Frame);
    }
    /// Aim latch written by the Do_Aimed core.
    pub fn aimed(&self) -> bool {
        self.aimed
    }
    /// Melee-guard latch cleared by Do_Aimed(false).
    pub fn guarding(&self) -> bool {
        self.guarding
    }
    /// Test/host setter for the melee-guard latch (Update/SetFreeBoxingAnim
    /// writers DEFERRED).
    pub fn set_guarding(&mut self, guarding: bool) {
        self.guarding = guarding;
    }
    /// Weapon-change-in-progress latch read by the Do_Aimed core.
    pub fn changing_weapon(&self) -> bool {
        self.changing_weapon
    }
    /// Test/host setter for the weapon-change latch (Do_ChangeWeapon/NOTE
    /// writers DEFERRED).
    pub fn set_changing_weapon(&mut self, changing: bool) {
        self.changing_weapon = changing;
    }
    /// Staged ChangeWeaponModel call count (weapon owner DEFERRED).
    pub fn change_weapon_model_calls(&self) -> u32 {
        self.change_weapon_model_calls
    }
    /// Staged DelExtendedAnim call count (animation owner DEFERRED).
    pub fn del_extended_anim_calls(&self) -> u32 {
        self.del_extended_anim_calls
    }
    /// Blend of the last staged DelExtendedAnim marker, if any.
    pub fn del_extended_anim_blend(&self) -> Option<f32> {
        self.del_extended_anim_blend
    }
    /// GAME 0x47b7a0 (RVA 0x7b7a0) C_human::SetLookFrame (mafia-re 113b5b6
    /// game/actors/C_human.h:1114-1118; field game/actors/C_human.h:822):
    /// store the look frame, None for NULL.
    pub fn set_look_frame(&mut self, frame: Option<FrameReferenceId>) {
        self.look_frame = frame;
    }
    /// Look frame staged by SetLookFrame, None for NULL.
    pub fn look_frame(&self) -> Option<FrameReferenceId> {
        self.look_frame
    }
    /// GAME 0x47b7c0 (RVA 0x7b7c0) C_human::SetWingman (mafia-re 113b5b6
    /// game/actors/C_human.h:1124-1129; fields game/actors/C_human.h:993
    /// -995): store the HUD wingman indicator index and name.
    pub fn set_wingman(&mut self, index: i32, name: u32) {
        self.wingman = index;
        self.wingman_name = name;
    }
    /// Wingman indicator index (-1 for none) staged by SetWingman.
    pub fn wingman(&self) -> i32 {
        self.wingman
    }
    /// Wingman indicator name (0 to 7) staged by SetWingman.
    pub fn wingman_name(&self) -> u32 {
        self.wingman_name
    }
    /// GAME 0x47b7e0 (RVA 0x7b7e0) C_human::SetFireTarget (mafia-re 113b5b6
    /// game/actors/C_human.h:1130-1134; field game/actors/C_human.h:996):
    /// store the script fire target, None for NULL.
    pub fn set_fire_target(&mut self, frame: Option<FrameReferenceId>) {
        self.fire_target = frame;
    }
    /// Script fire target staged by SetFireTarget, None for NULL.
    pub fn fire_target(&self) -> Option<FrameReferenceId> {
        self.fire_target
    }
    /// GAME 0x47b7f0 (RVA 0x7b7f0) C_human::SetNoAnimHit (mafia-re 113b5b6
    /// game/actors/C_human.h:1135-1139; field game/actors/C_human.h:1022):
    /// store the no-anim-hit latch.
    pub fn set_no_anim_hit(&mut self, on: bool) {
        self.no_anim_hit = on;
    }
    /// No-anim-hit latch staged by SetNoAnimHit.
    pub fn no_anim_hit(&self) -> bool {
        self.no_anim_hit
    }
    /// GAME 0x47b800 (RVA 0x7b800) C_human::SetIdleAnims (mafia-re 113b5b6
    /// game/actors/C_human.h:1140-1144; field game/actors/C_human.h:926):
    /// store the idle-animation latch.
    pub fn set_idle_anims(&mut self, value: bool) {
        self.idle_anims = value;
    }
    /// Idle-animation latch staged by SetIdleAnims.
    pub fn idle_anims(&self) -> bool {
        self.idle_anims
    }
    /// GAME 0x47b850 (RVA 0x7b850) C_human::SetShutUp (mafia-re 113b5b6
    /// game/actors/C_human.h:1152-1156; field game/actors/C_human.h:963):
    /// store the shut-up latch.
    pub fn set_shut_up(&mut self, on: bool) {
        self.shut_up = on;
    }
    /// Shut-up latch staged by SetShutUp.
    pub fn shut_up(&self) -> bool {
        self.shut_up
    }
    /// Test/host setter for the held-shot latch (Do_Shoot press/release
    /// writers DEFERRED; the ResetActions core of this slice clears it).
    pub fn set_fire_held(&mut self, held: bool) {
        self.fire_held = held;
    }
    /// Held-shot latch cleared by the ResetActions core.
    pub fn fire_held(&self) -> bool {
        self.fire_held
    }
    /// Test/host setter for the weapon-kind staging (GameInit/inventory
    /// writers DEFERRED; the corner-fire guards of this slice read it).
    pub fn set_weapon_kind(&mut self, kind: u32) {
        self.weapon_kind = kind;
    }
    /// Weapon-kind staging read by the corner-fire guards.
    pub fn weapon_kind(&self) -> u32 {
        self.weapon_kind
    }
    /// Test/host setter for the right-hand fire-animation staging
    /// (inventory placement writers DEFERRED).
    pub fn set_right_hand_fire_anim(&mut self, fire_anim: u32) {
        self.right_hand_fire_anim = fire_anim;
    }
    /// Right-hand fire-animation staging read by the corner-fire Thompson
    /// selects.
    pub fn right_hand_fire_anim(&self) -> u32 {
        self.right_hand_fire_anim
    }
    /// Working-name reader for the 0x1ed note-fire latch staged by
    /// set_note_fire (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn note_fire(&self) -> bool {
        self.note_fire
    }
    /// Working-name writer for the 0x1ed note-fire latch (NOTE_UNKNOWN_1A
    /// sets it with the held shot, NOTE_UNKNOWN_1B clears both; Shooting
    /// reads it; those owners stay DEFERRED).
    pub fn set_note_fire(&mut self, held: bool) {
        self.note_fire = held;
    }
    /// Working-name reader for the 0x1fc reload-under-way latch staged by
    /// set_reloading (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn reloading(&self) -> bool {
        self.reloading
    }
    /// Working-name writer for the 0x1fc reload-under-way latch (AI sets it
    /// at the fire's FIRE_ACTION_RELOAD step and clears it at the fire end;
    /// those owners stay DEFERRED).
    pub fn set_reloading(&mut self, reloading: bool) {
        self.reloading = reloading;
    }
    /// Working-name reader for the 0x1fd forced-reload latch staged by
    /// set_reload_forced (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn reload_forced(&self) -> bool {
        self.reload_forced
    }
    /// Working-name writer for the 0x1fd forced-reload latch (Do_Reload asks
    /// for it; cleared at the fire end and by a shot; those owners stay
    /// DEFERRED).
    pub fn set_reload_forced(&mut self, forced: bool) {
        self.reload_forced = forced;
    }
    /// Working-name reader for the 0x1fe shell-by-shell latch staged by
    /// set_loading_shells (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn loading_shells(&self) -> bool {
        self.loading_shells
    }
    /// Working-name writer for the 0x1fe shell-by-shell latch (Do_Reload and
    /// Shooting set it; a shot or a started strike ends it; the AI re-aim
    /// loop reads it; those owners stay DEFERRED).
    pub fn set_loading_shells(&mut self, loading: bool) {
        self.loading_shells = loading;
    }
    /// Working-name reader for the 0x580 displaced-weapon latch staged by
    /// set_weapon_displaced (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn weapon_displaced(&self) -> bool {
        self.weapon_displaced
    }
    /// Working-name writer for the 0x580 displaced-weapon latch (reload
    /// notes take the weapon out; RepairWeaponPosition puts it back; those
    /// owners stay DEFERRED).
    pub fn set_weapon_displaced(&mut self, displaced: bool) {
        self.weapon_displaced = displaced;
    }
    /// Working-name reader for the 0x581 reload-effects latch staged by
    /// set_reload_effects (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn reload_effects(&self) -> bool {
        self.reload_effects
    }
    /// Working-name writer for the 0x581 reload-effects latch (Do_Reload
    /// sets it; the fire end and ResetWeaponEffects clear it; the weapon
    /// notes read it; those owners stay DEFERRED).
    pub fn set_reload_effects(&mut self, effects: bool) {
        self.reload_effects = effects;
    }
    /// Working-name reader for the 0x22d sniper-mode latch staged by
    /// set_sniper_mode (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn sniper_mode(&self) -> bool {
        self.sniper_mode
    }
    /// Working-name writer for the 0x22d sniper-mode latch
    /// (C_player::SetSniperMode writes it; Shooting reads it; those owners
    /// stay DEFERRED). Distinct from the C_player set-alpha/indicator
    /// stubs, which stage no human word.
    pub fn set_sniper_mode(&mut self, on: bool) {
        self.sniper_mode = on;
    }
    /// Working-name reader for the 0x22e ground-retest latch staged by
    /// set_test_ground (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn test_ground(&self) -> bool {
        self.test_ground
    }
    /// Working-name writer for the 0x22e ground-retest latch (MovementIntern
    /// probes write it; Update/GameInit write it; those owners stay
    /// DEFERRED).
    pub fn set_test_ground(&mut self, test: bool) {
        self.test_ground = test;
    }
    /// Working-name reader for the 0x22f drowned latch staged by
    /// set_drowned (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn drowned(&self) -> bool {
        self.drowned
    }
    /// Working-name writer for the 0x22f drowned latch (MovementIntern sets
    /// it on the MAT_WATER_DEATH path; GameInit clears it; those owners
    /// stay DEFERRED).
    pub fn set_drowned(&mut self, drowned: bool) {
        self.drowned = drowned;
    }
    /// Working-name reader for the 0x224 bat-backswing latch staged by
    /// set_backswing (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn backswing(&self) -> bool {
        self.backswing
    }
    /// Working-name writer for the 0x224 bat-backswing latch (Do_Shoot sets
    /// it past the 200 ms hold; the strike path reads it; those owners stay
    /// DEFERRED).
    pub fn set_backswing(&mut self, backswing: bool) {
        self.backswing = backswing;
    }
    /// Working-name reader for the 0x228 strike-series index staged by
    /// set_strike_index (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn strike_index(&self) -> i32 {
        self.strike_index
    }
    /// Working-name writer for the 0x228 strike-series index (0 to 3, -1
    /// past the series; the AI damage-doubling read stays DEFERRED).
    pub fn set_strike_index(&mut self, index: i32) {
        self.strike_index = index;
    }
    /// Working-name reader for the 0x238 look-tilt word staged by set_tilt
    /// (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn tilt(&self) -> f32 {
        self.tilt
    }
    /// Working-name writer for the 0x238 look-tilt word (player walk/AI
    /// writers and the camera tilt read stay DEFERRED).
    pub fn set_tilt(&mut self, tilt: f32) {
        self.tilt = tilt;
    }
    /// Working-name reader for the 0xa78 speed-limiter latch staged by
    /// set_speed_limiter (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn speed_limiter(&self) -> bool {
        self.speed_limiter
    }
    /// Working-name writer for the 0xa78 speed-limiter latch (the seat path
    /// selects the 16/1000 car limit through it; the car owner stays
    /// DEFERRED).
    pub fn set_speed_limiter(&mut self, limit: bool) {
        self.speed_limiter = limit;
    }
    /// Working-name reader for the 0xa79 score-bonus latch staged by
    /// set_score_bonus (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn score_bonus(&self) -> bool {
        self.score_bonus
    }
    /// Working-name writer for the 0xa79 score-bonus latch (the Hit/HitInCar
    /// +500 player-kill score gate reads it; those owners stay DEFERRED).
    pub fn set_score_bonus(&mut self, bonus: bool) {
        self.score_bonus = bonus;
    }
    /// Working-name reader for the 0x234 strike-animation time staged by
    /// set_strike_anim_time (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn strike_anim_time(&self) -> i32 {
        self.strike_anim_time
    }
    /// Working-name writer for the 0x234 strike-animation time (the
    /// SetFreeBoxingAnim end-time write and the Update countdown read it;
    /// those owners stay DEFERRED).
    pub fn set_strike_anim_time(&mut self, time: i32) {
        self.strike_anim_time = time;
    }
    /// Working-name reader for the 0x458 agony-animation selector staged by
    /// set_agony_anim (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn agony_anim(&self) -> i32 {
        self.agony_anim
    }
    /// Working-name writer for the 0x458 agony-animation selector (the
    /// HitAgony write and the Hit read-back stay DEFERRED).
    pub fn set_agony_anim(&mut self, anim: i32) {
        self.agony_anim = anim;
    }
    /// Working-name reader for the 0x45c agony counter staged by
    /// set_agony_count (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn agony_count(&self) -> i32 {
        self.agony_count
    }
    /// Working-name writer for the 0x45c agony counter (the HitAgony write
    /// and the Movement countdown read stay DEFERRED).
    pub fn set_agony_count(&mut self, count: i32) {
        self.agony_count = count;
    }
    /// Working-name reader for the 0x41c jump-fall latch staged by
    /// set_jump_fall (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn jump_fall(&self) -> bool {
        self.jump_fall
    }
    /// Working-name writer for the 0x41c jump-fall latch (the MovementIntern
    /// write and the landing-damage read stay DEFERRED).
    pub fn set_jump_fall(&mut self, jump_fall: bool) {
        self.jump_fall = jump_fall;
    }
    /// Working-name reader for the 0x410 vehicle-use selector staged by
    /// set_vehicle_action (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn vehicle_action(&self) -> i32 {
        self.vehicle_action
    }
    /// Working-name writer for the 0x410 vehicle-use selector (the Update
    /// and car-function writers plus the Update dispatch read stay
    /// DEFERRED).
    pub fn set_vehicle_action(&mut self, action: i32) {
        self.vehicle_action = action;
    }
    /// Working-name reader for the 0x454 shot-death latch staged by
    /// set_killed_by_shot (no standalone FUNCTION copy, so no RVA is
    /// claimed).
    pub fn killed_by_shot(&self) -> bool {
        self.killed_by_shot
    }
    /// Working-name writer for the 0x454 shot-death latch (the Hit write and
    /// the Movement death-camera read stay DEFERRED).
    pub fn set_killed_by_shot(&mut self, killed: bool) {
        self.killed_by_shot = killed;
    }
    /// Working-name reader for the 0x584 rail-wagon selector staged by
    /// set_wagon (no standalone FUNCTION copy, so no RVA is claimed).
    pub fn wagon(&self) -> i32 {
        self.wagon
    }
    /// Working-name writer for the 0x584 rail-wagon selector (the Use_Actor
    /// rail writer stays DEFERRED; the savegame persistence is staged by the
    /// caller-supplied word).
    pub fn set_wagon(&mut self, wagon: i32) {
        self.wagon = wagon;
    }
    pub fn collection_is_empty(&self, slot: HumanResourceSlot) -> bool {
        match slot {
            HumanResourceSlot::LastAuxiliary => self.last_auxiliary.is_empty(),
            HumanResourceSlot::SecondAuxiliary => self.second_auxiliary.is_empty(),
            HumanResourceSlot::FirstAuxiliary => self.first_auxiliary.is_empty(),
            HumanResourceSlot::Inventory => self.inventory.items.is_empty(),
            HumanResourceSlot::CustomAnimations => self.custom_animations.is_empty(),
            HumanResourceSlot::Player => false,
        }
    }
    pub(crate) fn load_source_data(
        &mut self,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<(), HumanDataError> {
        let mut version = [0];
        if !reader.read_bounded(&mut version) {
            return Err(HumanDataError::MissingVersion);
        }
        match version[0] {
            1..=4 => Err(HumanDataError::UnsupportedConversion(version[0])),
            5 | 6 => {
                reader.read_word_bounded(&mut self.human_type_mask);
                if version[0] == 6 {
                    reader.read_word_bounded(&mut self.voice_index);
                }
                reader.read_bounded(&mut self.properties.bytes);
                Ok(())
            }
            _ => Ok(()),
        }
    }
    /// GAME 0x56f400 (RVA 0x16f400) C_human::DuplicateFrom (mafia-re
    /// game/actors/C_human.cpp:1303): copy the maximum-property bank and the
    /// human type word. The C_actor::DuplicateFrom prefix is the linker's
    /// folded empty no-op (mafia-re game/actors/C_actor.cpp:925), so there is
    /// no base state to forward. The original casts its C_actor source to
    /// C_human without a type check; the typed source reference carries that
    /// caller precondition. Current properties, voice, frame targets,
    /// inventory and auxiliary records are preserved.
    #[allow(dead_code)] // Credited RVA port; production caller not wired yet.
    pub(crate) fn duplicate_from(&mut self, source: &HumanState) {
        self.properties = source.properties.clone();
        self.human_type_mask = source.human_type_mask;
    }
    /// GAME 0x574bd0 (RVA 0x174bd0) C_human::GameInit PREFIX SLICE (mafia-re
    /// 113b5b6 game/actors/C_human.cpp, non-contiguous statements :3174-3176
    /// plus :3180; interleaved :3177-3179 deferred): clear the car and
    /// using_car latches to NULL, set action_state to HUMAN_ACTION_STAND
    /// (C_human.h:137), and copy the maximum-property bank over the current
    /// bank (memcpy(properties, max_properties, sizeof(properties))). SCOPE:
    /// disconnected historical slice only. game_init_through_pose_setup owns
    /// the longer contiguous entry-to-CreateDynColls prefix and does not call
    /// this helper. Production callers must not use this slice as successful
    /// Human/Player GameInit or replay it after an interrupted live attempt.
    #[allow(dead_code)] // RVA-mapped GameInit core; production caller not wired yet.
    pub(crate) fn apply_game_init_prefix(&mut self) {
        self.car = None;
        self.using_car = None;
        self.action_state = HUMAN_ACTION_STAND;
        self.current_properties = self.properties.clone();
    }
    /// GAME 0x57e020 (RVA 0x17e020) C_human::Intern_UseCar SEAT-PLACEMENT
    /// CORE SLICE (mafia-re 113b5b6 game/actors/C_human.cpp:5568-5655):
    /// the :5570 guard's seat-range arm (`c->GetNumSeats() <= s`) plus the
    /// owned state writes :5589 (`car = c`), :5601 (`seat = s`) and
    /// :5610 (`action_state = HUMAN_ACTION_CAR`). `num_seats` is the car's
    /// `GetNumSeats()` value (native `int` on both sides, so i32 here).
    /// Returns true on admission; on refusal the state is untouched and
    /// false is returned (the original is void with an early return; the
    /// bool is the admission signal, not new state). Negative seats refuse:
    /// the original indexes `v_seats[s]` with the raw int, so admitting a
    /// sub-zero seat would read out of bounds; the bound is a defensive
    /// refusal, not original behavior. SCOPE: seat-placement core only.
    /// DEFERRED with explicit markers, no new owner here: the :5570
    /// `box || dead_body` guard arms (no box/dead-body owners exist; callers
    /// must establish them as a precondition), `SetOwner` (car owner),
    /// `track_test = 0` and `unknown_b0 = 0` (unowned human words),
    /// `last_car = c` (no owner yet; NOT written here),
    /// `PlayerInTaxi`/`VyfunOdTeMasiny` (traffic owner), `DelExtendedAnim`/
    /// `PersonAnim`/`Tick` and the `next_anim_id` select (animation owner;
    /// the GAME 0x57dfc0 select itself is a frozen-ledger port, not owned
    /// here; `CarInitAnimationCatalog` stages the catalog side), `Do_Aimed`/`PoseNullRotate`/
    /// `PoseInterpolate` (pose/aim owners), `DeactivateColls` (collision
    /// owner), `SetEngineOn`/`SetSpeedLimit`/`auto_gearing` (car owner),
    /// `DelFrameForShadow`/`shadow` (frame owner), `pos`/`dir` plus
    /// `SetPos`/`SetDir`/`LinkTo` (frame owner), camera/indicators/
    /// player-alpha/lights/dynamic-colls (no owners), `SetInCar` (inventory
    /// owner), `ChangeWeaponModel`/weapon models (weapon owner),
    /// `shvestky.DriveCar` (police owner) and `HideLegs`. `using_car` is
    /// deliberately untouched: the body writes no such word on this path.
    #[allow(dead_code)] // RVA-mapped Intern_UseCar core; production caller not wired yet.
    pub(crate) fn apply_intern_use_car(
        &mut self,
        car: ActorReferenceId,
        seat: i32,
        num_seats: i32,
    ) -> bool {
        if seat < 0 || num_seats <= seat {
            return false;
        }
        self.car = Some(car);
        self.seat = seat;
        self.action_state = HUMAN_ACTION_CAR;
        true
    }
    /// GAME 0x57e500 (RVA 0x17e500) C_human::Intern_FromCar PLACEMENT CORE
    /// SLICE (mafia-re 113b5b6 game/actors/C_human.cpp:5656-5717): the :5658
    /// guard (`!frm || !car || car->type != ACTOR_CAR || seat == -1`) plus
    /// the owned state writes :5668 (`action_state = HUMAN_ACTION_STAND`),
    /// :5674 (`car = NULL`) and :5675 (`using_car = NULL`).
    /// `destination_present` is the `frm` null check and `car_is_car_actor`
    /// the `car->type == ACTOR_CAR` check; both live with owners outside
    /// this slice, so the caller supplies them. Returns true on admission;
    /// on refusal the state is untouched and false is returned (the original
    /// is void with an early return). The seat latch is deliberately NOT
    /// cleared: the :5656-5717 body carries no seat write, so the index is
    /// retained while the car latches drop. SCOPE: placement core only.
    /// DEFERRED with explicit markers, no new owner here: `PlayerInTaxi`
    /// (traffic owner), `Do_Aimed`/free-look (aim/camera owners),
    /// `SetEngineOn`/`DriveCar` (car/police owners), `pos`/`dir`/frame
    /// `SetPos`/`SetDir`/`LinkTo`/`SetFrameSectorPos` (frame owner),
    /// indicators/camera (no owners), `SetOwner(NULL, ...)` (car owner),
    /// `ActivateColls`/shadow (collision/frame owners), `SetInCar`/`dropped`
    /// /`DropOutItems` (inventory owner), `ChangeWeaponModel`/weapon models
    /// (weapon owner), `StopAnims`/`Reset`/`PersonAnim` (animation owner)
    /// and `HideLegs`.
    #[allow(dead_code)] // RVA-mapped Intern_FromCar core; production caller not wired yet.
    pub(crate) fn apply_intern_from_car(
        &mut self,
        destination_present: bool,
        car_is_car_actor: bool,
    ) -> bool {
        if !destination_present
            || self.car.is_none()
            || !car_is_car_actor
            || self.seat == HUMAN_SEAT_NONE
        {
            return false;
        }
        self.action_state = HUMAN_ACTION_STAND;
        self.car = None;
        self.using_car = None;
        true
    }
    /// GAME 0x57d2e0 (RVA 0x17d2e0) C_human::Do_StopAnim STOP CORE (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:5362, ~12 lines): set action_state to
    /// HUMAN_ACTION_STAND (C_human.h:137); when alive, clear anim_id to 0,
    /// select next_anim_id ANIM_BREATH01A and invoke
    /// PersonAnim(0.0, true, false). The PersonAnim invocation is recorded as
    /// a HumanPersonAnimRequest handoff for the future animation owner; the
    /// frame/animation-machine effects inside the PersonAnim body (stance and
    /// anim-set remap, breath guards, SetAnim) stay DEFERRED with no invented
    /// behavior. The dead path writes only action_state, leaving the anim
    /// words and any pending request untouched, exactly as the original's
    /// `if (alive)` placement. SCOPE: stop core only. DEFERRED with explicit
    /// markers, no new owner here: the TestMoveColl move_coll word (0x414),
    /// crouching/weapon/aimed reads inside PersonAnim, and every Movement,
    /// Update and car-function writer of these words.
    #[allow(dead_code)] // RVA-mapped Do_StopAnim core; production caller not wired yet.
    pub(crate) fn apply_do_stop_anim(&mut self) {
        self.action_state = HUMAN_ACTION_STAND;
        if self.alive {
            self.anim_id = 0;
            self.next_anim_id = ANIM_BREATH01A;
            self.person_anim_request = Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            });
        }
    }
    /// Shared car-seat guard of the Go_* cores (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5390,5402,5412,5427: `if (car && car->type ==
    /// ACTOR_CAR && seat != -1) return;`). `car_is_car_actor` carries the
    /// car-type owner's verdict (DEFERRED); the seat latch is owned here while
    /// the car/seat owner lifecycle stays DEFERRED.
    fn seated_in_car(&self, car_is_car_actor: bool) -> bool {
        self.car.is_some() && car_is_car_actor && self.seat != HUMAN_SEAT_NONE
    }
    /// GAME 0x57d310 (RVA 0x17d310) C_human::Do_Breath (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5373-5385): when alive and the action is
    /// STAND, WALK or FALL, settle to STAND, stop the turn (turn_speed 0),
    /// zero the velocity and select ANIM_BREATH01A; otherwise a no-op (early
    /// return, not even the STAND write). No PersonAnim call: the original
    /// only arms next_anim_id here. SCOPE: breath settle only. DEFERRED with
    /// explicit markers, no new owner here: the PersonAnim/Update/Movement
    /// writers of these words, collision, tick.
    pub fn apply_do_breath(&mut self) {
        if !self.alive {
            return;
        }
        if self.action_state == HUMAN_ACTION_STAND
            || self.action_state == HUMAN_ACTION_WALK
            || self.action_state == HUMAN_ACTION_FALL
        {
            self.action_state = HUMAN_ACTION_STAND;
            self.turn_speed = 0.0;
            self.velocity = [0.0; 3];
            self.next_anim_id = ANIM_BREATH01A;
        }
    }
    /// GAME 0x57d360 (RVA 0x17d360) C_human::Go_Front (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5387-5397): guarded no-op while seated in a
    /// car; crouching, a carried box or a carried dead body force the walk
    /// variant. Otherwise WALK with velocity dir * (run ? 5.0 : 1.7) *
    /// properties[SPEED] and next_anim_id RUN1/WALK1. turn_speed is
    /// deliberately untouched (the original writes none here, unlike the
    /// strafes). Returns true on admission. SCOPE: velocity/anim select only.
    /// DEFERRED with explicit markers, no new owner here: the car-type
    /// verdict arrives via `car_is_car_actor` (car/seat owner lifecycle
    /// DEFERRED), plus collision, PersonAnim, tick.
    pub fn apply_go_front(&mut self, run: bool, car_is_car_actor: bool) -> bool {
        if self.seated_in_car(car_is_car_actor) {
            return false;
        }
        let run = run && !self.crouching && !self.carrying_box() && !self.carrying_dead_body();
        self.action_state = HUMAN_ACTION_WALK;
        let base = if run { 5.0 } else { 1.7 };
        let speed = base * self.current_properties.speed_factor();
        self.velocity = [
            self.dir[0] * speed,
            self.dir[1] * speed,
            self.dir[2] * speed,
        ];
        self.next_anim_id = if run { ANIM_RUN1 } else { ANIM_WALK1 };
        true
    }
    /// GAME 0x57d430 (RVA 0x17d430) C_human::Go_Back (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5399-5407): pinned symmetry with Go_Front: the
    /// same car-seat guard and WALK entry, but no crouch/box/dead-body arm
    /// (the original has none there), velocity -dir * 1.5 *
    /// properties[SPEED], next_anim_id BACK1, turn_speed untouched. Returns
    /// true on admission. SCOPE and DEFERRED markers as in `apply_go_front`.
    pub fn apply_go_back(&mut self, car_is_car_actor: bool) -> bool {
        if self.seated_in_car(car_is_car_actor) {
            return false;
        }
        self.action_state = HUMAN_ACTION_WALK;
        let speed = 1.5 * self.current_properties.speed_factor();
        self.velocity = [
            -self.dir[0] * speed,
            -self.dir[1] * speed,
            -self.dir[2] * speed,
        ];
        self.next_anim_id = ANIM_BACK1;
        true
    }
    /// GAME 0x57d4d0 (RVA 0x17d4d0) C_human::Go_Left (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5409-5423): guarded no-op while seated in a
    /// car; crouching, a carried box or a carried dead body force the walk
    /// variant. Otherwise WALK with the turn stopped (turn_speed 0), the
    /// strafe perpendicular velocity.x = -dir.z, velocity.z = dir.x,
    /// velocity.y = dir.y scaled by (run ? 3.0 : 1.5) * properties[SPEED],
    /// and next_anim_id STRAFRL1/STRAFL1. Returns true on admission. SCOPE
    /// and DEFERRED markers as in `apply_go_front`.
    pub fn apply_go_left(&mut self, run: bool, car_is_car_actor: bool) -> bool {
        if self.seated_in_car(car_is_car_actor) {
            return false;
        }
        let run = run && !self.crouching && !self.carrying_box() && !self.carrying_dead_body();
        self.action_state = HUMAN_ACTION_WALK;
        self.turn_speed = 0.0;
        let base = if run { 3.0 } else { 1.5 };
        let speed = base * self.current_properties.speed_factor();
        self.velocity = [
            -self.dir[2] * speed,
            self.dir[1] * speed,
            self.dir[0] * speed,
        ];
        self.next_anim_id = if run { ANIM_STRAFRL1 } else { ANIM_STRAFL1 };
        true
    }
    /// GAME 0x57d5a0 (RVA 0x17d5a0) C_human::Go_Right (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5425-5439): mirror of Go_Left with velocity.x
    /// = dir.z, velocity.z = -dir.x, velocity.y = dir.y scaled by (run ? 3.0
    /// : 1.5) * properties[SPEED], next_anim_id STRAFRR1/STRAFR1, turn
    /// stopped, same car-seat guard. Returns true on admission. SCOPE and
    /// DEFERRED markers as in `apply_go_front`.
    pub fn apply_go_right(&mut self, run: bool, car_is_car_actor: bool) -> bool {
        if self.seated_in_car(car_is_car_actor) {
            return false;
        }
        let run = run && !self.crouching && !self.carrying_box() && !self.carrying_dead_body();
        self.action_state = HUMAN_ACTION_WALK;
        self.turn_speed = 0.0;
        let base = if run { 3.0 } else { 1.5 };
        let speed = base * self.current_properties.speed_factor();
        self.velocity = [
            self.dir[2] * speed,
            self.dir[1] * speed,
            -self.dir[0] * speed,
        ];
        self.next_anim_id = if run { ANIM_STRAFRR1 } else { ANIM_STRAFR1 };
        true
    }
    /// GAME 0x57d670 (RVA 0x17d670) C_human::Go_FrontLeft (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5442): guarded no-op while seated in a car;
    /// crouching, a carried box or a carried dead body force the walk variant.
    /// Otherwise WALK with the turn stopped (turn_speed 0), the normalized
    /// (side + dir) blend (side.x = -dir.z, side.y = dir.y, side.z = dir.x)
    /// scaled by (run ? 5.0 : 1.7) * properties[SPEED] and next_anim_id
    /// RUNL1/WALKL1. Returns true on admission. SCOPE and DEFERRED markers
    /// as in `apply_go_front`.
    pub fn apply_go_front_left(&mut self, run: bool, car_is_car_actor: bool) -> bool {
        if self.seated_in_car(car_is_car_actor) {
            return false;
        }
        let run = run && !self.crouching && !self.carrying_box() && !self.carrying_dead_body();
        let side = [-self.dir[2], self.dir[1], self.dir[0]];
        self.action_state = HUMAN_ACTION_WALK;
        self.turn_speed = 0.0;
        let blended = normalize_strafe_vector([
            side[0] + self.dir[0],
            side[1] + self.dir[1],
            side[2] + self.dir[2],
        ]);
        let base = if run { 5.0 } else { 1.7 };
        let speed = base * self.current_properties.speed_factor();
        self.velocity = [blended[0] * speed, blended[1] * speed, blended[2] * speed];
        self.next_anim_id = if run { ANIM_RUNL1 } else { ANIM_WALKL1 };
        true
    }
    /// GAME 0x57d860 (RVA 0x17d860) C_human::Go_FrontRight (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5458): mirror of Go_FrontLeft with side.x =
    /// dir.z, side.y = dir.y, side.z = -dir.x, the same car-seat guard, walk
    /// forcing, normalization, scaling and turn stop, and next_anim_id
    /// RUNR1/WALKR1. Returns true on admission. SCOPE and DEFERRED markers
    /// as in `apply_go_front`.
    pub fn apply_go_front_right(&mut self, run: bool, car_is_car_actor: bool) -> bool {
        if self.seated_in_car(car_is_car_actor) {
            return false;
        }
        let run = run && !self.crouching && !self.carrying_box() && !self.carrying_dead_body();
        let side = [self.dir[2], self.dir[1], -self.dir[0]];
        self.action_state = HUMAN_ACTION_WALK;
        self.turn_speed = 0.0;
        let blended = normalize_strafe_vector([
            side[0] + self.dir[0],
            side[1] + self.dir[1],
            side[2] + self.dir[2],
        ]);
        let base = if run { 5.0 } else { 1.7 };
        let speed = base * self.current_properties.speed_factor();
        self.velocity = [blended[0] * speed, blended[1] * speed, blended[2] * speed];
        self.next_anim_id = if run { ANIM_RUNR1 } else { ANIM_WALKR1 };
        true
    }
    /// GAME 0x57da50 (RVA 0x17da50) C_human::Go_BackLeft (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5474): guarded no-op while seated in a car;
    /// no crouch/box/dead-body arm (the original has none here). Otherwise
    /// WALK with the turn stopped (turn_speed 0), the normalized (side +
    /// -dir) blend (side.x = -dir.z, side.y = dir.y, side.z = dir.x) scaled
    /// by properties[SPEED] * 1.5 and next_anim_id BACKL1. Returns true on
    /// admission. SCOPE and DEFERRED markers as in `apply_go_front`.
    pub fn apply_go_back_left(&mut self, car_is_car_actor: bool) -> bool {
        if self.seated_in_car(car_is_car_actor) {
            return false;
        }
        let side = [-self.dir[2], self.dir[1], self.dir[0]];
        self.action_state = HUMAN_ACTION_WALK;
        self.turn_speed = 0.0;
        let blended = normalize_strafe_vector([
            side[0] - self.dir[0],
            side[1] - self.dir[1],
            side[2] - self.dir[2],
        ]);
        let speed = self.current_properties.speed_factor() * 1.5;
        self.velocity = [blended[0] * speed, blended[1] * speed, blended[2] * speed];
        self.next_anim_id = ANIM_BACKL1;
        true
    }
    /// GAME 0x57dc10 (RVA 0x17dc10) C_human::Go_BackRight (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5488): mirror of Go_BackLeft with side.x =
    /// dir.z, side.y = dir.y, side.z = -dir.x, the same car-seat guard, WALK
    /// entry and turn stop, scaled by properties[SPEED] * 1.5 with
    /// next_anim_id BACKR1, but WITHOUT the normalization: the original only
    /// tests IsMrgZeroLess(velocity.Square()) and discards the result (noted
    /// at C_human.cpp:5496-5500 as going on like Go_BackLeft), so the raw
    /// blend is scaled directly. The discarded pure read has no observable
    /// effect and is not replicated. Returns true on admission. SCOPE and
    /// DEFERRED markers as in `apply_go_front`.
    pub fn apply_go_back_right(&mut self, car_is_car_actor: bool) -> bool {
        if self.seated_in_car(car_is_car_actor) {
            return false;
        }
        let side = [self.dir[2], self.dir[1], -self.dir[0]];
        self.action_state = HUMAN_ACTION_WALK;
        self.turn_speed = 0.0;
        let speed = self.current_properties.speed_factor() * 1.5;
        self.velocity = [
            (side[0] - self.dir[0]) * speed,
            (side[1] - self.dir[1]) * speed,
            (side[2] - self.dir[2]) * speed,
        ];
        self.next_anim_id = ANIM_BACKR1;
        true
    }
    /// GAME 0x57f830 (RVA 0x17f830) C_human::Do_Aimed (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6079-6095): carrying a box or a dead body
    /// clears the aim latch and returns; an aim request while changing the
    /// weapon stages a ChangeWeaponModel marker; the latch takes `aim`;
    /// leaving aim while guarding stages a DelExtendedAnim(4.0) marker and
    /// clears the guard. Marker-only: the weapon-model/sound/kind effects
    /// (ChangeWeaponModel, C_human.h:574) and the extended-animation effect
    /// (DelExtendedAnim) stay with their owners (DEFERRED); the staged counts
    /// and blend expose the calls. SCOPE: aim latch plus call markers only.
    /// DEFERRED with explicit markers, no new owner here: collision, tick,
    /// and the Do_Shoot/reload/change writers of the latch.
    pub fn apply_do_aimed(&mut self, aim: bool) {
        if self.carrying_box() || self.carrying_dead_body() {
            self.aimed = false;
            return;
        }
        if aim && self.changing_weapon {
            self.change_weapon_model_calls += 1;
        }
        self.aimed = aim;
        if !aim && self.guarding {
            self.del_extended_anim_calls += 1;
            self.del_extended_anim_blend = Some(4.0);
            self.guarding = false;
        }
    }
    /// GAME 0x57f8a0 (RVA 0x17f8a0) C_human::Do_Crouched owned latch slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:6098-6118): carrying a box
    /// or a dead body clears the crouch latch and returns; otherwise a stand
    /// request while crouched is held down (crouch stays true) unless the
    /// headroom probe clears it, and the latch takes `crouch`. The stand-up
    /// headroom probe (frame GetWorldPos + 1.0 y lift, TestSphereB radius 0.3
    /// dir (0, 0.55, 0) excluding the colls/ghosts, DynSetNextCollOwnerMult
    /// plumbing at C_human.cpp:6108-6113) has no frame or collision owner yet,
    /// so the caller supplies its verdict as `headroom_clear` (true when the
    /// probe reports no hit). SCOPE: latch only. DEFERRED with explicit
    /// markers, no new owner here: the frame and collision owners of the
    /// probe, plus the PersonAnim/Update/Movement writers of the latch.
    pub fn apply_do_crouched(&mut self, crouch: bool, headroom_clear: bool) {
        if self.carrying_box() || self.carrying_dead_body() {
            self.crouching = false;
            return;
        }
        let mut crouch = crouch;
        if self.crouching && !crouch && !headroom_clear {
            crouch = true;
        }
        self.crouching = crouch;
    }
    /// GAME 0x58ac50 (RVA 0x18ac50) C_human::Force_CanWorking (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:9028-9031): set action_state to
    /// HUMAN_ACTION_STAND (C_human.h:137). No guard, no anim write; the
    /// HUMAN_WAITTOREADY gate that reads it stays DEFERRED.
    pub fn apply_force_can_working(&mut self) {
        self.action_state = HUMAN_ACTION_STAND;
    }
    /// GAME 0x58ac60 (RVA 0x18ac60) C_human::Turn_Turn owned select slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:9034-9040): select
    /// next_anim_id ANIM_TURN1 and invoke PersonAnim(0.0, true, false),
    /// recorded here as the handoff for the future animation owner (same
    /// shape as the Do_StopAnim alive path). The velocity_ramp = 0 and
    /// last_velocity.Zero() writes have no owners yet and stay DEFERRED with
    /// an explicit marker; no invented motion state.
    pub fn apply_turn_turn(&mut self) {
        self.next_anim_id = ANIM_TURN1;
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
    }
    /// GAME 0x58a960 (RVA 0x18a960) C_human::Do_CornerBreath (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:8922-8936): carrying a box or a dead
    /// body refuses; CORNER_0 selects ANIM_ENM_ROH_STOJ_STAT_L and CORNER_1
    /// selects ANIM_ENM_ROH_STOJ_STAT_R (both return true); CORNER_2 has no
    /// arm and refuses (false), matching the original switch fall-through.
    /// No PersonAnim call: the original only arms next_anim_id here. SCOPE:
    /// anim select only. DEFERRED with explicit markers, no new owner here:
    /// the PersonAnim/Update/Movement writers of the word, collision, tick.
    pub fn apply_do_corner_breath(&mut self, view: CornerView) -> bool {
        if self.carrying_box() || self.carrying_dead_body() {
            return false;
        }
        match view {
            CornerView::Corner0 => {
                self.next_anim_id = ANIM_ENM_ROH_STOJ_STAT_L;
                true
            }
            CornerView::Corner1 => {
                self.next_anim_id = ANIM_ENM_ROH_STOJ_STAT_R;
                true
            }
            CornerView::Corner2 => false,
        }
    }
    /// GAME 0x58a9a0 (RVA 0x18a9a0) C_human::Do_CornerView owned select
    /// slice (mafia-re 113b5b6 game/actors/C_human.cpp:8939-8961): carrying
    /// a box or a dead body refuses; CORNER_0 selects
    /// ANIM_ENM_ROH_STOJ_NAHL_L and CORNER_1 selects ANIM_ENM_ROH_STOJ_NAHL_R;
    /// CORNER_2 refuses unless crouching and then selects
    /// ANIM_ENM_ROH_DREP_NAHL_T; any other view (unrepresentable here)
    /// refuses. On admission the inline SetWaitAnim runs: its PersonAnim(0.0,
    /// true, false) invocation is recorded here as the handoff for the future
    /// animation owner, while its action_time/last_velocity/velocity_ramp
    /// writes plus the HUMAN_ACTION_WAIT select (C_human.h:1160-1172) have no
    /// owners yet and stay DEFERRED with an explicit marker; no invented
    /// wait state. Returns true on admission.
    pub fn apply_do_corner_view(&mut self, view: CornerView) -> bool {
        if self.carrying_box() || self.carrying_dead_body() {
            return false;
        }
        match view {
            CornerView::Corner0 => {
                self.next_anim_id = ANIM_ENM_ROH_STOJ_NAHL_L;
            }
            CornerView::Corner1 => {
                self.next_anim_id = ANIM_ENM_ROH_STOJ_NAHL_R;
            }
            CornerView::Corner2 => {
                if !self.crouching {
                    return false;
                }
                self.next_anim_id = ANIM_ENM_ROH_DREP_NAHL_T;
            }
        }
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        true
    }
    /// GAME 0x587cb0 (RVA 0x187cb0) C_human::Do_ShockUp (mafia-re 113b5b6
    /// game/actors/C_human.cpp:8143-8153): carrying a box or a dead body is a
    /// no-op; when the current animation is one of the panic stativs
    /// (ANIM_X_PANIKA_DREP_STATIV, ANIM_X_PANIKA_NA4_STATIV,
    /// ANIM_X_PANIKA_LEH_STATIV), the next animation advances by exactly one
    /// and PersonAnim(0.0, true, false) runs, recorded here as the handoff
    /// for the future animation owner. Any other anim_id leaves the state
    /// untouched. SCOPE: anim advance only. DEFERRED with explicit markers,
    /// no new owner here: the PersonAnim/Update/Movement writers, collision,
    /// tick.
    pub fn apply_do_shock_up(&mut self) {
        if self.carrying_box() || self.carrying_dead_body() {
            return;
        }
        if self.anim_id == ANIM_X_PANIKA_DREP_STATIV
            || self.anim_id == ANIM_X_PANIKA_NA4_STATIV
            || self.anim_id == ANIM_X_PANIKA_LEH_STATIV
        {
            self.next_anim_id = self.anim_id + 1;
            self.person_anim_request = Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            });
        }
    }
    /// GAME 0x587cf0 (RVA 0x187cf0) C_human::Do_ShockStumble (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:8156-8165): carrying a box or a dead
    /// body is a no-op; when the current animation is one of the panic runs
    /// (ANIM_PANIKA_RUN01A, ANIM_PANIKA_RUN03A, ANIM_PANIKA_RUN02A), the next
    /// animation advances by exactly one (verbatim `anim_id + 1`, gaps
    /// included) and PersonAnim(0.0, true, false) runs, recorded here as the
    /// handoff. Any other anim_id leaves the state untouched. SCOPE and
    /// DEFERRED markers as in `apply_do_shock_up`.
    pub fn apply_do_shock_stumble(&mut self) {
        if self.carrying_box() || self.carrying_dead_body() {
            return;
        }
        if self.anim_id == ANIM_PANIKA_RUN01A
            || self.anim_id == ANIM_PANIKA_RUN03A
            || self.anim_id == ANIM_PANIKA_RUN02A
        {
            self.next_anim_id = self.anim_id + 1;
            self.person_anim_request = Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            });
        }
    }
    /// GAME 0x58b7e0 (RVA 0x18b7e0) C_human::Do_DeadBodyDrop owned anim
    /// slice (mafia-re 113b5b6 game/actors/C_human.cpp:9271-9280): without a
    /// carried dead body this is a no-op; otherwise the body release runs
    /// (Do_DeadBody(NULL) with the body/cart owners, DEFERRED with an
    /// explicit marker and no latch write here: the drop body itself carries
    /// no latch store, matching the Intern_FromCar seat convention), then
    /// anim_id clears to 0, next_anim_id selects
    /// ANIM_NOSENI_MRTVOLY_TOM_SHOZENI and PersonAnim(0.0, true, false) runs,
    /// recorded here as the handoff. The trailing inline SetWaitAnim's
    /// PersonAnim part is that same handoff; its
    /// action_time/last_velocity/velocity_ramp writes plus the
    /// HUMAN_ACTION_WAIT select (C_human.h:1160-1172) stay DEFERRED with an
    /// explicit marker. SCOPE: anim words plus handoff only.
    pub fn apply_do_dead_body_drop(&mut self) {
        if !self.carrying_dead_body() {
            return;
        }
        self.anim_id = 0;
        self.next_anim_id = ANIM_NOSENI_MRTVOLY_TOM_SHOZENI;
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
    }
    /// GAME 0x47b810 (RVA 0x7b810) C_human::IsReady (mafia-re 113b5b6
    /// game/actors/C_human.h:1145-1151): alive with the action STAND, WALK or
    /// CAR and a non-blocking animation machine. `anim_blocking` stages the
    /// `anim_machine.IsBlocking()` verdict, whose animation-machine owner
    /// stays DEFERRED; no invented blocking state.
    pub fn is_ready(&self, anim_blocking: bool) -> bool {
        self.alive
            && (self.action_state == HUMAN_ACTION_STAND
                || self.action_state == HUMAN_ACTION_WALK
                || self.action_state == HUMAN_ACTION_CAR)
            && !anim_blocking
    }
    /// GAME 0x57a630 (RVA 0x17a630) C_human::GetAnimIDForDeath pure select
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:4723-4748): the death
    /// animation id from the hit part, the crouch arm, the facing-angle
    /// verdict and the native random draws. `close_range` stages
    /// `v2.AngleTo(v1) < PI / 2` (vector owner DEFERRED); `draw2`/`draw3`
    /// stage the native `rnd(2)`/`rnd(3)` draws, so the caller supplies
    /// values already in 0..2/0..3. The random source and the animation
    /// owner stay DEFERRED.
    pub fn get_anim_id_for_death(
        hit_part: u32,
        crouched: bool,
        close_range: bool,
        draw2: u32,
        draw3: u32,
    ) -> i32 {
        if crouched {
            if hit_part == HIT_PART_HEAD {
                if close_range {
                    return (if draw2 != 0 { 2 } else { 0 }) + ANIM_SMRT_DREP_HLAVA_ZEZADU;
                }
                return (if draw2 != 0 { 1 } else { 0 }) + ANIM_SMRT_DREP_HLAVA_ZEPREDU;
            }
            if close_range {
                return draw2 as i32 + ANIM_SMRT_DREP_ZADA_A;
            }
            return draw2 as i32 + ANIM_SMRT_DREP_BRICHO_A;
        }
        if hit_part == HIT_PART_HEAD {
            if close_range {
                return (if draw2 != 0 { 2 } else { 0 }) + ANIM_SMRT_STOJ_HLAVA_ZEZADU;
            }
            return (if draw2 != 0 { 1 } else { 0 }) + ANIM_SMRT_STOJ_HLAVA_ZEPREDU;
        }
        if close_range {
            return draw3 as i32 + ANIM_SMRT_STOJ_ZADA_A;
        }
        draw3 as i32 + ANIM_SMRT_STOJ_BRICHO_A
    }
    /// GAME 0x58e270 (RVA 0x18e270) C_human::Can_Hit_FilterHumanType pure
    /// table leaf (mafia-re 113b5b6 game/actors/C_human.cpp:10083-10129):
    /// whether the shooter type may hit the target type, by the types' bit
    /// numbers in the static 11x11 table (GLOBAL GAME 0x636908, embedded here
    /// verbatim). A zero mask on either side admits; bit numbers above 10
    /// admit. On the (1, 0) cell the table's `true` is gated by the entity
    /// anger log (`ai_character_log`), whose owner stays DEFERRED, so the
    /// caller supplies `target_is_angry_focus` for that single cell.
    pub fn can_hit_filter_human_type(
        shooter_type: u32,
        target_type: u32,
        target_is_angry_focus: bool,
    ) -> bool {
        const CAN_HIT: [[bool; 11]; 11] = [
            [
                true, true, true, true, true, true, true, true, true, true, true,
            ],
            [
                true, false, true, true, true, true, true, true, true, true, true,
            ],
            [
                true, true, false, true, true, true, true, true, true, true, true,
            ],
            [
                true, true, true, false, false, true, true, true, true, true, true,
            ],
            [
                true, true, true, false, false, true, true, true, true, true, true,
            ],
            [
                true, true, true, true, true, false, true, true, true, true, true,
            ],
            [
                true, true, true, true, true, true, false, true, true, true, true,
            ],
            [
                true, true, true, true, true, true, true, true, true, true, true,
            ],
            [
                true, true, true, true, true, true, true, true, true, true, true,
            ],
            [
                true, true, true, true, true, true, true, true, true, true, true,
            ],
            [
                true, true, true, true, true, true, true, true, true, true, true,
            ],
        ];
        let mut mask = shooter_type;
        if mask == 0 {
            return true;
        }
        let mut shooter_bit = 0;
        while mask & 1 == 0 {
            mask >>= 1;
            shooter_bit += 1;
        }
        mask = target_type;
        if mask == 0 {
            return true;
        }
        let mut target_bit = 0;
        while mask & 1 == 0 {
            mask >>= 1;
            target_bit += 1;
        }
        if shooter_bit > 10 || target_bit > 10 {
            return true;
        }
        if shooter_bit == 1 && target_bit == 0 {
            return target_is_angry_focus;
        }
        CAN_HIT[shooter_bit as usize][target_bit as usize]
    }
    /// GAME 0x58b870 (RVA 0x18b870) C_human::ResetActions owned latch slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:9282-9300): stand the human
    /// down through Do_Crouched(false) (the headroom probe verdict arrives as
    /// `headroom_clear`, its frame/collision owners stay DEFERRED), clear the
    /// aimed and held-shot latches, and on the alive path clear anim_id,
    /// select ANIM_BREATH01A and invoke PersonAnim(0.0, true, false),
    /// recorded here as the handoff for the future animation owner. SCOPE:
    /// latch and anim-select words only. DEFERRED with explicit markers, no
    /// new owner here: PoseNullRotate (no pose owner, ledger-claimed at
    /// 0x17a560 outside this module), the player fade_alpha/SetAlpha branch
    /// (no actor-type/player owner), the INDF_THIEF indicator effect, and
    /// every Movement/Update writer of these words.
    pub fn apply_reset_actions(&mut self, headroom_clear: bool) {
        self.apply_do_crouched(false, headroom_clear);
        self.aimed = false;
        self.fire_held = false;
        if self.alive {
            self.anim_id = 0;
            self.next_anim_id = ANIM_BREATH01A;
            self.person_anim_request = Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            });
        }
    }
    /// GAME 0x58a790 (RVA 0x18a790) C_human::Can_Aimed probe verdict leaf
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:8911-8918): true when the
    /// head-height forward TestLineH probe finds no wall. The frame read
    /// (1.5 m lift, world direction) and the collision probe stay DEFERRED
    /// with their owners; the caller supplies `wall_ahead` (the probe hit
    /// verdict) and this leaf owns only the inversion.
    pub fn can_aimed(wall_ahead: bool) -> bool {
        !wall_ahead
    }
    /// Working-name seat default of C_human::Can_DropOutFromCar (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:6328-6329: `if (s < 0) s = seat`; no
    /// standalone FUNCTION, the default is inlined, so no RVA claimed).
    /// Resolves the caller's -1 (own seat) to the staged seat latch.
    pub fn can_drop_seat_default(requested: i32, seat: i32) -> i32 {
        if requested < 0 {
            seat
        } else {
            requested
        }
    }
    /// Working-name strength gate of C_human::Can_SpecialStroke (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:7199:
    /// `properties[STRENGTH] * 10.0 < human->properties[ENERGY]`; no
    /// standalone FUNCTION, the comparison is inlined, so no RVA claimed).
    /// True when the victim's energy is above ten times the attacker's
    /// strength.
    pub fn special_stroke_strength_gate(strength: f32, energy: f32) -> bool {
        strength * 10.0 < energy
    }
    /// Working-name range gate of C_human::Can_SpecialStroke (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:7203: `d.Square() < 1.0`; no
    /// standalone FUNCTION, the comparison is inlined, so no RVA claimed).
    /// True when the squared distance is within one metre.
    pub fn special_stroke_in_range(squared_distance: f32) -> bool {
        squared_distance < 1.0
    }
    /// Working-name facing gates of C_human::Can_SpecialStroke (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:7203-7204:
    /// `d.AngleTo(frame_dir) < 0.3 && d.AngleTo(human_dir) > 2.85`; no
    /// standalone FUNCTION, the comparisons are inlined, so no RVA
    /// claimed). True when the target is ahead of this human and turned
    /// away from them.
    pub fn special_stroke_angles_ok(front_angle: f32, back_angle: f32) -> bool {
        front_angle < 0.3 && back_angle > 2.85
    }
    /// Working-name seat-side sign of the Can_DropOutFromCar_Free,
    /// Can_DropOutFromCar and Can_EnterToCar offsets (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6292-6293, :6336-6337, :6380-6381:
    /// `if (!b1) off.x *= -1.0`; no standalone FUNCTION, the sign is
    /// inlined, so no RVA claimed). Returns +1 for the flag side and -1
    /// against it; the caller scales the 2.5/1.2/1.3 m base offset.
    pub fn drop_side_sign(seat_flag: bool) -> f32 {
        if seat_flag {
            1.0
        } else {
            -1.0
        }
    }
    /// Working-name ground-height staging of the Can_DropOutFromCar_Free,
    /// Can_DropOutFromCar and Can_EnterToCar probes (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6303-6307, :6350-6354, :6395-6399:
    /// `pos.y = hit.y + 0.7` with ground, else `pos.y += 1.0`; no
    /// standalone FUNCTION, the assignment is inlined and the TestLineV
    /// probe stays with the collision owner, so no RVA claimed). Stages the
    /// caller's probe verdict into the adjusted height.
    pub fn drop_ground_adjust(has_ground: bool, hit_y: f32, pos_y: f32) -> f32 {
        if has_ground {
            hit_y + 0.7
        } else {
            pos_y + 1.0
        }
    }
    /// Working-name line-check arm of C_human::Can_EnterToCar (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:6410-6417: with `test_line` the line
    /// from the exit point to a metre above the human must not cross the
    /// car (`TestColHierarchy`); no standalone FUNCTION, the arm is
    /// inlined and the hierarchy probe stays with the scene owner, so no
    /// RVA claimed). True when the staged probe reports a crossing while
    /// the check is requested (the caller refuses).
    pub fn enter_test_line_blocks(test_line: bool, crosses_car: bool) -> bool {
        test_line && crosses_car
    }
    /// Working-name null-car guard of C_human::Can_DropOutFromCar_Free
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:6286-6287: `if (!c)
    /// return false`; no standalone FUNCTION, the guard is inlined, so no
    /// RVA claimed). True only with a staged car (admission); the car and
    /// seat-property owners stay DEFERRED.
    pub fn can_drop_free_null_guard(car_present: bool) -> bool {
        car_present
    }
    /// Working-name side offset of C_human::Can_DropOutFromCar_Free (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:6291-6293: `S_vector off(2.5f, 0, 0)`
    /// with `if (!b1) off.x *= -1.0`; no standalone FUNCTION, the vector is
    /// inlined, so no RVA claimed). The car matrix/frame owners stay DEFERRED;
    /// the caller rotates the staged offset.
    pub fn drop_free_side_offset(seat_flag: bool) -> [f32; 3] {
        [2.5 * Self::drop_side_sign(seat_flag), 0.0, 0.0]
    }
    /// Working-name side offset of C_human::Can_DropOutFromCar (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:6336-6338: `S_vector off(1.2f, 0, 0)`
    /// with `if (!b1) off.x *= -1.0`; no standalone FUNCTION, the vector is
    /// inlined, so no RVA claimed). The frame/collision owners stay DEFERRED;
    /// the caller stages the frame-relative probe from this offset.
    pub fn drop_side_offset(seat_flag: bool) -> [f32; 3] {
        [1.2 * Self::drop_side_sign(seat_flag), 0.0, 0.0]
    }
    /// Working-name side offset of C_human::Can_EnterToCar (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6380-6382: `S_vector off(1.3f, 0, 0)` with
    /// `if (!b1) off.x *= -1.0`; no standalone FUNCTION, the vector is
    /// inlined, so no RVA claimed). The car matrix/frame owners stay DEFERRED;
    /// the caller rotates the staged offset.
    pub fn enter_side_offset(seat_flag: bool) -> [f32; 3] {
        [1.3 * Self::drop_side_sign(seat_flag), 0.0, 0.0]
    }
    /// Working-name GetSeatProperty gate shared by Can_DropOutFromCar_Free,
    /// Can_DropOutFromCar and Can_EnterToCar (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6289, :6334, :6378:
    /// `if (!c->GetSeatProperty(...)) return false`; no standalone FUNCTION,
    /// the gate is inlined and the car seat-property owner stays DEFERRED, so
    /// no RVA claimed). True when the staged seat lookup succeeds.
    pub fn can_seat_property_admits(has_property: bool) -> bool {
        has_property
    }
    /// Working-name room-probe conjunction of Can_DropOutFromCar_Free and
    /// Can_DropOutFromCar (mafia-re 113b5b6 game/actors/C_human.cpp:6308-6316,
    /// :6355-6363: two `TestSphereB` sweeps must both miss; no standalone
    /// FUNCTION, the conjunction is inlined and both probes stay with the
    /// collision owner, so no RVA claimed). True when neither staged sweep
    /// reports a block.
    pub fn can_drop_room_clears(first_blocked: bool, second_blocked: bool) -> bool {
        !first_blocked && !second_blocked
    }
    /// Working-name room-probe conjunction of C_human::Can_EnterToCar
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:6400-6408: `TestLineH` then
    /// `TestSphereB` must both miss; no standalone FUNCTION, the conjunction
    /// is inlined and both probes stay with the collision owner, so no RVA
    /// claimed). True when neither staged probe reports a block.
    pub fn enter_room_clears(line_blocked: bool, sphere_blocked: bool) -> bool {
        !line_blocked && !sphere_blocked
    }
    /// Working-name test-line vector of C_human::Can_EnterToCar (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:6412-6414: `hit = frame->GetWorldPos()
    /// + S_vector(0, 1, 0) - pos`; no standalone FUNCTION, the arithmetic is
    /// inlined and the frame/hierarchy owners stay DEFERRED, so no RVA
    /// claimed). The caller stages the frame world position and the exit
    /// position (`pos + off` after the ground adjust).
    pub fn enter_test_line_vector(frame_world: [f32; 3], exit_pos: [f32; 3]) -> [f32; 3] {
        [
            frame_world[0] - exit_pos[0],
            frame_world[1] + 1.0 - exit_pos[1],
            frame_world[2] - exit_pos[2],
        ]
    }
    /// Working-name ground-probe legs shared by Can_DropOutFromCar_Free,
    /// Can_DropOutFromCar and Can_EnterToCar (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6303, :6350, :6395:
    /// `pos + off + S_vector(0.0f, 1.0f, 0.0f)` probed down
    /// `S_vector(0.0f, -2.0f, 0.0f)`; no standalone FUNCTION, the vectors
    /// are inlined and the TestLineV probe stays with the collision owner,
    /// so no RVA claimed). Stages the (lift, fall) pair the caller probes.
    pub fn drop_line_probe_legs() -> ([f32; 3], [f32; 3]) {
        ([0.0, 1.0, 0.0], [0.0, -2.0, 0.0])
    }
    /// Working-name sweep radius of the Can_DropOutFromCar_Free,
    /// Can_DropOutFromCar and Can_EnterToCar room probes (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6308, :6355, :6404: `.3f`; no standalone
    /// FUNCTION, the literal is inlined and the TestSphereB probes stay with
    /// the collision owner, so no RVA claimed).
    pub fn drop_sweep_radius() -> f32 {
        0.3
    }
    /// Working-name exit-point shift of the Can_DropOutFromCar_Free,
    /// Can_DropOutFromCar and Can_EnterToCar end probes (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6312, :6359, :6404: `pos + off`; no
    /// standalone FUNCTION, the addition is inlined, so no RVA claimed).
    /// The caller stages the ground-adjusted `pos` and the side `off`.
    pub fn drop_exit_point(pos: [f32; 3], off: [f32; 3]) -> [f32; 3] {
        [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]]
    }
    /// Working-name end-probe rise of Can_DropOutFromCar_Free and
    /// Can_DropOutFromCar (mafia-re 113b5b6 game/actors/C_human.cpp:6312,
    /// :6359: `S_vector(0.0f, .3f, 0.0f)`; no standalone FUNCTION, the
    /// vector is inlined and the TestSphereB probe stays with the collision
    /// owner, so no RVA claimed). The caller sweeps the exit point shifted
    /// by this rise.
    pub fn drop_end_probe_up() -> [f32; 3] {
        [0.0, 0.3, 0.0]
    }
    /// Working-name end-probe rise of C_human::Can_EnterToCar (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:6404:
    /// `S_vector(0.0f, .5f, 0.0f)`; no standalone FUNCTION, the vector is
    /// inlined and the TestSphereB probe stays with the collision owner, so
    /// no RVA claimed). The caller sweeps the exit point shifted by this
    /// rise.
    pub fn enter_end_probe_up() -> [f32; 3] {
        [0.0, 0.5, 0.0]
    }
    /// Working-name head-height staging of C_human::Can_Aimed (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:8914: `pos.y += 1.5f`; no standalone
    /// FUNCTION, the lift is inlined and the frame read plus the TestLineH
    /// probe stay with their owners, so no RVA claimed). The caller lifts
    /// the staged head position by this offset before the wall probe.
    pub fn can_aimed_probe_offset() -> [f32; 3] {
        [0.0, 1.5, 0.0]
    }
    /// Working-name exit-offset flattening of the Can_DropOutFromCar_Free,
    /// Can_DropOutFromCar and Can_EnterToCar offsets (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6296, :6341, :6386: `off.y = 0.0f` after the
    /// car/frame rotation; no standalone FUNCTION, the assignment is inlined
    /// and the matrix rotation stays with the frame owner, so no RVA
    /// claimed). The caller stages the rotated offset.
    pub fn drop_offset_flatten_y(off: [f32; 3]) -> [f32; 3] {
        [off[0], 0.0, off[2]]
    }
    /// Working-name exclusion-list order of the Can_DropOutFromCar_Free,
    /// Can_DropOutFromCar and Can_EnterToCar probes (mafia-re 113b5b6
    /// game/actors/C_human.cpp:6298-6300, :6343-6346, :6389-6392: the
    /// human's own collisions reversed, then the car's dynamic collision;
    /// Free admits only the car; no standalone FUNCTION, the list build is
    /// inlined and the DynSetNextCollOwnerMult call stays with the collision
    /// owner, so no RVA claimed). An empty `own` stages the Free shape. The
    /// caller owns identity storage; only the order is staged here.
    pub fn drop_probe_owner_order(
        own: &[HumanDynCollId],
        car: HumanDynCollId,
    ) -> Vec<HumanDynCollId> {
        let mut order = Vec::with_capacity(own.len() + 1);
        for coll in own.iter().rev() {
            order.push(*coll);
        }
        order.push(car);
        order
    }
    /// GAME 0x58cfb0 (RVA 0x18cfb0) C_human::IsThisCarStealing claimant scan
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:9592-9610): whether any
    /// PLAYER/ENTITY claimant holds the car as stealing_car, car or
    /// using_car. The active-actor scan stays with the mission owner
    /// (DEFERRED); the caller supplies the claimant projection and this leaf
    /// owns only the type gate and the identity compare. None (NULL) admits
    /// no claimant.
    pub fn car_has_human_claimant(
        car: Option<ActorReferenceId>,
        claimants: &[CarTheftClaimant],
    ) -> bool {
        let Some(car) = car else {
            return false;
        };
        claimants.iter().any(|claimant| {
            (claimant.actor_type == ACTOR_PLAYER || claimant.actor_type == ACTOR_ENTITY)
                && (claimant.stealing_car == Some(car)
                    || claimant.car == Some(car)
                    || claimant.using_car == Some(car))
        })
    }
    /// GAME 0x58aa60 (RVA 0x18aa60) C_human::Do_CornerFire owned select slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:8963-8993): carrying a box
    /// or a dead body refuses; rifles and fists refuse. Otherwise CORNER_0
    /// selects FIRE01_L (SAP_STOJ_FIRE01_L for the Thompson while standing),
    /// CORNER_1 the right-hand pair, and CORNER_2 refuses unless crouching
    /// and then selects DREP_FIRE01_T. On admission the inline SetWaitAnim
    /// runs: its PersonAnim(0.0, true, false) invocation is recorded here as
    /// the handoff for the future animation owner, while its
    /// action_time/last_velocity/velocity_ramp writes plus the
    /// HUMAN_ACTION_WAIT select stay DEFERRED with an explicit marker; then
    /// aimed latches. The weapon-kind and right-hand fire-animation reads
    /// stage the inventory/weapon owners (DEFERRED). Returns true on
    /// admission.
    pub fn apply_do_corner_fire(&mut self, view: CornerView) -> bool {
        if self.carrying_box() || self.carrying_dead_body() {
            return false;
        }
        if self.weapon_kind == WEAPON_KIND_RIFLE || self.weapon_kind == WEAPON_KIND_FISTS {
            return false;
        }
        let thompson_standing = !self.crouching && self.right_hand_fire_anim == GUN_ANIM_THOMPSON;
        match view {
            CornerView::Corner0 => {
                self.next_anim_id = if thompson_standing {
                    ANIM_ENM_ROH_SAP_STOJ_FIRE01_L
                } else {
                    ANIM_ENM_ROH_FIRE01_L
                };
            }
            CornerView::Corner1 => {
                self.next_anim_id = if thompson_standing {
                    ANIM_ENM_ROH_SAP_STOJ_FIRE01_R
                } else {
                    ANIM_ENM_ROH_FIRE01_R
                };
            }
            CornerView::Corner2 => {
                if !self.crouching {
                    return false;
                }
                self.next_anim_id = ANIM_ENM_ROH_DREP_FIRE01_T;
            }
        }
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        self.aimed = true;
        true
    }
    /// GAME 0x58ab80 (RVA 0x18ab80) C_human::Do_CornerFireAimed owned select
    /// slice (mafia-re 113b5b6 game/actors/C_human.cpp:8995-9025): the same
    /// guards and FIRE02/SAP_STOJ_FIRE02/DREP_FIRE02_T selects as
    /// Do_CornerFire, but PersonAnim(0.0, true, false) runs directly (no
    /// SetWaitAnim wait words) before the aimed latch. SCOPE and DEFERRED
    /// markers as in `apply_do_corner_fire`. Returns true on admission.
    pub fn apply_do_corner_fire_aimed(&mut self, view: CornerView) -> bool {
        if self.carrying_box() || self.carrying_dead_body() {
            return false;
        }
        if self.weapon_kind == WEAPON_KIND_RIFLE || self.weapon_kind == WEAPON_KIND_FISTS {
            return false;
        }
        let thompson_standing = !self.crouching && self.right_hand_fire_anim == GUN_ANIM_THOMPSON;
        match view {
            CornerView::Corner0 => {
                self.next_anim_id = if thompson_standing {
                    ANIM_ENM_ROH_SAP_STOJ_FIRE02_L
                } else {
                    ANIM_ENM_ROH_FIRE02_L
                };
            }
            CornerView::Corner1 => {
                self.next_anim_id = if thompson_standing {
                    ANIM_ENM_ROH_SAP_STOJ_FIRE02_R
                } else {
                    ANIM_ENM_ROH_FIRE02_R
                };
            }
            CornerView::Corner2 => {
                if !self.crouching {
                    return false;
                }
                self.next_anim_id = ANIM_ENM_ROH_DREP_FIRE02_T;
            }
        }
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        self.aimed = true;
        true
    }
    /// GAME 0x585f40 (RVA 0x185f40) C_human::GetBoundPoints2D pure geometry
    /// leaf (mafia-re 113b5b6 game/actors/C_human.cpp:7630-7638): the four
    /// 2D bound points around the world position, 0.7 m out on each axis.
    /// The frame read stays with the frame owner (DEFERRED); the caller
    /// stages the position as `center_x`/`center_z`. The original returns
    /// true unconditionally, which carries no information and is not
    /// replicated.
    pub fn bound_points_2d(center_x: f32, center_z: f32) -> [[f32; 2]; 4] {
        [
            [center_x + 0.7, center_z],
            [center_x - 0.7, center_z],
            [center_x, center_z + 0.7],
            [center_x, center_z - 0.7],
        ]
    }
    /// GAME 0x584480 (RVA 0x184480) C_human::Do_Castrate owned strike slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:7213-7234): a missing target
    /// or an unready target refuses; the invulnerability cheat gate (player
    /// or friend target spared) arrives as the caller verdict
    /// `cheat_refusal`, its game/player/type owners stay DEFERRED. On
    /// admission the striker selects ANIM_BOJ_BOX_ROZKROK and the target
    /// ANIM_BOJ_ZASAH_ROZKROK_SM, both with a PersonAnim(0.0, true, false)
    /// handoff for the future animation owner, and the target loses
    /// `strength * 10` energy on the live property bank. SCOPE: anim selects,
    /// handoffs and the energy write only. DEFERRED with explicit markers:
    /// the target IsReady probe behind `target_ready`, collision, tick, and
    /// every frame/weapon effect of the strike.
    pub fn apply_do_castrate(
        &mut self,
        target: Option<&mut HumanState>,
        target_ready: bool,
        cheat_refusal: bool,
    ) -> bool {
        let Some(target) = target else {
            return false;
        };
        if !target_ready {
            return false;
        }
        if cheat_refusal {
            return false;
        }
        self.next_anim_id = ANIM_BOJ_BOX_ROZKROK;
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        target.next_anim_id = ANIM_BOJ_ZASAH_ROZKROK_SM;
        target.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        let strength = self
            .current_properties
            .float_component(HUMAN_PROPERTY_STRENGTH);
        let energy = target
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY);
        target
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, (energy - strength * 10.0).to_bits());
        true
    }
    /// GAME 0x584550 (RVA 0x184550) C_human::Do_HardHead owned strike slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:7236-7257): the same guards
    /// as Do_Castrate, but the striker selects ANIM_BOJ_BOX_HLAVICKA and the
    /// target ANIM_BOJ_ZASAH_HLAVICKA, with the same handoffs and the same
    /// `strength * 10` live-energy write. SCOPE and DEFERRED markers as in
    /// `apply_do_castrate`.
    pub fn apply_do_hard_head(
        &mut self,
        target: Option<&mut HumanState>,
        target_ready: bool,
        cheat_refusal: bool,
    ) -> bool {
        let Some(target) = target else {
            return false;
        };
        if !target_ready {
            return false;
        }
        if cheat_refusal {
            return false;
        }
        self.next_anim_id = ANIM_BOJ_BOX_HLAVICKA;
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        target.next_anim_id = ANIM_BOJ_ZASAH_HLAVICKA;
        target.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        let strength = self
            .current_properties
            .float_component(HUMAN_PROPERTY_STRENGTH);
        let energy = target
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY);
        target
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, (energy - strength * 10.0).to_bits());
        true
    }
    /// GAME 0x587bc0 (RVA 0x187bc0) C_human::Do_ShockStart owned select slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:8107-8118): carrying a box
    /// or a dead body is a no-op; otherwise the variant clamps to 0..3 and
    /// the next animation selects LEKNUTI01L plus the variant on a nonzero
    /// native `rnd(2)` draw, LEKNUTI02L plus the variant on zero, staged here
    /// as `draw`. PersonAnim(0.0, true, false) runs, recorded here as the
    /// handoff for the future animation owner. The random source stays
    /// DEFERRED. SCOPE: anim select plus handoff only. DEFERRED with explicit
    /// markers, no new owner here: the PersonAnim/Update/Movement writers of
    /// the word, collision, tick.
    pub fn apply_do_shock_start(&mut self, variant: i32, draw: u32) {
        if self.carrying_box() || self.carrying_dead_body() {
            return;
        }
        let variant = variant.clamp(0, 3);
        self.next_anim_id = if draw != 0 {
            ANIM_PANIKA_LEKNUTI01L + variant
        } else {
            ANIM_PANIKA_LEKNUTI02L + variant
        };
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
    }
    /// GAME 0x57f9a0 (RVA 0x17f9a0) C_human::InventoryTruncate (mafia-re
    /// 113b5b6 game/actors/C_human.cpp:6133-6140): clamp right_hand,
    /// big_weapon and every pocket through the TruncateAmmo leaf. Delegates
    /// to the inventory owner; the gameItemTable owner stays DEFERRED (the
    /// caller supplies `num_game_items`/`ammo_limits`), as do collision and
    /// tick.
    pub fn apply_inventory_truncate(
        &mut self,
        num_game_items: u32,
        ammo_limits: &dyn Fn(u16) -> Option<(u32, u32)>,
    ) {
        self.inventory
            .apply_inventory_truncate(num_game_items, ammo_limits);
    }
    /// GAME 0x5808c0 (RVA 0x1808c0) C_human::Can_EnterToCar OWNED-CAR GUARD
    /// MARKER (mafia-re 113b5b6 game/actors/C_human.cpp:6373, ~54 lines):
    /// only the `if (car) return false;` arm is owned here; a human latched
    /// to a car cannot enter another. True admits to the deferred probes,
    /// false refuses. CONTRACT CEILING: no collision, scene or door owner
    /// exists for the remainder, so the rest stays DEFERRED with explicit
    /// markers and no invented geometry: `GetSeatProperty` (owned as
    /// `car_get_seat_property`; wiring deferred), the 1.3 m side offset and
    /// the ground `TestLineV`/room `TestLineH`/`TestSphereB` probes plus the
    /// `DynSetNextCollOwnerMult` plumbing (collision owner), and the
    /// `test_line` `TestColHierarchy` probe (scene owner).
    #[allow(dead_code)] // Marker-scoped CanEnterToCar guard; production caller not wired yet.
    pub(crate) fn can_enter_to_car_guard(&self) -> bool {
        self.car.is_none()
    }
    /// Staged `C_human::ghost_colls` @0x698 view (mafia-re 113b5b6
    /// game/actors/C_human.h:970-973). Empty at construction; filled from the
    /// `C_entity::ai_ghost` vector (whose Tick refresh stays DEFERRED as
    /// pedestrian AI, GAME 0x508150) and consumed only by
    /// [`HumanState::rebuild_next_coll_owners`].
    pub fn ghost_colls(&self) -> &[HumanDynCollId] {
        &self.ghost_colls
    }
    /// Staged `C_human::next_coll_owners` @0x6a8 view (mafia-re 113b5b6
    /// game/actors/C_human.h:974-976). Empty at construction; rebuilt around
    /// each `TestMoveColl` sweep.
    pub fn next_coll_owners(&self) -> &[HumanDynCollId] {
        &self.next_coll_owners
    }
    /// GAME 0x52f920 (RVA 0x12f920) `ghost_colls` push leaf (mafia-re 113b5b6
    /// game/actors/C_human.h:970-973: `C_entity` puts the ghosts' collisions
    /// here whenever the ghosts change). Marker-only staging: appends one
    /// opaque collision identity. The ghost-vector refresh, the actor/time/
    /// radius bookkeeping (`C_entity::ai_ghost` @0x1268, `ai_ghost_actor`
    /// items) and the pedestrian `C_entity::AI` Tick (GAME 0x508150) stay
    /// DEFERRED with the entity owner.
    pub fn push_ghost_coll(&mut self, coll: HumanDynCollId) {
        self.ghost_colls.push(coll);
    }
    /// GAME 0x507b50 (RVA 0x107b50) `ghost_colls` empty leaf (mafia-re 113b5b6
    /// game/actors/C_human.h:970-973: `C_entity::GameInit` and 0x507b50 empty
    /// it). Marker-only lifecycle: clears the staged vector. The surrounding
    /// `C_entity::GameInit` body (GAME 0x5074d0, `C_human::GameInit` prefix
    /// included) stays DEFERRED; callers threading `GameInit` invoke this to
    /// keep the staging empty.
    pub fn empty_ghost_colls(&mut self) {
        self.ghost_colls.clear();
    }
    /// GAME 0x57cfe0 (RVA 0x17cfe0) `C_human::DynSetNextCollOwnerMult` merge
    /// leaf (mafia-re 113b5b6 game/actors/C_human.cpp:5308-5322, called at
    /// :5048 for the `MovementIntern` ground probe and at :5296 for the
    /// `TestMoveColl` sweep; :5342 `TestMoveCollInOwner` passes `colls` only).
    /// With staged ghosts, clears and refills `next_coll_owners` with `colls`
    /// reversed then `ghost_colls` reversed, exactly matching the original's
    /// two reverse `push_back` loops; without ghosts the original passes
    /// `colls` straight through, so the staging is cleared and left empty as
    /// the marker for "pass `colls` directly". `colls` arrives from the
    /// caller because the `colls`/`num_colls` owner (@0x688/0x690) does not
    /// exist here yet. The `g_collision::DynSetNextCollOwnerMult` call itself
    /// stays with the collision manager (DEFERRED). `is_player` does not enter
    /// this merge; it selects `flags2` in `human_move_coll::test_move_coll_prefix`
    /// (C_human.cpp:5293-5295).
    pub fn rebuild_next_coll_owners(&mut self, colls: &[HumanDynCollId]) {
        self.next_coll_owners.clear();
        if self.ghost_colls.is_empty() {
            return;
        }
        self.next_coll_owners
            .reserve(colls.len() + self.ghost_colls.len());
        for coll in colls.iter().rev() {
            self.next_coll_owners.push(*coll);
        }
        for ghost in self.ghost_colls.iter().rev() {
            self.next_coll_owners.push(*ghost);
        }
    }
    /// Remaining bloody-track steps (mafia-re 113b5b6
    /// game/actors/C_human.h:1003: track_steps @0x6ee).
    pub fn track_steps(&self) -> i16 {
        self.track_steps
    }
    /// Step count the current track started from, fading it (mafia-re 113b5b6
    /// game/actors/C_human.h:1002: track_steps_max @0x6ec).
    pub fn track_steps_max(&self) -> i16 {
        self.track_steps_max
    }
    /// Track texture index (mafia-re 113b5b6 game/actors/C_human.h:1004:
    /// track_texture @0x6f0).
    pub fn track_texture(&self) -> u8 {
        self.track_texture
    }
    /// GAME 0x587d30 (RVA 0x187d30) C_human::cbCollTester marker slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:8167-8181): while game
    /// effects are HIGH or above, restart bloody-footprint tracking (10 steps
    /// of TRACK_TEXTURE_BFOOTPRINT) when no steps remain, then publish the
    /// live count as the fade maximum. The collided object never enters this
    /// slice; collision ownership stays DEFERRED. Animal bodies, the
    /// track-tick consumer (C_human.cpp:821-840), ThrowCocot/TryGoToAssHole
    /// AI/nav and the police effects stay DEFERRED with their owners.
    pub fn cb_coll_tester(&mut self, game_effects: i32) {
        if game_effects >= OPTION_HIGH {
            let mut steps = self.track_steps as u16;
            if steps == 0 {
                steps = 10;
                self.track_texture = TRACK_TEXTURE_BFOOTPRINT;
                self.track_steps = steps as i16;
            }
            self.track_steps_max = steps as i16;
        }
    }
    /// GAME 0x56f440 (RVA 0x16f440) C_human::SaveData (mafia-re
    /// game/actors/C_human.cpp:1312): version byte HUMAN_DATA_VERSION
    /// (6, game/actors/C_human.h:131), human type word, voice word, then the
    /// 64-byte maximum-property bank; 73 bytes total. The C_actor::SaveData
    /// prefix writes nothing and returns true (mafia-re
    /// game/actors/C_actor.cpp:1896). Voice is native `int`
    /// (game/actors/C_human.h:961) written as four bytes with no conversion,
    /// so the bit-preserving u32 encoding is exact. Pairs with
    /// load_source_data's version-6 path. The destructor's StopAnimation(0)
    /// device effect (GAME 0x56f210, C_human.cpp:1275) stays with the frame
    /// owner (ActorWorld/ModelArena): DEFERRED, no new owner filed here.
    #[allow(dead_code)] // RVA-mapped SaveData encoder; production save path not wired yet.
    pub(crate) fn encode_source_data(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(73);
        bytes.push(6);
        bytes.extend_from_slice(&self.human_type_mask.to_le_bytes());
        bytes.extend_from_slice(&self.voice_index.to_le_bytes());
        bytes.extend_from_slice(self.properties.record());
        bytes
    }
    pub(crate) fn clear_resource(&mut self, slot: HumanResourceSlot) {
        match slot {
            HumanResourceSlot::LastAuxiliary => self.last_auxiliary.clear(),
            HumanResourceSlot::SecondAuxiliary => self.second_auxiliary.clear(),
            HumanResourceSlot::FirstAuxiliary => self.first_auxiliary.clear(),
            HumanResourceSlot::Inventory => self.inventory.items.clear(),
            HumanResourceSlot::CustomAnimations => self.custom_animations.clear(),
            HumanResourceSlot::Player => unreachable!("derived player owner"),
        }
    }
    /// Active-collision latch staged by the ActivateColls/DeactivateColls
    /// select slices.
    pub fn colls_active(&self) -> bool {
        self.colls_active
    }
    /// Staged animation steps (Do_ShockDown fills the first two and ends
    /// the third; the Movement player stays DEFERRED).
    pub fn anim_steps(&self) -> &[HumanAnimStep; 5] {
        &self.anim_steps
    }
    /// Current staged-step index written by the Do_ShockDown core.
    pub fn anim_step(&self) -> i32 {
        self.anim_step
    }
    /// Staged fire-action table identity (weapon owner DEFERRED).
    pub fn fire_action(&self) -> FireActionTable {
        self.fire_action
    }
    /// Current fire-action step cleared by ResetWeaponEffects.
    pub fn fire_step(&self) -> i32 {
        self.fire_step
    }
    /// Fire-action step time cleared by ResetWeaponEffects.
    pub fn fire_time(&self) -> i32 {
        self.fire_time
    }
    /// Voice priority word written by the NewScream gate.
    pub fn voice_priority(&self) -> i32 {
        self.voice_priority
    }
    /// Cutscene-recorded staging gating the SetCutsceneLink core.
    pub fn cutscene_recorded(&self) -> bool {
        self.cutscene_recorded
    }
    /// Test/host setter for the cutscene-recorded staging (act_flags owner
    /// DEFERRED).
    pub fn set_cutscene_recorded(&mut self, recorded: bool) {
        self.cutscene_recorded = recorded;
    }
    /// Staged cutscene link written by the SetCutsceneLink core, if any.
    pub fn cutscene_link(&self) -> Option<&HumanCutsceneLink> {
        self.cutscene_link.as_ref()
    }
    /// GAME 0x575fc0 (RVA 0x175fc0) C_human::ActivateColls select slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:3635): seated in a car the
    /// body returns at once with no latch write (None). Otherwise the
    /// active-collision latch sets and each live collision selects
    /// insertion by mode: ALL inserts an upper-flagged coll or any coll
    /// while alive; UPPER inserts an upper-flagged coll while alive; LOWER
    /// inserts a lower-flagged coll while alive. `coll_flags` stages the
    /// live `colls[i]->flags` words in order (NULL entries are the caller's
    /// to drop; the colls array owner stays DEFERRED) and the returned mask
    /// runs in the same order for the collision manager. `mode` stages
    /// HUMAN_COLLS_* verbatim, so an unknown mode inserts nothing, exactly
    /// like the original's switch. SCOPE: latch plus select only. DEFERRED
    /// with explicit markers, no new owner here: every
    /// `gifCollision.DynInsert` call and the colls array owner.
    pub fn apply_activate_colls(
        &mut self,
        in_car: bool,
        mode: i32,
        coll_flags: &[u32],
    ) -> Option<Vec<bool>> {
        if in_car {
            return None;
        }
        self.colls_active = true;
        Some(
            coll_flags
                .iter()
                .map(|flags| match mode {
                    HUMAN_COLLS_ALL => (flags & DYNCOLLF_UPPER) != 0 || self.alive,
                    HUMAN_COLLS_UPPER => (flags & DYNCOLLF_UPPER) != 0 && self.alive,
                    HUMAN_COLLS_LOWER => (flags & DYNCOLLF_LOWER) != 0 && self.alive,
                    _ => false,
                })
                .collect(),
        )
    }
    /// GAME 0x575f60 (RVA 0x175f60) C_human::DeactivateColls select slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:3619): clear the
    /// active-collision latch, then erase every live collision except an
    /// upper-flagged one while `keep_upper` holds. `coll_flags` stages the
    /// live `colls[i]->flags` words in order (NULL entries are the caller's
    /// to drop; the colls array owner stays DEFERRED) and the returned mask
    /// runs in the same order for the collision manager. SCOPE: latch plus
    /// select only. DEFERRED with explicit markers, no new owner here: every
    /// `gifCollision.DynErase`/`InvalidateColl` call and the colls array
    /// owner.
    pub fn apply_deactivate_colls(&mut self, keep_upper: bool, coll_flags: &[u32]) -> Vec<bool> {
        self.colls_active = false;
        coll_flags
            .iter()
            .map(|flags| !(keep_upper && (flags & DYNCOLLF_UPPER) != 0))
            .collect()
    }
    /// GAME 0x587c20 (RVA 0x187c20) C_human::Do_ShockDown owned step slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:8121): carrying a box or a
    /// dead body refuses. Otherwise the variant clamps to 0..2 and fills
    /// the staged steps: step 0 plays `variant * 3 + ANIM_X_PANIKA_DREP_DOLU`
    /// once (unstanced, no flags), step 1 plays `variant * 3 +`
    /// ANIM_X_PANIKA_DREP_STATIV the same way, step 2 ends the steps; then
    /// HUMAN_ACTION_STEPS selects and the step index zeroes. Only the words
    /// the original writes are written (the step waits keep their staged
    /// values). SCOPE: step and action words only. DEFERRED with explicit
    /// markers, no new owner here: the Movement HUMAN_ACTION_STEPS player
    /// and every PersonAnim effect of the steps.
    pub fn apply_do_shock_down(&mut self, variant: i32) {
        if self.carrying_box() || self.carrying_dead_body() {
            return;
        }
        let clamped = variant.clamp(0, 2);
        self.anim_steps[0].anim_id = clamped * 3 + ANIM_X_PANIKA_DREP_DOLU;
        self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
        self.anim_steps[0].stance = false;
        self.anim_steps[0].flags = 0;
        self.anim_steps[1].anim_id = clamped * 3 + ANIM_X_PANIKA_DREP_STATIV;
        self.anim_steps[1].step_type = HUMAN_STEP_ANIM;
        self.anim_steps[1].stance = false;
        self.anim_steps[1].flags = 0;
        self.anim_steps[2].step_type = HUMAN_STEP_END;
        self.action_state = HUMAN_ACTION_STEPS;
        self.anim_step = 0;
    }
    /// GAME 0x573ce0 (RVA 0x173ce0) C_human::ChangeDeadAnim pure select
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:2688): the carried dead's
    /// animation from the carrier's next id masked with ANIM_BASE: walks
    /// map to MrtWalk, backs to MrtBack, sidesteps to MrtLeft/MrtRight,
    /// strafes to MrtStrafL/MrtStrafR, the pickup to MrtNahozeni and the
    /// drop to MrtShozeni, anything else to MrtStat. Returns the animation
    /// file plus the Do_PlayAnim simple/unknown pair (`!loop`, `unknown`):
    /// only the pickup and the drop play once, only the pickup sets the
    /// extra flag. The dead_body/dead_body_human presence gate is the
    /// caller's (carrying_dead_body latch); the dead_body_human Do_PlayAnim
    /// call and every using-object/scene write stay DEFERRED with their
    /// owners.
    pub fn dead_body_anim_for_carrier(carrier_next_anim_id: i32) -> (&'static str, bool, bool) {
        match carrier_next_anim_id & ANIM_BASE {
            ANIM_WALK1 | ANIM_WALKL1 | ANIM_WALKR1 => ("NoseniMrtvolyMrtWalk.I3D", false, false),
            ANIM_BACK1 | ANIM_BACKL1 | ANIM_BACKR1 => ("NoseniMrtvolyMrtBack.I3D", false, false),
            ANIM_LEFT1 => ("NoseniMrtvolyMrtLeft.I3D", false, false),
            ANIM_RIGHT1 => ("NoseniMrtvolyMrtRight.I3D", false, false),
            ANIM_STRAFL1 => ("NoseniMrtvolyMrtStrafL.I3D", false, false),
            ANIM_STRAFR1 => ("NoseniMrtvolyMrtStrafR.I3D", false, false),
            ANIM_NOSENI_MRTVOLY_TOM_NAHOZENI => ("NoseniMrtvolyMrtNahozeni.I3D", true, true),
            ANIM_NOSENI_MRTVOLY_TOM_SHOZENI => ("NoseniMrtvolyMrtShozeni.I3D", true, false),
            _ => ("NoseniMrtvolyMrtStat.I3D", false, false),
        }
    }
    /// GAME 0x58df60 (RVA 0x18df60) C_human::ResetWeaponEffects owned latch
    /// slice (mafia-re 113b5b6 game/actors/C_human.cpp:9998): select the
    /// ready fire-action table and clear the step and its time. SCOPE: the
    /// three fire words only. DEFERRED with explicit markers, no new owner
    /// here: the effect_frame switch over the right-hand item
    /// (GAMEITEM_*, weapon-model owner) and every Shooting/Do_Reload writer
    /// of these words.
    pub fn apply_reset_weapon_effects(&mut self) {
        self.fire_action = FireActionTable::Ready;
        self.fire_step = 0;
        self.fire_time = 0;
    }
    /// GAME 0x584010 (RVA 0x184010) C_human::Can_SpecialStroke claimant
    /// scan (mafia-re 113b5b6 game/actors/C_human.cpp:7190): the tail-first
    /// scan admits the last matching stranger within a metre ahead, turned
    /// away: an
    /// ACTOR_PLAYER/ACTOR_ENTITY claimant in the active state, uncrouched,
    /// ready (alive with a STAND/WALK/CAR action and a non-blocking
    /// animation, the IsReady gate with the candidate's words), whose
    /// energy tops ten times this human's `properties` strength, closer
    /// than 1.0 in squared 3D distance, within 0.3 rad of this human's
    /// facing and over 2.85 rad away from its own facing. The tail-first
    /// order matches the original's reverse global-actor walk, so the LAST
    /// matching slice entry wins; the caller drops this human itself (the
    /// `human != this`
    /// identity). Angles stage S_vector::AngleTo through the local helper
    /// (LS3DF native; the vector owner stays DEFERRED): a zero-length side
    /// yields NaN, which fails both gates exactly like a missed probe. The
    /// active-actor list, the frames and the property banks behind the
    /// staging stay DEFERRED with their owners.
    pub fn find_special_stroke_target(
        &self,
        self_position: [f32; 3],
        candidates: &[SpecialStrokeCandidate],
    ) -> Option<usize> {
        let strength = self.properties.float_component(HUMAN_PROPERTY_STRENGTH);
        candidates.iter().rposition(|candidate| {
            if candidate.actor_type != ACTOR_PLAYER && candidate.actor_type != ACTOR_ENTITY {
                return false;
            }
            if !candidate.active_state || candidate.crouching {
                return false;
            }
            let ready = candidate.alive
                && (candidate.action_state == HUMAN_ACTION_STAND
                    || candidate.action_state == HUMAN_ACTION_WALK
                    || candidate.action_state == HUMAN_ACTION_CAR)
                && !candidate.anim_blocking;
            if !ready {
                return false;
            }
            if strength * 10.0 >= candidate.energy {
                return false;
            }
            let delta = [
                candidate.position[0] - self_position[0],
                candidate.position[1] - self_position[1],
                candidate.position[2] - self_position[2],
            ];
            let dist_sq = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
            if dist_sq >= 1.0 {
                return false;
            }
            vector_angle(delta, self.dir) < 0.3 && vector_angle(delta, candidate.facing) > 2.85
        })
    }
    /// GAME 0x58b470 (RVA 0x18b470) C_human::NewScream owned gate slice
    /// (mafia-re 113b5b6 game/actors/C_human.cpp:9208): the voice says
    /// voices.def's entry `voice_id - 2` in its voice type unless shut up,
    /// voiceless, out of the camera's scream areas, past the voice table,
    /// talked over (a playing voice of at least the stored priority), over
    /// priority 500, or soundless. `scream_areas`/`camera_scream_areas`
    /// stage the ushort words widened (the game owner stays DEFERRED);
    /// `voice_playing` stages `voice->IsPlaying(false)`,
    /// `candidate_priority`/`candidate_sound_present` stage
    /// `gameVoices[index].priority` and its `sounds[voice_type]` word (the
    /// voice-table owner stays DEFERRED). The `voice_id - 2` wraps like the
    /// native uint, so ids below 2 miss the table exactly like the
    /// original. On admission the stored priority takes the candidate
    /// (native uint-to-int wrap preserved) and true returns. SCOPE: gate
    /// plus the priority word only. DEFERRED with explicit markers, no new
    /// owner here: the voice/sound-cache pipeline (SetOn/Open/Loop/LinkTo/
    /// SetSoundType/SetRange/SetVolume and the NOTE queue).
    pub fn apply_new_scream_gate(
        &mut self,
        voice_present: bool,
        scream_areas: u32,
        camera_scream_areas: u32,
        voice_id: u32,
        num_game_voices: u32,
        voice_playing: bool,
        candidate_priority: u32,
        candidate_sound_present: bool,
    ) -> bool {
        if self.shut_up || !voice_present {
            return false;
        }
        if scream_areas & camera_scream_areas == 0 {
            return false;
        }
        let index = voice_id.wrapping_sub(2);
        if index >= num_game_voices {
            return false;
        }
        if voice_playing && candidate_priority <= self.voice_priority as u32 {
            return false;
        }
        if self.voice_priority > 500 {
            return false;
        }
        if !candidate_sound_present {
            return false;
        }
        self.voice_priority = candidate_priority as i32;
        true
    }
    /// GAME 0x578e20 (RVA 0x178e20) C_human::SetCutsceneLink owned staging
    /// slice (mafia-re 113b5b6 game/actors/C_human.cpp:4539): while the
    /// human is not recorded nothing happens and no link is allocated.
    /// While recorded the link is allocated on first use, then marked new
    /// with the kind, the frame placement and the linked actor's frame name
    /// ("" for none). `frame_pos`/`frame_rot` stage `frame->GetPos/GetRot`
    /// and `actor_name` stages the linked `act->frame->GetName()` (both
    /// frame owners stay DEFERRED); the name copies at most
    /// CUTSCENE_LINK_NAME_LEN - 1 bytes plus the terminator, a host bound
    /// for a word the original `strcpy`s without one. The RecordKey
    /// consumer of `is_new` stays DEFERRED. SCOPE: link staging only.
    pub fn apply_set_cutscene_link(
        &mut self,
        kind: i32,
        actor_name: Option<&str>,
        frame_pos: [f32; 3],
        frame_rot: [f32; 4],
    ) {
        if !self.cutscene_recorded {
            return;
        }
        let mut name = [0u8; CUTSCENE_LINK_NAME_LEN];
        if let Some(actor_name) = actor_name {
            let bytes = actor_name.as_bytes();
            let len = bytes.len().min(CUTSCENE_LINK_NAME_LEN - 1);
            name[..len].copy_from_slice(&bytes[..len]);
        }
        match self.cutscene_link.as_mut() {
            Some(link) => {
                link.is_new = true;
                link.kind = kind;
                link.name = name;
                link.pos = frame_pos;
                link.rot = frame_rot;
            }
            None => {
                self.cutscene_link = Some(HumanCutsceneLink {
                    is_new: true,
                    kind,
                    name,
                    pos: frame_pos,
                    rot: frame_rot,
                });
            }
        }
    }
    /// GAME 0x51af20 (RVA 0x11af20) C_human::GetActorSpeed (mafia-re 113b5b6
    /// game/actors/C_human.h:678, inline: "the human's speed, the walk's"):
    /// copy the walk velocity into the caller's speed word. The velocity
    /// writers (Go_*/Movement) stay DEFERRED; this leaf only publishes the
    /// staged word.
    pub fn actor_speed_into(&self, speed: &mut [f32; 3]) {
        *speed = self.velocity;
    }
    /// GAME 0x56b180 (RVA 0x16b180) C_human::AddToCutscene (mafia-re 113b5b6
    /// game/actors/C_human.cpp:42-48): the human files three record kinds
    /// (0x28, 0x2c and 0x38 bytes) and reports true. The recorder call
    /// (`cutscene.AddActor`) stays with the cutscene owner (DEFERRED); this
    /// leaf only stages the three size words plus the constant verdict, in
    /// (sizes, verdict) order.
    pub fn add_to_cutscene(&self) -> ([u32; 3], bool) {
        ([0x28, 0x2c, 0x38], true)
    }
    /// Static C_human::HideLegs no-op (mafia-re 113b5b6
    /// game/actors/C_human.h:672-673; working name, no standalone FUNCTION
    /// and no RVA claimed: hides or shows a driver's legs, but empty on the
    /// PC, so neither the model nor the flag is touched). The model owner is
    /// irrelevant here: there is no body to run.
    pub fn hide_legs_empty(_hide: bool) {}
    /// C_human::NetDirect empty leaf (working name, no RVA claimed:
    /// mafia-re 113b5b6 game/actors/C_human.h:509-510 keeps no out-of-line
    /// body; its calls go to the empty function the linker folded it into,
    /// 0x4ab130, whose RVA 0xab130 the frozen ledger already retains for
    /// another port, so no address is claimed here). The net owner stays
    /// DEFERRED; invoking it stages nothing.
    pub fn net_direct_empty() {}
    /// C_human::UniversalUse empty leaf (working name, no RVA claimed:
    /// mafia-re 113b5b6 game/actors/C_human.h:594-595 and
    /// game/actors/C_human.cpp:10078-10081 keep no out-of-line copy; empty on
    /// the PC, its calls go to the empty function the linker folded it into,
    /// 0x4aabe0, whose RVA 0xaabe0 the frozen ledger already retains, so no
    /// address is claimed here). No use program runs; invoking it stages
    /// nothing.
    pub fn universal_use_empty() {}
    /// GAME 0x57a5f0 (RVA 0x17a5f0) C_human::PoseValidate EXPLICIT
    /// UNSUPPORTED STUB (mafia-re 113b5b6 game/actors/C_human.cpp:4714):
    /// the body is frame-only (`frame->SetPoseBlend(valid ? 1.0 : 0.0)` plus
    /// `frame->Tick(1)`), reads and writes no human state, and both calls
    /// belong to the frame/model owner, which does not exist here. No
    /// verdict is produced and no owner is filed; the stub exists only to
    /// pin the address while the frame owner stays DEFERRED.
    pub fn pose_validate_unsupported(_valid: bool) {}
    /// GAME 0x5802f0 (RVA 0x1802f0) `C_human::Can_DropOutFromCar_Free`
    /// (`C_human.cpp:6330-6365`): checks whether the human can exit `car` on
    /// `seat`'s free side (2.5 m offset along car-local `+x`/`-x`, ground
    /// `TestLineV` probe, and two `TestSphereB` room checks with the car's
    /// own dynamic collision excluded).
    pub fn can_drop_out_from_car_free(
        &mut self,
        ctx: Option<&CarDropOutFreeContext>,
        collision: &mut dyn HumanCollisionProbe,
    ) -> bool {
        let Some(ctx) = ctx else {
            return false;
        };
        if !ctx.seat_valid {
            return false;
        }
        let mut off = [if ctx.seat_right { 2.5 } else { -2.5 }, 0.0, 0.0];
        off = mat4_mul_dir(off, &ctx.car_matrix);
        off[1] = 0.0;
        self.next_coll_owners.clear();
        self.next_coll_owners.push(ctx.car_dyn_coll);
        collision.set_next_coll_owners(&self.next_coll_owners);
        let mut pos = mat4_mul_point(ctx.seat_local_pos, &ctx.car_matrix);
        let flags = DYNCOLLF_HUMAN | DYNCOLLF_UPPER;
        let line_from = vec3_add(vec3_add(pos, off), [0.0, 1.0, 0.0]);
        if let Some(hit) = collision.test_line_v(line_from, [0.0, -2.0, 0.0], flags, 0) {
            pos[1] = hit.pos[1] + 0.7;
        } else {
            pos[1] += 1.0;
        }
        if collision.test_sphere_b(pos, off, 0.3, flags, 0) {
            collision.clear_next_coll_owner();
            return false;
        }
        if collision.test_sphere_b(vec3_add(pos, off), [0.0, 0.3, 0.0], 0.3, flags, 0) {
            collision.clear_next_coll_owner();
            return false;
        }
        collision.clear_next_coll_owner();
        true
    }
    /// GAME 0x5805c0 (RVA 0x1805c0) `C_human::Can_DropOutFromCar`
    /// (`C_human.cpp:6372-6412`): checks whether the human can exit the car
    /// they currently occupy from `seat_override` (defaulting to `self.seat`
    /// when negative), using a 1.2 m frame-relative side offset and excluding
    /// both the human's and the car's dynamic collisions.
    pub fn can_drop_out_from_car(
        &mut self,
        seat_override: i32,
        ctx: &CarDropOutContext<'_>,
        collision: &mut dyn HumanCollisionProbe,
    ) -> bool {
        let effective_seat = if seat_override < 0 {
            self.seat
        } else {
            seat_override
        };
        if self.car.is_none() || effective_seat < 0 {
            return false;
        }
        let seat_idx = effective_seat as usize;
        let seat_right = match ctx.seat_right_for_seat.get(seat_idx) {
            Some(Some(right)) => *right,
            _ => return false,
        };
        let mut off = [if seat_right { 1.2 } else { -1.2 }, 0.0, 0.0];
        off = mat4_mul_dir(off, &ctx.frame_matrix);
        off[1] = 0.0;
        self.next_coll_owners.clear();
        for &coll_id in ctx.human_colls.iter().rev() {
            self.next_coll_owners.push(coll_id);
        }
        self.next_coll_owners.push(ctx.car_dyn_coll);
        collision.set_next_coll_owners(&self.next_coll_owners);
        let mut pos = ctx.frame_world_pos;
        let flags = DYNCOLLF_HUMAN | DYNCOLLF_UPPER;
        let line_from = vec3_add(vec3_add(pos, off), [0.0, 1.0, 0.0]);
        if let Some(hit) = collision.test_line_v(line_from, [0.0, -2.0, 0.0], flags, 0) {
            pos[1] = hit.pos[1] + 0.7;
        } else {
            pos[1] += 1.0;
        }
        if collision.test_sphere_b(pos, off, 0.3, flags, 0) {
            collision.clear_next_coll_owner();
            return false;
        }
        if collision.test_sphere_b(vec3_add(pos, off), [0.0, 0.3, 0.0], 0.3, flags, 0) {
            collision.clear_next_coll_owner();
            return false;
        }
        collision.clear_next_coll_owner();
        true
    }
    /// GAME 0x5706a0 (RVA 0x1706a0) `C_human::SoundsChange`
    /// (`C_human.cpp:1732-1746`): turns off all active human sounds (step,
    /// weapon, reload, pump, voice) immediately, plus the player's horn sound
    /// when `is_player` holds. Returns the number of sounds turned off.
    pub fn apply_sounds_change(
        &self,
        _mode: i32,
        is_player: bool,
        player_horn_sound: Option<SoundKey>,
        backend: &mut dyn HumanSoundControlBackend,
    ) -> usize {
        let mut count = 0usize;
        let handles = [
            self.runtime.step_sound,
            self.runtime.weapon_sound,
            self.runtime.reload_sound,
            self.runtime.pump_sound,
            self.runtime.voice,
        ];
        for handle in handles.into_iter().flatten() {
            backend.set_sound_on(handle, false, true);
            count += 1;
        }
        if is_player {
            if let Some(horn) = player_horn_sound {
                backend.set_sound_on(horn, false, true);
                count += 1;
            }
        }
        count
    }
    /// GAME 0x5877a0 (RVA 0x1877a0) `C_human::InitFFEffects`
    /// (`C_human.cpp:8084-8094`): creates and configures the four human
    /// force-feedback effects (`shot`, `jump`, `hit`, `fall`).
    pub fn init_ff_effects(ff: &mut dyn HumanForceFeedbackBackend) -> HumanForceFeedbackHandles {
        let shot = ff.create_effect(FF_CONSTANT_FORCE, 0.0, 120_000, 1.0, 30, true);
        ff.set_constant_force(shot, 1.0);
        let jump = ff.create_effect(FF_SINE, std::f32::consts::PI, 500_000, 1.0, 20, true);
        ff.set_periodic_force(jump, 1.0, 0.0, 0, 500_000);
        let hit = ff.create_effect(FF_CONSTANT_FORCE, 0.0, 200_000, 1.0, 50, true);
        ff.set_constant_force(hit, 1.0);
        let fall = ff.create_effect(FF_RAMP_FORCE, 0.0, 400_000, 1.0, 40, true);
        ff.set_ramp_force(fall, 1.0, -1.0);
        HumanForceFeedbackHandles {
            shot,
            jump,
            hit,
            fall,
        }
    }
    /// GAME 0x587880 (RVA 0x187880) `C_human::DoneFFEffects`
    /// (`C_human.cpp:8097-8103`): deletes the four human force-feedback
    /// effects in creation order (`shot`, `jump`, `hit`, `fall`).
    pub fn done_ff_effects(
        handles: HumanForceFeedbackHandles,
        ff: &mut dyn HumanForceFeedbackBackend,
    ) {
        ff.delete_effect(handles.shot);
        ff.delete_effect(handles.jump);
        ff.delete_effect(handles.hit);
        ff.delete_effect(handles.fall);
    }
    /// GAME 0x570570 (RVA 0x170570) `C_human::Death` (`C_human.cpp:1694-1719`):
    /// zeroes velocities and ramp, drops shadow, null-rotates poses, deactivates
    /// collisions, clears extended anim, removes human from police, switches
    /// player camera to death, drops base lightness, unlocks locked cars, and
    /// latches `dead = true`.
    pub fn death(&mut self, backend: &mut dyn HumanDeathBackend) {
        self.velocity = [0.0; 3];
        self.runtime.last_velocity = [0.0; 3];
        self.runtime.velocity_ramp = 0.0;
        backend.del_human_shadow();
        self.runtime.shadow_frame = None;
        self.pose_null_rotate();
        self.colls_active = false;
        self.runtime.colls_active = false;
        backend.deactivate_colls(true);
        self.del_extended_anim_calls = self.del_extended_anim_calls.wrapping_add(1);
        self.del_extended_anim_blend = Some(4.0);
        backend.del_extended_anim(4.0);
        backend.shvestky_del_person();
        if backend.is_player() {
            backend.camera_set_mode(CAMERA_DEATH, true);
        }
        if self.base_frame.is_some() {
            backend.lightness_del();
        }
        if let Some(locked_car) = self.runtime.locked_car.take() {
            backend.unlock_car(locked_car);
        }
        if let Some(locked_vehicle) = self.runtime.locked_vehicle.take() {
            backend.unlock_vehicle(locked_vehicle);
        }
        self.runtime.dead = true;
    }

    /// GAME 0x570660 (RVA 0x170660) `C_human::Extern_AI_Update`
    /// (`C_human.cpp:1722-1728`): ticks the animation machine while active,
    /// ticks the frame for `time_ms`, and updates dynamic collisions.
    pub fn extern_ai_update(&mut self, time_ms: u32, backend: &mut dyn HumanExternAiUpdateBackend) {
        if backend.anim_machine_is_active() {
            backend.anim_machine_tick(time_ms);
        }
        backend.frame_tick(time_ms);
        backend.update_dyn_coll();
    }

    /// GAME 0x5716d0 (RVA 0x1716d0) `C_human::Intern_UseCar(bool)`
    /// (`C_human.cpp:2093-2178`): finishes entering a car seat from `using_car`
    /// or finishes exiting a car back to on-foot state.
    pub fn intern_use_car_flag(
        &mut self,
        entering: bool,
        backend: &mut dyn HumanInternUseCarFlagBackend,
    ) {
        if entering {
            let Some(car) = self.using_car else {
                self.vehicle_action = 0;
                return;
            };
            self.next_anim_id = if self.seat == 0 {
                if backend.car_is_formula(car) {
                    ANIM_FORMULE_STATIV
                } else {
                    ANIM_AUTO_RIDIC_STATIV
                }
            } else {
                ANIM_AUTO_SPOL_STATIV
            };
            backend.person_anim(0.0, true, false);
            self.runtime.car_stance_time = 250;
            self.runtime.car_stance = HUMAN_CARSTANCE_SEATED;
            self.runtime.no_fuel_car = 0;
            self.car = Some(car);
            if self.seat == 0 {
                if self.runtime.actor_type != ACTOR_PLAYER {
                    backend.car_enable_sounds(car, false);
                    backend.car_set_engine_on(car, true, false);
                    backend.car_enable_sounds(car, true);
                }
                backend.car_set_speed_limit(car, if self.speed_limiter { 16 } else { 1000 });
            }
            backend.car_lock_vehicle(car, false);
            backend.car_set_enter_protect1(car, self.seat, true);
            self.dir = [0.0, 0.0, 1.0];
            let seat_pos = backend.car_seat_pos(car, self.seat);
            self.runtime.pos = seat_pos;
            backend.frame_set_pos_dir_update_and_link(seat_pos, self.dir, car);
            self.action_state = HUMAN_ACTION_CAR;
            if backend.is_player() {
                backend.player_enter_car_setup(car, self.seat, self.speed_limiter);
            }
            backend.police_move_person(None);
            self.using_car = None;
            backend.hide_legs(true);
            self.vehicle_action = 0;
            if self.runtime.next_car_action != 0 {
                self.runtime.car_action_time = 250;
                self.runtime.next_car_action = self
                    .runtime
                    .next_car_action
                    .wrapping_add(HUMAN_CAR_ACTION_DUE);
            }
        } else {
            let old_car = self.using_car;
            self.using_car = None;
            self.car = None;
            if let Some(c) = old_car {
                backend.car_set_enter_protect1(c, self.seat, true);
            }
            if backend.game_initialized() {
                self.runtime.shadow_frame = backend.add_human_shadow();
            }
            if backend.is_player() {
                backend.player_exit_car_cleanup();
            }
            let dropped = backend.inventory_set_in_car_false_dropped(&mut self.inventory);
            if !dropped.is_empty() {
                backend.drop_out_items(&dropped);
            }
            backend.change_weapon_model();
            if let Some(wm) = self.runtime.weapon_model {
                backend.set_weapon_model_on(wm, true);
            }
            if let Some(wm2) = self.runtime.weapon_model2 {
                backend.set_weapon_model_on(wm2, true);
            }
            self.runtime.fall = 0.1;
            self.vehicle_action = 0;
        }
    }

    /// GAME 0x571b90 (RVA 0x171b90) `C_human::Intern_UseRailway`
    /// (`C_human.cpp:2184-2253`): transforms position/direction and animation
    /// machine matrix into or out of a rail vehicle wagon, updates dynamic
    /// collisions, camera links, entries, police state, shadow and rain dummy.
    pub fn intern_use_railway(
        &mut self,
        entering: bool,
        backend: &mut dyn HumanInternUseRailwayBackend,
    ) {
        if entering {
            let Some(rail) = self.using_car else {
                self.vehicle_action = 0;
                return;
            };
            self.car = Some(rail);
            self.using_car = None;
            let wagon_mat = backend.wagon_matrix(rail, self.wagon);
            let inv = mat4_inverse(&wagon_mat).unwrap_or_else(mat4_identity);
            self.runtime.pos = mat4_mul_point(self.runtime.pos, &inv);
            self.dir = mat4_mul_dir(self.dir, &inv);
            backend.frame_link_to_wagon(rail, self.wagon);
            backend.frame_set_pos_dir_update(self.runtime.pos, self.dir);
            if backend.game_initialized() {
                for slot in (0..self.runtime.coll_objects.len()).rev() {
                    if self.runtime.coll_objects[slot].is_some() {
                        backend.dyn_get_in_railway(slot, rail, self.wagon);
                    }
                }
            }
            backend.anim_machine_recompile_matrix(&inv);
            if backend.is_player() {
                backend.camera_link_wagon(rail, self.wagon);
                backend.rail_swap_entries(rail, true);
            }
            backend.rail_unlock(rail);
            backend.police_move_person(None);
            backend.rail_set_rain_dummy(rail, self.wagon, true);
        } else {
            let Some(rail) = self.car else {
                self.using_car = None;
                self.vehicle_action = 0;
                return;
            };
            self.car = None;
            self.using_car = None;
            let wagon_mat = backend.wagon_matrix(rail, self.wagon);
            let (local_pos, local_dir) = backend.frame_local_pos_dir();
            self.runtime.pos = mat4_mul_point(local_pos, &wagon_mat);
            self.dir = mat4_mul_dir(local_dir, &wagon_mat);
            backend.frame_set_pos_dir_update(self.runtime.pos, self.dir);
            backend.frame_link_to_primary_sector();
            if self.base_frame.is_some() {
                if let Some(base_pos) = backend.base_frame_world_pos() {
                    backend.scene_set_frame_sector_pos(base_pos);
                }
            }
            backend.anim_machine_recompile_matrix(&wagon_mat);
            if backend.game_initialized() {
                for slot in (0..self.runtime.coll_objects.len()).rev() {
                    if self.runtime.coll_objects[slot].is_some() {
                        backend.dyn_get_out_railway(slot, rail, self.wagon);
                    }
                }
                self.runtime.shadow_frame = backend.add_human_shadow();
            }
            if backend.is_player() {
                backend.camera_unlink();
                backend.rail_swap_entries(rail, false);
                if !backend.camera_is_inside_view() {
                    backend.frame_set_on(true);
                }
            }
            backend.rail_unlock(rail);
            backend.police_move_person(Some(rail));
            backend.rail_set_rain_dummy(rail, self.wagon, false);
        }
        self.vehicle_action = 0;
    }

    /// GAME 0x5721b0 (RVA 0x1721b0) `C_human::_intern_UseCarTruck`
    /// (`C_human.cpp:2259-2319`): mounts onto or dismounts from a truck bed
    /// (`seat = -1`), moving collisions, shadow, camera, police state and
    /// settling into `HUMAN_ACTION_STAND`.
    pub fn intern_use_car_truck(
        &mut self,
        truck: Option<ActorReferenceId>,
        entering: bool,
        backend: &mut dyn HumanInternUseCarTruckBackend,
    ) {
        let Some(truck) = truck else {
            return;
        };
        if !backend.can_use_truck(truck) || self.carrying_box() || self.carrying_dead_body() {
            return;
        }
        if entering {
            self.using_car = None;
            self.car = Some(truck);
            self.seat = HUMAN_SEAT_NONE;
            let (truck_pos, truck_dir) = backend.truck_pos_dir(truck);
            self.runtime.pos = truck_pos;
            self.dir = truck_dir;
            backend.frame_link_to_truck(truck);
            backend.frame_set_pos_dir_update(self.runtime.pos, self.dir);
            backend.truck_dc_add_person(truck);
            if backend.game_initialized() {
                for slot in (0..self.runtime.coll_objects.len()).rev() {
                    if self.runtime.coll_objects[slot].is_some() {
                        backend.dyn_get_in_truck(slot, truck);
                    }
                }
                backend.del_human_shadow();
                self.runtime.shadow_frame = None;
            }
            backend.anim_machine_reset();
            if backend.is_player() {
                backend.camera_link_truck(truck);
                backend.camera_set_mode(CAMERA_P_BEHIND_TRUCK, true);
            }
            backend.police_move_person(None);
            self.runtime.last_velocity = [0.0; 3];
            self.runtime.velocity_ramp = 0.0;
            self.action_state = HUMAN_ACTION_STAND;
        } else if self.car == Some(truck) {
            self.car = None;
            self.using_car = None;
            let nav_local = backend.truck_nav_exit_pos(truck, 0.5);
            let truck_mat = backend.truck_matrix(truck);
            self.runtime.pos = mat4_mul_point(nav_local, &truck_mat);
            self.dir = backend.truck_world_dir(truck);
            let _ = ground_delta_nodyn_y(self.runtime.pos, backend);
            backend.frame_link_to_primary_sector();
            backend.frame_set_pos_dir_update(self.runtime.pos, self.dir);
            backend.truck_dc_del_person(truck);
            if backend.game_initialized() {
                for slot in (0..self.runtime.coll_objects.len()).rev() {
                    if self.runtime.coll_objects[slot].is_some() {
                        backend.dyn_get_out_truck(slot, truck);
                    }
                }
                self.runtime.shadow_frame = backend.add_human_shadow();
            }
            if backend.is_player() {
                backend.camera_unlink();
            }
            backend.police_move_person(Some(truck));
            self.runtime.last_velocity = [0.0; 3];
            self.runtime.velocity_ramp = 0.0;
            self.action_state = HUMAN_ACTION_STAND;
        }
        self.vehicle_action = 0;
    }

    /// GAME 0x572530 (RVA 0x172530) `C_human::ThrowFromCarTruck`
    /// (`C_human.cpp:2325-2355` + inline `HitFall` `C_human.cpp:4332-4386`):
    /// ejects a human riding in a truck bed (`seat == -1`), applies crash
    /// damage (killing/dropping weapon if energy drops below 0.01), and enters
    /// the directional `HitFall` step sequence.
    pub fn throw_from_car_truck(
        &mut self,
        throw_dir: [f32; 3],
        damage: f32,
        backend: &mut dyn HumanThrowFromCarTruckBackend,
    ) {
        if !damage.is_finite() {
            return;
        }
        let Some(truck) = self.car else {
            return;
        };
        if !backend.actor_is_car(truck) || self.seat != HUMAN_SEAT_NONE {
            return;
        }
        self.car = None;
        self.using_car = None;
        backend.frame_link_to_primary_sector_upd();
        let (pos, dir) = backend.frame_local_pos_dir();
        self.runtime.pos = pos;
        self.dir = dir;
        backend.truck_dc_del_person(truck);
        if backend.game_initialized() {
            for slot in (0..self.runtime.coll_objects.len()).rev() {
                if self.runtime.coll_objects[slot].is_some() {
                    backend.dyn_get_out_truck(slot, truck);
                }
            }
            self.runtime.shadow_frame = backend.add_human_shadow();
        }
        if backend.is_player() {
            backend.camera_unlink();
        }
        backend.police_move_person(Some(truck));
        let new_energy = self
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY)
            - damage;
        if new_energy < 0.01 {
            backend.death_human_talk();
            self.current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, 0.0f32.to_bits());
            self.alive = false;
            backend.do_weapon_drop();
            backend.free_hand();
        } else {
            self.current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, new_energy.to_bits());
        }
        // Inline HitFall(throw_dir, HIT_PART_BODY)
        self.anim_id = 0;
        let d = [throw_dir[0], 0.0, throw_dir[2]];
        let angle = vec3_angle_to(d, self.dir);
        let pi = std::f32::consts::PI;
        if angle.is_finite() && angle < pi * 0.25 {
            self.dir = d;
            self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
            self.anim_steps[0].anim_id = if self.alive {
                ANIM_SMRT_PAD_DOPREDU_C
            } else if backend.rnd(2) != 0 {
                ANIM_SMRT_PAD_DOPREDU_A
            } else {
                ANIM_SMRT_PAD_DOPREDU_B
            };
            self.anim_steps[0].stance = false;
            self.anim_steps[0].flags = 0;
            self.anim_steps[1].step_type = HUMAN_STEP_END;
        } else {
            if angle.is_finite() && angle > pi * 0.75 {
                self.dir = [-d[0], -d[1], -d[2]];
                self.anim_steps[0].anim_id = ANIM_SMRT_PAD_DOZADU;
            } else if angle_to_2d([self.dir[0], self.dir[2]], [d[0], d[2]]) > 0.0 {
                self.anim_steps[0].anim_id = ANIM_SMRT_PAD_VLEVO;
                self.dir = [d[2], d[1], -d[0]];
            } else {
                self.anim_steps[0].anim_id = ANIM_SMRT_PAD_VPRAVO;
                self.dir = [-d[2], d[1], d[0]];
            }
            self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
            self.anim_steps[0].stance = false;
            self.anim_steps[0].flags = 0;
            self.anim_steps[1].step_type = HUMAN_STEP_ANIM;
            self.anim_steps[1].stance = false;
            self.anim_steps[1].flags = 0;
            self.anim_steps[1].anim_id = if self.alive {
                ANIM_SMRT_PAD_END_VSTAVANI
            } else if backend.rnd(2) != 0 {
                ANIM_SMRT_PAD_END_A
            } else {
                ANIM_SMRT_PAD_END_B
            };
            self.anim_steps[2].step_type = HUMAN_STEP_END;
        }
        self.dir = vec3_normalize(self.dir);
        backend.frame_set_dir_update(self.dir);
        self.action_state = HUMAN_ACTION_STEPS;
        self.anim_step = 0;
        backend.movement_1();
        if self.alive {
            let draw = backend.rnd(7);
            backend.new_scream(draw.wrapping_add(VOICE_HIT));
        } else {
            let draw = backend.rnd(2);
            backend.new_scream(draw.wrapping_add(VOICE_DEATH));
        }
    }

    /// GAME 0x5757c0 (RVA 0x1757c0) `C_human::GameDone`
    /// (`C_human.cpp:3432-3582`): full actor teardown — detaches truck
    /// collisions, restores original model, releases clip/using-objects/poses/
    /// sounds/weapons/hand targets, clears custom move animations, and restores
    /// any converted pedestrian traffic element.
    pub fn human_game_done(&mut self, backend: &mut dyn HumanGameDoneBackend) {
        if let Some(car) = self.car {
            if backend.car_is_truck(car) && self.seat == HUMAN_SEAT_NONE {
                for slot in (0..self.runtime.coll_objects.len()).rev() {
                    if self.runtime.coll_objects[slot].is_some() {
                        backend.dyn_get_out_truck(slot, car);
                    }
                }
            }
        }
        if let Some(orig) = self.runtime.orig_model.take() {
            backend.intern_change_model(&orig, true);
        }
        backend.hide_legs(false);
        if let Some(clip) = self.runtime.hand_clip.take() {
            backend.unlink_and_release_frame(clip);
        }
        backend.del_using_object(0);
        backend.del_using_object(1);
        self.runtime.using_objects = [None, None];
        let old_pos = self.runtime.pos;
        let old_dir = self.dir;
        backend.actor_game_done();
        if self.base_frame.is_some() {
            backend.lightness_del();
        }
        backend.del_human_shadow();
        self.runtime.shadow_frame = None;
        backend.anim_machine_stop_anims();
        let had_frame = backend.has_frame();
        if had_frame {
            backend.frame_set_on(true);
            if !self.runtime.traffic_frame {
                backend.scene_add_frame();
            }
            backend.release_main_frame();
        }
        if had_frame {
            let bone_names = ["back1", "back2", "neck"];
            for (slot, bone) in bone_names.iter().enumerate() {
                if let Some(pose) = self.runtime.poses[slot].take() {
                    backend.detach_and_release_pose(bone, pose);
                }
            }
        }
        backend.erase_dyn_colls();
        self.runtime.coll_objects = [None, None];
        self.runtime.coll_frames = [None, None];
        self.runtime.colls_active = false;
        self.colls_active = false;
        if let Some(s) = self.runtime.step_sound.take() {
            backend.stop_and_release_sound(s);
        }
        if let Some(s) = self.runtime.weapon_sound.take() {
            backend.stop_and_release_sound(s);
        }
        if let Some(s) = self.runtime.reload_sound.take() {
            backend.stop_and_release_sound(s);
        }
        if let Some(s) = self.runtime.pump_sound.take() {
            backend.stop_and_release_sound(s);
        }
        if let Some(s) = self.runtime.voice.take() {
            backend.stop_and_release_sound(s);
        }
        backend.clear_notify_callback();
        self.runtime.notify_frame = None;
        if let Some(wm) = self.runtime.weapon_model.take() {
            backend.unlink_and_release_model(wm);
        }
        if let Some(wm2) = self.runtime.weapon_model2.take() {
            backend.unlink_and_release_model(wm2);
        }
        if let Some(t) = self.runtime.left_hand_target.take() {
            backend.unlink_and_release_frame(t);
        }
        if let Some(t) = self.runtime.right_hand_target.take() {
            backend.unlink_and_release_frame(t);
        }
        if let Some(te) = self.target_e {
            backend.relink_target_to_frame(te);
        }
        if let Some(tn) = self.target_n {
            backend.relink_target_to_frame(tn);
        }
        self.runtime.move_anims.clear();
        if self.runtime.traffic_element.is_some() || self.runtime.traffic_frame {
            if !backend.is_game_done() {
                if let Some(elem) = self.runtime.traffic_element {
                    backend.restore_traffic_element(elem, old_pos, old_dir);
                }
            }
            if self.runtime.traffic_frame {
                backend.release_main_frame();
            }
            self.runtime.traffic_element = None;
            self.runtime.traffic_frame = false;
        }
    }

    /// GAME 0x584620 (RVA 0x184620) `C_human::Shooting` (`C_human.cpp:7402-7562`
    /// plus inline `ShootingInCar` `C_human.cpp:7326-7388`): fires the right-hand
    /// weapon once the fire table settles, handling car-seat side shots,
    /// grenade-gun cheat, spread cone, sniper/railway camera origin, wagon hit,
    /// pellets, recoil, ammo consumption, pump/Colt effects, sound and fire anim.
    pub fn shooting(&mut self, backend: &mut dyn HumanShootingBackend) {
        if !backend.fire_step_is_end(self.fire_action, self.fire_step) {
            return;
        }
        if self.changing_weapon {
            backend.change_weapon_model();
        }
        let (loaded, spare) = self.inventory.get_ammo();
        if loaded == 0 {
            if self.runtime.actor_type == ACTOR_PLAYER && spare != 0 {
                backend.do_reload();
            }
            return;
        }
        if self.runtime.shot_frame.is_none() {
            return;
        }
        let in_car_seat = match self.car {
            Some(c) => backend.actor_is_car(c) && self.seat != HUMAN_SEAT_NONE,
            None => false,
        };
        if in_car_seat {
            let Some(car) = self.car else {
                return;
            };
            if self.runtime.car_stance_time < 0 && self.runtime.car_stance == HUMAN_CARSTANCE_AIMED
            {
                if let Some(target) = self.fire_target {
                    self.runtime.throw_dir = backend.fire_target_world_pos(target);
                }
                let shot_pos = backend.shot_frame_world_pos();
                let d = vec3_sub(self.runtime.throw_dir, shot_pos);
                let frame_dir = backend.frame_world_dir();
                if !d.iter().all(|v| v.is_finite()) || !frame_dir.iter().all(|v| v.is_finite()) {
                    return;
                }
                let mut angle = angle_to_2d([frame_dir[0], frame_dir[2]], [d[0], d[2]]);
                if !angle.is_finite() {
                    return;
                }
                if !backend.car_is_seat_left(car, self.seat) {
                    angle = -angle;
                }
                if angle < 0.0 {
                    return;
                }
                let weapon = backend.weapon_def();
                if !weapon.range.is_finite() || !weapon.power.is_finite() {
                    return;
                }
                if self.weapon_displaced {
                    backend.repair_weapon_position();
                }
                if backend.shvestky_active() {
                    backend.shvestky_firing();
                }
                self.runtime.last_fire_time = backend.game_time();
                let n = vec3_normalize(d);
                let up0 = [n[2], n[1], -n[0]];
                let side = vec3_cross(n, up0);
                let up = vec3_cross(side, n);
                let a = backend.rnd_float() * (std::f32::consts::PI * 2.0);
                let shooting_skill = self
                    .current_properties
                    .float_component(HUMAN_PROPERTY_SHOOTING);
                let r = if self.runtime.actor_type == ACTOR_PLAYER {
                    backend.rnd_float() * (1.0 - weapon.accuracy * shooting_skill)
                } else {
                    backend.rnd_float() * (1.0 - weapon.accuracy * shooting_skill * 0.95)
                };
                let (s, c) = a.sin_cos();
                let spread_dir =
                    vec3_add(vec3_add(n, vec3_scale(side, s * r)), vec3_scale(up, c * r));
                let shot_dir = vec3_scale(vec3_normalize(spread_dir), weapon.range);
                backend.new_shoot(shot_pos, shot_dir, weapon.power, self.runtime.muzzle, 1);
                self.runtime.shots += 1.0;
                self.runtime.velocity_ramp *= 0.3;
                if backend.is_player() {
                    backend.player_shoot_de_aimed();
                }
                self.fire_action = weapon.fire_table;
                self.fire_step = 0;
                self.fire_time = 0;
                backend.inventory_vystrel(&mut self.inventory);
                if i32::from(self.inventory.right_hand().item_id()) == GAMEITEM_SHOTGUN
                    && self.inventory.get_ammo().0 == 0
                    && backend.inventory_muze_nabit_jeden(&self.inventory)
                {
                    self.loading_shells = true;
                }
                if backend.is_player() {
                    backend.ff_shot();
                }
                if let Some(ws) = self.runtime.weapon_sound {
                    backend.weapon_sound_fire(ws, [0.0, 1.0, 0.0], true);
                }
            }
            return;
        }

        if self.weapon_displaced {
            backend.repair_weapon_position();
        }
        self.runtime.idle_time = backend.rnd(5000).wrapping_add(5000) as i32;
        self.runtime.breath_time = -1;
        let anim_base = self.anim_id & ANIM_BASE;
        if (ANIM_BREATH01B..=ANIM_BREATH01D).contains(&anim_base) {
            self.fire_action = FireActionTable::Aimed;
            self.fire_step = 0;
            return;
        }
        let right_id = self.inventory.right_hand().item_id();
        if right_id == GAMEITEM_SW_MAGNUM && (backend.game_cheats() & GAMEF_GRENADE_GUN) != 0 {
            let shot_pos = backend.shot_frame_world_pos();
            let d_norm = vec3_normalize(vec3_sub(self.runtime.throw_dir, shot_pos));
            let spawn_pos = vec3_add(d_norm, shot_pos);
            let vel = vec3_scale(d_norm, 50.0);
            backend.spawn_grenade_shot(spawn_pos, vel);
            let weapon = backend.weapon_def();
            self.fire_action = weapon.fire_table;
            self.fire_step = 0;
            self.fire_time = 0;
            return;
        }
        if let Some(target) = self.fire_target {
            self.runtime.throw_dir = backend.fire_target_world_pos(target);
        }
        let shot_pos = backend.shot_frame_world_pos();
        let d = vec3_sub(self.runtime.throw_dir, shot_pos);
        let frame_dir = backend.frame_world_dir();
        if !d.iter().all(|v| v.is_finite()) || !frame_dir.iter().all(|v| v.is_finite()) {
            return;
        }
        let dir_angle = vec3_angle_to(d, frame_dir);
        if dir_angle.is_finite() && dir_angle > std::f32::consts::FRAC_PI_2 && !self.note_fire {
            return;
        }
        let weapon = backend.weapon_def();
        if !weapon.range.is_finite() || !weapon.power.is_finite() {
            return;
        }
        if backend.shvestky_active() {
            backend.shvestky_firing();
        }
        self.runtime.last_fire_time = backend.game_time();
        let n = vec3_normalize(d);
        let up0 = [n[2], n[1], -n[0]];
        let side = vec3_cross(n, up0);
        let up = vec3_cross(side, n);
        let a = backend.rnd_float() * (std::f32::consts::PI * 2.0);
        let mut acc = weapon.accuracy;
        if backend.is_player() {
            acc = 1.0 - backend.player_recoil() * (1.0 - acc);
        }
        let shooting_skill = self
            .current_properties
            .float_component(HUMAN_PROPERTY_SHOOTING);
        let r = backend.rnd_float() * (1.0 - acc * shooting_skill);
        let (s, c) = a.sin_cos();
        let spread_dir = vec3_add(vec3_add(n, vec3_scale(side, s * r)), vec3_scale(up, c * r));
        let shot_dir = vec3_scale(vec3_normalize(spread_dir), weapon.range);
        let in_railway = match self.car {
            Some(c_ref) => backend.actor_is_railway(c_ref),
            None => false,
        };
        let from_pos = if backend.is_player() && (self.sniper_mode || in_railway) {
            backend.active_camera_world_pos()
        } else {
            shot_pos
        };
        let count = if (weapon.flags & ITEMF_CLOSE_RANGE) != 0 {
            10
        } else {
            1
        };
        let wagon_blocked = match self.car {
            Some(rail) if in_railway => {
                backend.railway_hit_wagon(rail, self.wagon, shot_dir, from_pos, weapon.power)
            }
            _ => false,
        };
        if !wagon_blocked {
            backend.new_shoot(from_pos, shot_dir, weapon.power, self.runtime.muzzle, count);
            if self.car.is_none() && backend.game_effects_option() >= OPTION_HIGH as u32 {
                backend.add_shoot_light(from_pos, 7.0, 50, 0);
            }
        }
        self.runtime.shots += count as f32;
        self.runtime.velocity_ramp *= 0.3;
        if backend.is_player() {
            backend.player_shoot_de_aimed();
        }
        self.fire_action = weapon.fire_table;
        self.fire_step = 0;
        self.fire_time = 0;
        backend.inventory_vystrel(&mut self.inventory);
        self.reload_forced = false;
        let post_id = self.inventory.right_hand().item_id();
        if i32::from(post_id) == GAMEITEM_SHOTGUN {
            if self.inventory.get_ammo().0 != 0 {
                self.runtime.pump_time = 500;
            } else if backend.inventory_muze_nabit_jeden(&self.inventory) {
                self.loading_shells = true;
            }
        }
        if i32::from(post_id) == GAMEITEM_COLT_1911 {
            if self.inventory.get_ammo().0 != 0 {
                backend.start_weapon_effect(WEAPON_EFFECT_SHOT);
            } else {
                backend.start_weapon_effect(WEAPON_EFFECT_LAST_SHOT);
            }
        }
        if backend.is_player() {
            backend.ff_shot();
        }
        if let Some(ws) = self.runtime.weapon_sound {
            let sound_pos = if let Some(c_ref) = self.car {
                if backend.actor_is_car(c_ref) && self.seat == HUMAN_SEAT_NONE {
                    [0.0, 1.2, 2.0]
                } else if self.crouching {
                    [0.0, 0.6, 1.0]
                } else {
                    [0.0, 1.3, 1.0]
                }
            } else if self.crouching {
                [0.0, 0.6, 1.0]
            } else {
                [0.0, 1.3, 1.0]
            };
            backend.weapon_sound_fire(ws, sound_pos, false);
        }
        let (post_loaded, post_spare) = self.inventory.get_ammo();
        if post_id != 0 && post_loaded == 0 && post_spare != 0 {
            self.reload_effects = true;
        }
        if self.crouching && post_id == GAMEITEM_THOMPSON {
            return;
        }
        let gun = weapon.fire_anim;
        let walk = self.anim_id & ANIM_BASE;
        let strafe = walk == ANIM_STRAFL1 || walk == ANIM_STRAFR1;
        let anim_name = if self.crouching {
            if (gun == GUN_ANIM_RIFLE
                || gun == GUN_ANIM_THOMPSON as i32
                || gun == GUN_ANIM_SAWED_OFF)
                && strafe
            {
                format!("gun0{gun} drep Fire Straf.i3d")
            } else {
                format!("gun0{gun} drep Fire.i3d")
            }
        } else if (gun == GUN_ANIM_RIFLE
            || gun == GUN_ANIM_THOMPSON as i32
            || gun == GUN_ANIM_SAWED_OFF
            || gun == GUN_ANIM_SHOTGUN)
            && strafe
        {
            format!("gun0{gun} stoj Fire Straf.i3d")
        } else {
            format!("gun0{gun} stoj Fire.i3d")
        };
        backend.play_fire_extended_anim(&anim_name);
    }

    /// GAME 0x58b8d0 (RVA 0x18b8d0) `C_human::RecompileDeathPos`
    /// (`C_human.cpp:9369-9476`): evaluates the death animation's final bone
    /// pose (`neck`, `r_foot`, `l_foot`, `base`), runs `settle_on_ground`,
    /// `push_out_of_walls`, and `slide_off_edge` on a dummy frame, records
    /// `death_pos`/`death_move`/`death_length`, and aligns the human frame.
    pub fn recompile_death_pos(&mut self, backend: &mut dyn HumanRecompileDeathPosBackend) {
        self.runtime.death_pos_set = true;
        let anim_name = self
            .runtime
            .move_anims
            .iter()
            .rev()
            .find(|slot| slot.id == self.anim_id)
            .map(|slot| slot.name.clone())
            .or_else(|| backend.lookup_anim_name(self.anim_id));
        let mut anim_loaded = false;
        if let Some(mut name) = anim_name {
            if let Some(q_idx) = name.find('?') {
                let side = if self.runtime.anim_left { "L" } else { "R" };
                name.replace_range(q_idx..q_idx + 1, side);
            }
            if let Some(end_time) = backend.load_and_pose_last_frame(&name) {
                let end = end_time.saturating_sub(1);
                self.runtime.death_length = (end / 3) as i32;
                anim_loaded = true;
            }
        }
        let mut pts = [[0.0f32; 3]; 4];
        let mut ok = true;
        let bone_names = ["neck", "r_foot", "l_foot", "base"];
        for (idx, bone) in bone_names.iter().enumerate() {
            if let Some(wp) = backend.child_world_pos(bone) {
                pts[idx] = wp;
            } else {
                ok = false;
            }
        }
        let inv_world = mat4_inverse(&backend.frame_world_matrix()).unwrap_or_else(mat4_identity);
        for pt in pts.iter_mut() {
            *pt = mat4_mul_point(*pt, &inv_world);
        }
        if anim_loaded {
            backend.stop_last_frame_channel();
        }
        let frame_pos = backend.frame_pos();
        self.runtime.death_pos = frame_pos;
        self.runtime.death_move = [0.0; 3];
        self.runtime.death_time = 0;
        if ok {
            let frame_rot = backend.frame_rot();
            let mut rot_mat = mat4_set_rot(frame_rot);
            rot_mat[3][0] = frame_pos[0];
            rot_mat[3][1] = frame_pos[1];
            rot_mat[3][2] = frame_pos[2];
            let mut dummy = DeathFrameState {
                pos: frame_pos,
                world_pos: frame_pos,
                dir: backend.frame_dir(),
                world_matrix: rot_mat,
                parent_matrix: backend.frame_parent_matrix(),
                local_matrix: rot_mat,
                frm_flags: 0,
                updated: false,
            };
            let sync_dummy = |d: &mut DeathFrameState| {
                d.world_pos = d.pos;
                d.world_matrix = d.local_matrix;
                d.world_matrix[3][0] = d.pos[0];
                d.world_matrix[3][1] = d.pos[1];
                d.world_matrix[3][2] = d.pos[2];
            };
            for _ in 0..2 {
                for _ in 0..2 {
                    settle_on_ground(&mut dummy, &pts, backend);
                    sync_dummy(&mut dummy);
                }
                if !push_out_of_walls(&mut dummy, &pts, backend) {
                    break;
                }
                sync_dummy(&mut dummy);
                for _ in 0..2 {
                    settle_on_ground(&mut dummy, &pts, backend);
                    sync_dummy(&mut dummy);
                }
            }
            let feet = vec3_scale(vec3_add(pts[1], pts[2]), 0.5);
            if slide_off_edge(&mut dummy, pts[0], pts[3], feet, backend) {
                sync_dummy(&mut dummy);
                settle_on_ground(&mut dummy, &pts, backend);
                sync_dummy(&mut dummy);
            }
            self.runtime.death_move = vec3_sub(dummy.pos, self.runtime.death_pos);
            let new_rot = quat_make_from_mat4(&dummy.local_matrix);
            backend.frame_set_rot_update(new_rot);
            if !anim_loaded {
                self.runtime.death_length = 1;
                if let Some(step) = process_death_pos(
                    self.runtime.death_time,
                    self.runtime.death_length,
                    1,
                    self.runtime.death_pos,
                    self.runtime.death_move,
                ) {
                    self.runtime.death_time = step.new_time;
                    backend.frame_set_pos_update(step.pos);
                }
            }
        } else {
            self.runtime.death_length = -1;
        }
        let move_sq = vec3_square(self.runtime.death_move);
        if move_sq > 1.0 {
            let angle = vec3_angle_to(self.runtime.death_move, [0.0, 1.0, 0.0]);
            if angle.is_finite() && angle < std::f32::consts::PI * 0.2 {
                self.runtime.death_move[1] = 0.0;
            }
        }
    }

    /// GAME 0x56b8d0 (RVA 0x16b8d0) `C_human::PlayStep` (`C_human.cpp:253-364`):
    /// advances cutscene playback for one step, interpolating record pose,
    /// stepping channel blends, applying `.tck` offset/direction, ticking the
    /// model, placing the frame when not in a car, and refreshing sector pos.
    pub fn play_step(&mut self, time_ms: i32, backend: &mut dyn HumanPlayStepBackend) {
        let Some(&rec) = self.runtime.cutscene_records.current() else {
            return;
        };
        let next = self
            .runtime
            .cutscene_records
            .next_or_current()
            .copied()
            .unwrap_or(rec);
        let dt = if self.runtime.cutscene_step > 0 {
            let step = self.runtime.cutscene_step;
            self.runtime.cutscene_step = -1;
            step
        } else {
            time_ms
        };
        let scaled_time = backend.cutscene_scaled_time();
        let (mut pos, mut rot) =
            if scaled_time > rec.time && (rec.anim & HUMAN_REC_ANIM_NO_BLEND) == 0 {
                if next.time > rec.time && scaled_time < next.time {
                    let f = ((i64::from(scaled_time) - i64::from(rec.time)) as f32
                        / (i64::from(next.time) - i64::from(rec.time)) as f32)
                        .clamp(0.0, 1.0);
                    let p = vec3_add(vec3_scale(rec.pos, 1.0 - f), vec3_scale(next.pos, f));
                    let r = quat_slerp(rec.rot, next.rot, f);
                    (p, r)
                } else {
                    (next.pos, next.rot)
                }
            } else {
                (rec.pos, rec.rot)
            };
        self.next_anim_id = (rec.anim & HUMAN_REC_ANIM) as i32;
        let cutscene_anim = if self.next_anim_id < HUMAN_REC_ANIM_CUTSCENE {
            backend.call_person_anim(0.0, true, false);
            None
        } else {
            backend
                .cutscene_get_anim_by_index((self.next_anim_id - HUMAN_REC_ANIM_CUTSCENE) as usize)
        };
        if self.runtime.cutscene_blending {
            if self.runtime.cutscene_channel_0 {
                self.runtime.cutscene_blend += dt as f32 * 0.004;
            } else {
                self.runtime.cutscene_blend -= dt as f32 * 0.004;
            }
            if self.runtime.cutscene_blend >= 1.0 {
                backend.model_stop_animation(1);
                self.runtime.cutscene_blend = 1.0;
                self.runtime.cutscene_blending = false;
            }
            if self.runtime.cutscene_blend <= 0.0 {
                backend.model_stop_animation(0);
                self.runtime.cutscene_blend = 0.0;
                self.runtime.cutscene_blending = false;
            }
            backend.model_set_anim_blend(0, self.runtime.cutscene_blend);
            backend.model_set_anim_blend(1, 1.0 - self.runtime.cutscene_blend);
        }
        if self.runtime.tck_on {
            if let Some(anim) = cutscene_anim {
                if let Some(tck) = anim.tck {
                    self.runtime.tck_time = self.runtime.tck_time.wrapping_add(dt as u32);
                    let (offset, maybe_dir) = tck.sample(self.runtime.tck_time, false);
                    let m = mat4_set_rot(rot);
                    pos = vec3_add(pos, mat4_mul_dir(offset, &m));
                    if let Some(dir) = maybe_dir {
                        rot = quat_set_dir(mat4_mul_dir(dir, &m), 0.0);
                    }
                }
            }
        }
        backend.model_tick(dt);
        backend.model_update();
        if self.car.is_none() {
            backend.frame_set_pos_rot_update(pos, rot);
        }
        if self.base_frame.is_some() {
            if let Some(base_pos) = backend.base_frame_world_pos() {
                backend.scene_set_frame_sector_pos(base_pos);
            }
        } else {
            let wp = backend.frame_world_pos();
            backend.scene_set_frame_sector_pos([wp[0], wp[1] + 0.5, wp[2]]);
        }
    }

    /// GAME 0x56c6e0 (RVA 0x16c6e0) `C_human::DumpRecords`
    /// (`C_human.cpp:542-563`): formats the debug dump of stored cutscene
    /// records up through `last_key_time` for `<frame_name>.dump`.
    pub fn dump_records(&self, frame_name: &str) -> HumanRecordsDump {
        use std::fmt::Write as _;
        let filename = format!("{frame_name}.dump");
        let last_key_time = self.runtime.cutscene_records.last_key_time;
        let mut content = String::new();
        let _ = writeln!(content, "lastKeyTime = {last_key_time}");
        for (index, rec) in self.runtime.cutscene_records.records.iter().enumerate() {
            let _ = writeln!(
                content,
                "key[{index}]({}):   animid = {}      animflags = {}",
                rec.time,
                rec.anim & HUMAN_REC_ANIM,
                rec.anim & HUMAN_REC_ANIM_FLAGS
            );
            if rec.time >= last_key_time {
                break;
            }
        }
        HumanRecordsDump { filename, content }
    }
    /// GAME 0x578ee0 (RVA 0x178ee0) `C_human::PoseInterpolate`
    /// (`C_human.cpp:4588-4653`): eases the three pose frames (`back1`,
    /// `back2`, `neck`) toward their target directions at `time / 1000 * PI`
    /// rad (minimum threshold 0.03 rad), and detaches all present poses once
    /// a dead human finishes settling.
    pub fn pose_interpolate(&mut self, time: u32, backend: &mut dyn HumanPoseInterpolateBackend) {
        self.runtime.pose_moving = false;
        let speed = (time as f32 / 1000.0) * std::f32::consts::PI;
        let max_angle = 0.03f32.max(speed);

        let targets = [
            (0usize, self.runtime.pose_back1_dir),
            (1usize, self.runtime.pose_back2_dir),
            (2usize, self.runtime.pose_neck_dir),
        ];
        for (slot, target_dir) in targets {
            if let Some(rot) = backend.pose_rot1(slot) {
                let dir = quat_rotation_matrix_z(rot);
                let angle = vec3_angle_to(dir, target_dir);
                if angle.is_finite() && angle > max_angle {
                    let t = (speed / angle).clamp(0.0, 1.0);
                    let blended = vec3_add(vec3_scale(dir, 1.0 - t), vec3_scale(target_dir, t));
                    backend.set_pose_dir(slot, vec3_normalize(blended), 0.0);
                    self.runtime.pose_moving = true;
                } else {
                    backend.set_pose_dir(slot, target_dir, 0.0);
                }
            }
        }

        if self.runtime.dead && !self.runtime.pose_moving {
            let names = ["back1", "back2", "neck"];
            for (slot, name) in names.iter().enumerate() {
                if self.runtime.poses[slot].is_some() {
                    backend.detach_pose(name);
                }
            }
        }
    }
    /// GAME 0x585c60 (RVA 0x185c60) C_human::Do_Holster carry guard
    /// (mafia-re 113b5b6 game/actors/C_human.h:610,
    /// game/actors/C_human.cpp:7557-7561): a carried box or dead body diverts
    /// to the box drop first. The inventory Holster/ChangeWeaponModel/
    /// DropOutItems program past the guard stays DEFERRED with the weapon
    /// owner; this leaf only reports whether the carry must be dropped first.
    pub fn holster_requires_carry_drop(&self) -> bool {
        self.carrying_box() || self.carrying_dead_body()
    }
    /// GAME 0x585d90 (RVA 0x185d90) C_human::Do_WeaponDrop carry gate
    /// (mafia-re 113b5b6 game/actors/C_human.h:611,
    /// game/actors/C_human.cpp:7583-7592): a carried box diverts to the box
    /// drop, a carried dead body to the dead-body drop; otherwise the
    /// inventory Remove/DropOutItems/ChangeWeaponModel program runs, whose
    /// owners stay DEFERRED. This leaf only reports the selected arm.
    pub fn weapon_drop_carry_action(&self) -> WeaponDropCarry {
        if self.carrying_box() {
            WeaponDropCarry::CarryBoxDrop
        } else if self.carrying_dead_body() {
            WeaponDropCarry::CarryDeadBodyDrop
        } else {
            WeaponDropCarry::Inventory
        }
    }
    /// GAME 0x58b690 (RVA 0x18b690) C_human::Do_FuckingBoxDrop cancel gate
    /// (mafia-re 113b5b6 game/actors/C_human.h:655,
    /// game/actors/C_human.cpp:9245-9250; `FuckingBox` is the upstream
    /// working-name family for the carried box, NOT original): without a box
    /// the leaf ends at once; a successful box cancel ends it too. The
    /// scene/physics owners of the remaining arm (sector link,
    /// C_drop_in_weapon placement, temporary-actor filing) and the trailing
    /// box-release call stay DEFERRED; this leaf only reports the selected
    /// arm for the staged `cancel_succeeded` verdict.
    pub fn box_drop_after_cancel(&self, cancel_succeeded: bool) -> BoxDropNext {
        if !self.carrying_box() {
            BoxDropNext::NoBox
        } else if cancel_succeeded {
            BoxDropNext::Cancelled
        } else {
            BoxDropNext::StageSceneDrop
        }
    }
    /// GAME 0x5747d0 (RVA 0x1747d0) `C_human::ShiftAnimation`
    /// (`C_human.cpp:3060-3089`): resolves the current `anim_id` name
    /// (substituting `'?'` with `'L'`/`'R'` from `runtime.anim_left`),
    /// scans the `"notify"` note keys of its animation set, and ticks the
    /// animation machine and frame for every key matching `note`. Returns the
    /// number of matching ticks applied.
    pub fn shift_animation(
        &self,
        note: i32,
        backend: &mut dyn HumanShiftAnimationBackend,
    ) -> usize {
        let Some(raw_name) = backend.lookup_anim_name(self.anim_id) else {
            return 0;
        };
        let resolved_name = if let Some(idx) = raw_name.find('?') {
            let mut s = raw_name;
            let side = if self.runtime.anim_left { "L" } else { "R" };
            s.replace_range(idx..=idx, side);
            s
        } else {
            raw_name
        };
        let Some(keys) = backend.note_keys_for_anim(&resolved_name, "notify") else {
            return 0;
        };
        let mut ticks = 0usize;
        for (time, value) in keys {
            if i32::from(value) == note {
                backend.tick_anim_machine_and_frame(time);
                ticks += 1;
            }
        }
        ticks
    }
    /// GAME 0x5748f0 (RVA 0x1748f0) `C_human::ChangeState`
    /// (`C_human.cpp:3111-3185`): applies actor-state transitions across
    /// `ACTSTATE_ACTIVE`, `ACTSTATE_NONE` (including dead-body animation
    /// finish, search/move using-object staging, pose invalidation, and
    /// fallthrough), and `ACTSTATE_INACTIVE`.
    pub fn change_state(&mut self, backend: &mut dyn HumanChangeStateBackend) {
        match self.runtime.act_state {
            ACTSTATE_ACTIVE => {
                if self.car.is_none() {
                    self.colls_active = true;
                }
                backend.activate_colls(HUMAN_COLLS_ALL);
                if backend.is_entity() && backend.has_event_use_ab() && self.runtime.ab_created {
                    backend.add_entity_using_object();
                }
                if self.runtime.shadow_frame.is_none() && self.car.is_none() {
                    self.runtime.shadow_frame = backend.add_human_shadow();
                }
            }
            ACTSTATE_NONE => {
                if self.runtime.dead {
                    if self.car.is_none() && self.using_car.is_none() {
                        for channel in [0usize, 1usize] {
                            if let Some((end, time, blend)) = backend.channel_anim_state(channel) {
                                if blend > 0.5 && time < end {
                                    backend.tick_frame(end - time);
                                }
                            }
                        }
                    }
                    if let Some(back_pos) = backend.find_back1_world_pos() {
                        let pos = [back_pos[0], back_pos[1] + 0.5, back_pos[2]];
                        let search = HumanDeadBodyUsingObject {
                            pos,
                            radius_sq: 0.7,
                            flags: 0,
                            item_id: GAMEITEM_SPECIAL_ACTION,
                            ammo_loaded: USING_ACTION_SEARCH_DEAD_BODY,
                        };
                        self.runtime.using_objects[0] = Some(search);
                        if self.car.is_none() {
                            backend.add_dead_body_using_object(search);
                        }
                        let move_body = HumanDeadBodyUsingObject {
                            pos,
                            radius_sq: 0.7,
                            flags: 0,
                            item_id: GAMEITEM_SPECIAL_ACTION,
                            ammo_loaded: USING_ACTION_MOVE_DEAD_BODY,
                        };
                        self.runtime.using_objects[1] = Some(move_body);
                    }
                    backend.pose_validate(false);
                }
                // Intentional fallthrough into ACTSTATE_INACTIVE matching C_human.cpp:3174.
                self.colls_active = false;
                backend.deactivate_colls(self.runtime.dead);
                if backend.is_entity() {
                    backend.del_entity_using_object();
                }
                if self.runtime.shadow_frame.is_some() {
                    backend.del_human_shadow();
                    self.runtime.shadow_frame = None;
                }
            }
            ACTSTATE_INACTIVE => {
                self.colls_active = false;
                backend.deactivate_colls(self.runtime.dead);
                if backend.is_entity() {
                    backend.del_entity_using_object();
                }
                if self.runtime.shadow_frame.is_some() {
                    backend.del_human_shadow();
                    self.runtime.shadow_frame = None;
                }
            }
            _ => {}
        }
    }
    /// GAME 0x575ca0 (RVA 0x175ca0, VA 0x575ca0) C_human::CreateDynColls
    /// EXPLICIT UNSUPPORTED STUB (mafia-re 113b5b6
    /// game/actors/C_human.cpp:3561): the body allocates the two dynamic
    /// collision objects and links them to the model's frames. The
    /// frame/collision owners do not exist here, so no state is touched and
    /// no owner is filed; the stub exists only to pin the address while those
    /// owners stay DEFERRED.
    pub fn create_dyn_colls_unsupported() {}
    /// GAME 0x575ed0 (RVA 0x175ed0, VA 0x575ed0) C_human::EraseDynColls
    /// EXPLICIT UNSUPPORTED STUB (mafia-re 113b5b6
    /// game/actors/C_human.cpp:3598): the body erases the dynamic collision
    /// objects through the global collision owner and frees them. The
    /// collision owner does not exist here, so no state is touched and no
    /// owner is filed; the stub exists only to pin the address while that
    /// owner stays DEFERRED.
    pub fn erase_dyn_colls_unsupported() {}
    /// GAME 0x576040 (RVA 0x176040) `C_human::UpdateDynColl`
    /// (`C_human.cpp:3691-3736`): updates dynamic collision sphere positions
    /// from their attached model frames using `DYN_COLLS_OFFSET` (`[0.8, -0.3]`),
    /// handling on-foot active spheres (respecting `lower_coll_off`), train or
    /// truck-back local-space spheres, and a dead on-foot human's upper sphere.
    pub fn update_dyn_coll(
        &self,
        colls: &mut [Option<DynCollUpdateSlot>],
        car_type: Option<u32>,
        parent_matrix: Option<[[f32; 4]; 4]>,
        on_dyn_update: &mut dyn FnMut(usize, [f32; 3]),
    ) {
        let count = colls.len().min(DYN_COLLS_OFFSET.len());
        if self.colls_active {
            if self.car.is_none() {
                for i in (0..count).rev() {
                    let Some(slot) = colls[i].as_mut() else {
                        continue;
                    };
                    if self.runtime.lower_coll_off && (slot.flags & DYNCOLLF_LOWER) != 0 {
                        continue;
                    }
                    let mut p = slot.frame_world_pos;
                    p[1] += DYN_COLLS_OFFSET[i];
                    slot.sphere_pos = p;
                    on_dyn_update(i, p);
                }
            } else if car_type == Some(ACTOR_RAILWAY)
                || (car_type == Some(ACTOR_CAR) && self.seat == HUMAN_SEAT_NONE)
            {
                let inv = parent_matrix
                    .and_then(|m| mat4_inverse(&m))
                    .unwrap_or_else(mat4_identity);
                for i in (0..count).rev() {
                    let Some(slot) = colls[i].as_mut() else {
                        continue;
                    };
                    let mut p = slot.frame_world_pos;
                    p[1] += DYN_COLLS_OFFSET[i];
                    p = mat4_mul_point(p, &inv);
                    slot.sphere_pos = p;
                }
            }
        } else if self.car.is_none() {
            for i in (0..count).rev() {
                if let Some(slot) = colls[i].as_mut() {
                    if self.runtime.dead && (slot.flags & DYNCOLLF_UPPER) != 0 {
                        let mut p = slot.frame_world_pos;
                        p[1] += DYN_COLLS_OFFSET[i];
                        slot.sphere_pos = p;
                        on_dyn_update(i, p);
                    }
                }
            }
        }
    }
    /// GAME 0x579630 (RVA 0x179630) `C_human::PoseSetPoseNormal`
    /// (`C_human.cpp:4657-4693`): turns back1/back2 (`4*fdir + d`) and neck
    /// (`2*fdir + 3*d`) into model space toward `pos` within a `PI/2` cone.
    pub fn pose_set_pose_normal(&mut self, pos: [f32; 3], ctx: &HumanPoseTargetContext) -> bool {
        if self.using_car.is_some() {
            return false;
        }
        if self.car.is_some() && ctx.car_is_car && self.seat != HUMAN_SEAT_NONE {
            return false;
        }
        let Some(neck_pos) = ctx.neck_world_pos else {
            return false;
        };
        let d_raw = vec3_sub(pos, neck_pos);
        let angle = vec3_angle_to(d_raw, self.dir);
        if !angle.is_finite() || angle > std::f32::consts::FRAC_PI_2 {
            return false;
        }
        let fdir = vec3_normalize(ctx.frame_world_dir);
        let d = vec3_normalize(d_raw);
        let back = vec3_normalize(vec3_add(vec3_scale(fdir, 4.0), d));
        let head = vec3_normalize(vec3_add(vec3_scale(fdir, 2.0), vec3_scale(d, 3.0)));
        if self.base_frame.is_none() && self.runtime.base_frame_key.is_none() {
            return false;
        }
        let inv = mat4_inverse(&ctx.frame_matrix).unwrap_or_else(mat4_identity);
        let back_local = mat4_mul_dir(back, &inv);
        let head_local = mat4_mul_dir(head, &inv);
        self.runtime.pose_back1_dir = back_local;
        self.runtime.pose_back2_dir = back_local;
        self.runtime.pose_neck_dir = head_local;
        self.runtime.pose_flags &= !(HUMAN_POSEF_AIMED | HUMAN_POSEF_NULL_ROTATE);
        self.runtime.pose_flags |= HUMAN_POSEF_NEW;
        self.runtime.pose_pos = pos;
        self.runtime.pose_moving = true;
        true
    }
    /// GAME 0x579ea0 (RVA 0x179ea0) `C_human::PoseSetPoseAimed`
    /// (`C_human.cpp:4698-4731`): turns back1/back2 (`fdir + d`) into model
    /// space while keeping neck straight (`[0, 0, 1]`) within a `PI/3` cone.
    pub fn pose_set_pose_aimed(&mut self, pos: [f32; 3], ctx: &HumanPoseTargetContext) -> bool {
        if self.using_car.is_some() {
            return false;
        }
        if self.car.is_some() && ctx.car_is_car && self.seat != HUMAN_SEAT_NONE {
            return false;
        }
        let Some(neck_pos) = ctx.neck_world_pos else {
            return false;
        };
        let d_raw = vec3_sub(pos, neck_pos);
        let angle = vec3_angle_to(d_raw, self.dir);
        if !angle.is_finite() || angle > std::f32::consts::FRAC_PI_3 {
            return false;
        }
        let fdir = vec3_normalize(ctx.frame_world_dir);
        let d = vec3_normalize(d_raw);
        let back = vec3_normalize(vec3_add(fdir, d));
        if self.base_frame.is_none() && self.runtime.base_frame_key.is_none() {
            return false;
        }
        let inv = mat4_inverse(&ctx.frame_matrix).unwrap_or_else(mat4_identity);
        let back_local = mat4_mul_dir(back, &inv);
        self.runtime.pose_back1_dir = back_local;
        self.runtime.pose_back2_dir = back_local;
        self.runtime.pose_neck_dir = [0.0, 0.0, 1.0];
        self.runtime.pose_flags &= !HUMAN_POSEF_NULL_ROTATE;
        self.runtime.pose_flags |= HUMAN_POSEF_NEW | HUMAN_POSEF_AIMED;
        self.runtime.pose_pos = pos;
        self.runtime.pose_moving = true;
        true
    }
    /// GAME 0x57ec20 (RVA 0x17ec20, VA 0x57ec20) C_human::ChangeWeaponModel
    /// EXPLICIT UNSUPPORTED STUB (mafia-re 113b5b6
    /// game/actors/C_human.cpp:5773): the body resets the weapon-effect words
    /// and rebuilds the hand weapon models through the model owner. The
    /// model/animation owners do not exist here, so no state is touched and
    /// no owner is filed; the stub exists only to pin the address while those
    /// owners stay DEFERRED.
    pub fn change_weapon_model_unsupported() {}
    /// GAME 0x57faa0 (RVA 0x17faa0) `C_human::DropOutItems`
    /// (`C_human.cpp:6191-6300`): drops each carried item as a physical weapon
    /// with hit-sound classification, crouching/standing placement, ammo
    /// truncation, dry-fire/clip-out effects, and thief-indicator clear.
    pub fn drop_out_items(
        &mut self,
        items: &[HumanInventoryItem],
        backend: &mut dyn HumanDropOutItemsBackend,
    ) -> bool {
        if self.runtime.right_hand.is_none() || self.runtime.left_hand.is_none() {
            return false;
        }
        if items.is_empty() {
            return false;
        }
        self.runtime.idle_time = (backend.rnd(5000) as i32).saturating_add(5000);
        self.runtime.breath_time = -1;
        self.aimed = false;
        self.fire_held = false;
        self.runtime.throw_swung = false;
        if backend.is_player() {
            backend.clear_indicator_flags(INDF_THIEF);
        }
        let mut dropped = false;
        let num_game_items = backend.num_game_items();
        for item_src in items.iter().rev() {
            let item_id = item_src.item_id();
            let Some(model_name) = backend.item_model_name(item_id) else {
                continue;
            };
            if model_name.is_empty() {
                continue;
            }
            let pos = if !self.crouching {
                backend.right_hand_world_pos()
            } else {
                let fp = backend.frame_world_pos();
                [fp[0], fp[1] + 0.6, fp[2]]
            };
            let mut item = *item_src;
            if item_id > 1 && u32::from(item_id) < num_game_items {
                if let Some((ammo_max, spare_max)) = backend.item_ammo_limits(item_id) {
                    truncate_item_ammo(&mut item, ammo_max, spare_max);
                }
            }
            let spawn = DroppedWeaponSpawn {
                model_name,
                pos,
                dir: self.dir,
                scale: [1.0, 1.0, 1.0],
                hit_sound: dropped_item_hit_sound(item_id),
                weight: 10.0,
                velocity: [self.dir[2], 0.2, -self.dir[0]],
                friction: 0.45,
                item,
                fake_weapon_effect: item_src.ammo_loaded() == 0,
                bez_zasobniku_effect: item_src.clip_out() != 0,
            };
            if backend.spawn_dropped_weapon(spawn) {
                dropped = true;
            }
        }
        dropped
    }
    /// GAME 0x580ca0 (RVA 0x180ca0) `C_human::ZasrateLezeniZAuta_ve2rano`
    /// (`C_human.cpp:6474-6558`): emergency crawl exit from an overturned car
    /// (falling back to `zasrate_vybliknuti_ve3rano` when tilted > 0.7 rad or
    /// blocked by a wall beside the seat).
    pub fn zasrate_lezeni_ve2rano(
        &mut self,
        ctx: &CarEmergencyExitContext,
        collision: &mut dyn HumanCollisionProbe,
        backend: &mut dyn HumanCarEmergencyExitBackend,
    ) -> bool {
        if self.car.is_none() || !ctx.is_car || self.seat == HUMAN_SEAT_NONE {
            return false;
        }
        let up = mat4_mul_dir([0.0, 1.0, 0.0], &ctx.car_matrix);
        let angle_down = vec3_angle_to(up, [0.0, -1.0, 0.0]);
        if !angle_down.is_finite() || angle_down > 0.55 {
            let angle_up = vec3_angle_to(up, [0.0, 1.0, 0.0]);
            if angle_up.is_finite() && angle_up > 0.7 {
                self.zasrate_vybliknuti_ve3rano(ctx, collision, backend);
                return true;
            }
            return false;
        }
        let mut v_pos = ctx.seat_local_pos;
        let mut exit_pos = ctx.seat_local_pos;
        let mut exit_dir = if exit_pos[0] < 0.0 {
            exit_pos[0] = -2.5;
            [-1.0, 0.0, 0.0]
        } else {
            exit_pos[0] = 2.5;
            [1.0, 0.0, 0.0]
        };
        v_pos = mat4_mul_point(v_pos, &ctx.car_matrix);
        exit_pos = mat4_mul_point(exit_pos, &ctx.car_matrix);
        exit_dir = mat4_mul_dir(exit_dir, &ctx.car_matrix);
        exit_pos[1] += ground_delta_y(exit_pos, collision);
        let mut d = vec3_sub(exit_pos, v_pos);
        d[1] = 0.0;
        v_pos[1] = exit_pos[1] + 0.5;
        if collision.test_line_h(v_pos, d, 0, 0).is_some() {
            self.zasrate_vybliknuti_ve3rano(ctx, collision, backend);
            return true;
        }
        if self.seat == 0 {
            backend.set_car_engine_on(false, false);
            if ctx.shvestky_active {
                backend.shvestky_drive_car_none();
            }
        }
        let old_car = self.car;
        self.car = None;
        self.using_car = None;
        backend.police_human_car_exit(old_car);
        self.runtime.pos = exit_pos;
        self.dir = exit_dir;
        backend.set_frame_pos_dir_update(exit_pos, exit_dir);
        backend.link_frame_to_primary_sector(0);
        if self.base_frame.is_some() || self.runtime.base_frame_key.is_some() {
            backend.set_frame_sector_pos_from_base();
        }
        backend.set_car_owner_none(self.seat, 0.0);
        if ctx.game_initialized {
            self.colls_active = true;
            backend.activate_colls(HUMAN_COLLS_ALL);
            self.runtime.shadow_frame = backend.add_human_shadow();
        }
        if ctx.is_player {
            backend.indicator_set_aimed();
            backend.clear_indicator_flags(
                INDF_RADAR | INDF_TACHOMETR | INDF_SPEED_LIMITER | INDF_CAR_DAMAGE | INDF_MAP,
            );
            backend.camera_push_mode_and_look_to_frame();
        }
        let dropped = backend.inventory_set_in_car_false_dropped();
        if !dropped.is_empty() {
            backend.drop_out_items(&dropped);
        }
        self.change_weapon_model_calls = self.change_weapon_model_calls.saturating_add(1);
        backend.change_weapon_model();
        if let Some(m) = self.runtime.weapon_model {
            backend.set_weapon_model_on(m, true);
        }
        if let Some(m2) = self.runtime.weapon_model2 {
            backend.set_weapon_model_on(m2, true);
        }
        self.next_anim_id = ANIM_AUTO_LEZENI_Z_VRAKU;
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        backend.set_stage_blending_dir();
        let length = backend.active_anim_length();
        if length > 250 {
            self.runtime.action_time = (length - 250) as i32;
            self.runtime.last_velocity = [0.0; 3];
            self.runtime.velocity_ramp = 0.0;
            self.action_state = HUMAN_ACTION_WAIT;
        }
        Self::hide_legs_empty(false);
        true
    }
    /// GAME 0x581220 (RVA 0x181220) `C_human::ZasrateVybliknutiZAuta_ve3rano`
    /// (`C_human.cpp:6566-6658`): fallback emergency ejection beside the car's
    /// front AI point, then back AI point on the opposite side, then on the
    /// roof above the seat.
    pub fn zasrate_vybliknuti_ve3rano(
        &mut self,
        ctx: &CarEmergencyExitContext,
        collision: &mut dyn HumanCollisionProbe,
        backend: &mut dyn HumanCarEmergencyExitBackend,
    ) {
        if self.car.is_none() || !ctx.is_car || self.seat == HUMAN_SEAT_NONE {
            return;
        }
        let wpos = ctx.car_world_pos;
        let car_dir = ctx.car_world_dir;
        self.dir = car_dir;

        // First candidate: beside front AI point on seat's side
        let d_raw = vec3_sub(ctx.ai_front, wpos);
        let len = vec3_magnitude(d_raw);
        let d_norm = vec3_normalize(d_raw);
        let mut exit_pos = vec3_add(wpos, vec3_scale(d_norm, len + 0.5));
        let d_side = vec3_scale(d_norm, 0.4);
        let mut side = [-d_side[2], 0.0, d_side[0]];
        if !ctx.seat_left {
            side = vec3_scale(side, -1.0);
        }
        exit_pos = vec3_add(exit_pos, side);
        exit_pos[1] += ground_delta_y(exit_pos, collision);
        let from1 = vec3_sub(
            vec3_add(exit_pos, [0.0, 0.5, 0.0]),
            vec3_scale(car_dir, 1.3),
        );
        let coll1 =
            collision.test_sphere_b(from1, vec3_scale(car_dir, 1.6), 0.25, DYNCOLLF_UPPER, 0);
        let coll2 = collision.test_sphere_b(
            vec3_add(exit_pos, [0.0, 0.5, 0.0]),
            [0.0, 0.5, 0.0],
            0.3,
            DYNCOLLF_UPPER,
            0,
        );
        if coll1 || coll2 {
            // Second candidate: beside back AI point on opposite side
            let d_raw = vec3_sub(ctx.ai_back, wpos);
            let len = vec3_magnitude(d_raw);
            let d_norm = vec3_normalize(d_raw);
            exit_pos = vec3_add(wpos, vec3_scale(d_norm, len + 0.5));
            let d_side = vec3_scale(d_norm, 0.4);
            let mut side = [-d_side[2], 0.0, d_side[0]];
            if ctx.seat_left {
                side = vec3_scale(side, -1.0);
            }
            exit_pos = vec3_add(exit_pos, side);
            exit_pos[1] += ground_delta_y(exit_pos, collision);
            let from2 = vec3_add(
                vec3_add(exit_pos, [0.0, 0.5, 0.0]),
                vec3_scale(car_dir, 1.3),
            );
            let coll1 =
                collision.test_sphere_b(from2, vec3_scale(car_dir, -1.6), 0.25, DYNCOLLF_UPPER, 0);
            let coll2 = collision.test_sphere_b(
                vec3_add(exit_pos, [0.0, 0.5, 0.0]),
                [0.0, 0.5, 0.0],
                0.3,
                DYNCOLLF_UPPER,
                0,
            );
            if coll1 || coll2 {
                // Final fallback: on the roof above the seat
                exit_pos = mat4_mul_point(ctx.seat_local_pos, &ctx.car_matrix);
                exit_pos[1] += 1.5;
                exit_pos[1] += ground_delta_y(exit_pos, collision);
            }
        }
        if self.seat == 0 {
            backend.set_car_engine_on(false, false);
            if ctx.shvestky_active {
                backend.shvestky_drive_car_none();
            }
        }
        let old_car = self.car;
        self.car = None;
        self.using_car = None;
        backend.police_human_car_exit(old_car);
        self.runtime.pos = exit_pos;
        backend.set_frame_pos_dir_update(exit_pos, car_dir);
        backend.link_frame_to_primary_sector(0);
        if self.base_frame.is_some() || self.runtime.base_frame_key.is_some() {
            backend.set_frame_sector_pos_from_base();
        }
        if ctx.is_player {
            backend.clear_indicator_flags(
                INDF_TACHOMETR | INDF_SPEED_LIMITER | INDF_CAR_DAMAGE | INDF_MAP,
            );
        }
        backend.set_car_owner_none(self.seat, 0.0);
        if ctx.game_initialized {
            self.colls_active = true;
            backend.activate_colls(HUMAN_COLLS_ALL);
            self.runtime.shadow_frame = backend.add_human_shadow();
        }
        if ctx.is_player {
            backend.indicator_set_aimed();
            backend.camera_set_car_none();
            backend.clear_indicator_flags(
                INDF_RADAR | INDF_TACHOMETR | INDF_SPEED_LIMITER | INDF_CAR_DAMAGE | INDF_MAP,
            );
        }
        let dropped = backend.inventory_set_in_car_false_dropped();
        if !dropped.is_empty() {
            backend.drop_out_items(&dropped);
        }
        self.change_weapon_model_calls = self.change_weapon_model_calls.saturating_add(1);
        backend.change_weapon_model();
        if let Some(m) = self.runtime.weapon_model {
            backend.set_weapon_model_on(m, true);
        }
        if let Some(m2) = self.runtime.weapon_model2 {
            backend.set_weapon_model_on(m2, true);
        }
        self.action_state = HUMAN_ACTION_STAND;
        self.apply_do_breath();
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        backend.set_stage_blending_dir();
        Self::hide_legs_empty(false);
    }
    /// GAME 0x5878d0 (RVA 0x1878d0) `C_human::_intern_ForceDeath`
    /// (`C_human.cpp:8108-8151`): selects one of 9 standing death animations
    /// (`ANIM_SMRT_STOJ_ZADA_A + rnd(9)`), snaps it to its last frame, zeroes
    /// energy and liveness, disables the animation machine, runs `Death`,
    /// `ACTSTATE_NONE`, `PoseValidate(false)`, `InventoryTruncate`,
    /// `Do_WeaponDrop`, and spawns 1..=3 blood splatters when effects >= MEDIUM.
    pub fn intern_force_death(&mut self, backend: &mut dyn HumanForceDeathBackend) {
        let chosen = (backend.rnd(9) as i32).wrapping_add(ANIM_SMRT_STOJ_ZADA_A);
        self.anim_id = chosen;
        self.next_anim_id = chosen;
        if let Some(name) = backend.lookup_anim_name(chosen) {
            backend.play_anim_to_last_frame(&name);
        }
        self.current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 0.0f32.to_bits());
        self.alive = false;
        self.runtime.dead = true;
        backend.set_anim_machine_disabled(true);
        backend.call_death();
        self.runtime.act_state = ACTSTATE_NONE;
        backend.set_act_state(ACTSTATE_NONE);
        backend.pose_validate(false);
        backend.inventory_truncate();
        backend.do_weapon_drop();
        let p = vec3_add(backend.frame_world_pos(), [0.0, 1.0, 0.0]);
        let count = backend.rnd(3).saturating_add(1);
        for _ in 0..count {
            let d = vec3_normalize([
                backend.rnd_float() + 0.001,
                backend.rnd_float(),
                backend.rnd_float(),
            ]);
            if backend.game_effects_level() >= OPTION_MEDIUM {
                backend.add_blood(p, d, 1.0, 0, false);
            }
        }
    }
    /// GAME 0x588b40 (RVA 0x188b40) `C_human::_intern_ThrowMeFromCar`
    /// (`C_human.cpp:8425-8507`): ejects the human from the current car seat,
    /// transforms frame pos/dir out of car space, selects alive/dead throw
    /// animation by `(right, front)`, computes TCK landing height via
    /// `ground_delta_nodyn_y`, clears player indicators/camera/aim, notifies
    /// police, drops car-held items, and refreshes weapon model.
    pub fn intern_throw_me_from_car(
        &mut self,
        ctx: &ThrowFromCarContext,
        collision: &mut dyn HumanCollisionProbe,
        backend: &mut dyn HumanThrowFromCarBackend,
    ) {
        let Some(car_id) = self.car else {
            return;
        };
        if !ctx.is_car || self.seat == HUMAN_SEAT_NONE || !ctx.seat_valid {
            return;
        }
        self.action_state = HUMAN_ACTION_STAND;
        if self.seat == 0 {
            backend.set_car_power(0.0, true);
            backend.set_car_brake(0.0);
            if ctx.shvestky_active {
                backend.shvestky_drive_car_none();
            }
        }
        backend.set_car_owner_none(self.seat, 0.0);
        backend.set_car_door_lock_time(2500);
        self.using_car = Some(car_id);
        self.car = None;
        let world_pos = mat4_mul_point(ctx.frame_local_pos, &ctx.car_matrix);
        let world_dir = mat4_mul_dir(ctx.frame_local_dir, &ctx.car_matrix);
        self.runtime.pos = world_pos;
        self.dir = world_dir;
        backend.set_frame_pos_dir_update(world_pos, world_dir);
        backend.link_frame_to_primary_sector(0);
        if self.base_frame.is_some() || self.runtime.base_frame_key.is_some() {
            backend.set_frame_sector_pos_from_base();
        }
        self.anim_id = 0;
        if self.alive {
            if ctx.game_initialized {
                self.colls_active = true;
                backend.activate_colls(HUMAN_COLLS_ALL);
            }
            self.next_anim_id = match (ctx.seat_right, ctx.seat_front) {
                (true, true) => ANIM_VYHOZ_FRONT_R,
                (true, false) => ANIM_VYHOZ_BACK_R,
                (false, true) => ANIM_VYHOZ_FRONT_L,
                (false, false) => ANIM_VYHOZ_BACK_L,
            };
        } else {
            backend.add_dead_human_for_tick();
            backend.set_car_owner_none(self.seat, 0.0);
            self.car = None;
            self.next_anim_id = match (ctx.seat_right, ctx.seat_front) {
                (true, true) => ANIM_VYHOZ_MRT_FRONT_R,
                (true, false) => ANIM_VYHOZ_MRT_BACK_R,
                (false, true) => ANIM_VYHOZ_MRT_FRONT_L,
                (false, false) => ANIM_VYHOZ_MRT_BACK_L,
            };
        }
        self.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        });
        self.vehicle_action = HUMAN_VEHICLE_CAR_THROWN_OUT;
        if let Some(anim_name) = backend.lookup_anim_name(self.next_anim_id) {
            let tck_name = anim_name_to_tck(&anim_name);
            let tck_end = backend.get_tck_end_point(&tck_name, world_pos);
            let world_end = mat4_mul_point(tck_end, &ctx.frame_world_matrix_after);
            let land_h = ground_delta_nodyn_y(world_end, collision);
            backend.set_land_height(land_h);
        }
        if ctx.is_player {
            backend.clear_indicator_flags(
                INDF_TACHOMETR | INDF_SPEED_LIMITER | INDF_MAP | INDF_CAR_DAMAGE | INDF_RADAR,
            );
            backend.camera_set_car_none();
            if self.aimed {
                self.apply_do_aimed(false);
                backend.set_car_free_look(false);
                backend.camera_enable_free_look(false, false);
            }
        }
        backend.police_human_car_exit(Some(car_id));
        Self::hide_legs_empty(false);
        let dropped = backend.inventory_set_in_car_false_dropped();
        if !dropped.is_empty() {
            backend.drop_out_items(&dropped);
        }
        self.change_weapon_model_calls = self.change_weapon_model_calls.saturating_add(1);
        backend.change_weapon_model();
    }
    /// GAME 0x58ac90 (RVA 0x18ac90) `C_human::Activate`
    /// (`C_human.cpp:9094-9225`): re-arms every runtime latch, copies
    /// `properties` (`max_properties`) into `current_properties`, rebuilds
    /// dynamic collisions/inventory/shadow/weapon model, snaps to ground via
    /// `TestLineV`, adds base-frame lightness, and resets `loc` and `blob_log`.
    pub fn activate(
        &mut self,
        collision: &mut dyn HumanCollisionProbe,
        backend: &mut dyn HumanActivateBackend,
    ) {
        self.runtime.dead = false;
        self.alive = true;
        self.runtime.rendered = false;
        backend.set_frame_on(true);
        let pos = backend.frame_pos();
        let dir = backend.frame_dir();
        self.runtime.pos = pos;
        self.dir = dir;
        self.runtime.act_state = ACTSTATE_ACTIVE;
        self.vehicle_action = 0;
        self.action_state = HUMAN_ACTION_STAND;
        backend.init_anim_machine();
        self.next_anim_id = ANIM_BREATH01A;
        self.current_properties = self.properties.clone();
        self.anim_id = 0;
        self.runtime.anim_set = 0;
        self.car = None;
        self.using_car = None;
        self.velocity = [0.0; 3];
        self.runtime.last_velocity = [0.0; 3];
        self.turn_speed = 0.0;
        self.runtime.fall = 0.0;
        self.runtime.velocity_ramp = 0.0;
        self.runtime.idle_time = -1;
        self.runtime.move_pos = pos;
        self.runtime.breath_time = -1;
        self.guarding = false;
        self.runtime.striking = false;
        self.sniper_mode = false;
        self.runtime.dead_time = 1500;
        self.agony_anim = -1;
        self.wingman = -1;
        self.runtime.last_fire_time = 0;
        self.fire_target = None;
        self.runtime.track_test = 0;
        self.runtime.bleed_count = 0;
        self.track_steps = 0;
        self.carried_box = HumanCarriedFrame::Absent;
        self.runtime.human_flags = 0;
        self.runtime.move_time = 0;
        self.runtime.move_ratio = 1.0;
        self.runtime.step_time = 0;
        self.runtime.move_coll = 0;
        self.no_anim_hit = false;
        self.note_fire = false;
        self.reloading = false;
        self.reload_forced = false;
        self.loading_shells = false;
        self.runtime.car_stance = HUMAN_CARSTANCE_SEATED;
        self.runtime.car_stance_time = 0;
        self.runtime.car_anim_index = 0;
        self.runtime.car_anim_length = 0;
        self.runtime.car_aim = 0.5;
        self.runtime.pose_moving = false;
        self.anim_step = 0;
        self.anim_steps[0].step_type = HUMAN_STEP_END;
        self.runtime.last_hit_time = 0;
        self.runtime.shots = 1.0;
        self.runtime.hits = 1.0;
        self.runtime.prev_shots = 1.0;
        self.runtime.prev_hits = 1.0;
        self.runtime.last_hit_render = 0;
        self.idle_anims = false;
        self.test_ground = true;
        self.voice_priority = -1;
        self.carried_dead_body = HumanCarriedFrame::Absent;
        self.runtime.dead_body_human = 0;
        self.runtime.dead_body_time = -1;
        self.runtime.lower_coll_off = false;
        self.killed_by_shot = false;
        self.runtime.death_pos_set = false;
        self.runtime.stealing_car = None;
        self.runtime.freeze_time = -1;
        self.runtime.effect_step = 0;
        self.runtime.pump_time = -1;
        self.runtime.hand_clip = None;
        self.runtime.killer = None;
        self.drowned = false;
        self.changing_weapon = false;
        self.runtime.scream_areas = 1;
        self.runtime.no_fuel_car = 0;
        self.runtime.next_car_action = 0;
        self.runtime.car_action_time = -1;
        self.speed_limiter = false;
        self.strike_anim_time = -1;
        self.score_bonus = false;
        self.runtime.temp_driver = false;
        self.runtime.last_car = None;
        self.weapon_displaced = false;
        self.reload_effects = false;
        self.shut_up = false;
        self.runtime.ab_created = true;
        self.runtime.strike_time = 0;
        self.runtime.locked_car = None;
        self.runtime.locked_vehicle = None;

        let coll_ids = backend.create_dyn_colls();
        self.runtime.move_anims.clear();
        self.aimed = false;
        self.runtime.throw_swung = false;
        self.fire_held = false;
        self.crouching = false;
        self.strike_index = 0;
        self.weapon_kind = WEAPON_KIND_FISTS;
        self.runtime.ground_material = 0;
        self.tilt = 0.5;
        self.runtime.tilt = 0.5;
        self.runtime.shadow_frame = backend.add_human_shadow();
        self.runtime.pose_flags = 0;
        self.fire_action = FireActionTable::Ready;
        self.fire_step = 0;
        self.fire_time = 0;
        self.inventory.reset_for_game_init();
        self.inventory.set_can_have_big_weapon_true();
        self.change_weapon_model_calls = self.change_weapon_model_calls.saturating_add(1);
        backend.change_weapon_model();
        backend.pose_validate(true);

        collision.set_next_coll_owners(&coll_ids);
        let probe_from = [
            self.runtime.pos[0],
            self.runtime.pos[1] + 1.0,
            self.runtime.pos[2],
        ];
        let hit = collision.test_line_v(probe_from, [0.0, -5.0, 0.0], DYNCOLLF_UPPER, 0);
        collision.clear_next_coll_owner();
        if let Some(hit) = hit {
            self.runtime.pos = hit.pos;
            self.runtime.ground_material = hit.material;
        }
        if self.base_frame.is_some() || self.runtime.base_frame_key.is_some() {
            backend.lightness_add([0.0, 1.0, 0.0]);
        }
        self.runtime.loc = Some(ai_loc_init(backend.actor_id(), self.runtime.pos));
        blob_log_clear(&mut self.runtime.blob_log);
    }
    /// GAME 0x58b330 (RVA 0x18b330) `C_human::Deactivate`
    /// (`C_human.cpp:9228-9253`): hides the frame, unregisters both dead-body
    /// using objects, restores `orig_model` if changed, removes lightness and
    /// shadow, stops animations, null-rotates poses, erases dynamic collisions,
    /// resets weapon effects, clears `move_anims` and car latches.
    pub fn deactivate(&mut self, backend: &mut dyn HumanDeactivateBackend) {
        backend.set_frame_on(false);
        backend.del_using_object(0);
        backend.del_using_object(1);
        if let Some(orig) = self.runtime.orig_model.take() {
            backend.restore_orig_model(&orig);
        }
        if self.base_frame.is_some() || self.runtime.base_frame_key.is_some() {
            backend.lightness_del();
        }
        backend.del_human_shadow();
        self.runtime.shadow_frame = None;
        backend.stop_anims();
        self.pose_null_rotate_inline();
        backend.erase_dyn_colls();
        self.apply_reset_weapon_effects();
        self.runtime.effect_step = 0;
        self.runtime.effect_frame = None;
        self.runtime.pump_time = -1;
        if let Some(clip) = self.runtime.hand_clip.take() {
            backend.unlink_and_release_hand_clip(clip);
        }
        backend.reset_weapon_effects();
        self.reload_effects = false;
        self.runtime.move_anims.clear();
        self.car = None;
        self.using_car = None;
        Self::hide_legs_empty(false);
    }
    /// GAME 0x58d020 (RVA 0x18d020) `C_human::FreeHand`
    /// (`C_human.cpp:9681-9710`): runs `Do_Holster`, collects all `FRAME_MODEL`
    /// children of `"r_hand"` then `"l_hand"` in reverse child order, and
    /// detaches each into the primary sector as a physical object (`weight=5.0`,
    /// `friction=0.45`, `velocity=(0, -0.1, 0)`, `DYNCOLLF_DROPPED`), hiding
    /// any whose physics init fails. Returns how many models were processed.
    pub fn free_hand(&self, backend: &mut dyn HumanFreeHandBackend) -> usize {
        backend.do_holster(self.holster_requires_carry_drop());
        let mut models = Vec::new();
        let r_models = backend.hand_child_models("r_hand");
        for m in r_models.into_iter().rev() {
            models.push(m);
        }
        let l_models = backend.hand_child_models("l_hand");
        for m in l_models.into_iter().rev() {
            models.push(m);
        }
        let count = models.len();
        for model in models.into_iter().rev() {
            backend.add_frame_placement(model);
            backend.link_to_primary_sector(model, 1);
            backend.set_frame_sector(model);
            let ok =
                backend.init_public_physics(model, 5.0, 0.45, [0.0, -0.1, 0.0], DYNCOLLF_DROPPED);
            if !ok {
                backend.set_frame_on(model, false);
            }
        }
        count
    }
    /// GAME 0x58d2c0 (RVA 0x18d2c0) `C_human::StartWeaponEffect`
    /// (`C_human.cpp:9728-9921`): starts reload/shot weapon part animation,
    /// physical clip ejection, revolver shell ejection (6 cartridges), left-hand
    /// replacement clip attachment, or shotgun/rifle pump sound.
    pub fn start_weapon_effect(
        &mut self,
        effect: i32,
        backend: &mut dyn HumanStartWeaponEffectBackend,
    ) {
        self.runtime.effect_step = 0;
        let item_id = self.inventory.right_hand().item_id();
        match effect {
            WEAPON_EFFECT_OPEN => match item_id {
                GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MAGNUM | GAMEITEM_SW_MP => {
                    if let Some((frame, _)) = backend.find_weapon_child("cylinder") {
                        self.runtime.effect_frame = Some(frame);
                        self.runtime.effect_pos = 0.0;
                        self.runtime.effect_speed = 0.01;
                        self.runtime.effect_step = WEAPON_EFFECT_OPEN;
                    } else {
                        self.runtime.effect_frame = None;
                    }
                }
                id if i32::from(id) == GAMEITEM_COLT_1911 || id == GAMEITEM_THOMPSON => {
                    if self.inventory.right_hand().clip_out() == 0 {
                        if let Some((clip, is_visual)) = backend.find_weapon_child("clip") {
                            if is_visual {
                                backend.set_frame_on(clip, false);
                                let spec = WeaponClipDropSpec {
                                    clip_frame: clip,
                                    hit_sound: 8,
                                    weight: 0.5,
                                    friction: 0.45,
                                    velocity: [0.0, -1.0, 0.0],
                                    unknown_6d: false,
                                    coll_flags: DYNCOLLF_DROPPED,
                                };
                                if backend.spawn_dropped_clip(spec) {
                                    self.inventory.right_hand_mut().set_clip_out(1);
                                }
                            }
                        }
                    }
                }
                GAMEITEM_SAWED_OFF => {
                    if let Some((frame, _)) = backend.find_weapon_child("hlavne") {
                        self.runtime.effect_frame = Some(frame);
                        self.runtime.effect_pos = 0.0;
                        self.runtime.effect_speed = 0.01;
                        self.runtime.effect_step = WEAPON_EFFECT_OPEN;
                    } else {
                        self.runtime.effect_frame = None;
                    }
                }
                _ => {}
            },
            WEAPON_EFFECT_CLOSE => {
                match item_id {
                    GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MAGNUM | GAMEITEM_SW_MP => {
                        if let Some((frame, _)) = backend.find_weapon_child("cylinder") {
                            self.runtime.effect_frame = Some(frame);
                            self.runtime.effect_pos = 1.0;
                            self.runtime.effect_speed = -0.01;
                            self.runtime.effect_step = WEAPON_EFFECT_CLOSE;
                        } else {
                            self.runtime.effect_frame = None;
                        }
                    }
                    id if i32::from(id) == GAMEITEM_COLT_1911 => {
                        if let Some((frame, _)) = backend.find_weapon_child("zaver1") {
                            self.runtime.effect_frame = Some(frame);
                            self.runtime.effect_pos = 1.0;
                            self.runtime.effect_speed = -0.05;
                            self.runtime.effect_step = WEAPON_EFFECT_CLOSE;
                        } else {
                            self.runtime.effect_frame = None;
                        }
                    }
                    GAMEITEM_THOMPSON => {
                        if let Some((clip, _)) = backend.find_weapon_child("clip") {
                            backend.set_frame_on(clip, true);
                        }
                    }
                    GAMEITEM_SAWED_OFF => {
                        if let Some((frame, _)) = backend.find_weapon_child("hlavne") {
                            self.runtime.effect_frame = Some(frame);
                            self.runtime.effect_pos = 1.0;
                            self.runtime.effect_speed = -0.01;
                            self.runtime.effect_step = WEAPON_EFFECT_CLOSE;
                        } else {
                            self.runtime.effect_frame = None;
                        }
                    }
                    _ => {}
                }
                if let Some(hc) = self.runtime.hand_clip.take() {
                    backend.unlink_and_release_hand_clip(hc);
                }
            }
            WEAPON_EFFECT_PUMP => match item_id {
                id if i32::from(id) == GAMEITEM_SHOTGUN => {
                    if let Some((frame, _)) = backend.find_weapon_child("foregrip") {
                        self.runtime.effect_frame = Some(frame);
                        self.runtime.effect_pos = 0.0;
                        self.runtime.effect_speed = 0.01;
                        self.runtime.effect_step = WEAPON_EFFECT_PUMP;
                    } else {
                        self.runtime.effect_frame = None;
                    }
                    if let Some(snd) = self.runtime.pump_sound {
                        backend.set_sound_on(snd, true);
                    }
                }
                GAMEITEM_SPRINGFIELD | GAMEITEM_MOSIN_NAGANT => {
                    if let Some(snd) = self.runtime.pump_sound {
                        backend.set_sound_on(snd, true);
                    }
                }
                _ => {}
            },
            WEAPON_EFFECT_SHELLS => {
                if (GAMEITEM_COLT_DETECTIVE..=GAMEITEM_SW_MP).contains(&item_id)
                    && self.inventory.right_hand().clip_out() == 0
                {
                    self.inventory.right_hand_mut().set_clip_out(1);
                    if let Some((frame, _)) = backend.find_weapon_child("cylinder") {
                        self.runtime.effect_frame = Some(frame);
                        let dir = vec3_scale(backend.frame_matrix_row1(frame), 0.1);
                        for _ in 0..6 {
                            backend.new_cartridge(frame, dir, false, true);
                        }
                    } else {
                        self.runtime.effect_frame = None;
                    }
                }
            }
            WEAPON_EFFECT_NEW_CLIP => {
                if i32::from(item_id) == GAMEITEM_COLT_1911 || item_id == GAMEITEM_THOMPSON {
                    if let Some((clip, is_visual)) = backend.find_weapon_child("clip") {
                        if is_visual {
                            backend.set_frame_on(clip, false);
                            let pose = if item_id == GAMEITEM_THOMPSON {
                                NewHandClipPose::Thompson {
                                    pos: [0.01, 0.068, 0.071],
                                    rot: [-0.7, 0.5, -0.509, 1.185],
                                }
                            } else {
                                NewHandClipPose::Colt1911 {
                                    pos: [0.0, 0.0, 0.0],
                                    dir: [0.0, 0.0, 1.0],
                                    roll: 0.0,
                                }
                            };
                            if let Some(old) = self.runtime.hand_clip.take() {
                                backend.unlink_and_release_hand_clip(old);
                            }
                            self.runtime.hand_clip =
                                backend.create_left_hand_clip(clip, self.runtime.left_hand, pose);
                        }
                    }
                }
            }
            WEAPON_EFFECT_SHOT => {
                if i32::from(item_id) == GAMEITEM_COLT_1911 {
                    if let Some((frame, _)) = backend.find_weapon_child("zaver1") {
                        self.runtime.effect_frame = Some(frame);
                        self.runtime.effect_pos = 0.0;
                        self.runtime.effect_speed = 0.03;
                        self.runtime.effect_step = WEAPON_EFFECT_SHOT;
                    } else {
                        self.runtime.effect_frame = None;
                    }
                }
            }
            WEAPON_EFFECT_LAST_SHOT if i32::from(item_id) == GAMEITEM_COLT_1911 => {
                if let Some((frame, _)) = backend.find_weapon_child("zaver1") {
                    self.runtime.effect_frame = Some(frame);
                    self.runtime.effect_pos = 0.0;
                    self.runtime.effect_speed = 0.05;
                    self.runtime.effect_step = WEAPON_EFFECT_OPEN;
                } else {
                    self.runtime.effect_frame = None;
                }
            }
            _ => {}
        }
    }
    /// GAME 0x58da70 (RVA 0x18da70) `C_human::TickWeaponEffect`
    /// (`C_human.cpp:9927-10048`): advances `effect_pos` by `time_ms *
    /// effect_speed` and poses the weapon's cylinder, slide, barrels, or
    /// foregrip according to the right-hand item and active `effect_step`.
    pub fn tick_weapon_effect(
        &mut self,
        time_ms: u32,
        backend: &mut dyn HumanTickWeaponEffectBackend,
    ) {
        let item_id = self.inventory.right_hand().item_id();
        match self.runtime.effect_step {
            WEAPON_EFFECT_OPEN => {
                self.runtime.effect_pos += (time_ms as f32) * self.runtime.effect_speed;
                if !self.runtime.effect_pos.is_finite() || self.runtime.effect_pos >= 1.0 {
                    self.runtime.effect_pos = 1.0;
                    self.runtime.effect_step = 0;
                }
                self.apply_open_close_weapon_pose(item_id, backend);
            }
            WEAPON_EFFECT_CLOSE => {
                self.runtime.effect_pos += (time_ms as f32) * self.runtime.effect_speed;
                if !self.runtime.effect_pos.is_finite() || self.runtime.effect_pos <= 0.0 {
                    self.runtime.effect_pos = 0.0;
                    self.runtime.effect_step = 0;
                }
                self.apply_open_close_weapon_pose(item_id, backend);
            }
            WEAPON_EFFECT_PUMP => {
                if i32::from(item_id) == GAMEITEM_SHOTGUN {
                    if let Some(frame) = self.runtime.effect_frame {
                        self.runtime.effect_pos += (time_ms as f32) * self.runtime.effect_speed;
                        if !self.runtime.effect_pos.is_finite() || self.runtime.effect_pos >= 2.0 {
                            self.runtime.effect_pos = 2.0;
                            self.runtime.effect_step = 0;
                        }
                        let mut p = self.runtime.effect_pos;
                        if p > 1.0 {
                            p = 2.0 - p;
                        }
                        backend.set_frame_pos_and_update(frame, [0.0, 0.0, -p * 0.1]);
                    } else {
                        self.runtime.effect_step = 0;
                    }
                } else {
                    self.runtime.effect_step = 0;
                }
            }
            WEAPON_EFFECT_SHOT => {
                if i32::from(item_id) == GAMEITEM_COLT_1911 {
                    if let Some(frame) = self.runtime.effect_frame {
                        let mut step = (time_ms as f32) * self.runtime.effect_speed;
                        if !step.is_finite() || step > 1.0 {
                            step = 1.0;
                        }
                        self.runtime.effect_pos += step;
                        if !self.runtime.effect_pos.is_finite() || self.runtime.effect_pos >= 2.0 {
                            self.runtime.effect_pos = 2.0;
                            self.runtime.effect_step = 0;
                        }
                        let mut p = self.runtime.effect_pos;
                        if p > 1.0 {
                            p = 2.0 - p;
                        }
                        backend.set_frame_pos_and_update(frame, [0.0, 0.0, -p * 0.04]);
                    } else {
                        self.runtime.effect_step = 0;
                    }
                } else {
                    self.runtime.effect_step = 0;
                }
            }
            _ => {}
        }
    }
    fn apply_open_close_weapon_pose(
        &mut self,
        item_id: u16,
        backend: &mut dyn HumanTickWeaponEffectBackend,
    ) {
        match item_id {
            GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MAGNUM | GAMEITEM_SW_MP => {
                if let Some(frame) = self.runtime.effect_frame {
                    let q = quat_make_axis_angle([0.0, 0.0, 1.0], self.runtime.effect_pos * -0.6);
                    backend.set_frame_rot_and_update(frame, q);
                } else {
                    self.runtime.effect_step = 0;
                }
            }
            id if i32::from(id) == GAMEITEM_COLT_1911 => {
                if let Some(frame) = self.runtime.effect_frame {
                    backend.set_frame_pos_and_update(
                        frame,
                        [0.0, 0.0, self.runtime.effect_pos * -0.04],
                    );
                } else {
                    self.runtime.effect_step = 0;
                }
            }
            GAMEITEM_SAWED_OFF => {
                if let Some(frame) = self.runtime.effect_frame {
                    let q = quat_make_axis_angle([1.0, 0.0, 0.0], self.runtime.effect_pos * -1.57);
                    backend.set_frame_rot_and_update(frame, q);
                } else {
                    self.runtime.effect_step = 0;
                }
            }
            _ => {
                self.runtime.effect_step = 0;
            }
        }
    }
    /// GAME 0x58a5a0 (RVA 0x18a5a0) `C_human::EineMeineKleineAutoInLuft`
    /// (`C_human.cpp:8903-8959`): links the seated human to the exploded car
    /// wreck, swaps to `"ohorelec01.i3d"`, kills the human if alive, zeroes
    /// wingman/player lives, snaps the matching in-car death animation to its
    /// last frame, and sets `HUMAN_ACTION_DEAD`.
    pub fn eine_meine_kleine_auto_in_luft(
        &mut self,
        ctx: &CarExplosionContext,
        backend: &mut dyn HumanCarExplosionBackend,
    ) {
        if self.car.is_none() || !ctx.in_car_is_car {
            return;
        }
        if ctx.wreck_has_frame {
            backend.link_frame_to_wreck(ctx.wreck_actor);
        }
        self.car = Some(ctx.wreck_actor);
        backend.death_human_talk();
        backend.intern_change_model("ohorelec01.i3d", false);
        if self.alive {
            self.current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, 0.0f32.to_bits());
            self.alive = false;
            self.runtime.dead = true;
            backend.set_anim_machine_disabled(true);
            backend.call_death();
            self.runtime.act_state = ACTSTATE_NONE;
            backend.set_act_state(ACTSTATE_NONE);
        }
        if self.wingman > -1 {
            backend.player_set_wingman_lives(self.wingman, 0);
        }
        self.next_anim_id = if self.runtime.car_stance == HUMAN_CARSTANCE_AIMED {
            if ctx.seat_left {
                ANIM_SMRT_AUTO_SPOL_OUTL
            } else {
                ANIM_SMRT_AUTO_SPOL_OUTR
            }
        } else if self.seat == 0 {
            ANIM_SMRT_AUTO_RIDIC01
        } else if self.weapon_kind == WEAPON_KIND_RIFLE || self.weapon_kind == WEAPON_KIND_SMG {
            ANIM_SMRT_AUTO_SPOL_IN02
        } else {
            ANIM_SMRT_AUTO_SPOL_IN01
        };
        if let Some(anim_name) = backend.lookup_anim_name(self.next_anim_id) {
            backend.play_anim_to_last_frame(&anim_name);
        }
        if ctx.is_player {
            backend.player_set_lives(0);
        }
        self.action_state = HUMAN_ACTION_DEAD;
    }
    /// GAME 0x587190 (RVA 0x187190) `C_human::_intern_ChangeModel`
    /// (`C_human.cpp:7930-8080`): preserves the original model basename on
    /// first swap, tears down shadow/anims/dyn-colls/poses/notify/hand targets/
    /// lightness, opens `name`, and rebuilds targets, poses, dyn-colls,
    /// `shot_skeleton`, notify callback, shadow, hand targets, lightness,
    /// weapon model, and cutscene/TCK latches. Returns `true` if opened.
    pub fn intern_change_model(
        &mut self,
        name: &str,
        restore: bool,
        backend: &mut dyn HumanChangeModelBackend,
    ) -> bool {
        if !backend.has_frame() {
            return false;
        }
        if self.runtime.orig_model.is_none() {
            let full = backend.current_model_filename();
            let base = match full.rfind('\\') {
                Some(idx) => &full[idx + 1..],
                None => full.as_str(),
            };
            self.runtime.orig_model = Some(base.to_string());
        }
        if !restore {
            let was_player = backend.is_player();
            backend.invalidate_actor(true);
            if was_player {
                backend.restore_player_pointer();
            }
        }
        backend.del_human_shadow();
        self.runtime.shadow_frame = None;
        backend.stop_anims();
        backend.erase_dyn_colls();
        let pose_names = ["back1", "back2", "neck"];
        for (slot, bone_name) in pose_names.iter().enumerate() {
            if let Some(pose) = self.runtime.poses[slot].take() {
                backend.detach_and_release_pose(bone_name, pose);
            }
        }
        if let Some(notify) = backend.find_child_frame("notify") {
            backend.clear_notify_callback(notify);
        }
        if let Some(lht) = self.runtime.left_hand_target.take() {
            backend.release_frame(lht);
        }
        if let Some(rht) = self.runtime.right_hand_target.take() {
            backend.release_frame(rht);
        }
        if let Some(te) = self.target_e {
            backend.disable_and_link_target(te);
        }
        if let Some(tn) = self.target_n {
            backend.disable_and_link_target(tn);
        }
        if backend.frame_is_model() {
            backend.stop_model_animation_0();
        }
        if self.base_frame.is_some() || self.runtime.base_frame_key.is_some() {
            backend.lightness_del();
        }
        backend.invalidate_frame();
        if !backend.open_model(name) {
            return false;
        }
        if backend.is_player() {
            backend.player_intern_change_model();
        }
        if backend.is_entity() {
            backend.entity_invalidate_self();
        }
        self.target_e = backend.find_target_frame("targetE");
        self.target_n = backend.find_target_frame("targetN");
        if let Some(te) = self.target_e {
            backend.set_target_frame_on(te, false);
        }
        if let Some(tn) = self.target_n {
            backend.set_target_frame_on(tn, false);
        }
        backend.clear_projector_flags_on_visual_children();
        backend.init_anim_machine();
        if self.alive {
            self.anim_id = 0;
            self.next_anim_id = ANIM_BREATH01A;
        }
        self.runtime.pose_moving = false;
        for (slot, bone_name) in pose_names.iter().enumerate() {
            self.runtime.poses[slot] = backend.create_and_set_pose(bone_name);
        }
        self.look_frame = None;
        self.runtime.base_frame_key = backend.find_child_frame("base");
        if self.alive {
            backend.create_dyn_colls();
        }
        self.runtime
            .shot_skeleton
            .init(|joint_name| backend.find_child_frame(joint_name));
        let notify = backend.find_child_frame("notify");
        self.runtime.notify_frame = notify;
        if let Some(n) = notify {
            backend.install_notify_callback(n);
        }
        self.runtime.shadow_frame = backend.add_human_shadow();
        let mut right_hand = backend.find_child_frame("gun1");
        let mut left_hand = backend.find_child_frame("gun2");
        self.runtime.left_hand_target = left_hand.and_then(|h| backend.create_hand_target(h));
        self.runtime.right_hand_target = right_hand.and_then(|h| backend.create_hand_target(h));
        if right_hand.is_none() {
            right_hand = backend.find_child_frame("r_hand");
        }
        if left_hand.is_none() {
            left_hand = backend.find_child_frame("l_hand");
        }
        self.runtime.right_hand = right_hand;
        self.runtime.left_hand = left_hand;
        if self.runtime.base_frame_key.is_some() {
            backend.lightness_add([0.0, 1.0, 0.0]);
        }
        if !restore {
            self.change_weapon_model_calls = self.change_weapon_model_calls.saturating_add(1);
            backend.change_weapon_model();
        }
        self.runtime.cutscene_channel_0 = true;
        self.runtime.cutscene_blending = false;
        self.runtime.cutscene_blend = 1.0;
        self.runtime.tck_time = 0;
        self.runtime.tck_on = false;
        true
    }
    /// GAME 0x582180 (RVA 0x182180) `C_human::Use_Actor`
    /// (`C_human.cpp:6726-7000`): dispatches actor interaction across doors,
    /// turnouts, cars (`HUMAN_USE_IN` boarding and `HUMAN_USE_OUT` exiting /
    /// seat-climb / emergency ejection), and railways/metros.
    pub fn use_actor(
        &mut self,
        target: UseActorTarget,
        how: i32,
        new_seat: i32,
        climb_over: i32,
        collision: &mut dyn HumanCollisionProbe,
        backend: &mut dyn HumanUseActorBackend,
    ) {
        // Leading PoseNullRotate
        self.pose_null_rotate_inline();
        match target {
            UseActorTarget::Door { state } => {
                match state {
                    DOOR_STATE_CLOSED => {
                        backend.set_door_state(DOOR_STATE_OPENING, true, true);
                        Self::universal_use_empty();
                    }
                    DOOR_STATE_OPEN => {
                        backend.set_door_state(DOOR_STATE_CLOSING, true, true);
                        Self::universal_use_empty();
                    }
                    _ => {}
                }
                self.car = None;
            }
            UseActorTarget::Turnout => {
                backend.turnout_start();
                Self::universal_use_empty();
            }
            UseActorTarget::Car {
                actor,
                current_car_is_car,
            } => {
                if backend.is_player() {
                    self.sniper_mode = false;
                    backend.player_set_sniper_mode(false);
                }
                self.runtime.throw_swung = false;
                if backend.is_player() {
                    backend.clear_indicator_flags(INDF_THIEF);
                }
                if how == HUMAN_USE_IN {
                    let Some(initial_vehicle) = actor else {
                        return;
                    };
                    if self.carrying_box() || self.carrying_dead_body() {
                        return;
                    }
                    if !backend.is_entity() && !backend.can_enter_to_car(initial_vehicle, new_seat)
                    {
                        return;
                    }
                    let door_before = backend
                        .get_seat_property(initial_vehicle, new_seat)
                        .map(|p| p.door_open)
                        .unwrap_or(false);
                    let Some(c2) = backend.claim_traffic_car(initial_vehicle) else {
                        return;
                    };
                    if c2 != initial_vehicle {
                        if door_before {
                            backend.open_car_door(c2, new_seat, 1.0, true);
                        }
                        backend.shvestky_dezo_car(c2);
                    }
                    backend.shvestky_rename_police_car(c2);
                    let door = backend
                        .get_seat_property(c2, new_seat)
                        .map(|p| p.door_open)
                        .unwrap_or(false);
                    self.seat = new_seat;
                    let Some(sp) = backend.get_seat_property(c2, self.seat) else {
                        return;
                    };
                    let id = compute_anim_id_for_use_car(
                        sp.right,
                        sp.front,
                        sp.big,
                        sp.door_open,
                        false,
                        backend.car_is_formula(c2),
                    );
                    let Some((p, d)) = backend.get_placement_from_tck(c2, self.seat, id) else {
                        return;
                    };
                    if backend.is_player() {
                        backend.player_in_taxi(Some(c2));
                        backend.console_add_car_name(c2, 0x00ff_ffff);
                    }
                    self.runtime.next_car_action = i32::from(climb_over != 0);
                    backend.traffic_vyfun(c2);
                    self.del_extended_anim_calls = self.del_extended_anim_calls.saturating_add(1);
                    self.del_extended_anim_blend = Some(4.0);
                    self.apply_do_aimed(false);
                    self.pose_null_rotate_inline();
                    backend.pose_interpolate_1000();
                    self.colls_active = false;
                    backend.deactivate_colls(false);
                    self.fire_held = false;
                    self.using_car = Some(c2);
                    self.runtime.last_car = Some(c2);
                    self.runtime.pos = p;
                    self.dir = d;
                    backend.set_frame_pos_dir_update(p, d);
                    self.next_anim_id = id;
                    self.person_anim_request = Some(HumanPersonAnimRequest {
                        blend: 0.0,
                        stance: true,
                        play_once: false,
                    });
                    if door {
                        backend.shift_animation_skip_door(NOTE_SKIP_DOOR);
                    }
                    let land_h = ground_delta_nodyn_y(p, collision);
                    backend.set_land_height(land_h, true);
                    let mass = self.current_properties.float_component(HUMAN_PROPERTY_MASS);
                    backend.set_car_owner(c2, self.seat, true, mass);
                    backend.lock_vehicle(c2, true);
                    backend.set_enter_protect1(c2, self.seat, false);
                    self.vehicle_action = HUMAN_VEHICLE_CAR_IN;
                    if backend.game_initialized() {
                        backend.del_human_shadow();
                        self.runtime.shadow_frame = None;
                    }
                    if backend.is_player() {
                        backend.clear_indicator_flags(INDF_CROSSHAIR);
                        backend.player_enter_car_hooks(c2);
                    }
                    backend.inventory_set_in_car(true);
                    if (self.weapon_kind == WEAPON_KIND_RIFLE
                        || self.weapon_kind == WEAPON_KIND_SMG)
                        && !backend.car_is_seat_left(c2, self.seat)
                    {
                        self.change_weapon_model_calls =
                            self.change_weapon_model_calls.saturating_add(1);
                        backend.change_weapon_model();
                    }
                    if self.seat == 0
                        && self.weapon_kind == WEAPON_KIND_PISTOL
                        && backend.car_is_seat_left(c2, 0)
                    {
                        self.change_weapon_model_calls =
                            self.change_weapon_model_calls.saturating_add(1);
                        backend.change_weapon_model();
                    }
                    if let Some(m) = self.runtime.weapon_model {
                        backend.set_weapon_model_on(m, false);
                    }
                    if let Some(m2) = self.runtime.weapon_model2 {
                        backend.set_weapon_model_on(m2, false);
                    }
                    if self.seat == 0 {
                        let auto = if backend.is_player() {
                            !backend.player_is_manual_gearing()
                        } else {
                            true
                        };
                        backend.set_auto_gearing(c2, auto);
                        if backend.shvestky_active() {
                            backend.shvestky_drive_car(Some(c2));
                        }
                    }
                } else {
                    if backend.is_player() {
                        backend.player_in_taxi(None);
                    }
                    let Some(c3) = self.car else {
                        return;
                    };
                    if !current_car_is_car || self.seat == HUMAN_SEAT_NONE {
                        return;
                    }
                    if backend.on_high_bridge() {
                        return;
                    }
                    if backend.is_player() && self.aimed {
                        self.apply_do_aimed(false);
                        backend.set_car_free_look(false);
                        backend.camera_enable_free_look(false, false);
                    }
                    if backend.try_zasrate_lezeni() {
                        return;
                    }
                    let vehicle = actor.unwrap_or(c3);
                    if backend.can_drop_out_from_car(-1) {
                        let Some(sp) = backend.get_seat_property(vehicle, self.seat) else {
                            return;
                        };
                        self.action_state = HUMAN_ACTION_STAND;
                        if self.seat == 0 {
                            backend.set_car_engine_on(vehicle, false, false);
                            if backend.shvestky_active() {
                                backend.shvestky_drive_car(None);
                            }
                        }
                        backend.set_car_owner(vehicle, self.seat, false, 0.0);
                        backend.set_car_door_lock_time(vehicle, 2000);
                        backend.set_enter_protect1(vehicle, self.seat, false);
                        self.car = None;
                        backend.police_human_car_exit(vehicle);
                        self.using_car = Some(vehicle);
                        let car_mat = backend.car_matrix(vehicle);
                        let (local_pos, local_dir) = backend.frame_local_pos_dir();
                        let world_pos = mat4_mul_point(local_pos, &car_mat);
                        let world_dir = mat4_mul_dir(local_dir, &car_mat);
                        self.runtime.pos = world_pos;
                        self.dir = world_dir;
                        backend.set_frame_pos_dir_update(world_pos, world_dir);
                        backend.link_frame_to_primary_sector(0);
                        backend.set_frame_sector_pos_from_base();
                        self.next_anim_id = compute_anim_id_for_use_car(
                            sp.right,
                            sp.front,
                            sp.big,
                            sp.door_open,
                            true,
                            backend.car_is_formula(vehicle),
                        );
                        self.person_anim_request = Some(HumanPersonAnimRequest {
                            blend: 0.0,
                            stance: true,
                            play_once: false,
                        });
                        self.vehicle_action = HUMAN_VEHICLE_CAR_OUT;
                        if backend.game_initialized() {
                            self.colls_active = true;
                            backend.activate_colls(HUMAN_COLLS_UPPER);
                            self.runtime.lower_coll_off = true;
                        }
                        if let Some(anim_name) = backend.lookup_anim_name(self.next_anim_id) {
                            let tck_name = anim_name_to_tck(&anim_name);
                            let tck_end = backend.get_tck_end_point(&tck_name, world_pos);
                            let fmat = backend.frame_world_matrix();
                            let world_end = mat4_mul_point(tck_end, &fmat);
                            let land_h = ground_delta_nodyn_y(world_end, collision);
                            backend.set_land_height(land_h, false);
                        }
                        if backend.is_player() {
                            backend.clear_indicator_flags(
                                INDF_RADAR
                                    | INDF_TACHOMETR
                                    | INDF_SPEED_LIMITER
                                    | INDF_CAR_DAMAGE
                                    | INDF_MAP,
                            );
                            backend.camera_leze_do_toyoty(true);
                        }
                        Self::hide_legs_empty(false);
                    } else {
                        let other = if (self.seat & 1) != 0 {
                            self.seat - 1
                        } else {
                            self.seat + 1
                        };
                        if other >= 0
                            && backend.car_num_seats(c3) > other
                            && !backend.car_seat_occupied(c3, other)
                            && backend.can_drop_out_from_car(other)
                        {
                            backend.do_climb_in_car_lr();
                            self.runtime.next_car_action = HUMAN_CAR_ACTION_GET_OUT;
                            return;
                        }
                        backend.call_zasrate_vybliknuti();
                    }
                }
            }
            UseActorTarget::Railway {
                actor: rail,
                is_metro,
            } => {
                if backend.is_player() {
                    self.sniper_mode = false;
                    backend.player_set_sniper_mode(false);
                }
                self.runtime.throw_swung = false;
                if backend.is_player() {
                    backend.clear_indicator_flags(INDF_THIEF);
                }
                let Some((p, mut d, wagon)) = backend.railway_get_entry(rail) else {
                    return;
                };
                self.wagon = wagon;
                d[1] = 0.0;
                d = vec3_normalize(d);
                if how == HUMAN_USE_IN {
                    self.pose_null_rotate_inline();
                    self.del_extended_anim_calls = self.del_extended_anim_calls.saturating_add(1);
                    self.del_extended_anim_blend = Some(4.0);
                    self.aimed = false;
                    backend.railway_lock(rail);
                    self.using_car = Some(rail);
                    self.runtime.pos = p;
                    self.dir = d;
                    backend.set_frame_pos_dir_update(p, d);
                    if backend.game_initialized() {
                        backend.del_human_shadow();
                        self.runtime.shadow_frame = None;
                    }
                    if is_metro {
                        self.next_anim_id = ANIM_WALK1;
                        self.runtime.last_velocity = vec3_scale(d, 1.5);
                        self.runtime.action_time = 800;
                        self.action_state = HUMAN_ACTION_WAIT;
                    } else {
                        self.next_anim_id = ANIM_SALINA_NASTUP;
                    }
                    self.person_anim_request = Some(HumanPersonAnimRequest {
                        blend: 0.0,
                        stance: true,
                        play_once: false,
                    });
                    self.vehicle_action = HUMAN_VEHICLE_RAILWAY_IN;
                } else {
                    backend.railway_lock(rail);
                    self.runtime.pos = p;
                    self.dir = d;
                    backend.set_frame_pos_dir_update(p, d);
                    if is_metro {
                        self.next_anim_id = ANIM_WALK1;
                        self.runtime.last_velocity = vec3_scale(d, 1.5);
                        self.runtime.action_time = 800;
                        self.action_state = HUMAN_ACTION_WAIT;
                    } else {
                        self.next_anim_id = ANIM_SALINA_VYSTUP;
                    }
                    self.person_anim_request = Some(HumanPersonAnimRequest {
                        blend: 0.0,
                        stance: true,
                        play_once: false,
                    });
                    self.vehicle_action = HUMAN_VEHICLE_RAILWAY_OUT;
                }
            }
        }
    }
    fn pose_null_rotate_inline(&mut self) {
        self.pose_null_rotate();
        self.runtime.pose_moving = true;
    }
    /// GAME 0x56b1a0 (RVA 0x16b1a0) `C_human::RecordKey` (`C_human.cpp:54-161`):
    /// records a cutscene keyframe when the last record is at least 100 ms old
    /// (40 ms with `HUMAN_POSEF_NEW`), `HUMAN_POSEF_FORCE_RECORD` is set, no
    /// record exists yet, or a new cutscene link is staged. Returns the new
    /// record's type (`1` or `3`), or `-1` when nothing was recorded.
    pub fn record_key(&mut self, time: i32, backend: &mut dyn HumanRecordKeyBackend) -> i32 {
        let mut force = false;
        if self.runtime.cutscene_records.current().is_some() {
            let dt = time.wrapping_sub(self.runtime.cutscene_records.last_key_time);
            if dt >= 100 {
                force = true;
            }
            if (self.runtime.pose_flags & HUMAN_POSEF_NEW) != 0 && dt >= 40 {
                force = true;
            }
            if (self.runtime.pose_flags & HUMAN_POSEF_FORCE_RECORD) != 0 {
                force = true;
            }
        } else {
            force = true;
        }
        let link_is_new = self.cutscene_link.as_ref().is_some_and(|l| l.is_new);
        if !link_is_new && !force {
            return -1;
        }
        let pos = backend.frame_pos();
        let rot = backend.frame_rot();
        let mut link_key: u32 = 0;
        if let Some(link) = self.cutscene_link.as_mut() {
            if link.is_new {
                let nul_end = link
                    .name
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(link.name.len());
                let name_str = std::str::from_utf8(&link.name[..nul_end]).unwrap_or("");
                let kind_bits =
                    ((link.kind as u32) & HUMAN_REC_LINK_KIND_MASK) << HUMAN_REC_LINK_KIND_SHIFT;
                if !name_str.is_empty() {
                    let id = backend.cutscene_add_anim_name(name_str);
                    if id != -1 {
                        link_key = kind_bits
                            | (((id as u32) & HUMAN_REC_LINK_ID_MASK) << HUMAN_REC_LINK_ID_SHIFT);
                    }
                } else {
                    link_key = kind_bits | (HUMAN_REC_LINK_NONE << HUMAN_REC_LINK_ID_SHIFT);
                }
                link.is_new = false;
            }
        }
        let anim_base = (self.anim_id as u32) & HUMAN_REC_ANIM;
        let pose_flags = self.runtime.pose_flags;
        let (rec_type, pose_bits, clear_mask) = match pose_flags {
            0 => (HUMAN_REC_TYPE_PLAIN, 0u32, 0u32),
            HUMAN_POSEF_NULL_ROTATE => (
                HUMAN_REC_TYPE_PLAIN,
                HUMAN_POSEF_NULL_ROTATE << HUMAN_REC_POSE_SHIFT,
                0u32,
            ),
            HUMAN_POSEF_AIMED => (
                HUMAN_REC_TYPE_PLAIN,
                HUMAN_POSEF_AIMED << HUMAN_REC_POSE_SHIFT,
                0u32,
            ),
            x if x == (HUMAN_POSEF_FORCE_RECORD | HUMAN_POSEF_AIMED) => (
                HUMAN_REC_TYPE_POSED,
                HUMAN_POSEF_AIMED << HUMAN_REC_POSE_SHIFT,
                HUMAN_POSEF_FORCE_RECORD,
            ),
            x if x == (HUMAN_POSEF_AIMED | HUMAN_POSEF_NEW) => (
                HUMAN_REC_TYPE_POSED,
                (HUMAN_POSEF_AIMED | HUMAN_POSEF_NEW) << HUMAN_REC_POSE_SHIFT,
                HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW,
            ),
            HUMAN_POSEF_NEW => (
                HUMAN_REC_TYPE_POSED,
                HUMAN_POSEF_NEW << HUMAN_REC_POSE_SHIFT,
                HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW,
            ),
            x if x == (HUMAN_POSEF_FORCE_RECORD | HUMAN_POSEF_AIMED | HUMAN_POSEF_NEW) => (
                HUMAN_REC_TYPE_POSED,
                (HUMAN_POSEF_AIMED | HUMAN_POSEF_NEW) << HUMAN_REC_POSE_SHIFT,
                HUMAN_POSEF_FORCE_RECORD | HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW,
            ),
            _ => return -1,
        };
        let rec = HumanRecord {
            time,
            rec_type,
            pos,
            rot,
            anim: anim_base | link_key | pose_bits,
            anim_pos: 0,
            pose_pos: if rec_type == HUMAN_REC_TYPE_POSED {
                self.runtime.pose_pos
            } else {
                [0.0; 3]
            },
        };
        if !self.runtime.cutscene_records.push_checked(rec) {
            return -1;
        }
        self.runtime.pose_flags &= !clear_mask;
        rec_type
    }

    /// GAME 0x56b670 (RVA 0x16b670) `C_human::PlayRecord` (`C_human.cpp:167-246`):
    /// applies the current cutscene record's animation, either through
    /// `PersonAnim` (for human animation ids) or by flipping the cutscene model
    /// channel, configuring blend/loop/tck/anim-time and clearing `"base"`
    /// interpolators on the inactive channel.
    pub fn play_record(&mut self, time: i32, backend: &mut dyn HumanPlayRecordBackend) {
        let Some(&rec) = self.runtime.cutscene_records.current() else {
            return;
        };
        let timed = rec.rec_type == HUMAN_REC_TYPE_TIMED || rec.rec_type == HUMAN_REC_TYPE_POSED;
        self.next_anim_id = (rec.anim & HUMAN_REC_ANIM) as i32;
        let flags = rec.anim & HUMAN_REC_ANIM_FLAGS;
        if self.next_anim_id < HUMAN_REC_ANIM_CUTSCENE {
            if (flags & HUMAN_REC_ANIM_RESET) != 0 {
                backend.anim_machine_reset();
            }
            backend.call_person_anim(0.0, true, false);
            return;
        }
        let cutscene_idx = (self.next_anim_id - HUMAN_REC_ANIM_CUTSCENE) as usize;
        let Some(anim) = backend.cutscene_get_anim_by_index(cutscene_idx) else {
            return;
        };
        if self.anim_id == self.next_anim_id && !timed {
            return;
        }
        self.runtime.cutscene_channel_0 = !self.runtime.cutscene_channel_0;
        let looping = (flags & HUMAN_REC_ANIM_LOOP) != 0;
        let reset = (flags & HUMAN_REC_ANIM_RESET) != 0;
        let (channel, other_channel) = if self.runtime.cutscene_channel_0 {
            self.runtime.cutscene_blend = if reset { 1.0 } else { 0.0 };
            (0u32, 1u32)
        } else {
            self.runtime.cutscene_blend = if reset { 0.0 } else { 1.0 };
            (1u32, 0u32)
        };
        backend.model_set_animation(anim.anim_set_id, channel, 1.0, looping);
        if (flags & HUMAN_REC_ANIM_TCK) != 0 && anim.tck.as_ref().is_some_and(|t| t.length > 0) {
            self.runtime.tck_on = true;
            self.runtime.tck_time = 0;
        } else {
            self.runtime.tck_on = false;
        }
        self.runtime.cutscene_step = time.wrapping_sub(rec.time);
        self.runtime.cutscene_blending = true;
        if timed {
            let t =
                (rec.anim_pos & HUMAN_REC_ANIM_POS_MASK).saturating_mul(HUMAN_REC_ANIM_POS_UNIT);
            backend.model_set_anim_time(channel, t);
        }
        if (flags & HUMAN_REC_ANIM_BASE) != 0 {
            backend.model_clear_base_interpolators(other_channel);
        }
        self.anim_id = self.next_anim_id;
    }

    /// GAME 0x56bec0 (RVA 0x16bec0) `C_human::PlaceAtTime` (`C_human.cpp:371-537`):
    /// seeks the record stream to `time`, interpolates pose/tck, updates the
    /// model and sector placement, restores the record's cutscene link, and
    /// applies the recorded pose state.
    pub fn place_at_time(&mut self, time: i32, backend: &mut dyn HumanPlaceAtTimeBackend) -> bool {
        if self.runtime.cutscene_records.records.is_empty() {
            return true;
        }
        let last_key_time = self.runtime.cutscene_records.last_key_time;
        let first = self.runtime.cutscene_records.records[0];
        let mut anim = (first.anim & HUMAN_REC_ANIM) as i32;
        let mut flags = first.anim & HUMAN_REC_ANIM_FLAGS;
        let mut anim_time = first.time;
        let mut prev_idx = 0usize;
        for (idx, rec) in self.runtime.cutscene_records.records.iter().enumerate() {
            if rec.time > last_key_time {
                break;
            }
            if rec.time <= time {
                prev_idx = idx;
                let rec_anim = (rec.anim & HUMAN_REC_ANIM) as i32;
                if rec_anim != anim {
                    anim = rec_anim;
                    anim_time = rec.time;
                }
                if rec.rec_type == HUMAN_REC_TYPE_TIMED {
                    let offset = (rec.anim_pos & HUMAN_REC_ANIM_POS_MASK)
                        .saturating_mul(HUMAN_REC_ANIM_POS_UNIT)
                        as i32;
                    anim_time = rec.time.wrapping_sub(offset);
                }
                let rec_flags = rec.anim & HUMAN_REC_ANIM_FLAGS;
                if rec_flags != flags {
                    flags = rec_flags;
                }
            }
            if rec.time >= last_key_time {
                break;
            }
        }
        let prev = self.runtime.cutscene_records.records[prev_idx];
        let next = if prev.time < last_key_time {
            self.runtime
                .cutscene_records
                .records
                .get(prev_idx + 1)
                .copied()
                .unwrap_or(prev)
        } else {
            prev
        };
        let posed = if prev.rec_type == HUMAN_REC_TYPE_POSED {
            Some(prev)
        } else {
            None
        };
        let (mut pos, mut rot) = if time <= prev.time {
            (prev.pos, prev.rot)
        } else if next.time > prev.time && time < next.time {
            if (prev.anim & HUMAN_REC_ANIM_NO_BLEND) != 0 {
                (prev.pos, prev.rot)
            } else {
                let f = ((i64::from(time) - i64::from(prev.time)) as f32
                    / (i64::from(next.time) - i64::from(prev.time)) as f32)
                    .clamp(0.0, 1.0);
                let p = vec3_add(vec3_scale(prev.pos, 1.0 - f), vec3_scale(next.pos, f));
                let r = quat_slerp(prev.rot, next.rot, f);
                (p, r)
            }
        } else {
            (next.pos, next.rot)
        };
        if anim >= HUMAN_REC_ANIM_CUTSCENE {
            let cutscene_idx = (anim - HUMAN_REC_ANIM_CUTSCENE) as usize;
            if let Some(a) = backend.cutscene_get_anim_by_index(cutscene_idx) {
                self.runtime.tck_on = (flags & HUMAN_REC_ANIM_TCK) != 0
                    && a.tck.as_ref().is_some_and(|t| t.length > 0);
                let raw_t = time.wrapping_sub(anim_time);
                let t = if (flags & HUMAN_REC_ANIM_LOOP) != 0 && a.end_time > 0 {
                    i64::from(raw_t).rem_euclid(i64::from(a.end_time)) as i32
                } else {
                    raw_t
                };
                backend.model_stop_animation(1);
                backend.model_set_animation(a.anim_set_id, 0, 1.0, 0);
                backend.model_set_anim_time(0, t);
                if self.runtime.tck_on {
                    if let Some(tck) = a.tck {
                        self.runtime.tck_time = t as u32;
                        let (offset, maybe_dir) = tck.sample(self.runtime.tck_time, false);
                        let m = mat4_set_rot(rot);
                        pos = vec3_add(pos, mat4_mul_dir(offset, &m));
                        if let Some(dir) = maybe_dir {
                            rot = quat_set_dir(mat4_mul_dir(dir, &m), 0.0);
                        }
                    }
                }
            }
            backend.model_tick(0);
            backend.model_update();
        }
        backend.frame_set_pos_rot_update(pos, rot);
        if self.base_frame.is_some() {
            if let Some(base_pos) = backend.base_frame_world_pos() {
                backend.scene_set_frame_sector_pos(base_pos);
            }
        } else {
            let wp = backend.frame_world_pos();
            backend.scene_set_frame_sector_pos([wp[0], wp[1] + 0.5, wp[2]]);
        }
        let kind = ((prev.anim >> HUMAN_REC_LINK_KIND_SHIFT) & HUMAN_REC_LINK_KIND_MASK) as i32;
        if kind != 0 {
            let id = (prev.anim >> HUMAN_REC_LINK_ID_SHIFT) & HUMAN_REC_LINK_ID_MASK;
            if id == HUMAN_REC_LINK_NONE {
                backend.set_cutscene_link(None, kind);
            } else if let Some(act) = backend.resolve_cutscene_link_actor((id + 0x100) as i32) {
                backend.set_cutscene_link(Some(act), kind);
            }
        }
        match prev.anim >> HUMAN_REC_POSE_SHIFT {
            HUMAN_POSEF_NULL_ROTATE => {
                self.pose_null_rotate();
                return true;
            }
            x if x == (HUMAN_POSEF_AIMED | HUMAN_POSEF_NEW)
                || x == (HUMAN_POSEF_FORCE_RECORD | HUMAN_POSEF_AIMED | HUMAN_POSEF_NEW) =>
            {
                if let Some(p) = posed {
                    backend.pose_set_pose_aimed(p.pose_pos);
                }
            }
            HUMAN_POSEF_NEW => {
                if let Some(p) = posed {
                    backend.pose_set_pose_normal(p.pose_pos);
                }
                return true;
            }
            _ => {}
        }
        true
    }

    /// GAME 0x56c7c0 (RVA 0x16c7c0) `C_human::GetRecordPos` (`C_human.cpp:569-670`):
    /// evaluates the recorded position at `time`, blending between neighboring
    /// keys and adding any active cutscene `.tck` offset rotated by the record's
    /// orientation (returning `[0.0; 3]` when no records exist).
    pub fn get_record_pos(
        &mut self,
        time: i32,
        anim_lookup: &dyn Fn(usize) -> Option<HumanCutsceneAnim>,
    ) -> HumanVec3 {
        if self.runtime.cutscene_records.records.is_empty() {
            return [0.0; 3];
        }
        let last_key_time = self.runtime.cutscene_records.last_key_time;
        let first = self.runtime.cutscene_records.records[0];
        let mut anim = (first.anim & HUMAN_REC_ANIM) as i32;
        let mut flags = first.anim & HUMAN_REC_ANIM_FLAGS;
        let mut anim_time = first.time;
        let mut prev_idx = 0usize;
        for (idx, rec) in self.runtime.cutscene_records.records.iter().enumerate() {
            if rec.time > last_key_time {
                break;
            }
            if rec.time <= time {
                prev_idx = idx;
                let rec_anim = (rec.anim & HUMAN_REC_ANIM) as i32;
                if rec_anim != anim {
                    anim = rec_anim;
                    anim_time = rec.time;
                }
                let rec_flags = rec.anim & HUMAN_REC_ANIM_FLAGS;
                if rec_flags != flags {
                    flags = rec_flags;
                }
            }
            if rec.time >= last_key_time {
                break;
            }
        }
        let prev = self.runtime.cutscene_records.records[prev_idx];
        let next = if prev.time < last_key_time {
            self.runtime
                .cutscene_records
                .records
                .get(prev_idx + 1)
                .copied()
                .unwrap_or(prev)
        } else {
            prev
        };
        let timed = prev.rec_type == HUMAN_REC_TYPE_TIMED || prev.rec_type == HUMAN_REC_TYPE_POSED;
        let mut blended = false;
        let (mut pos, mut rot) = if time <= prev.time {
            (prev.pos, prev.rot)
        } else if next.time > prev.time && time < next.time {
            let f = ((i64::from(time) - i64::from(prev.time)) as f32
                / (i64::from(next.time) - i64::from(prev.time)) as f32)
                .clamp(0.0, 1.0);
            blended = true;
            let p = vec3_add(vec3_scale(prev.pos, 1.0 - f), vec3_scale(next.pos, f));
            let r = quat_slerp(prev.rot, next.rot, f);
            (p, r)
        } else {
            (next.pos, next.rot)
        };
        if anim >= HUMAN_REC_ANIM_CUTSCENE {
            if let Some(a) = anim_lookup((anim - HUMAN_REC_ANIM_CUTSCENE) as usize) {
                let anim_start = if timed {
                    (a.end_time as f32 * (prev.anim_pos & HUMAN_REC_ANIM_POS_MASK) as f32 * 0.01)
                        as i32
                } else {
                    0
                };
                self.runtime.tck_on = (flags & HUMAN_REC_ANIM_TCK) != 0
                    && a.tck.as_ref().is_some_and(|t| t.length > 0);
                if self.runtime.tck_on {
                    if let Some(tck) = a.tck {
                        self.runtime.tck_time =
                            anim_start.wrapping_sub(anim_time).wrapping_add(time) as u32;
                        let (offset, _) = tck.sample(self.runtime.tck_time, true);
                        if blended {
                            pos = prev.pos;
                            rot = prev.rot;
                        }
                        let m = mat4_set_rot(rot);
                        pos = vec3_add(pos, mat4_mul_dir(offset, &m));
                    }
                }
            }
        }
        pos
    }

    /// GAME 0x56cc70 (RVA 0x16cc70) `C_human::GetRecordRot` (`C_human.cpp:676-785`):
    /// evaluates the recorded rotation at `time`, slerping between neighboring
    /// keys and applying any active cutscene `.tck` direction (returning
    /// `[0.0; 4]` when no records exist).
    pub fn get_record_rot(
        &mut self,
        time: i32,
        anim_lookup: &dyn Fn(usize) -> Option<HumanCutsceneAnim>,
    ) -> HumanQuat {
        if self.runtime.cutscene_records.records.is_empty() {
            return [0.0; 4];
        }
        let last_key_time = self.runtime.cutscene_records.last_key_time;
        let first = self.runtime.cutscene_records.records[0];
        let mut anim = (first.anim & HUMAN_REC_ANIM) as i32;
        let mut flags = first.anim & HUMAN_REC_ANIM_FLAGS;
        let mut anim_time = first.time;
        let mut prev_idx = 0usize;
        for (idx, rec) in self.runtime.cutscene_records.records.iter().enumerate() {
            if rec.time > last_key_time {
                break;
            }
            if rec.time <= time {
                prev_idx = idx;
                let rec_anim = (rec.anim & HUMAN_REC_ANIM) as i32;
                if rec_anim != anim {
                    anim = rec_anim;
                    anim_time = rec.time;
                }
                let rec_flags = rec.anim & HUMAN_REC_ANIM_FLAGS;
                if rec_flags != flags {
                    flags = rec_flags;
                }
            }
            if rec.time >= last_key_time {
                break;
            }
        }
        let prev = self.runtime.cutscene_records.records[prev_idx];
        let next = if prev.time < last_key_time {
            self.runtime
                .cutscene_records
                .records
                .get(prev_idx + 1)
                .copied()
                .unwrap_or(prev)
        } else {
            prev
        };
        let timed = prev.rec_type == HUMAN_REC_TYPE_TIMED || prev.rec_type == HUMAN_REC_TYPE_POSED;
        let mut blended = false;
        let mut rot = if time <= prev.time {
            prev.rot
        } else if next.time > prev.time && time < next.time {
            let f = ((i64::from(time) - i64::from(prev.time)) as f32
                / (i64::from(next.time) - i64::from(prev.time)) as f32)
                .clamp(0.0, 1.0);
            blended = true;
            quat_slerp(prev.rot, next.rot, f)
        } else {
            next.rot
        };
        if anim >= HUMAN_REC_ANIM_CUTSCENE {
            if let Some(a) = anim_lookup((anim - HUMAN_REC_ANIM_CUTSCENE) as usize) {
                let anim_start = if timed {
                    (a.end_time as f32 * (prev.anim_pos & HUMAN_REC_ANIM_POS_MASK) as f32 * 0.01)
                        as i32
                } else {
                    0
                };
                self.runtime.tck_on = (flags & HUMAN_REC_ANIM_TCK) != 0
                    && a.tck.as_ref().is_some_and(|t| t.length > 0);
                if self.runtime.tck_on {
                    if let Some(tck) = a.tck {
                        self.runtime.tck_time =
                            anim_start.wrapping_sub(anim_time).wrapping_add(time) as u32;
                        let (_offset, maybe_dir) = tck.sample(self.runtime.tck_time, true);
                        if blended {
                            rot = prev.rot;
                        }
                        let m = mat4_set_rot(rot);
                        if let Some(dir) = maybe_dir {
                            rot = quat_set_dir(mat4_mul_dir(dir, &m), 0.0);
                        }
                    }
                }
            }
        }
        rot
    }

    /// GAME 0x56e3b0 (RVA 0x16e3b0) `ai_loc::Update` (`C_human.cpp:1103-1161`):
    /// refreshes the human's walking-web node/connection (throttled to 2 m and
    /// 5 s after the first update), collects matching AI segment specials, and
    /// prunes specials older than 4 s.
    pub fn ai_loc_update(&mut self, backend: &mut dyn HumanAiLocUpdateBackend) {
        if self.car.is_some() {
            return;
        }
        let Some(mut loc) = self.runtime.loc else {
            return;
        };
        if backend.web_path_num_nodes() == 0 {
            loc.flags = 0;
            self.runtime.loc = Some(loc);
            return;
        }
        let pos = backend.frame_world_pos();
        let game_time = backend.game_time();
        let d = vec3_sub(pos, loc.pos);
        if (loc.flags & AILOC_UPDATED) != 0 {
            if vec3_square(d) < 4.0 {
                return;
            }
            if game_time < loc.time.wrapping_add(5000) {
                return;
            }
        }
        let (node, found) = backend.wayfind_get_position(pos, 3);
        loc.node = node;
        loc.flags = 0;
        loc.pos = pos;
        loc.time = game_time;
        if (found & 1) != 0 {
            let num_conns = backend.node_num_conns(node);
            let mut matched_conn = false;
            for conn_idx in 0..num_conns {
                if backend.is_in_connection(node, conn_idx, pos) {
                    loc.conn = conn_idx as u32;
                    loc.other_node = backend.node_conn_other(node, conn_idx);
                    loc.flags |= AILOC_CONN | AILOC_UPDATED;
                    matched_conn = true;
                    break;
                }
            }
            if !matched_conn {
                loc.flags |= AILOC_NODE | AILOC_UPDATED;
            }
        } else {
            loc.flags |= AILOC_UPDATED;
        }
        let num_segs = backend.num_segments();
        for seg_idx in 0..num_segs {
            if backend.segment_num_indexes(seg_idx) == 0 {
                continue;
            }
            let in_seg = if (loc.flags & AILOC_CONN) != 0 {
                backend.segment_exist_index(seg_idx, loc.node)
                    || backend.segment_exist_index(seg_idx, loc.other_node)
            } else {
                backend.segment_exist_index(seg_idx, loc.node)
            };
            if !in_seg {
                continue;
            }
            let num_specials = backend.segment_num_specials(seg_idx);
            for spec_idx in 0..num_specials {
                let (seg_type, special) = backend.segment_get_special(seg_idx, spec_idx);
                if backend.segment_is_in_special(seg_idx, pos) {
                    ai_loc_add_segment(&mut self.runtime.loc_segs, seg_type, special, game_time);
                }
            }
        }
        ai_loc_seg_list_update(&mut self.runtime.loc_segs, game_time);
        self.runtime.loc = Some(loc);
    }

    /// GAME 0x56efd0 (RVA 0x16efd0) `C_human::C_human` (`C_human.cpp:1274-1295`):
    /// initializes actor type/subtype (`ACTOR_HUMAN`/`ACTORSUB_HUMAN`), default
    /// voice (`HUMAN_VOICE_DEFAULT = 12`), and all 16 default `max_properties`.
    pub fn ctor(&mut self) {
        self.runtime.actor_type = ACTOR_HUMAN;
        self.runtime.actor_subtype = ACTORSUB_HUMAN;
        self.voice_index = HUMAN_VOICE_DEFAULT;
        self.properties = HumanProperties::constructor();
    }

    /// GAME 0x56f350 (RVA 0x16f350) `C_human::Init` (`C_human.cpp:1308-1323`):
    /// requires a model frame when present, delegates to `C_actor::Init`,
    /// clears `human_type`, locates and disables `targetE`/`targetN`, and caches
    /// `base_frame`.
    pub fn init(
        &mut self,
        frame_is_present: bool,
        frame_is_model: bool,
        backend: &mut dyn HumanInitBackend,
    ) -> bool {
        if frame_is_present && !frame_is_model {
            return false;
        }
        if !backend.actor_init() {
            return false;
        }
        self.human_type_mask = 0;
        self.target_e = backend.find_child_target("targetE");
        self.target_n = backend.find_child_target("targetN");
        if let Some(te) = self.target_e {
            backend.set_frame_on(te, false);
        }
        if let Some(tn) = self.target_n {
            backend.set_frame_on(tn, false);
        }
        self.base_frame = backend.find_child_frame("base");
        true
    }

    /// GAME 0x56f4e0 (RVA 0x16f4e0) `C_human::LoadData` (`C_human.cpp:1400-1436`):
    /// bounds-checked reader for mission character data versions 1 through 6
    /// (`HUMAN_DATA_VERSION`), converting legacy 16-float and 15-float records
    /// via `read_old_char_struct` / `read_old_char_struct_ver4`.
    pub fn load_data(&mut self, bytes: &[u8]) -> bool {
        let mut reader = ActorDataReader::new(bytes);
        let mut ver_buf = [0u8; 1];
        if !reader.read_bounded(&mut ver_buf) {
            return false;
        }
        let read_u32 = |r: &mut ActorDataReader<'_>| -> Option<u32> {
            let mut b = [0u8; 4];
            if r.read_bounded(&mut b) {
                Some(u32::from_le_bytes(b))
            } else {
                None
            }
        };
        let read_f32_16 = |r: &mut ActorDataReader<'_>| -> Option<[f32; 16]> {
            let mut b = [0u8; 64];
            if !r.read_bounded(&mut b) {
                return None;
            }
            Some(std::array::from_fn(|i| {
                f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]])
            }))
        };
        let read_f32_15 = |r: &mut ActorDataReader<'_>| -> Option<[f32; 15]> {
            let mut b = [0u8; 60];
            if !r.read_bounded(&mut b) {
                return None;
            }
            Some(std::array::from_fn(|i| {
                f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]])
            }))
        };
        let floats_to_props = |vals: [f32; 16]| -> HumanProperties {
            let mut raw = [0u8; 64];
            for (i, v) in vals.iter().enumerate() {
                raw[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            HumanProperties::from_record(raw)
        };
        match ver_buf[0] {
            1 => {
                if read_u32(&mut reader).is_none() || read_u32(&mut reader).is_none() {
                    return false;
                }
                let Some(old) = read_f32_16(&mut reader) else {
                    return false;
                };
                self.properties = floats_to_props(read_old_char_struct(&old));
                true
            }
            2 => {
                let Some(old) = read_f32_16(&mut reader) else {
                    return false;
                };
                self.properties = floats_to_props(read_old_char_struct(&old));
                true
            }
            3 => {
                let Some(ht) = read_u32(&mut reader) else {
                    return false;
                };
                let Some(old) = read_f32_16(&mut reader) else {
                    return false;
                };
                self.human_type_mask = ht;
                self.properties = floats_to_props(read_old_char_struct(&old));
                true
            }
            4 => {
                let Some(ht) = read_u32(&mut reader) else {
                    return false;
                };
                let Some(old) = read_f32_15(&mut reader) else {
                    return false;
                };
                self.human_type_mask = ht;
                self.properties = floats_to_props(read_old_char_struct_ver4(&old));
                true
            }
            5 => {
                let Some(ht) = read_u32(&mut reader) else {
                    return false;
                };
                let mut raw = [0u8; 64];
                if !reader.read_bounded(&mut raw) {
                    return false;
                }
                self.human_type_mask = ht;
                self.properties = HumanProperties::from_record(raw);
                true
            }
            HUMAN_DATA_VERSION => {
                let Some(ht) = read_u32(&mut reader) else {
                    return false;
                };
                let Some(vt) = read_u32(&mut reader) else {
                    return false;
                };
                let mut raw = [0u8; 64];
                if !reader.read_bounded(&mut raw) {
                    return false;
                }
                self.human_type_mask = ht;
                self.voice_index = vt;
                self.properties = HumanProperties::from_record(raw);
                true
            }
            _ => true,
        }
    }

    /// GAME 0x56fa20 (RVA 0x16fa20) `C_human::SaveGameSave`
    /// (`C_human.cpp:1451-1511`): writes `C_actor` state, the packed `0x17e`-byte
    /// `S_human_savegame` record (`HUMAN_SAVEGAME_VERSION = 6`), `car` and
    /// `using_car` references, and inventory data into `out`.
    pub fn save_game_save(
        &self,
        out: &mut Vec<u8>,
        backend: &mut dyn HumanSaveGameSaveBackend,
    ) -> bool {
        if !backend.actor_save_game_save(out) {
            return false;
        }
        if out.try_reserve(HUMAN_SAVEGAME_STRUCT_SIZE).is_err() {
            return false;
        }
        let start_len = out.len();
        let push_vec3 = |buf: &mut Vec<u8>, v: [f32; 3]| {
            buf.extend_from_slice(&v[0].to_le_bytes());
            buf.extend_from_slice(&v[1].to_le_bytes());
            buf.extend_from_slice(&v[2].to_le_bytes());
        };
        out.push(HUMAN_SAVEGAME_VERSION);
        push_vec3(out, self.runtime.pos);
        push_vec3(out, self.dir);
        out.extend_from_slice(&self.anim_id.to_le_bytes());
        out.extend_from_slice(&self.runtime.anim_set.to_le_bytes());
        out.extend_from_slice(&self.seat.to_le_bytes());
        out.push(u8::from(self.crouching));
        out.push(u8::from(self.aimed));
        out.push(u8::from(self.runtime.anim_left));
        out.push(u8::from(self.fire_held));
        push_vec3(out, self.runtime.throw_dir);
        out.extend_from_slice(&self.runtime.throw_time.to_le_bytes());
        out.push(u8::from(self.runtime.throw_swung));
        out.extend_from_slice(&(self.runtime.strike_time as i32).to_le_bytes());
        out.extend_from_slice(&self.strike_index.to_le_bytes());
        out.push(u8::from(self.guarding));
        out.push(u8::from(self.sniper_mode));
        out.extend_from_slice(&self.tilt.to_le_bytes());
        out.push(u8::from(self.runtime.pose_moving));
        push_vec3(out, self.runtime.pose_back1_dir);
        push_vec3(out, self.runtime.pose_back2_dir);
        push_vec3(out, self.runtime.pose_neck_dir);
        out.extend_from_slice(&(self.action_state as u16).to_le_bytes());
        out.extend_from_slice(&(self.vehicle_action as u16).to_le_bytes());
        out.extend_from_slice(&self.runtime.fall.to_le_bytes());
        push_vec3(out, self.velocity);
        out.extend_from_slice(&self.turn_speed.to_le_bytes());
        push_vec3(out, self.runtime.last_velocity);
        out.extend_from_slice(&self.runtime.velocity_ramp.to_le_bytes());
        push_vec3(out, self.runtime.ground_normal);
        out.extend_from_slice(&self.runtime.action_time.to_le_bytes());
        out.extend_from_slice(&self.runtime.dead_time.to_le_bytes());
        out.extend_from_slice(&self.agony_anim.to_le_bytes());
        out.extend_from_slice(&self.agony_count.to_le_bytes());
        out.extend_from_slice(&(self.runtime.last_fire_time as i32).to_le_bytes());
        out.extend_from_slice(&(self.runtime.track_test as i32).to_le_bytes());
        push_vec3(out, self.runtime.track_test_pos);
        out.extend_from_slice(&self.wagon.to_le_bytes());
        out.extend_from_slice(&self.runtime.idle_time.to_le_bytes());
        out.extend_from_slice(&self.runtime.breath_time.to_le_bytes());
        out.extend_from_slice(&[0u8; 0x14]);
        out.extend_from_slice(self.current_properties.record());
        out.extend_from_slice(self.properties.record());
        out.extend_from_slice(&i32::from(self.runtime.ground_material).to_le_bytes());
        out.extend_from_slice(&self.wingman.to_le_bytes());
        out.extend_from_slice(&self.wingman_name.to_le_bytes());
        out.extend_from_slice(&self.runtime.bleed_count.to_le_bytes());
        out.extend_from_slice(&self.runtime.bleed_time.to_le_bytes());
        out.extend_from_slice(&self.track_steps_max.to_le_bytes());
        out.extend_from_slice(&self.track_steps.to_le_bytes());
        out.push(self.track_texture);
        debug_assert_eq!(out.len() - start_len, HUMAN_SAVEGAME_STRUCT_SIZE);
        backend.save_actor_ref(out, self.car);
        backend.save_actor_ref(out, self.using_car);
        backend.save_inventory(out, &self.inventory);
        true
    }

    /// GAME 0x56fd30 (RVA 0x16fd30) `C_human::SaveGameLoad`
    /// (`C_human.cpp:1517-1690`): detaches prior vehicle camera/frame state,
    /// bounds-checks and deserializes the `0x17e`-byte `S_human_savegame`
    /// payload, restores cars/railway/inventory/wingman HUD/death/collisions
    /// and notifies stolen cars.
    pub fn save_game_load(
        &mut self,
        data: &[u8],
        cursor: &mut usize,
        backend: &mut dyn HumanSaveGameLoadBackend,
    ) -> bool {
        if !backend.actor_save_game_load(data, cursor) {
            return false;
        }
        if let Some(prev_car) = self.car {
            if backend.is_player() {
                match backend.actor_type(prev_car) {
                    ACTOR_CAR => {
                        if self.aimed {
                            backend.do_aimed(false);
                            backend.set_car_free_look(false);
                            backend.camera_enable_free_look(false, false);
                        }
                        backend.camera_leze_do_toyoty(false);
                        backend.camera_set_car_none();
                    }
                    ACTOR_RAILWAY => {
                        backend.camera_link(None);
                    }
                    _ => {}
                }
            }
            backend.frame_link_to_primary_sector(0);
        }
        let Some(end) = cursor.checked_add(HUMAN_SAVEGAME_STRUCT_SIZE) else {
            return false;
        };
        let Some(rec) = data.get(*cursor..end) else {
            return false;
        };
        if rec[0] != HUMAN_SAVEGAME_VERSION {
            return false;
        }
        *cursor = end;
        let rd_i16 = |off: usize| i16::from_le_bytes([rec[off], rec[off + 1]]);
        let rd_u16 = |off: usize| u16::from_le_bytes([rec[off], rec[off + 1]]);
        let rd_i32 =
            |off: usize| i32::from_le_bytes([rec[off], rec[off + 1], rec[off + 2], rec[off + 3]]);
        let rd_u32 =
            |off: usize| u32::from_le_bytes([rec[off], rec[off + 1], rec[off + 2], rec[off + 3]]);
        let rd_f32 = |off: usize| f32::from_bits(rd_u32(off));
        let rd_vec3 = |off: usize| [rd_f32(off), rd_f32(off + 4), rd_f32(off + 8)];

        let loaded_car = backend.load_actor_ref(data, cursor);
        let loaded_using_car = backend.load_actor_ref(data, cursor);
        self.car = loaded_car;
        self.using_car = loaded_using_car;

        let saved_pos = rd_vec3(0x01);
        let saved_dir = rd_vec3(0x0d);
        self.runtime.pos = saved_pos;
        self.dir = saved_dir;
        self.next_anim_id = rd_i32(0x19);
        self.anim_id = 0;
        self.runtime.anim_set = rd_i32(0x1d);
        self.seat = rd_i32(0x21);
        self.crouching = rec[0x25] != 0;
        self.aimed = rec[0x26] != 0;
        self.runtime.anim_left = rec[0x27] != 0;
        self.fire_held = rec[0x28] != 0;
        self.runtime.throw_dir = rd_vec3(0x29);
        self.runtime.throw_time = rd_i32(0x35);
        self.runtime.throw_swung = rec[0x39] != 0;
        self.runtime.strike_time = rd_i32(0x3a) as u32;
        self.strike_index = rd_i32(0x3e);
        self.guarding = rec[0x42] != 0;
        self.sniper_mode = rec[0x43] != 0;
        self.tilt = rd_f32(0x44);
        self.runtime.tilt = self.tilt;
        self.runtime.pose_moving = rec[0x48] != 0;
        self.runtime.pose_back1_dir = rd_vec3(0x49);
        self.runtime.pose_back2_dir = rd_vec3(0x55);
        self.runtime.pose_neck_dir = rd_vec3(0x61);
        self.action_state = i32::from(rd_u16(0x6d));
        self.vehicle_action = i32::from(rd_u16(0x6f));
        self.runtime.fall = rd_f32(0x71);
        self.velocity = rd_vec3(0x75);
        self.turn_speed = rd_f32(0x81);
        self.runtime.last_velocity = rd_vec3(0x85);
        self.runtime.velocity_ramp = rd_f32(0x91);
        self.runtime.ground_normal = rd_vec3(0x95);
        self.runtime.action_time = rd_i32(0xa1);
        self.runtime.dead_time = rd_i32(0xa5);
        self.agony_anim = rd_i32(0xa9);
        self.agony_count = rd_i32(0xad);
        self.runtime.last_fire_time = rd_i32(0xb1) as u32;
        self.runtime.track_test = rd_i32(0xb5) as u32;
        self.runtime.track_test_pos = rd_vec3(0xb9);
        self.wagon = rd_i32(0xc5);
        self.runtime.idle_time = rd_i32(0xc9);
        self.runtime.breath_time = rd_i32(0xcd);
        let mut cur_props = [0u8; 64];
        cur_props.copy_from_slice(&rec[0xe5..0x125]);
        self.current_properties = HumanProperties::from_record(cur_props);
        let mut max_props = [0u8; 64];
        max_props.copy_from_slice(&rec[0x125..0x165]);
        self.properties = HumanProperties::from_record(max_props);
        self.runtime.ground_material = rd_i32(0x165) as u8;
        self.wingman = rd_i32(0x169);
        self.wingman_name = rd_u32(0x16d);
        self.runtime.bleed_count = rd_i32(0x171);
        self.runtime.bleed_time = rd_i32(0x175);
        self.track_steps_max = rd_i16(0x179);
        self.track_steps = rd_i16(0x17b);
        self.track_texture = rec[0x17d];
        self.runtime.move_coll = 0;

        backend.frame_set_pos_dir_update(saved_pos, saved_dir);
        backend.person_anim(0.0, true, false);
        if let Some(c) = self.car {
            match backend.actor_type(c) {
                ACTOR_CAR => {
                    backend.intern_use_car(c, self.seat);
                    backend
                        .set_indicator_flag(INDF_SPEED_LIMITER, backend.car_speed_limit(c) < 800.0);
                }
                ACTOR_RAILWAY => {
                    self.using_car = Some(c);
                    backend.intern_use_railway(true);
                    self.runtime.pos = saved_pos;
                    self.dir = saved_dir;
                    backend.frame_set_pos_dir_update(saved_pos, saved_dir);
                }
                _ => {
                    self.car = None;
                }
            }
        }
        if let Some(c) = self.using_car {
            if backend.actor_type(c) == ACTOR_CAR {
                if self.vehicle_action == HUMAN_VEHICLE_CAR_IN {
                    self.car = Some(c);
                    self.using_car = None;
                    backend.car_lock_vehicle(c, false);
                    backend.car_open_door(c, self.seat, 0.0, true);
                    backend.intern_use_car(c, self.seat);
                    backend
                        .set_indicator_flag(INDF_SPEED_LIMITER, backend.car_speed_limit(c) < 800.0);
                } else {
                    self.vehicle_action = 0;
                    self.using_car = None;
                    self.car = None;
                    let rot_mat = backend.car_rot_matrix(c);
                    let mut side = mat4_mul_dir([1.0, 0.0, 0.0], &rot_mat);
                    if backend.car_is_seat_left(c, self.seat) {
                        side = [-side[0], -side[1], -side[2]];
                    }
                    self.runtime.pos = vec3_add(self.runtime.pos, side);
                    backend.frame_set_pos_update(self.runtime.pos);
                }
            }
        }
        backend.load_inventory(data, cursor, &mut self.inventory);
        backend.change_weapon_model();
        if self.wingman > -1 {
            backend.player_set_wingman_name(self.wingman, self.wingman_name);
            let wingman_flag = match self.wingman {
                0 => INDF_WINGMAN1,
                1 => INDF_WINGMAN2,
                2 => INDF_WINGMAN3,
                3 => INDF_WINGMAN4,
                _ => 0,
            };
            if wingman_flag != 0 {
                backend.set_indicator_flag(wingman_flag, true);
            }
            let max_e = self.properties.float_component(HUMAN_PROPERTY_ENERGY);
            let cur_e = self
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY);
            let mut lives = if max_e > 0.0 && max_e.is_finite() {
                (cur_e / max_e * 100.0) as i32
            } else {
                0
            };
            if self.alive && lives < 1 {
                lives = 1;
            }
            backend.player_set_wingman_lives(self.wingman, lives);
        }
        if self.car.is_none()
            && self
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY)
                < 0.01
        {
            backend.intern_force_death();
        }
        if self.runtime.act_state == ACTSTATE_ACTIVE && !self.colls_active {
            self.colls_active = true;
            self.runtime.colls_active = true;
            backend.activate_colls(HUMAN_COLLS_ALL);
        } else if self.runtime.act_state != ACTSTATE_ACTIVE && self.colls_active {
            self.colls_active = false;
            self.runtime.colls_active = false;
            backend.deactivate_colls(false);
        }
        if let Some(c) = self.car {
            if backend.actor_type(c) == ACTOR_CAR {
                backend.car_is_stolen(c);
            }
        }
        if let Some(c) = self.using_car {
            if backend.actor_type(c) == ACTOR_CAR {
                backend.car_is_stolen(c);
            }
        }
        true
    }
    /// GAME 0x570740 (RVA 0x170740) `C_human::AI` (`C_human.cpp:1753-2086`):
    /// processes deferred car actions, aborted car stealing, 5-second rolling
    /// hit-ratio stats, fire-action table stepping (reloads, cartridges,
    /// shell-by-shell continuation), and active melee strike sweeps against
    /// dynamic actors and level materials.
    pub fn ai(&mut self, time_ms: u32, backend: &mut dyn HumanAiBackend) {
        if self.runtime.freeze_time > 0 {
            return;
        }
        if self.runtime.next_car_action > HUMAN_CAR_ACTION_DUE - 1 {
            self.runtime.car_action_time =
                self.runtime.car_action_time.wrapping_sub(time_ms as i32);
            if self.runtime.car_action_time != 0 {
                match self.runtime.next_car_action {
                    x if x == HUMAN_CAR_ACTION_DUE + HUMAN_CAR_ACTION_CLIMB_OVER => {
                        backend.do_climb_in_car_lr();
                    }
                    x if x == HUMAN_CAR_ACTION_DUE + HUMAN_CAR_ACTION_GET_OUT => {
                        if let Some(car) = self.car {
                            if backend.actor_is_car(car) && self.seat > -1 {
                                backend.use_actor_out(car);
                            }
                        }
                    }
                    _ => {}
                }
                self.runtime.next_car_action = 0;
            }
        }
        if !self.loading_shells
            && backend.anim_machine_ext_id() == EXT_ID_SHOTGUN_RELOAD
            && backend
                .fire_step_info(self.fire_action, self.fire_step)
                .action
                == FIRE_ACTION_END
        {
            backend.anim_machine_del_extended_anim(4.0);
        }
        if self.runtime.stealing_car.is_some() && self.action_state != HUMAN_ACTION_STEAL {
            backend.clear_indicator_flags(INDF_THIEF);
            self.runtime.stealing_car = None;
            self.runtime.action_time = -1;
            if let Some(wm) = self.runtime.weapon_model {
                backend.set_weapon_model_on(wm, true);
            }
            if let Some(wm2) = self.runtime.weapon_model2 {
                backend.set_weapon_model_on(wm2, true);
            }
            backend.stop_3d_sound(self.runtime.steal_sound, false, 0.001);
            backend.shvestky_car_steal(false, false);
            backend.camera_enable_free_look(false, false);
        }
        if self.runtime.ratio_time >= 0 {
            self.runtime.hit_ratio = if self.runtime.shots != 0.0 && self.runtime.shots.is_finite()
            {
                self.runtime.hits / self.runtime.shots
            } else {
                0.0
            };
            self.runtime.ratio_time = self.runtime.ratio_time.wrapping_sub(time_ms as i32);
            if self.runtime.ratio_time < 0 {
                self.runtime.ratio_time = 5000;
                self.runtime.shots = self.runtime.shots - self.runtime.prev_shots + 1.0;
                self.runtime.prev_shots = self.runtime.shots;
                self.runtime.hits = self.runtime.hits - self.runtime.prev_hits + 1.0;
                self.runtime.prev_hits = self.runtime.hits;
            }
        }

        // Fire-action step progression (bounded against degenerate zero-duration tables).
        let mut step_info = backend.fire_step_info(self.fire_action, self.fire_step);
        if step_info.action != FIRE_ACTION_END {
            self.fire_time = self.fire_time.wrapping_add(time_ms as i32);
            for _ in 0..64 {
                step_info = backend.fire_step_info(self.fire_action, self.fire_step);
                if self.fire_time < step_info.time_ms {
                    break;
                }
                self.fire_time = self.fire_time.wrapping_sub(step_info.time_ms);
                self.fire_step = self.fire_step.wrapping_add(1);
                step_info = backend.fire_step_info(self.fire_action, self.fire_step);
                let (loaded, spare) = self.inventory.get_ammo();
                if step_info.action == FIRE_ACTION_RELOAD
                    && (loaded != 0 || spare == 0)
                    && !self.reload_forced
                {
                    self.fire_step = self.fire_step.wrapping_add(1);
                    step_info = backend.fire_step_info(self.fire_action, self.fire_step);
                }
                if step_info.action == FIRE_ACTION_END {
                    if self.inventory.right_hand().item_id() != 0 {
                        self.inventory.right_hand_mut().set_clip_out(0);
                    }
                    break;
                }
                match step_info.action {
                    FIRE_ACTION_RELOAD => {
                        self.reloading = true;
                        if let Some(rs) = self.runtime.reload_sound {
                            backend.sound_set_on(rs, true);
                        }
                        let seated_in_car = match self.car {
                            Some(c) => backend.actor_is_car(c) && self.seat != HUMAN_SEAT_NONE,
                            None => false,
                        };
                        if !seated_in_car {
                            self.aimed = false;
                            self.runtime.idle_time = backend.rnd(5000).wrapping_add(5000) as i32;
                            self.runtime.breath_time = -1;
                            let gun = backend.right_hand_gun_anim();
                            let anim_name = if self.crouching {
                                format!("gun0{gun} drep Reload.i3d")
                            } else {
                                format!("gun0{gun} stoj Reload.i3d")
                            };
                            if gun != GUN_ANIM_SHOTGUN
                                || backend.anim_machine_ext_id() != EXT_ID_SHOTGUN_RELOAD
                            {
                                backend
                                    .play_reload_extended_anim(&anim_name, gun == GUN_ANIM_SHOTGUN);
                            }
                        }
                    }
                    FIRE_ACTION_CARTRIDGE => {
                        if let Some(cf) = self.runtime.cartridge_frame {
                            if !self.reload_forced {
                                let close_range = backend.right_hand_is_close_range();
                                backend.new_cartridge(cf, self.dir, close_range, false);
                            }
                        }
                    }
                    FIRE_ACTION_RESTART => {
                        self.fire_time = time_ms as i32;
                    }
                    _ => {}
                }
            }
        }

        if self.reloading
            && backend
                .fire_step_info(self.fire_action, self.fire_step)
                .action
                == FIRE_ACTION_END
        {
            self.reloading = false;
            self.reload_forced = false;
            self.reload_effects = false;
            let right_id = self.inventory.right_hand().item_id();
            let inf_ammo = (backend.game_cheats() & GAMEF_INFINITE_AMMO) != 0;
            let saved_spare = self.inventory.right_hand().ammo_spare();
            if i32::from(right_id) == GAMEITEM_SHOTGUN {
                backend.inventory_nabij_jeden(&mut self.inventory);
            } else {
                backend.inventory_nabij(&mut self.inventory);
            }
            if inf_ammo && right_id != 0 {
                let loaded_now = self.inventory.right_hand().ammo_loaded();
                self.inventory
                    .right_hand_mut()
                    .set_ammo(loaded_now, saved_spare);
            }
            if backend.is_player() {
                let (loaded, spare) = self.inventory.get_ammo();
                backend.player_set_ammo(loaded, spare);
            }
        }

        if self.loading_shells {
            if !self.aimed {
                self.aimed = true;
            }
            if backend
                .fire_step_info(self.fire_action, self.fire_step)
                .action
                == FIRE_ACTION_END
            {
                if i32::from(self.inventory.right_hand().item_id()) == GAMEITEM_SHOTGUN
                    && backend.inventory_muze_nabit_jeden(&self.inventory)
                {
                    backend.do_reload();
                } else {
                    self.loading_shells = false;
                    backend.anim_machine_del_extended_anim(4.0);
                }
            }
        }

        if !self.runtime.striking {
            return;
        }
        backend.set_next_coll_owners();
        let mut sound: i32 = -1;
        let frame_count = self.runtime.num_strike_frames.min(4);
        let right_id = self.inventory.right_hand().item_id();
        let strength = self
            .current_properties
            .float_component(HUMAN_PROPERTY_STRENGTH);
        for i in 0..frame_count {
            let cur = backend.strike_frame_world_pos(i);
            let prev = self.runtime.strike_pos[i];
            let d = vec3_sub(cur, prev);
            let mut hit = false;
            if let Some(coll) = backend.test_line_v_inner_dyn(prev, d) {
                hit = true;
                if coll.is_dynamic {
                    if let Some(act) = coll.owner {
                        match coll.owner_type {
                            ACTOR_CAR => {
                                if backend.is_player() {
                                    backend.player_set_car_damage(act);
                                }
                                sound = SOUND_STRIKE_CAR;
                            }
                            ACTOR_DROP_OUT | ACTOR_CRASH_OBJ | ACTOR_PUBLIC_PHYSICS
                            | ACTOR_BOX_NEW => {
                                if coll.owner_material > -1 {
                                    sound = backend.material_shot_sound(coll.owner_material);
                                }
                            }
                            ACTOR_PLAYER | ACTOR_DON_OCAS | ACTOR_ENTITY => {
                                sound = match right_id {
                                    0 | GAMEITEM_KNUCKLEDUSTER => SOUND_STRIKE_PUNCH,
                                    GAMEITEM_KNIFE | GAMEITEM_CROWBAR | GAMEITEM_BOTTLE
                                    | GAMEITEM_SWORD => SOUND_STRIKE_KNIFE,
                                    _ => SOUND_STRIKE_BAT,
                                };
                            }
                            _ => {}
                        }
                        let mut damage = match right_id {
                            0 => 4.0f32,
                            GAMEITEM_KNUCKLEDUSTER => 7.0,
                            GAMEITEM_KNIFE => 6.0,
                            GAMEITEM_BASEBALL_BAT => 10.0,
                            GAMEITEM_SWORD => 50.0,
                            _ => 5.0,
                        };
                        if coll.owner_type == ACTOR_PLAYER || coll.owner_type == ACTOR_ENTITY {
                            if Self::can_hit_filter_human_type(
                                self.human_type_mask,
                                coll.owner_human_type,
                                coll.owner_angry_focus,
                            ) && backend.test_shot_collision(act, prev, d)
                            {
                                damage *= strength;
                                if self.strike_index == -1 {
                                    damage *= 2.0;
                                    if right_id == GAMEITEM_BASEBALL_BAT
                                        || right_id == GAMEITEM_KNIFE
                                    {
                                        let my_dir = backend.world_dir();
                                        let angle = vec3_angle_to(my_dir, coll.owner_world_dir);
                                        let to_target =
                                            vec3_sub(coll.owner_world_pos, backend.world_pos());
                                        let angle_to = vec3_angle_to(my_dir, to_target);
                                        let pi = std::f32::consts::PI;
                                        if angle.is_finite()
                                            && angle_to.is_finite()
                                            && angle < pi * 0.4
                                            && angle_to < pi * 0.3
                                        {
                                            damage = coll.owner_energy + 1.0;
                                            if right_id == GAMEITEM_BASEBALL_BAT {
                                                sound = SOUND_STRIKE_BACK;
                                            }
                                        }
                                    }
                                }
                                if backend.particles_option() >= OPTION_MEDIUM {
                                    backend.create_particle(
                                        SHOTPARTICLE_BODY,
                                        coll.hit_pos,
                                        coll.normal,
                                    );
                                }
                                let part = backend.rnd(2).wrapping_add(HIT_PART_BODY);
                                backend.hit_actor(
                                    act,
                                    HIT_STROKE,
                                    d,
                                    coll.hit_pos,
                                    coll.normal,
                                    damage,
                                    part,
                                    None,
                                );
                                if backend.shvestky_active() {
                                    backend.shvestky_human_boxing();
                                }
                                self.runtime.striking = false;
                                break;
                            }
                            sound = -1;
                            hit = false;
                        } else {
                            if backend.shvestky_active() && coll.owner_type == ACTOR_DON_OCAS {
                                backend.shvestky_human_boxing();
                            }
                            backend.hit_actor(
                                act,
                                HIT_STROKE,
                                d,
                                coll.hit_pos,
                                coll.normal,
                                damage * strength,
                                0,
                                coll.frame,
                            );
                            self.runtime.striking = false;
                            break;
                        }
                    }
                } else {
                    if coll.material == MAT_CRASH {
                        if self.weapon_kind == WEAPON_KIND_BAT {
                            let crash_dir = vec3_scale(vec3_normalize(d), 2.0);
                            let f = match right_id {
                                0 => 4.0f32,
                                GAMEITEM_KNUCKLEDUSTER => 7.0,
                                GAMEITEM_KNIFE => 6.0,
                                GAMEITEM_BASEBALL_BAT => 10.0,
                                _ => 5.0,
                            };
                            let mut power = f * strength;
                            if self.strike_index == -1 {
                                power *= 2.0;
                            }
                            backend.create_crash_model(coll.frame, prev, crash_dir, power);
                        }
                    } else if coll.material == MAT_GLASS {
                        if self.weapon_kind != WEAPON_KIND_KNIFE {
                            let glass_dir = vec3_scale(vec3_normalize(d), 0.3);
                            backend.break_glass(coll.frame, glass_dir, "lustr1.wav", true);
                        }
                    } else {
                        let slot = match right_id {
                            0 | GAMEITEM_KNUCKLEDUSTER => 2,
                            GAMEITEM_KNIFE | GAMEITEM_CROWBAR | GAMEITEM_BOTTLE
                            | GAMEITEM_SWORD => 1,
                            _ => 0,
                        };
                        sound = backend.material_strike_sound(coll.material, slot);
                    }
                    if coll.material == MAT_MASLOVKA {
                        hit = false;
                    }
                    self.runtime.striking = false;
                }
            }
            if hit {
                backend.generate_debris(prev, 5, 0.02, 0.5, 2.0);
            }
            self.runtime.strike_pos[i] = cur;
        }
        backend.clear_next_coll_owner();
        if sound > -1 {
            backend.play_shoot_sound(sound, self.runtime.pos);
        }
    }

    /// GAME 0x572b80 (RVA 0x172b80) `C_human::Update` (`C_human.cpp:2363-2709`):
    /// advances one human simulation tick — freeze/strike timers, cutscene fast
    /// path, carried dead body tick, blob/loc logs, velocity ramp and turning,
    /// movement, weapon/pump effects, animation completion and vehicle-action
    /// transitions, car-seat stances, bleeding, look/pose interpolation, track
    /// collision testing, firearm/melee-guard updates, frame/sector placement,
    /// idle breaths, dynamic collisions, and death settling.
    pub fn update(&mut self, time_ms: u32, backend: &mut dyn HumanUpdateBackend) {
        if self.runtime.freeze_time > 0 {
            self.runtime.freeze_time = self.runtime.freeze_time.wrapping_sub(time_ms as i32);
            return;
        }
        if self.strike_anim_time >= 0 {
            self.strike_anim_time = self.strike_anim_time.wrapping_sub(time_ms as i32);
        }
        if (self.runtime.act_flags & (ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_PLAY)) != 0 {
            backend.call_ai(time_ms);
            if self.base_frame.is_some() {
                if let Some(bp) = backend.base_frame_world_pos() {
                    backend.scene_set_frame_sector_pos(bp);
                }
            }
            if self.weapon_kind > WEAPON_KIND_FISTS
                && self.weapon_kind <= WEAPON_KIND_SMG
                && self.fire_held
            {
                backend.call_shooting();
            }
            return;
        }
        if self.runtime.dead_body_human != 0 {
            backend.dead_body_extern_ai_update(self.runtime.dead_body_human, time_ms);
            if !self.carrying_dead_body() {
                self.runtime.dead_body_time =
                    self.runtime.dead_body_time.wrapping_sub(time_ms as i32);
                if self.runtime.dead_body_time <= 0 {
                    self.runtime.dead_body_human = 0;
                }
            }
        }
        let owner_id = self.runtime.loc.map_or(1, |l| l.actor.max(1));
        blob_log_push(
            &mut self.runtime.blob_log,
            owner_id,
            backend.frame_world_pos(),
            backend.frame_world_dir(),
            backend.game_time(),
            self.crouching,
            self.fire_held,
            self.anim_id,
        );
        backend.ai_loc_update();

        // Walk velocity ramp up/down.
        if self.action_state != HUMAN_ACTION_JUMP {
            if self.car.is_none() && self.using_car.is_none() {
                if vec3_square(self.velocity) < 1e-16 {
                    if self.runtime.velocity_ramp > 0.0 {
                        self.runtime.velocity_ramp -= time_ms as f32 * 0.004;
                        if self.runtime.velocity_ramp < 0.0 {
                            self.runtime.velocity_ramp = 0.0;
                        }
                        self.action_state = HUMAN_ACTION_WALK;
                    }
                } else {
                    self.runtime.last_velocity = self.velocity;
                    if self.runtime.velocity_ramp < 1.0 {
                        self.runtime.velocity_ramp += time_ms as f32 * 0.004;
                        if self.runtime.velocity_ramp > 1.0 {
                            self.runtime.velocity_ramp = 1.0;
                        }
                        self.velocity = vec3_scale(self.velocity, self.runtime.velocity_ramp);
                    }
                }
            } else {
                let car_is_car = self.car.is_some_and(|c| backend.actor_is_car(c))
                    || self.using_car.is_some_and(|c| backend.actor_is_car(c));
                if car_is_car && self.seat != HUMAN_SEAT_NONE {
                    self.runtime.velocity_ramp = 0.0;
                    self.velocity = [0.0; 3];
                }
            }
        }

        // Turning around Y.
        if self.turn_speed.abs() > MATH_MRG_ZERO {
            let angle = time_ms as f32 * self.turn_speed * 0.001;
            self.dir = rotate_dir_y(self.dir, angle);
        }
        backend.call_movement(time_ms);
        if self.runtime.effect_step != 0 {
            backend.call_tick_weapon_effect(time_ms);
        }
        if self.runtime.pump_time > 0 {
            self.runtime.pump_time = self.runtime.pump_time.wrapping_sub(time_ms as i32);
            if self.runtime.pump_time <= 0 {
                let _ = backend.play_extended_anim("gun08 stoj Pump.i3d", 1.0, 4.0, true);
            }
        }
        if (self.runtime.act_flags & ACTF_CUTSCENE_PLAYED) == 0 {
            backend.call_person_anim(0.0, true, false);
        }

        // Animation completion.
        if backend.anim_machine_is_active() {
            if (backend.anim_machine_tick(time_ms) & ANIMTICK_END) != 0 {
                let step_idx = (self.anim_step.clamp(0, 4)) as usize;
                if self.anim_steps[step_idx].step_type == HUMAN_STEP_END {
                    if self.runtime.dead {
                        self.action_state = HUMAN_ACTION_DEAD;
                        self.next_anim_id = 0;
                        self.anim_id = 0;
                    } else {
                        if self.anim_id != ANIM_NA_BEDNU_06M
                            && self.next_anim_id != ANIM_NA_BEDNU_1M
                        {
                            self.test_ground = true;
                        }
                        if self.vehicle_action == 0 {
                            if backend.shvestky_active()
                                && self.anim_id >= ANIM_VYHOZ_MAN_FRONT_L
                                && self.anim_id <= ANIM_VYHOZ_MRT_BACK_R
                            {
                                backend.shvestky_car_steal(false, false);
                            }
                            if self.alive {
                                self.action_state = HUMAN_ACTION_STAND;
                                self.anim_id = 0;
                                self.next_anim_id = ANIM_BREATH01A;
                                backend.call_person_anim(0.0, true, false);
                            }
                        } else {
                            match self.vehicle_action {
                                HUMAN_VEHICLE_CAR_IN => backend.call_intern_use_car(true),
                                HUMAN_VEHICLE_CAR_OUT | HUMAN_VEHICLE_CAR_THROWN_OUT => {
                                    backend.call_intern_use_car(false);
                                }
                                HUMAN_VEHICLE_RAILWAY_IN => {
                                    backend.call_intern_use_railway(true);
                                }
                                HUMAN_VEHICLE_RAILWAY_OUT => {
                                    backend.call_intern_use_railway(false);
                                }
                                HUMAN_VEHICLE_SEAT_CHANGE => {
                                    if let Some(c) = self.car {
                                        self.next_anim_id = if self.seat == 0 {
                                            if backend.car_is_formula(c) {
                                                ANIM_FORMULE_STATIV
                                            } else {
                                                ANIM_AUTO_RIDIC_STATIV
                                            }
                                        } else {
                                            ANIM_AUTO_SPOL_STATIV
                                        };
                                        backend.call_person_anim(0.0, true, false);
                                        self.runtime.car_stance_time = 250;
                                        self.runtime.car_stance = HUMAN_CARSTANCE_SEATED;
                                        self.runtime.no_fuel_car = 0;
                                        self.dir = [0.0, 0.0, 1.0];
                                        self.runtime.pos = backend.car_seat_pos(c, self.seat);
                                        backend
                                            .frame_set_pos_dir_update(self.runtime.pos, self.dir);
                                        self.action_state = HUMAN_ACTION_CAR;
                                        backend.car_seat_change_apply(
                                            c,
                                            self.seat,
                                            self.speed_limiter,
                                        );
                                        if self.runtime.next_car_action > 0 {
                                            self.runtime.car_action_time = 250;
                                            self.runtime.next_car_action = self
                                                .runtime
                                                .next_car_action
                                                .wrapping_add(HUMAN_CAR_ACTION_DUE);
                                        }
                                    }
                                }
                                _ => {}
                            }
                            self.vehicle_action = 0;
                            self.using_car = None;
                        }
                    }
                } else {
                    self.action_state = HUMAN_ACTION_STEPS;
                }
            }
        } else if self.action_state == HUMAN_ACTION_TRACK {
            self.action_state = HUMAN_ACTION_STAND;
        }

        let seated_in_car = match self.car {
            Some(c) => backend.actor_is_car(c) && self.seat != HUMAN_SEAT_NONE,
            None => false,
        };
        if (self.runtime.act_flags & ACTF_CUTSCENE) == 0 {
            if !seated_in_car
                || backend.anim_machine_is_active()
                || self.runtime.car_stance_time >= 0
            {
                backend.frame_tick(time_ms);
            }
            if seated_in_car && self.is_ready(backend.anim_machine_is_blocking()) {
                if let Some(c) = self.car {
                    self.runtime.car_stance_time =
                        self.runtime.car_stance_time.wrapping_sub(time_ms as i32);
                    if self.runtime.car_stance_time < 0
                        && (self.runtime.car_stance == HUMAN_CARSTANCE_AIMED
                            || self.runtime.car_stance == HUMAN_CARSTANCE_SEATED)
                    {
                        if self.runtime.car_stance == HUMAN_CARSTANCE_AIMED {
                            let mut id = ANIM_AUTO_FIRE01_L;
                            if !backend.car_is_seat_left(c, self.seat) {
                                id += 3;
                            }
                            if self.weapon_kind != WEAPON_KIND_PISTOL {
                                id += 6;
                            }
                            if self.seat == 0 {
                                id = ANIM_AUTO_FIRE03_L;
                            }
                            self.next_anim_id = id;
                        } else {
                            self.next_anim_id = if self.seat == 0 {
                                if backend.car_is_formula(c) {
                                    ANIM_FORMULE_STATIV
                                } else {
                                    ANIM_AUTO_RIDIC_STATIV
                                }
                            } else {
                                ANIM_AUTO_SPOL_STATIV
                            };
                            if let Some(wm) = self.runtime.weapon_model {
                                backend.set_weapon_model_on(wm, false);
                            }
                        }
                        backend.call_person_anim(0.0, true, false);
                        self.runtime.car_aim = 0.5;
                        let (_, length) = backend.anim_machine_active_anim_time();
                        self.runtime.car_anim_index = backend.anim_machine_anim_index();
                        self.runtime.car_anim_length = length as i32;
                        backend.frame_tick(0);
                    }
                }
            }
        }

        if seated_in_car {
            if self.action_state == HUMAN_ACTION_TRACK {
                self.dir[1] = 0.0;
                self.dir = vec3_normalize(self.dir);
                backend.frame_set_pos_dir_update(self.runtime.pos, self.dir);
            }
            return;
        }

        if self.runtime.bleed_count != 0 {
            self.runtime.bleed_time = self.runtime.bleed_time.wrapping_sub(time_ms as i32);
            if self.runtime.bleed_time <= 0 {
                self.runtime.bleed_count = self.runtime.bleed_count.wrapping_sub(1);
                self.runtime.bleed_time = backend.rnd(2000).wrapping_add(500) as i32;
                let wp = backend.frame_world_pos();
                if backend.game_effects_option() >= OPTION_HIGH as u32 {
                    backend.add_blood(
                        [wp[0], wp[1] + 0.5, wp[2]],
                        [0.0, -1.0, 0.01],
                        0.5,
                        0,
                        false,
                    );
                }
            }
        }
        if let Some(lf) = self.look_frame {
            let lp = backend.look_frame_world_pos(lf);
            backend.call_pose_set_pose_normal([lp[0], lp[1] + 1.7, lp[2]]);
        }
        if self.runtime.pose_moving {
            backend.call_pose_interpolate(time_ms);
        }

        if self.runtime.track_test != 0 {
            if self.runtime.track_test == 1 {
                let d = vec3_sub(self.runtime.pos, self.runtime.track_test_pos);
                let (hit, to) =
                    backend.test_move_coll(self.runtime.track_test_pos, d, self.car.is_some());
                if hit {
                    let expected = vec3_add(self.runtime.track_test_pos, d);
                    let off = [to[0] - expected[0], 0.0, to[2] - expected[2]];
                    backend.anim_machine_add_track_offset(off);
                }
                self.runtime.pos = to;
                self.runtime.track_test_pos = to;
            }
            let (track, prev_track, _) = backend.anim_machine_tracks();
            if track == -1 && prev_track == -1 {
                self.runtime.track_test = 0;
                self.runtime.fall = 0.01;
            }
        }

        match self.weapon_kind {
            WEAPON_KIND_PISTOL | WEAPON_KIND_RIFLE | WEAPON_KIND_SMG => {
                if self.fire_held {
                    backend.call_shooting();
                }
            }
            WEAPON_KIND_FISTS | WEAPON_KIND_KNUCKLEDUSTER | WEAPON_KIND_KNIFE | WEAPON_KIND_BAT
                if !seated_in_car
                    && self.aimed
                    && !backend.anim_machine_is_ext_on()
                    && self.action_state != HUMAN_ACTION_WAIT
                    && !self.fire_held =>
            {
                let guard_anim = match self.weapon_kind {
                    WEAPON_KIND_FISTS | WEAPON_KIND_KNUCKLEDUSTER => "boj HPT box kryt.i3d",
                    WEAPON_KIND_KNIFE => "boj HPT nuz kryt.i3d",
                    WEAPON_KIND_BAT => "boj HPT basb kryt.i3d",
                    _ => "",
                };
                if !guard_anim.is_empty() && backend.play_extended_anim(guard_anim, 0.8, 4.0, false)
                {
                    self.guarding = true;
                }
            }
            _ => {}
        }

        let in_agony_anim = self.anim_id >= ANIM_SMRT_STOJ_BRICHO_T_PAD
            && self.anim_id <= ANIM_SMRT_DREP_ZADA_T_END;
        if !self.runtime.death_pos_set {
            self.dir[1] = 0.0;
            self.dir = vec3_normalize(self.dir);
            backend.frame_set_pos_dir_update(self.runtime.pos, self.dir);
        } else if in_agony_anim {
            let (track, _, track_has_dir) = backend.anim_machine_tracks();
            if track > -1 && track_has_dir {
                backend.frame_set_pos_dir_update(self.runtime.pos, self.dir);
            } else {
                backend.frame_set_pos_update(self.runtime.pos);
            }
        }
        if self.base_frame.is_some() {
            if let Some(bp) = backend.base_frame_world_pos() {
                backend.scene_set_frame_sector_pos(bp);
            }
        }

        if self.alive {
            if self.runtime.idle_time > 0 && self.look_frame.is_none() {
                self.runtime.idle_time = self.runtime.idle_time.wrapping_sub(time_ms as i32);
                if self.runtime.idle_time < 0 && self.idle_anims {
                    self.next_anim_id = ANIM_BREATH01B + backend.rnd(3) as i32;
                    backend.call_person_anim(0.0, true, false);
                }
            }
            if self.runtime.breath_time >= 0 {
                self.runtime.breath_time = self.runtime.breath_time.wrapping_sub(time_ms as i32);
            }
        }
        backend.call_update_dyn_coll();

        if self.runtime.dead {
            if self.action_state != HUMAN_ACTION_TRACK && !in_agony_anim {
                if self.runtime.death_pos_set {
                    backend.call_process_death_pos(time_ms);
                } else {
                    backend.call_recompile_death_pos();
                }
            } else if in_agony_anim {
                backend.call_process_death_pos(time_ms);
            }
        }
    }

    /// GAME 0x573e50 (RVA 0x173e50) `C_human::PersonAnim` (`C_human.cpp:2770-3055`):
    /// resolves `next_anim_id` through weapon/crouch stance bits, `anim_set`
    /// remaps (`CALM`/`2`/`PANIC`), replaced custom animations, and side `'?'`
    /// substitution, starts the animation on the machine, and arms track
    /// collision testing and jump/fall landing height.
    pub fn person_anim(
        &mut self,
        mut start: f32,
        stance: bool,
        once: bool,
        backend: &mut dyn HumanPersonAnimBackend,
    ) {
        let mut add: i32 = 0;
        self.next_anim_id &= ANIM_BASE;
        let walk = (ANIM_RUN1..=ANIM_BACKR1).contains(&self.next_anim_id);
        if self.next_anim_id <= ANIM_SET_LAST && stance {
            if self.crouching {
                if self.weapon_kind == WEAPON_KIND_RIFLE || self.weapon_kind == WEAPON_KIND_SMG {
                    add = ANIM_SET_CROUCH_RIFLE;
                } else if self.weapon_kind == WEAPON_KIND_PISTOL && self.aimed {
                    add = ANIM_SET_CROUCH_PISTOL;
                } else {
                    add = ANIM_SET_CROUCH;
                }
            } else if self.weapon_kind == WEAPON_KIND_RIFLE {
                add = if self.aimed {
                    ANIM_SET_RIFLE
                } else {
                    ANIM_SET_TWO_HANDED
                };
            } else if self.weapon_kind == WEAPON_KIND_SMG {
                add = if self.aimed {
                    ANIM_SET_SMG
                } else {
                    ANIM_SET_TWO_HANDED
                };
            } else if self.weapon_kind == WEAPON_KIND_PISTOL && self.aimed {
                add = ANIM_SET_PISTOL;
            }
        }
        let idle = self.next_anim_id == ANIM_BREATH01A;
        let breath = (ANIM_BREATH01B..=ANIM_BREATH01D).contains(&self.next_anim_id);
        if !self.carrying_dead_body() && !self.carrying_box() {
            self.next_anim_id |= add;
        }
        if self.runtime.breath_time > -1
            && self.anim_id > self.next_anim_id
            && self.anim_id - self.next_anim_id < 4
        {
            self.next_anim_id = self.anim_id;
        }
        if self.runtime.anim_set != 0 {
            let id = self.next_anim_id & ANIM_BASE;
            match self.runtime.anim_set {
                HUMAN_ANIMSET_CALM => {
                    if add < ANIM_SET_CROUCH {
                        let mut calm_add = add;
                        if calm_add == ANIM_SET_PISTOL {
                            calm_add = 0;
                        } else if calm_add == ANIM_SET_TWO_HANDED {
                            calm_add = ANIM_SET_SMG;
                        }
                        let mapped = match id {
                            ANIM_BREATH01A => Some(ANIM_ENM_KLID_STAT_A),
                            ANIM_BREATH01B => Some(ANIM_ENM_KLID_STAT_B),
                            ANIM_BREATH01C | ANIM_BREATH01D => Some(ANIM_ENM_KLID_STAT_C),
                            ANIM_WALK1 => Some(ANIM_ENM_KLID_WALK),
                            ANIM_BACK1 => Some(ANIM_ENM_KLID_BACK),
                            ANIM_LEFT1 => Some(ANIM_ENM_KLID_LEFT),
                            ANIM_RIGHT1 => Some(ANIM_ENM_KLID_RIGHT),
                            ANIM_STRAFL1 => Some(ANIM_ENM_KLID_STRAFL),
                            ANIM_STRAFR1 => Some(ANIM_ENM_KLID_STRAFR),
                            ANIM_WALKL1 => Some(ANIM_ENM_KLID_WALKL),
                            ANIM_WALKR1 => Some(ANIM_ENM_KLID_WALKR),
                            ANIM_BACKL1 => Some(ANIM_ENM_KLID_BACKL),
                            ANIM_BACKR1 => Some(ANIM_ENM_KLID_BACKR),
                            _ => None,
                        };
                        if let Some(m) = mapped {
                            self.next_anim_id = calm_add | m;
                        }
                    }
                }
                HUMAN_ANIMSET_2 => {
                    if add > 0 && add < ANIM_SET_TWO_HANDED {
                        let mapped = match id {
                            ANIM_BREATH01A => Some(ANIM_ENM_STREH_STAT_A),
                            ANIM_BREATH01B => Some(ANIM_ENM_STREH_STAT_B),
                            ANIM_BREATH01C | ANIM_BREATH01D => Some(ANIM_ENM_STREH_STAT_C),
                            ANIM_WALK1 => Some(ANIM_ENM_STREH_WALK),
                            ANIM_BACK1 => Some(ANIM_ENM_STREH_BACK),
                            ANIM_LEFT1 => Some(ANIM_ENM_STREH_LEFT),
                            ANIM_RIGHT1 => Some(ANIM_ENM_STREH_RIGHT),
                            ANIM_STRAFL1 => Some(ANIM_ENM_STREH_STRAFL),
                            ANIM_STRAFR1 => Some(ANIM_ENM_STREH_STRAFR),
                            ANIM_WALKL1 => Some(ANIM_ENM_STREH_WALKL),
                            ANIM_WALKR1 => Some(ANIM_ENM_STREH_WALKR),
                            ANIM_BACKL1 => Some(ANIM_ENM_STREH_BACKL),
                            ANIM_BACKR1 => Some(ANIM_ENM_STREH_BACKR),
                            _ => None,
                        };
                        if let Some(m) = mapped {
                            self.next_anim_id = add | m;
                        }
                    }
                }
                HUMAN_ANIMSET_PANIC => {
                    let cur = self.anim_id & ANIM_BASE;
                    match id {
                        ANIM_BREATH01A | ANIM_BREATH01B | ANIM_BREATH01C | ANIM_BREATH01D => {
                            if cur == ANIM_X_PANIKA_DREP_STATIV
                                || cur == ANIM_X_PANIKA_NA4_STATIV
                                || cur == ANIM_X_PANIKA_LEH_STATIV
                            {
                                self.next_anim_id = cur;
                            } else if cur == ANIM_X_PANIKA_DREP_DOLU {
                                self.next_anim_id = ANIM_X_PANIKA_DREP_STATIV;
                            } else if cur == ANIM_X_PANIKA_NA4_DOLU {
                                self.next_anim_id = ANIM_X_PANIKA_NA4_STATIV;
                            } else if cur == ANIM_X_PANIKA_LEH_DOLU {
                                self.next_anim_id = ANIM_X_PANIKA_LEH_STATIV;
                            }
                        }
                        ANIM_BACK1 => {
                            self.next_anim_id = ANIM_PANIKA_RUN02A;
                        }
                        ANIM_RUN1 => {
                            self.next_anim_id = match cur {
                                ANIM_PANIKA_RUN01A => cur,
                                ANIM_PANIKA_RUN03A => cur,
                                _ => (backend.rnd(2) as i32) * 2 + ANIM_PANIKA_RUN01A,
                            };
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if self.next_anim_id == self.anim_id {
            return;
        }
        if self.weapon_displaced {
            backend.repair_weapon_position();
        }
        if backend.is_player() && self.anim_id == ANIM_AUTO_LEZENI_Z_VRAKU {
            backend.camera_pop_mode_and_clear_car();
        }
        if self.runtime.lower_coll_off {
            self.runtime.lower_coll_off = false;
            backend.activate_colls(HUMAN_COLLS_LOWER);
        }
        if idle {
            self.runtime.idle_time = backend.rnd(5000).wrapping_add(5000) as i32;
        } else {
            self.runtime.idle_time = -1;
        }
        if !breath {
            self.runtime.breath_time = -1;
        }
        if walk {
            if (self.runtime.human_flags & HUMANF_WALK_HALF) != 0 {
                self.runtime.human_flags &= !HUMANF_WALK_HALF;
                start = 0.5;
            } else {
                self.runtime.human_flags |= HUMANF_WALK_HALF;
            }
        }
        self.anim_id = self.next_anim_id;
        if self.runtime.dead_body_human != 0 {
            backend.change_dead_anim();
        }

        let Some(mut name) = self
            .runtime
            .move_anims
            .iter()
            .rev()
            .find(|slot| slot.id == self.anim_id)
            .map(|slot| slot.name.clone())
            .or_else(|| backend.lookup_anim_name(self.anim_id))
        else {
            return;
        };
        if let Some(q_idx) = name.find('?') {
            let side = if self.runtime.anim_left { "L" } else { "R" };
            name.replace_range(q_idx..q_idx + 1, side);
        }
        let (scale, anim_id_param) =
            if self.next_anim_id == ANIM_NA_BEDNU_06M || self.next_anim_id == ANIM_NA_BEDNU_1M {
                (
                    Some([self.runtime.climb_reach, self.runtime.climb_scale, 1.0]),
                    u32::MAX,
                )
            } else if self.next_anim_id == ANIM_AUTO_PRELEZ_L_TO_R
                || self.next_anim_id == ANIM_AUTO_PRELEZ_R_TO_L
            {
                (Some([self.runtime.climb_scale, 1.0, 1.0]), u32::MAX)
            } else {
                (None, self.anim_id as u32)
            };
        let track = backend.anim_machine_set_anim(&name, once, start, scale, anim_id_param);
        if track != -1 {
            self.runtime.velocity_ramp = 0.0;
            self.velocity = [0.0; 3];
            self.action_state = HUMAN_ACTION_TRACK;
            backend.anim_machine_del_extended_anim(4.0);
            self.runtime.track_test = 0;
            let base_id = self.anim_id & ANIM_BASE;
            if !(ANIM_AUTO_RIDIC_STATIV..=ANIM_FORMULE_VYSTUP_R).contains(&base_id)
                && base_id != ANIM_SALINA_NASTUP
                && base_id != ANIM_SALINA_VYSTUP
                && base_id != ANIM_NA_BEDNU_06M
                && base_id != ANIM_NA_BEDNU_1M
                && base_id != ANIM_AUTO_PRELEZ_L_TO_R
                && base_id != ANIM_AUTO_PRELEZ_R_TO_L
            {
                self.runtime.track_test = 1;
                self.runtime.track_test_pos = self.runtime.pos;
            }
            if (ANIM_UNKNOWN_5E..=ANIM_JUMPRX1).contains(&base_id)
                || (ANIM_SMRT_PAD_DOZADU..=ANIM_SMRT_PAD_DOPREDU_C).contains(&base_id)
                || (ANIM_JUMPL1..=ANIM_JUMPR3).contains(&base_id)
            {
                let tck_name = anim_name_to_tck(&name);
                if let Some((end_raw, _)) = backend.get_placement_from_tck(&tck_name) {
                    let negated = [-end_raw[0], -end_raw[1], -end_raw[2]];
                    let frame_mat = backend.frame_world_matrix();
                    let mut end = mat4_mul_point(negated, &frame_mat);
                    let mut lift = 0.0f32;
                    let d = vec3_sub(end, self.runtime.pos);
                    let from = [
                        self.runtime.pos[0],
                        self.runtime.pos[1] + 0.2,
                        self.runtime.pos[2],
                    ];
                    if let Some(hit) = backend.test_line_h(from, d, DYNCOLLF_UPPER, 0) {
                        let hit_rel = vec3_sub(hit.pos, self.runtime.pos);
                        let len = vec3_magnitude(d);
                        let len_hit = vec3_magnitude(hit_rel);
                        let angle = vec3_angle_to(hit.normal, [0.0, 1.0, 0.0]);
                        if angle.is_finite() && angle < std::f32::consts::FRAC_PI_4 {
                            let h = (angle.tan() * (len - len_hit)).min(4.0);
                            if h.is_finite() {
                                end[1] += h + 0.2;
                                lift = h + 0.2;
                            }
                        }
                    }
                    let delta_y = ground_delta_y(end, backend);
                    backend.anim_machine_set_land_height(delta_y + lift);
                }
            }
        } else if self.action_state == HUMAN_ACTION_TRACK {
            self.action_state = HUMAN_ACTION_STAND;
        }
        if breath {
            let (_, length) = backend.anim_machine_active_anim_time();
            self.runtime.breath_time = if length > 280 {
                (length - 280) as i32
            } else {
                length as i32
            };
        }
    }

    /// GAME 0x5762a0 (RVA 0x1762a0) `C_human::Hit` (`C_human.cpp:3754-4087`
    /// plus inline `HitLanding`, `HitAgony`, `HitStroke`, `HitGun`, `HitGunHPT`,
    /// `HitFall` `C_human.cpp:4090-4386`): applies damage/effects for all 10
    /// `HIT_*` kinds, handles invulnerability, agony termination, car-seat
    /// delegation, pending vehicle actions, blood/FF/wingman updates, hit
    /// throttling, and hit/death animation step selection.
    #[allow(clippy::too_many_arguments)]
    pub fn hit(
        &mut self,
        hit_type: i32,
        mut dir: [f32; 3],
        pos: [f32; 3],
        v3: [f32; 3],
        mut damage: f32,
        act: Option<ActorReferenceId>,
        mut part: u32,
        backend: &mut dyn HumanHitBackend,
    ) -> bool {
        if !damage.is_finite() {
            return false;
        }
        if hit_type == HIT_SHOT {
            if let Some(a) = act {
                if backend.is_self(a) {
                    return false;
                }
            }
        }
        if !backend.racing_damage_enabled() {
            return false;
        }
        if (backend.game_cheats() & GAMEF_INVULNERABLE) != 0
            && (backend.is_player() || self.human_type_mask == HUMAN_TYPE_FRIEND)
        {
            return false;
        }
        if (self.runtime.human_flags & HUMANF_EVENT_HIT_FROM_PLAYER) != 0 && backend.is_entity() {
            if let Some(a) = act {
                if backend.actor_is_player(a) {
                    backend.entity_set_event_hit_from_player();
                }
            }
        }
        let cur_energy = self
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY);
        if !self.alive || cur_energy < 0.01 {
            if self.agony_anim > -1
                && self.anim_id.wrapping_sub(self.agony_anim) != ANIM_SMRT_STOJ_BRICHO_T_PAD
            {
                backend.call_death();
                self.anim_steps[0].anim_id = self.agony_anim + ANIM_SMRT_STOJ_BRICHO_T_END;
                self.anim_steps[1].step_type = HUMAN_STEP_END;
                self.anim_steps[0].wait_ms = 0;
                self.anim_steps[0].flags = HUMAN_STEPF_ONCE | HUMAN_STEPF_WAIT;
                self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
                self.anim_steps[0].stance = false;
                self.action_state = HUMAN_ACTION_STEPS;
                self.anim_step = 0;
                backend.person_anim(0.0, true, false);
                return true;
            }
            return false;
        }
        if backend.is_player() {
            backend.clear_indicator_flags(INDF_THIEF | INDF_MAP);
        }
        self.runtime.killer = act;
        if self.carrying_box() {
            backend.do_fucking_box_drop();
        }
        if self.carrying_dead_body() {
            backend.do_dead_body_drop();
        }
        self.runtime.throw_swung = false;
        backend.anim_machine_del_extended_anim(4.0);
        self.loading_shells = false;
        self.fire_held = false;
        self.aimed = false;
        self.pose_null_rotate();
        backend.reset_weapon_effects();
        self.reload_effects = false;
        if self.changing_weapon {
            backend.change_weapon_model();
        }
        if self.action_state == HUMAN_ACTION_STEAL && backend.is_player() {
            backend.clear_indicator_flags(INDF_THIEF);
            self.runtime.stealing_car = None;
            self.runtime.action_time = -1;
            if let Some(wm) = self.runtime.weapon_model {
                backend.set_weapon_model_on(wm, true);
            }
            if let Some(wm2) = self.runtime.weapon_model2 {
                backend.set_weapon_model_on(wm2, true);
            }
            backend.stop_3d_sound(self.runtime.steal_sound, false, 0.001);
            backend.shvestky_car_steal(false, false);
            backend.camera_enable_free_look(false, false);
        }
        if let Some(c) = self.car {
            if backend.actor_is_car(c) && self.seat != HUMAN_SEAT_NONE {
                return self.hit_in_car(hit_type, dir, pos, v3, damage, act, part, backend);
            }
        }
        match self.vehicle_action {
            HUMAN_VEHICLE_CAR_IN => backend.call_intern_use_car(true),
            HUMAN_VEHICLE_CAR_OUT | HUMAN_VEHICLE_CAR_THROWN_OUT => {
                if backend.anim_machine_track() != -1 {
                    let (anim_time, length) = backend.anim_machine_active_anim_time();
                    if anim_time.saturating_add(240) < length {
                        backend.anim_machine_tick(length - anim_time - 240);
                        backend.frame_set_pos_dir_update(self.runtime.pos, dir);
                    }
                }
                backend.call_intern_use_car(false);
            }
            HUMAN_VEHICLE_RAILWAY_IN => backend.call_intern_use_railway(true),
            HUMAN_VEHICLE_RAILWAY_OUT => backend.call_intern_use_railway(false),
            _ => {}
        }
        self.vehicle_action = 0;
        self.using_car = None;

        let sub_prop = |props: &mut HumanProperties, idx: usize, delta: f32| {
            let v = props.float_component(idx) - delta;
            props.set_component_bits(idx, v.to_bits());
        };
        let mut fall = false;
        let mut heavy = false;
        let mut stroke = false;
        let mut agony = false;
        let mut landing = false;
        match hit_type {
            HIT_AIRPLANE => {
                self.current_properties
                    .set_component_bits(HUMAN_PROPERTY_ENERGY, (-1.0f32).to_bits());
                fall = true;
                if backend.particles_option() >= OPTION_MEDIUM {
                    backend.create_particle(HITPARTICLE_AIRPLANE, [0.0, 1.4, 0.0], dir, true);
                }
            }
            HIT_SHOT => {
                let full_damage = damage;
                match part {
                    HIT_PART_HAND_R => {
                        damage *= 0.3;
                        sub_prop(
                            &mut self.current_properties,
                            HUMAN_PROPERTY_ENERGY_HAND_R,
                            damage,
                        );
                    }
                    HIT_PART_HAND_L => {
                        damage *= 0.3;
                        sub_prop(
                            &mut self.current_properties,
                            HUMAN_PROPERTY_ENERGY_HAND_L,
                            damage,
                        );
                    }
                    HIT_PART_LEG_R => {
                        damage *= 0.5;
                        sub_prop(
                            &mut self.current_properties,
                            HUMAN_PROPERTY_ENERGY_LEG_R,
                            damage,
                        );
                    }
                    HIT_PART_LEG_L => {
                        damage *= 0.5;
                        sub_prop(
                            &mut self.current_properties,
                            HUMAN_PROPERTY_ENERGY_LEG_L,
                            damage,
                        );
                    }
                    HIT_PART_BODY => {}
                    HIT_PART_HEAD => {
                        damage *= 1.5;
                    }
                    _ => {}
                }
                sub_prop(&mut self.current_properties, HUMAN_PROPERTY_ENERGY, damage);
                let close_range = act.is_some_and(|a| backend.attacker_weapon_close_range(a));
                if close_range {
                    if let Some(a) = act {
                        let d = vec3_sub(backend.frame_world_pos(), backend.actor_world_pos(a));
                        let dist2 = (d[0] * d[0] + d[1] * d[1]) + d[2] * d[2];
                        if dist2 < 25.0 {
                            part = HIT_PART_BODY;
                            fall = true;
                            if dist2 < 9.0 {
                                self.current_properties
                                    .set_component_bits(HUMAN_PROPERTY_ENERGY, 0.0f32.to_bits());
                            }
                        }
                    }
                } else if full_damage > 80.0 && part < HIT_PART_BODY {
                    heavy = true;
                }
                if backend.is_player() {
                    let sx = (backend.rnd_float() * 800.0) as i32;
                    let sy = (backend.rnd_float() * 600.0) as i32;
                    let sz = (backend.rnd_float() * 400.0) as i32 + 50;
                    backend.add_blood_splash(sx, sy, sz);
                }
                if heavy {
                    if self.crouching && part != HIT_PART_HEAD {
                        fall = true;
                    }
                    if !self.crouching && part == HIT_PART_BODY {
                        fall = true;
                    }
                }
                let energy_now = self
                    .current_properties
                    .float_component(HUMAN_PROPERTY_ENERGY);
                if !fall
                    && energy_now < 0.01
                    && part == HIT_PART_BODY
                    && backend.rnd(5) == 0
                    && !backend.is_player()
                {
                    agony = true;
                }
                let jitter = [
                    backend.rnd_float() * 0.3,
                    backend.rnd_float() * 0.3,
                    backend.rnd_float() * 0.3,
                ];
                let blood_dir_n = vec3_normalize(vec3_add(dir, jitter));
                let blood_pos = vec3_add(pos, vec3_scale(blood_dir_n, 0.3));
                let blood_vel = vec3_scale(blood_dir_n, 3.0);
                if backend.game_effects_option() >= OPTION_MEDIUM {
                    backend.add_blood(blood_pos, blood_vel, 1.0, 0, false);
                }
                let max_e = self.properties.float_component(HUMAN_PROPERTY_ENERGY);
                if self.runtime.bleed_count == 0
                    && act.is_none()
                    && backend.rnd(3) == 0
                    && energy_now > 1.0
                    && max_e > 0.0
                    && (energy_now / max_e) < 0.3
                {
                    self.runtime.bleed_count = 10;
                    self.runtime.bleed_time = 500;
                }
            }
            HIT_STROKE => {
                stroke = true;
                sub_prop(&mut self.current_properties, HUMAN_PROPERTY_ENERGY, damage);
            }
            HIT_EXPLOSION => {
                sub_prop(&mut self.current_properties, HUMAN_PROPERTY_ENERGY, damage);
                if damage > 100.0 {
                    fall = true;
                } else if damage > 50.0 {
                    heavy = true;
                    part = backend.rnd(4).wrapping_add(HIT_PART_HAND_R);
                } else {
                    part = HIT_PART_BODY;
                }
            }
            HIT_CAR => {
                let len2 = vec3_square(dir);
                sub_prop(&mut self.current_properties, HUMAN_PROPERTY_ENERGY, damage);
                if len2 > 9.0 {
                    let mut side = [dir[2], 0.0, -dir[0]];
                    fall = true;
                    if backend.rnd(2) == 0 {
                        side[0] = -side[0];
                        side[2] = -side[2];
                    }
                    dir = vec3_add(dir, side);
                } else {
                    part = HIT_PART_BODY;
                }
            }
            HIT_FIRE => {
                sub_prop(&mut self.current_properties, HUMAN_PROPERTY_ENERGY, damage);
                sub_prop(
                    &mut self.current_properties,
                    HUMAN_PROPERTY_ENERGY_HAND_L,
                    damage * 0.3,
                );
                sub_prop(
                    &mut self.current_properties,
                    HUMAN_PROPERTY_ENERGY_HAND_R,
                    damage * 0.3,
                );
                sub_prop(
                    &mut self.current_properties,
                    HUMAN_PROPERTY_ENERGY_LEG_L,
                    damage * 0.5,
                );
                sub_prop(
                    &mut self.current_properties,
                    HUMAN_PROPERTY_ENERGY_LEG_R,
                    damage * 0.5,
                );
            }
            HIT_DOG_BITE => {
                sub_prop(&mut self.current_properties, HUMAN_PROPERTY_ENERGY, damage);
                part = backend.rnd(2).wrapping_add(HIT_PART_LEG_R);
                let jitter = [
                    backend.rnd_float() * 0.3,
                    backend.rnd_float() * 0.3,
                    backend.rnd_float() * 0.3,
                ];
                let blood_dir_n = vec3_normalize(vec3_add(dir, jitter));
                let wp = backend.frame_world_pos();
                let blood_pos = [wp[0], wp[1] + 0.6, wp[2]];
                let blood_vel = vec3_scale(blood_dir_n, 2.0);
                if backend.game_effects_option() >= OPTION_MEDIUM {
                    backend.add_blood(blood_pos, blood_vel, 1.0, 0, false);
                }
                if backend.particles_option() >= OPTION_MEDIUM {
                    backend.create_particle(SHOTPARTICLE_BODY, blood_pos, blood_vel, false);
                }
            }
            HIT_IN_CAR => {}
            HIT_LANDING => {
                landing = true;
                sub_prop(&mut self.current_properties, HUMAN_PROPERTY_ENERGY, damage);
            }
            HIT_UNKNOWN_9 => {
                sub_prop(&mut self.current_properties, HUMAN_PROPERTY_ENERGY, damage);
            }
            _ => {}
        }

        if let Some(a) = act {
            if backend.actor_is_entity(a) {
                backend.actor_cb_hit_info(a, hit_type, damage);
            }
            if backend.actor_is_entity(a) || backend.actor_is_player(a) {
                backend.actor_inc_hits(a);
            }
        }

        if self
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY)
            < 0.01
        {
            backend.death_human_talk();
            if backend.is_score_on() {
                if let Some(a) = act {
                    if backend.is_hit_by_player(a) {
                        if self.human_type_mask == HUMAN_TYPE_POLICE {
                            backend.add_score(0);
                        } else if self.score_bonus {
                            backend.add_score(500);
                        }
                    }
                }
            }
            self.current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, 0.0f32.to_bits());
            self.alive = false;
            if hit_type == HIT_SHOT {
                self.killed_by_shot = true;
            }
            backend.inventory_truncate();
            backend.do_weapon_drop();
            backend.free_hand();
        }
        for limb in [
            HUMAN_PROPERTY_ENERGY_HAND_L,
            HUMAN_PROPERTY_ENERGY_HAND_R,
            HUMAN_PROPERTY_ENERGY_LEG_L,
            HUMAN_PROPERTY_ENERGY_LEG_R,
        ] {
            if self.current_properties.float_component(limb) < 0.0 {
                self.current_properties
                    .set_component_bits(limb, 0.0f32.to_bits());
            }
        }
        if heavy && part > HIT_PART_LEG_L {
            fall = true;
        }
        self.fire_held = false;

        if backend.is_player() {
            let raw_gain = damage * 0.033_333;
            let gain = if raw_gain.is_finite() {
                raw_gain.clamp(0.2, 1.0)
            } else {
                1.0
            };
            let look = backend.frame_world_dir();
            let mut angle = angle_to_2d([dir[0], dir[2]], [-look[0], -look[2]]);
            if !angle.is_finite() {
                angle = 0.0;
            } else if angle < 0.0 {
                angle += std::f32::consts::PI * 2.0;
            }
            backend.ff_hit(gain, angle);
        }
        if self.wingman > -1 {
            let max_e = self.properties.float_component(HUMAN_PROPERTY_ENERGY);
            let cur_e = self
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY);
            let mut lives = if max_e > 0.0 && max_e.is_finite() {
                (cur_e / max_e * 100.0) as i32
            } else {
                0
            };
            if self.alive && lives < 1 {
                lives = 1;
            }
            backend.player_set_wingman_lives(self.wingman, lives);
        }
        if self.no_anim_hit && self.alive {
            return true;
        }
        let now_ms = backend.tick_count();
        let render_num = backend.render_number();
        if now_ms.wrapping_sub(self.runtime.last_hit_time) < 200
            || render_num == self.runtime.last_hit_render
        {
            if self.alive {
                return true;
            }
            if fall {
                fall = false;
                heavy = true;
            }
        }
        self.runtime.last_hit_time = now_ms;
        self.runtime.last_hit_render = render_num;

        let pi = std::f32::consts::PI;
        let run_hit_gun = |human: &mut HumanState,
                           dir: [f32; 3],
                           part: u32,
                           heavy: bool,
                           backend: &mut dyn HumanHitBackend| {
            if human.alive {
                if (ANIM_X_PANIKA_DREP_DOLU..=ANIM_X_PANIKA_LEH_NAHORU).contains(&human.anim_id) {
                    return;
                }
                if backend.is_player()
                    && !heavy
                    && part != HIT_PART_LEG_R
                    && part != HIT_PART_LEG_L
                    && part != HIT_PART_HEAD
                {
                    let angle = vec3_angle_to(dir, human.dir);
                    let mut id = match human.weapon_kind {
                        WEAPON_KIND_FISTS => ANIM_ZASAH_HPT_NOGUNF,
                        WEAPON_KIND_PISTOL => {
                            if human.aimed {
                                ANIM_ZASAH_HPT_PISTOL1F
                            } else {
                                ANIM_ZASAH_HPT_NOGUNF
                            }
                        }
                        WEAPON_KIND_RIFLE => {
                            if human.aimed {
                                ANIM_ZASAH_HPT_PUSKA1F
                            } else {
                                ANIM_ZASAH_HPT_PUSKA2F
                            }
                        }
                        WEAPON_KIND_SMG => {
                            if human.aimed {
                                ANIM_ZASAH_HPT_SAPIKF
                            } else {
                                ANIM_ZASAH_HPT_PUSKA2F
                            }
                        }
                        _ => -1,
                    };
                    if id != -1 && angle.is_finite() && angle > pi * 0.5 {
                        id += 1;
                    }
                    if id != -1 {
                        backend.play_hpt_extended_anim(id);
                    }
                    return;
                }
            }
            human.anim_id = 0;
            if human.alive {
                let angle = vec3_angle_to(dir, human.dir);
                let from_back = angle.is_finite() && angle < pi * 0.5;
                if heavy {
                    if human.crouching {
                        if part == HIT_PART_HEAD {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_LG_DREP_HLAVA_B
                            } else {
                                ANIM_ZASAH_LG_DREP_HLAVA_F
                            };
                        }
                    } else {
                        match part {
                            HIT_PART_HAND_R => {
                                human.anim_steps[0].anim_id = if from_back {
                                    ANIM_ZASAH_LG_RAMENO_BR
                                } else {
                                    ANIM_ZASAH_LG_RAMENO_FR
                                };
                            }
                            HIT_PART_HAND_L => {
                                human.anim_steps[0].anim_id = if from_back {
                                    ANIM_ZASAH_LG_RAMENO_BL
                                } else {
                                    ANIM_ZASAH_LG_RAMENO_FL
                                };
                            }
                            HIT_PART_LEG_R => human.anim_steps[0].anim_id = ANIM_ZASAH_LG_NOHA_R,
                            HIT_PART_LEG_L => human.anim_steps[0].anim_id = ANIM_ZASAH_LG_NOHA_L,
                            HIT_PART_HEAD => {
                                human.anim_steps[0].anim_id = if from_back {
                                    ANIM_ZASAH_LG_HLAVA_B
                                } else {
                                    ANIM_ZASAH_LG_HLAVA_F
                                };
                            }
                            _ => {}
                        }
                    }
                } else if human.crouching {
                    match part {
                        HIT_PART_HAND_R => {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_DREP_RAMENO_BR
                            } else {
                                ANIM_ZASAH_DREP_RAMENO_FR
                            };
                        }
                        HIT_PART_HAND_L => {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_DREP_RAMENO_BL
                            } else {
                                ANIM_ZASAH_DREP_RAMENO_FL
                            };
                        }
                        HIT_PART_LEG_R => human.anim_steps[0].anim_id = ANIM_ZASAH_DREP_NOHA_R,
                        HIT_PART_LEG_L => human.anim_steps[0].anim_id = ANIM_ZASAH_DREP_NOHA_L,
                        HIT_PART_BODY => {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_DREP_ZADA
                            } else {
                                ANIM_ZASAH_DREP_BRICHO
                            };
                        }
                        HIT_PART_HEAD => {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_SM_DREP_HLAVA_B
                            } else {
                                ANIM_ZASAH_SM_DREP_HLAVA_F
                            };
                        }
                        _ => {}
                    }
                } else {
                    match part {
                        HIT_PART_HAND_R => {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_SM_RAMENO_BR
                            } else {
                                ANIM_ZASAH_SM_RAMENO_FR
                            };
                        }
                        HIT_PART_HAND_L => {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_SM_RAMENO_BL
                            } else {
                                ANIM_ZASAH_SM_RAMENO_FL
                            };
                        }
                        HIT_PART_LEG_R => human.anim_steps[0].anim_id = ANIM_ZASAH_SM_NOHA_R,
                        HIT_PART_LEG_L => human.anim_steps[0].anim_id = ANIM_ZASAH_SM_NOHA_L,
                        HIT_PART_BODY => {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_SM_ZADA
                            } else {
                                ANIM_ZASAH_SM_BRICHO
                            };
                        }
                        HIT_PART_HEAD => {
                            human.anim_steps[0].anim_id = if from_back {
                                ANIM_ZASAH_SM_HLAVA_B
                            } else {
                                ANIM_ZASAH_SM_HLAVA_F
                            };
                        }
                        _ => {}
                    }
                }
                human.anim_steps[0].wait_ms = -250;
                if heavy && (part == HIT_PART_LEG_R || part == HIT_PART_LEG_L) {
                    backend.new_scream(VOICE_HIT_LEG);
                } else {
                    let draw = backend.rnd(7);
                    backend.new_scream(draw.wrapping_add(VOICE_HIT));
                }
            } else {
                let angle = vec3_angle_to(dir, human.dir);
                let close = angle.is_finite() && angle < pi * 0.5;
                let d2 = backend.rnd(2);
                let d3 = backend.rnd(3);
                human.anim_steps[0].anim_id =
                    Self::get_anim_id_for_death(part, human.crouching, close, d2, d3);
                human.anim_steps[0].wait_ms = 0;
                let draw = backend.rnd(2);
                backend.new_scream(draw.wrapping_add(VOICE_DEATH));
            }
            human.anim_steps[0].flags = HUMAN_STEPF_ONCE | HUMAN_STEPF_WAIT;
            human.anim_steps[0].step_type = HUMAN_STEP_ANIM;
            human.anim_steps[0].stance = false;
            human.anim_steps[1].step_type = HUMAN_STEP_END;
            human.action_state = HUMAN_ACTION_STEPS;
            human.anim_step = 0;
            backend.call_movement(1);
        };

        if self.car.is_none() {
            if landing {
                self.anim_id = 0;
                if self.alive {
                    self.next_anim_id = ANIM_DOSKOK;
                    backend.person_anim(0.0, true, false);
                    let (_, length) = backend.anim_machine_active_anim_time();
                    if length > 250 {
                        self.runtime.action_time = (length - 250) as i32;
                        self.runtime.last_velocity = [0.0; 3];
                        self.runtime.velocity_ramp = 0.0;
                        self.action_state = HUMAN_ACTION_WAIT;
                    }
                    let draw = backend.rnd(7);
                    backend.new_scream(draw.wrapping_add(VOICE_HIT));
                } else {
                    let d2 = backend.rnd(2);
                    let d3 = backend.rnd(3);
                    self.anim_steps[0].anim_id =
                        Self::get_anim_id_for_death(HIT_PART_BODY, self.crouching, true, d2, d3);
                    self.anim_steps[0].wait_ms = 0;
                    self.anim_steps[0].flags = HUMAN_STEPF_ONCE | HUMAN_STEPF_WAIT;
                    self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
                    self.anim_steps[0].stance = false;
                    self.anim_steps[1].step_type = HUMAN_STEP_END;
                    self.action_state = HUMAN_ACTION_STEPS;
                    self.anim_step = 0;
                    backend.call_movement(1);
                    let draw = backend.rnd(2);
                    backend.new_scream(draw.wrapping_add(VOICE_DEATH));
                }
            } else if agony {
                self.runtime.dead = true;
                self.agony_count = backend.rnd(8).wrapping_add(5) as i32;
                let angle = vec3_angle_to(dir, self.dir);
                let from_back = angle.is_finite() && angle < pi * 0.5;
                self.agony_anim = if self.crouching {
                    if from_back {
                        AGONY_CROUCH_BACK
                    } else {
                        AGONY_CROUCH_BELLY
                    }
                } else if from_back {
                    AGONY_STAND_BACK
                } else {
                    AGONY_STAND_BELLY
                };
                self.anim_id = self.agony_anim + ANIM_SMRT_STOJ_BRICHO_T_PAD;
                backend.call_recompile_death_pos();
                self.anim_id = 0;
                self.anim_steps[0].anim_id = self.agony_anim + ANIM_SMRT_STOJ_BRICHO_T_PAD;
                self.anim_steps[0].wait_ms = 0;
                self.anim_steps[0].flags = HUMAN_STEPF_ONCE | HUMAN_STEPF_WAIT;
                self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
                self.anim_steps[0].stance = false;
                self.anim_steps[1].step_type = HUMAN_STEP_AGONY;
                self.action_state = HUMAN_ACTION_STEPS;
                self.anim_step = 0;
                backend.call_movement(1);
                let draw = backend.rnd(3);
                backend.new_scream(draw.wrapping_add(VOICE_AGONY));
            } else if fall {
                self.anim_id = 0;
                let d = [dir[0], 0.0, dir[2]];
                let angle = vec3_angle_to(d, self.dir);
                if angle.is_finite() && angle < pi * 0.25 {
                    self.dir = d;
                    self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
                    self.anim_steps[0].anim_id = if self.alive {
                        ANIM_SMRT_PAD_DOPREDU_C
                    } else if backend.rnd(2) != 0 {
                        ANIM_SMRT_PAD_DOPREDU_A
                    } else {
                        ANIM_SMRT_PAD_DOPREDU_B
                    };
                    self.anim_steps[0].stance = false;
                    self.anim_steps[0].flags = 0;
                    self.anim_steps[1].step_type = HUMAN_STEP_END;
                } else {
                    if angle.is_finite() && angle > pi * 0.75 {
                        self.dir = [-d[0], -d[1], -d[2]];
                        self.anim_steps[0].anim_id = ANIM_SMRT_PAD_DOZADU;
                    } else if angle_to_2d([self.dir[0], self.dir[2]], [d[0], d[2]]) > 0.0 {
                        self.anim_steps[0].anim_id = ANIM_SMRT_PAD_VLEVO;
                        self.dir = [d[2], d[1], -d[0]];
                    } else {
                        self.anim_steps[0].anim_id = ANIM_SMRT_PAD_VPRAVO;
                        self.dir = [-d[2], d[1], d[0]];
                    }
                    self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
                    self.anim_steps[0].stance = false;
                    self.anim_steps[0].flags = 0;
                    self.anim_steps[1].step_type = HUMAN_STEP_ANIM;
                    self.anim_steps[1].stance = false;
                    self.anim_steps[1].flags = 0;
                    self.anim_steps[1].anim_id = if self.alive {
                        ANIM_SMRT_PAD_END_VSTAVANI
                    } else if backend.rnd(2) != 0 {
                        ANIM_SMRT_PAD_END_A
                    } else {
                        ANIM_SMRT_PAD_END_B
                    };
                    self.anim_steps[2].step_type = HUMAN_STEP_END;
                }
                self.dir = vec3_normalize(self.dir);
                backend.frame_set_dir_update(self.dir);
                self.action_state = HUMAN_ACTION_STEPS;
                self.anim_step = 0;
                backend.call_movement(1);
                if self.alive {
                    let draw = backend.rnd(7);
                    backend.new_scream(draw.wrapping_add(VOICE_HIT));
                } else {
                    let draw = backend.rnd(2);
                    backend.new_scream(draw.wrapping_add(VOICE_DEATH));
                }
            } else if stroke {
                if !self.alive
                    || !(ANIM_X_PANIKA_DREP_DOLU..=ANIM_X_PANIKA_LEH_NAHORU).contains(&self.anim_id)
                {
                    self.anim_id = 0;
                    if self.alive {
                        if part == HIT_PART_HEAD {
                            let angle = vec3_angle_to(dir, self.dir);
                            if angle.is_finite() && angle < pi * 0.25 {
                                self.anim_steps[0].anim_id = ANIM_ZASAH_SM_HLAVA_B;
                            } else if angle.is_finite() && angle > pi * 0.75 {
                                self.anim_steps[0].anim_id = ANIM_BOJ_ZASAH_HL_D;
                            } else if angle_to_2d([self.dir[0], self.dir[2]], [dir[0], dir[2]])
                                > 0.0
                            {
                                self.anim_steps[0].anim_id = ANIM_BOJ_ZASAH_HL_L;
                            } else {
                                self.anim_steps[0].anim_id = ANIM_BOJ_ZASAH_HL_R;
                            }
                        } else if angle_to_2d([self.dir[0], self.dir[2]], [dir[0], dir[2]]) > 0.0 {
                            self.anim_steps[0].anim_id = ANIM_BOJ_ZASAH_BR_R;
                        } else {
                            self.anim_steps[0].anim_id = ANIM_BOJ_ZASAH_BR_L;
                        }
                        self.anim_steps[0].wait_ms = -250;
                        let draw = backend.rnd(7);
                        backend.new_scream(draw.wrapping_add(VOICE_HIT));
                    } else {
                        let angle = vec3_angle_to(dir, self.dir);
                        let close = angle.is_finite() && angle < pi * 0.5;
                        let d2 = backend.rnd(2);
                        let d3 = backend.rnd(3);
                        self.anim_steps[0].anim_id =
                            Self::get_anim_id_for_death(part, self.crouching, close, d2, d3);
                        self.anim_steps[0].wait_ms = 0;
                        let draw = backend.rnd(2);
                        backend.new_scream(draw.wrapping_add(VOICE_DEATH));
                    }
                    self.anim_steps[0].flags = HUMAN_STEPF_ONCE | HUMAN_STEPF_WAIT;
                    self.anim_steps[0].step_type = HUMAN_STEP_ANIM;
                    self.anim_steps[0].stance = false;
                    self.anim_steps[1].step_type = HUMAN_STEP_END;
                    self.action_state = HUMAN_ACTION_STEPS;
                    self.anim_step = 0;
                    backend.call_movement(1);
                }
            } else {
                run_hit_gun(self, dir, part, heavy, backend);
            }
        } else if let Some(c) = self.car {
            if (backend.actor_is_car(c) && self.seat == HUMAN_SEAT_NONE)
                || backend.actor_is_railway(c)
            {
                run_hit_gun(self, dir, part, false, backend);
            }
        }
        if hit_type == HIT_CAR && !self.alive && backend.anim_machine_track() == -1 {
            let (_, length) = backend.anim_machine_active_anim_time();
            backend.model_set_active_anim_time((length as f32 * 0.8) as u32);
        }
        backend.person_anim(0.0, true, false);
        true
    }

    /// GAME 0x578290 (RVA 0x178290) `C_human::HitInCar` (`C_human.cpp:4390-4440`):
    /// applies shot/in-car damage to a seated passenger/driver, notifies entity
    /// attacker, plays seated death animation & sets driver-killed/score on
    /// energy depletion, screams, and updates wingman HUD lives.
    #[allow(clippy::too_many_arguments)]
    pub fn hit_in_car(
        &mut self,
        hit_type: i32,
        _dir: [f32; 3],
        _pos: [f32; 3],
        _v3: [f32; 3],
        damage: f32,
        act: Option<ActorReferenceId>,
        _part: u32,
        backend: &mut dyn HumanHitInCarBackend,
    ) -> bool {
        if !damage.is_finite() {
            return false;
        }
        if hit_type == HIT_SHOT || hit_type == HIT_IN_CAR {
            let next_e = self
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY)
                - damage;
            self.current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, next_e.to_bits());
        }
        if let Some(a) = act {
            if backend.actor_is_entity(a) {
                backend.actor_cb_hit_info(a, hit_type, damage);
            }
        }
        if self
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY)
            < 0.01
        {
            self.current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, 0.0f32.to_bits());
            self.alive = false;
            if let Some(c) = self.car {
                if !self.runtime.net_direct && self.seat == 0 {
                    backend.car_set_driver_killed(c, true);
                }
                self.next_anim_id = if self.runtime.car_stance == HUMAN_CARSTANCE_AIMED {
                    if backend.car_is_seat_left(c, self.seat) {
                        ANIM_SMRT_AUTO_SPOL_OUTL
                    } else {
                        ANIM_SMRT_AUTO_SPOL_OUTR
                    }
                } else if self.seat == 0 {
                    ANIM_SMRT_AUTO_RIDIC01
                } else if self.weapon_kind == WEAPON_KIND_RIFLE
                    || self.weapon_kind == WEAPON_KIND_SMG
                {
                    ANIM_SMRT_AUTO_SPOL_IN02
                } else {
                    ANIM_SMRT_AUTO_SPOL_IN01
                };
            }
            backend.person_anim(0.0, true, true);
            let (_, length) = backend.anim_machine_active_anim_time();
            self.runtime.car_stance_time = length as i32;
            self.runtime.dead_time = length as i32;
            self.action_state = HUMAN_ACTION_DEAD;
            if backend.is_score_on() {
                if let Some(a) = act {
                    if backend.is_hit_by_player(a) {
                        if self.human_type_mask == HUMAN_TYPE_POLICE {
                            backend.add_score(0);
                        } else if self.score_bonus {
                            backend.add_score(500);
                        }
                    }
                }
            }
            backend.inventory_truncate();
        }
        let draw = backend.rnd(7);
        backend.new_scream(draw.wrapping_add(VOICE_HIT));
        if self.wingman > -1 {
            let max_e = self.properties.float_component(HUMAN_PROPERTY_ENERGY);
            let cur_e = self
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY);
            let mut lives = if max_e > 0.0 && max_e.is_finite() {
                (cur_e / max_e * 100.0) as i32
            } else {
                0
            };
            if self.alive && lives < 1 {
                lives = 1;
            }
            backend.player_set_wingman_lives(self.wingman, lives);
        }
        true
    }

    /// GAME 0x5784a0 (RVA 0x1784a0) `C_human::Collision` (`C_human.cpp:4445-4518`):
    /// resolves vehicle/train/airplane/wagon impacts against a human — fast
    /// impacts (`speed > 3.0`) deal scaled damage (`(speed - 2.5) * 4.2`, or
    /// instant-lethal for wagons), slower cars push aside + side-jump, high-speed
    /// impacts (`> 5.0` after subtract) play `SOUND_RUN_OVER`, and car kills
    /// notify police.
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        actor: Option<ActorReferenceId>,
        actor_type: u32,
        pos: [f32; 3],
        dir: [f32; 3],
        v3: [f32; 3],
        _f: f32,
        backend: &mut dyn HumanCollisionBackend,
    ) -> bool {
        let Some(act) = actor else {
            return false;
        };
        match actor_type {
            ACTOR_CAR => {
                if self.car.is_some() {
                    return false;
                }
                if !pos.iter().all(|v| v.is_finite()) || !dir.iter().all(|v| v.is_finite()) {
                    return false;
                }
                let mut speed = vec3_magnitude(dir);
                if speed > 3.0 {
                    speed -= 2.5;
                    backend.call_hit(HIT_CAR, dir, pos, v3, speed * 4.2, act);
                } else {
                    if backend.anim_machine_track() == -1 {
                        let my_wp = backend.frame_world_pos();
                        let act_wp = backend.actor_world_pos(act);
                        let d_orig = vec3_sub(act_wp, my_wp);
                        let mut from = vec3_sub(my_wp, d_orig);
                        from[1] += 0.5;
                        let ray = vec3_scale(d_orig, 2.0);
                        if let Some(dist) = backend.test_col_hierarchy(from, ray, act) {
                            if dist.is_finite() && dist > 0.8 {
                                let step = vec3_scale(vec3_normalize(ray), dist - 0.8);
                                from = vec3_add(from, step);
                                let e = vec3_sub(act_wp, my_wp);
                                if vec3_square(vec3_sub(act_wp, from)) > vec3_square(e) {
                                    self.runtime.pos = from;
                                    self.runtime.pos[1] +=
                                        ground_delta_nodyn_y(self.runtime.pos, backend);
                                    backend.frame_set_pos_update(self.runtime.pos);
                                }
                            }
                        }
                    }
                    backend.do_side_jump(pos, dir);
                }
                if backend.game_sounds_option() >= OPTION_HIGH as u32 && speed > 5.0 {
                    let wp = backend.frame_world_pos();
                    backend.play_3d_sound(SOUND_RUN_OVER, [wp[0], wp[1] + 1.0, wp[2]]);
                }
                if !self.alive && backend.shvestky_active() {
                    let driver = backend.car_driver(act);
                    backend.shvestky_next_na_sracky(driver);
                }
                false
            }
            ACTOR_RAILWAY | ACTOR_AIRPLANE | ACTOR_WAGON => {
                let mut speed = vec3_magnitude(dir);
                if speed > 3.0 {
                    speed -= 2.5;
                    if actor_type == ACTOR_WAGON {
                        speed = self
                            .current_properties
                            .float_component(HUMAN_PROPERTY_ENERGY)
                            + 1.0;
                    }
                    backend.call_hit(HIT_EXPLOSION, dir, pos, v3, speed * 4.2, act);
                }
                if backend.game_sounds_option() >= OPTION_HIGH as u32 && speed > 5.0 {
                    let wp = backend.frame_world_pos();
                    backend.play_3d_sound(SOUND_RUN_OVER, [wp[0], wp[1] + 1.0, wp[2]]);
                }
                false
            }
            _ => false,
        }
    }
}

/// Small-probe boundary for the value-returning C_human leaves pinned above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HumanSmallProbeError {
    Unsupported { entry: u32 },
}

/// `C_human::PoseSetPoseNormal` entry, GAME VA 0x579630.
pub const POSE_SET_POSE_NORMAL_ENTRY: u32 = 0x579630;
/// `C_human::PoseSetPoseAimed` entry, GAME VA 0x579ea0.
pub const POSE_SET_POSE_AIMED_ENTRY: u32 = 0x579ea0;
/// `C_human::DropOutItems` entry, GAME VA 0x57faa0.
pub const DROP_OUT_ITEMS_ENTRY: u32 = 0x57faa0;
/// `C_human::ZasrateLezeniZAuta_ve2rano` entry, GAME VA 0x580ca0.
pub const ZASRATE_LEZENI_VE2RANO_ENTRY: u32 = 0x580ca0;
/// `C_human::RecordKey` entry, GAME VA 0x56b1a0.
pub const RECORD_KEY_ENTRY: u32 = 0x56b1a0;
/// `C_human::PlayRecord` entry, GAME VA 0x56b670.
pub const PLAY_RECORD_ENTRY: u32 = 0x56b670;
/// `C_human::PlaceAtTime` entry, GAME VA 0x56bec0.
pub const PLACE_AT_TIME_ENTRY: u32 = 0x56bec0;
/// `C_human::GetRecordPos` entry, GAME VA 0x56c7c0.
pub const GET_RECORD_POS_ENTRY: u32 = 0x56c7c0;
/// `C_human::GetRecordRot` entry, GAME VA 0x56cc70.
pub const GET_RECORD_ROT_ENTRY: u32 = 0x56cc70;
/// ai_loc::Update entry, GAME VA 0x56e3b0.
pub const AI_LOC_UPDATE_ENTRY: u32 = 0x56e3b0;
/// `C_human::C_human` entry, GAME VA 0x56efd0.
pub const CTOR_ENTRY: u32 = 0x56efd0;
/// `C_human::Init` entry, GAME VA 0x56f350.
pub const INIT_ENTRY: u32 = 0x56f350;
/// `C_human::LoadData` entry, GAME VA 0x56f4e0.
pub const LOAD_DATA_ENTRY: u32 = 0x56f4e0;
/// `C_human::SaveGameSave` entry, GAME VA 0x56fa20.
pub const SAVE_GAME_SAVE_ENTRY: u32 = 0x56fa20;
/// `C_human::SaveGameLoad` entry, GAME VA 0x56fd30.
pub const SAVE_GAME_LOAD_ENTRY: u32 = 0x56fd30;
/// `C_human::AI` entry, GAME VA 0x570740.
pub const AI_ENTRY: u32 = 0x570740;
/// `C_human::Update` entry, GAME VA 0x572b80.
pub const UPDATE_ENTRY: u32 = 0x572b80;
/// `C_human::PersonAnim` entry, GAME VA 0x573e50.
pub const PERSON_ANIM_ENTRY: u32 = 0x573e50;
/// `C_human::Hit` entry, GAME VA 0x5762a0.
pub const HIT_ENTRY: u32 = 0x5762a0;
/// `C_human::HitInCar` entry, GAME VA 0x578290.
pub const HIT_IN_CAR_ENTRY: u32 = 0x578290;
/// `C_human::Collision` entry, GAME VA 0x5784a0.
pub const COLLISION_ENTRY: u32 = 0x5784a0;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HumanDataError {
    MissingVersion,
    UnsupportedConversion(u8),
}
/// Callback-free read-mode C_chunk boundary over an already selected payload.
/// Bounded reads skip an oversized whole field without advancing or mutation;
/// later CProgram reads use the same cursor with its strict source contract.
pub struct ActorDataReader<'a> {
    bytes: &'a [u8],
    position: usize,
}
impl<'a> ActorDataReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }
    pub fn position(&self) -> usize {
        self.position
    }
    pub fn read_bounded(&mut self, destination: &mut [u8]) -> bool {
        let Some(end) = self.position.checked_add(destination.len()) else {
            return false;
        };
        let Some(bytes) = self.bytes.get(self.position..end) else {
            return false;
        };
        destination.copy_from_slice(bytes);
        self.position = end;
        true
    }
    fn read_word_bounded(&mut self, destination: &mut u32) {
        let mut bytes = destination.to_le_bytes();
        if self.read_bounded(&mut bytes) {
            *destination = u32::from_le_bytes(bytes);
        }
    }
}
impl ProgramReader for ActorDataReader<'_> {
    fn read_exact(&mut self, destination: &mut [u8]) -> Result<(), String> {
        if self.read_bounded(destination) {
            Ok(())
        } else {
            Err("truncated actor program chunk".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn seed() -> HumanSeed {
        HumanSeed {
            allocator_tag: 0xd7,
            animation_machine: HumanAnimationMachineSeed {
                untouched_word: 0xa5a5_a5a5,
            },
            previous_animation_code: 0x1122_3344,
            requested_animation_code: 0x5566_7788,
            human_type_mask: 0xa5a5_a5a5,
            current_properties: HumanProperties::from_record([0xa5; 64]),
            target_e: None,
            target_n: None,
            base_frame: None,
            auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
                untouched_word: 0xa5a5_a5a5,
                padding: [0xa5; 3],
                untouched_tail: [0xa5; 16],
            }),
        }
    }
    #[test]
    // GAME 0x47b7a0/0x47b7c0/0x47b7e0/0x47b7f0/0x47b800/0x47b850 (RVA
    // 0x7b7a0/0x7b7c0/0x7b7e0/0x7b7f0/0x7b800/0x7b850): the small
    // C_human setters store their words and start at the cleared/
    // none defaults.
    fn small_human_setters_round_trip_and_start_cleared() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.look_frame(), None);
        assert_eq!((human.wingman(), human.wingman_name()), (-1, 0));
        assert_eq!(human.fire_target(), None);
        assert!(!human.no_anim_hit());
        assert!(!human.idle_anims());
        assert!(!human.shut_up());
        human.set_look_frame(Some(FrameReferenceId::from_existing(7)));
        assert_eq!(human.look_frame(), Some(FrameReferenceId::from_existing(7)));
        human.set_look_frame(None);
        assert_eq!(human.look_frame(), None);
        human.set_wingman(2, 5);
        assert_eq!((human.wingman(), human.wingman_name()), (2, 5));
        human.set_fire_target(Some(FrameReferenceId::from_existing(9)));
        assert_eq!(
            human.fire_target(),
            Some(FrameReferenceId::from_existing(9))
        );
        human.set_fire_target(None);
        assert_eq!(human.fire_target(), None);
        human.set_no_anim_hit(true);
        assert!(human.no_anim_hit());
        human.set_idle_anims(true);
        assert!(human.idle_anims());
        human.set_shut_up(true);
        assert!(human.shut_up());
        human.set_no_anim_hit(false);
        human.set_idle_anims(false);
        human.set_shut_up(false);
        assert!(!human.no_anim_hit());
        assert!(!human.idle_anims());
        assert!(!human.shut_up());
    }
    #[test]
    // Working-name 0x234 strike-animation time: starts at -1 (GameInit
    // clear) and round-trips through the setter.
    fn strike_anim_time_working_name_defaults_and_round_trips() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.strike_anim_time(), -1);
        human.set_strike_anim_time(120);
        assert_eq!(human.strike_anim_time(), 120);
        human.set_strike_anim_time(-1);
        assert_eq!(human.strike_anim_time(), -1);
    }
    #[test]
    // Working-name 0x234 strike-animation time: the setter stores the exact
    // staged word without touching neighbours.
    fn set_strike_anim_time_working_name_stores_word() {
        let mut human = HumanState::construct(seed());
        human.set_strike_anim_time(0);
        assert_eq!(human.strike_anim_time(), 0);
        assert_eq!(human.agony_anim(), -1);
    }
    #[test]
    // Working-name 0x458 agony-animation selector: starts at -1 (GameInit
    // clear) and round-trips through the setter.
    fn agony_anim_working_name_defaults_and_round_trips() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.agony_anim(), -1);
        human.set_agony_anim(8);
        assert_eq!(human.agony_anim(), 8);
        human.set_agony_anim(-1);
        assert_eq!(human.agony_anim(), -1);
    }
    #[test]
    // Working-name 0x458 agony-animation selector: the setter stores the
    // exact staged word (a HitAgony 12/8/4/0 pick) without touching
    // neighbours.
    fn set_agony_anim_working_name_stores_word() {
        let mut human = HumanState::construct(seed());
        human.set_agony_anim(12);
        assert_eq!(human.agony_anim(), 12);
        assert_eq!(human.agony_count(), 0);
    }
    #[test]
    // Working-name 0x45c agony counter: starts at 0 and round-trips through
    // the setter.
    fn agony_count_working_name_defaults_and_round_trips() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.agony_count(), 0);
        human.set_agony_count(9);
        assert_eq!(human.agony_count(), 9);
        human.set_agony_count(0);
        assert_eq!(human.agony_count(), 0);
    }
    #[test]
    // Working-name 0x45c agony counter: the setter stores the exact staged
    // word (a HitAgony 5..12 pick) without touching neighbours.
    fn set_agony_count_working_name_stores_word() {
        let mut human = HumanState::construct(seed());
        human.set_agony_count(5);
        assert_eq!(human.agony_count(), 5);
        assert_eq!(human.agony_anim(), -1);
    }
    #[test]
    // Working-name 0x41c jump-fall latch: starts clear and round-trips
    // through the setter.
    fn jump_fall_working_name_defaults_and_round_trips() {
        let mut human = HumanState::construct(seed());
        assert!(!human.jump_fall());
        human.set_jump_fall(true);
        assert!(human.jump_fall());
        human.set_jump_fall(false);
        assert!(!human.jump_fall());
    }
    #[test]
    // Working-name 0x41c jump-fall latch: the setter stores the exact staged
    // latch without touching neighbours.
    fn set_jump_fall_working_name_stores_word() {
        let mut human = HumanState::construct(seed());
        human.set_jump_fall(true);
        assert!(human.jump_fall());
        assert_eq!(human.vehicle_action(), 0);
    }
    #[test]
    // Working-name 0x410 vehicle-use selector: starts at 0 (GameInit clear)
    // and round-trips through the setter.
    fn vehicle_action_working_name_defaults_and_round_trips() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.vehicle_action(), 0);
        human.set_vehicle_action(3);
        assert_eq!(human.vehicle_action(), 3);
        human.set_vehicle_action(0);
        assert_eq!(human.vehicle_action(), 0);
    }
    #[test]
    // Working-name 0x410 vehicle-use selector: the setter stores the exact
    // staged word without touching neighbours.
    fn set_vehicle_action_working_name_stores_word() {
        let mut human = HumanState::construct(seed());
        human.set_vehicle_action(1);
        assert_eq!(human.vehicle_action(), 1);
        assert!(!human.jump_fall());
    }
    #[test]
    // Working-name 0x454 shot-death latch: starts clear (GameInit clear) and
    // round-trips through the setter.
    fn killed_by_shot_working_name_defaults_and_round_trips() {
        let mut human = HumanState::construct(seed());
        assert!(!human.killed_by_shot());
        human.set_killed_by_shot(true);
        assert!(human.killed_by_shot());
        human.set_killed_by_shot(false);
        assert!(!human.killed_by_shot());
    }
    #[test]
    // Working-name 0x454 shot-death latch: the setter stores the exact staged
    // latch without touching neighbours.
    fn set_killed_by_shot_working_name_stores_word() {
        let mut human = HumanState::construct(seed());
        human.set_killed_by_shot(true);
        assert!(human.killed_by_shot());
        assert_eq!(human.wagon(), 0);
    }
    #[test]
    // Working-name 0x584 rail-wagon selector: starts at 0 (the vehicle
    // itself) and round-trips through the setter.
    fn wagon_working_name_defaults_and_round_trips() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.wagon(), 0);
        human.set_wagon(2);
        assert_eq!(human.wagon(), 2);
        human.set_wagon(0);
        assert_eq!(human.wagon(), 0);
    }
    #[test]
    // Working-name 0x584 rail-wagon selector: the setter stores the exact
    // staged word without touching neighbours.
    fn set_wagon_working_name_stores_word() {
        let mut human = HumanState::construct(seed());
        human.set_wagon(1);
        assert_eq!(human.wagon(), 1);
        assert!(!human.killed_by_shot());
    }
    #[test]
    // Predates the GameInit prefix (construct now also sets the car latches
    // to None and action_state to STAND); asserts the untouched remainder.
    // Overlap with the prefix defaults is covered by the prefix test below.
    fn human_constructor_defaults_do_not_overwrite_unwritten_seed_or_run_game_init() {
        let human = HumanState::construct(seed());
        assert_eq!(human.human_type_mask(), 0xa5a5_a5a5);
        assert_eq!(human.voice_index(), 12);
        assert_eq!(human.previous_animation_code(), 0x1122_3344);
        assert_eq!(human.requested_animation_code(), 0x5566_7788);
        assert_eq!(human.current_properties().record(), &[0xa5; 64]);
        assert_eq!(
            human.properties().component_bits(),
            [
                0x3f333333, 0x42c80000, 0x41a00000, 0x41a00000, 0x41a00000, 0x41a00000, 0x3f333333,
                0x3f800000, 0x3f19999a, 0x3f4ccccd, 0x3f333333, 0x3f800000, 0x3f800000, 0x3f4ccccd,
                0x42a00000, 0x3f000000
            ]
        );
        assert_eq!(human.animation_machine().owner(), None);
        assert_eq!(human.animation_machine().model(), None);
        for collection in [
            &human.custom_animations,
            &human.first_auxiliary,
            &human.second_auxiliary,
            &human.last_auxiliary,
        ] {
            assert_eq!(collection.allocator_tag, 0xd7);
            assert!(collection.is_empty());
        }
        assert_eq!(human.inventory().allocator_tag(), 0xd7);
        for record in human.auxiliary_records() {
            assert_eq!(record.constructor_words(), &[0; 8]);
            assert_eq!(record.constructor_byte(), 0);
            assert_eq!(record.untouched_seed().untouched_word, 0xa5a5_a5a5);
            assert_eq!(record.untouched_seed().padding, [0xa5; 3]);
            assert_eq!(record.untouched_seed().untouched_tail, [0xa5; 16]);
        }
    }
    #[test]
    fn all_142_v5_v6_short_bounds_preserve_skipped_fields_and_return_success() {
        for version in [5u8, 6] {
            let mut payload = vec![version];
            payload.extend(0x1234_5678u32.to_le_bytes());
            if version == 6 {
                payload.extend(0x89ab_cdefu32.to_le_bytes());
            }
            payload.extend([0xff; 64]);
            for length in 1..=payload.len() {
                let mut human = HumanState::construct(seed());
                let original_properties = human.properties.clone();
                let mut reader = ActorDataReader::new(&payload[..length]);
                human.load_source_data(&mut reader).unwrap();
                assert_eq!(
                    human.human_type_mask(),
                    if length >= 5 {
                        0x1234_5678
                    } else {
                        0xa5a5_a5a5
                    },
                    "version{version} length{length}"
                );
                assert_eq!(
                    human.voice_index(),
                    if version == 6 && length >= 9 {
                        0x89ab_cdef
                    } else {
                        12
                    }
                );
                assert_eq!(
                    human.properties().record(),
                    if length == payload.len() {
                        &[0xff; 64]
                    } else {
                        original_properties.record()
                    }
                );
                let expected = if length == payload.len() {
                    length
                } else if version == 6 && length >= 9 {
                    9
                } else if length >= 5 {
                    5
                } else {
                    1
                };
                assert_eq!(reader.position(), expected);
                assert_eq!(human.current_properties().record(), &[0xa5; 64]);
            }
        }
    }
    #[test]
    fn missing_version_and_reached_old_conversions_are_not_fabricated_defaults() {
        let mut human = HumanState::construct(seed());
        let mut empty = ActorDataReader::new(&[]);
        assert_eq!(
            human.load_source_data(&mut empty),
            Err(HumanDataError::MissingVersion)
        );
        assert_eq!(empty.position(), 0);
        for version in 1..=4 {
            let bytes = [version, 9, 8, 7, 6];
            let mut reader = ActorDataReader::new(&bytes);
            assert_eq!(
                human.load_source_data(&mut reader),
                Err(HumanDataError::UnsupportedConversion(version))
            );
            assert_eq!(reader.position(), 1);
        }
        for version in [0, 7, 255] {
            let bytes = [version, 9, 8, 7, 6];
            let mut reader = ActorDataReader::new(&bytes);
            human.load_source_data(&mut reader).unwrap();
            assert_eq!(reader.position(), 1);
        }
        assert_eq!(human.human_type_mask(), 0xa5a5_a5a5);
    }
    #[test]
    fn machine_constructor_preserves_untouched_word_and_does_not_initialize_from_an_actor() {
        let mut machine = HumanAnimationMachine::construct(HumanAnimationMachineSeed {
            untouched_word: 0xa5f1_8732,
        });
        assert_eq!(machine.owner(), None);
        assert_eq!(machine.model(), None);
        machine.destruct();
        assert_eq!(machine.untouched_constructor_word(), 0xa5f1_8732);
    }
    #[test]
    fn inventory_constructor_owns_empty_storage_and_resets_all_item_records() {
        let inventory = HumanInventory::construct(HumanInventorySeed {
            allocator_tag: 0xa7,
        });
        assert_eq!(inventory.allocator_tag(), 0xa7);
        assert!(inventory.items().is_empty());
        assert_eq!(inventory.cycle_state, 1);
        assert_eq!(inventory.cycle_words, [0; 2]);
        assert_eq!(inventory.cycle_mask, 0x00ff_ffff);
        for item in inventory.first_slots.iter().chain(&inventory.second_slots) {
            assert_eq!(item.representation_bits(), &[0; 4]);
        }
        assert_eq!(
            (
                inventory.first_parameters,
                inventory.second_parameters,
                inventory.last_parameters
            ),
            ([0; 4], [0; 4], [0; 4])
        );
    }
    #[test]
    fn duplicate_from_copies_max_bank_and_type_and_preserves_live_state() {
        use crate::script_scheduler::FrameReferenceId;
        let mut target = HumanState::construct(seed());
        target.human_type_mask = 0x1111_1111;
        target.voice_index = 7;
        target.properties = HumanProperties::from_record([0x11; 64]);
        target.current_properties = HumanProperties::from_record([0x22; 64]);
        target.target_e = Some(FrameReferenceId::from_existing(3));
        target.target_n = Some(FrameReferenceId::from_existing(4));
        target.base_frame = Some(FrameReferenceId::from_existing(5));
        let mut source = HumanState::construct(seed());
        source.human_type_mask = 0x1234_5678;
        source.voice_index = 9;
        source.properties = HumanProperties::from_record([0x33; 64]);
        source.current_properties = HumanProperties::from_record([0x44; 64]);
        target.duplicate_from(&source);
        assert_eq!(target.human_type_mask(), 0x1234_5678);
        assert_eq!(target.properties().record(), &[0x33; 64]);
        assert_eq!(target.current_properties().record(), &[0x22; 64]);
        assert_eq!(target.voice_index(), 7);
        assert_eq!(target.target_e(), Some(FrameReferenceId::from_existing(3)));
        assert_eq!(target.target_n(), Some(FrameReferenceId::from_existing(4)));
        assert_eq!(
            target.base_frame(),
            Some(FrameReferenceId::from_existing(5))
        );
    }
    #[test]
    fn save_data_encodes_version_type_voice_and_max_bank_byte_exact() {
        let mut human = HumanState::construct(seed());
        human.human_type_mask = 0x1234_5678;
        human.voice_index = 12;
        let record: [u8; 64] = std::array::from_fn(|index| index as u8);
        human.properties = HumanProperties::from_record(record);
        // Hand-derived from C_human::SaveData field order: version byte,
        // human_type word, voice word, 64 maximum-property bytes.
        let mut expected = vec![6u8];
        expected.extend_from_slice(&0x1234_5678u32.to_le_bytes());
        expected.extend_from_slice(&12u32.to_le_bytes());
        expected.extend_from_slice(&record);
        let bytes = human.encode_source_data();
        assert_eq!(bytes.len(), 73);
        assert_eq!(bytes, expected);
    }
    #[test]
    fn save_then_load_round_trips_version_six_fields() {
        let mut source = HumanState::construct(seed());
        source.human_type_mask = 0xdead_beef;
        source.voice_index = 0x1d;
        source.properties = HumanProperties::from_record([0x5a; 64]);
        let bytes = source.encode_source_data();
        let mut target = HumanState::construct(seed());
        let mut reader = ActorDataReader::new(&bytes);
        target.load_source_data(&mut reader).unwrap();
        assert_eq!(reader.position(), bytes.len());
        assert_eq!(target.human_type_mask(), 0xdead_beef);
        assert_eq!(target.voice_index(), 0x1d);
        assert_eq!(target.properties().record(), &[0x5a; 64]);
        assert_eq!(target.current_properties().record(), &[0xa5; 64]);
    }
    #[test]
    fn car_latch_starts_empty_and_stores_owner() {
        use crate::script_scheduler::ActorReferenceId;
        let mut human = HumanState::construct(seed());
        assert_eq!(human.car(), None);
        let car = ActorReferenceId::from_existing(11);
        human.set_car(Some(car));
        assert_eq!(human.car(), Some(car));
        human.set_car(None);
        assert_eq!(human.car(), None);
    }
    #[test]
    fn game_init_prefix_defaults_to_null_cars_stand_and_max_bank_copy() {
        let mut human = HumanState::construct(seed());
        // Hand-derived from C_human::GameInit (mafia-re 113b5b6
        // game/actors/C_human.cpp:3174-3176,3180): NULL cars, STAND
        // (1, C_human.h:137), max bank copied over the current bank.
        assert_eq!(human.car(), None);
        assert_eq!(human.using_car(), None);
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        assert_eq!(human.action_state(), 1);
        assert_ne!(
            human.current_properties().record(),
            human.properties().record()
        );
        human.apply_game_init_prefix();
        assert_eq!(human.car(), None);
        assert_eq!(human.using_car(), None);
        assert_eq!(human.action_state(), 1);
        assert_eq!(
            human.current_properties().record(),
            human.properties().record()
        );
        assert_eq!(
            human.current_properties().component_bits(),
            [
                0x3f333333, 0x42c80000, 0x41a00000, 0x41a00000, 0x41a00000, 0x41a00000, 0x3f333333,
                0x3f800000, 0x3f19999a, 0x3f4ccccd, 0x3f333333, 0x3f800000, 0x3f800000, 0x3f4ccccd,
                0x42a00000, 0x3f000000
            ]
        );
    }
    #[test]
    fn game_init_prefix_clears_latched_cars_restores_bank_and_stand() {
        use crate::script_scheduler::ActorReferenceId;
        let mut human = HumanState::construct(seed());
        human.set_car(Some(ActorReferenceId::from_existing(11)));
        human.set_using_car(Some(ActorReferenceId::from_existing(12)));
        // Direct word write: no other owner produces action values yet
        // (Movement/car AI DEFERRED); 9 is HUMAN_ACTION_CAR (C_human.h:145).
        human.action_state = 9;
        human.current_properties = HumanProperties::from_record([0x77; 64]);
        human.apply_game_init_prefix();
        assert_eq!(human.car(), None);
        assert_eq!(human.using_car(), None);
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        assert_eq!(
            human.current_properties().record(),
            human.properties().record()
        );
        // Repeating the prefix over init state stays a pure no-op.
        let bank = human.current_properties().clone();
        human.apply_game_init_prefix();
        assert_eq!(human.car(), None);
        assert_eq!(human.using_car(), None);
        assert_eq!(human.action_state(), 1);
        assert_eq!(human.current_properties(), &bank);
    }
    #[test]
    fn intern_use_car_seat_core_admits_range_and_leaves_refusals_untouched() {
        use crate::script_scheduler::ActorReferenceId;
        let mut human = HumanState::construct(seed());
        // Hand-derived from C_human::Intern_UseCar (mafia-re 113b5b6
        // game/actors/C_human.cpp:5570 guard, :5589 car, :5601 seat,
        // :5610 HUMAN_ACTION_CAR 9, C_human.h:145): a 2-seat car admits
        // seats 0 and 1, starting from the no-seat sentinel.
        assert_eq!(human.seat(), HUMAN_SEAT_NONE);
        assert_eq!(human.seat(), -1);
        let car = ActorReferenceId::from_existing(21);
        assert!(human.apply_intern_use_car(car, 0, 2));
        assert_eq!(human.car(), Some(car));
        assert_eq!(human.seat(), 0);
        assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
        // The :5570 range arm refuses seat == num_seats with the latched
        // state untouched.
        let other = ActorReferenceId::from_existing(22);
        assert!(!human.apply_intern_use_car(other, 2, 2));
        assert_eq!(human.car(), Some(car));
        assert_eq!(human.seat(), 0);
        assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
        // Negative seats refuse: the body indexes v_seats[s] with the raw
        // int, so admission would read out of bounds.
        assert!(!human.apply_intern_use_car(other, -1, 2));
        assert_eq!(human.car(), Some(car));
        assert_eq!(human.seat(), 0);
        // A latched using_car survives refusal (no path here writes it).
        human.set_using_car(Some(ActorReferenceId::from_existing(23)));
        assert!(!human.apply_intern_use_car(other, 2, 2));
        assert_eq!(human.car(), Some(car));
        assert_eq!(human.seat(), 0);
        assert_eq!(human.using_car(), Some(ActorReferenceId::from_existing(23)));
        // The passenger seat admits over a previous latch.
        assert!(human.apply_intern_use_car(other, 1, 2));
        assert_eq!(human.car(), Some(other));
        assert_eq!(human.seat(), 1);
        assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
        // The using_car latch is untouched on this path (the body writes no
        // such word here), across both refusals and admissions; last_car
        // has no owner yet and stays unwritten.
        assert_eq!(human.using_car(), Some(ActorReferenceId::from_existing(23)));
    }
    #[test]
    fn intern_from_car_placement_clears_cars_keeps_seat_and_refuses_empty() {
        use crate::script_scheduler::ActorReferenceId;
        let mut human = HumanState::construct(seed());
        // Hand-derived from the C_human::Intern_FromCar guard (mafia-re
        // 113b5b6 game/actors/C_human.cpp:5658): no car, no destination, a
        // non-car carrier, or the no-seat sentinel each refuse with the
        // state untouched.
        assert!(!human.apply_intern_from_car(true, true));
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        let car = ActorReferenceId::from_existing(21);
        assert!(human.apply_intern_use_car(car, 1, 2));
        human.set_using_car(Some(ActorReferenceId::from_existing(23)));
        assert!(!human.apply_intern_from_car(false, true));
        assert!(!human.apply_intern_from_car(true, false));
        assert_eq!(human.car(), Some(car));
        assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
        // Refusals leave using_car and seat untouched.
        assert_eq!(human.using_car(), Some(ActorReferenceId::from_existing(23)));
        assert_eq!(human.seat(), 1);
        assert!(human.apply_intern_from_car(true, true));
        assert_eq!(human.car(), None);
        assert_eq!(human.using_car(), None);
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        // The :5656-5717 body carries no seat write: the index is retained
        // while the car latches drop.
        assert_eq!(human.seat(), 1);
    }
    #[test]
    fn can_enter_to_car_owned_guard_tracks_car_latch_only() {
        use crate::script_scheduler::ActorReferenceId;
        // Marker for GAME 0x5808c0 (mafia-re 113b5b6
        // game/actors/C_human.cpp:6373): only the `if (car) return false;`
        // arm is owned; seat-property and collision probes stay DEFERRED.
        let mut human = HumanState::construct(seed());
        assert!(human.can_enter_to_car_guard());
        human.set_car(Some(ActorReferenceId::from_existing(21)));
        assert!(!human.can_enter_to_car_guard());
        human.set_car(None);
        assert!(human.can_enter_to_car_guard());
    }
    #[test]
    fn stop_anim_core_starts_cleared_and_dead_with_no_request() {
        // Construction defaults for the Do_StopAnim words (GAME 0x57d2e0,
        // mafia-re 113b5b6 game/actors/C_human.cpp:5362): pre-GameInit not
        // alive, anim words cleared, no pending PersonAnim handoff.
        let human = HumanState::construct(seed());
        assert!(!human.alive());
        assert_eq!(human.anim_id(), 0);
        assert_eq!(human.next_anim_id(), 0);
        assert_eq!(human.person_anim_request(), None);
    }
    #[test]
    fn do_stop_anim_dead_path_writes_only_stand() {
        // Hand-derived from C_human::Do_StopAnim (mafia-re 113b5b6
        // game/actors/C_human.cpp:5362): the dead path writes only
        // action_state = HUMAN_ACTION_STAND (1, C_human.h:137); the anim
        // words and any pending PersonAnim request stay untouched.
        let mut human = HumanState::construct(seed());
        // Direct word writes: no other owner produces these values yet
        // (Movement/Update DEFERRED); 2 is HUMAN_ACTION_WALK (C_human.h:138).
        human.action_state = 2;
        human.anim_id = 7;
        human.next_anim_id = 0x42;
        assert!(!human.alive());
        human.apply_do_stop_anim();
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        assert_eq!(human.action_state(), 1);
        assert_eq!(human.anim_id(), 7);
        assert_eq!(human.next_anim_id(), 0x42);
        assert_eq!(human.person_anim_request(), None);
        // A stale pending request also survives the dead path (the original
        // issues no PersonAnim call there).
        human.person_anim_request = Some(HumanPersonAnimRequest {
            blend: 1.5,
            stance: false,
            play_once: true,
        });
        human.action_state = 2;
        human.apply_do_stop_anim();
        assert_eq!(human.action_state(), 1);
        assert_eq!(human.anim_id(), 7);
        assert_eq!(human.next_anim_id(), 0x42);
        assert_eq!(
            human.person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 1.5,
                stance: false,
                play_once: true,
            })
        );
    }
    #[test]
    fn do_stop_anim_alive_path_clears_anim_selects_breath_and_hands_off() {
        // Hand-derived from C_human::Do_StopAnim (mafia-re 113b5b6
        // game/actors/C_human.cpp:5362): the alive path sets STAND,
        // anim_id = 0, next_anim_id = ANIM_BREATH01A (1, C_actor.h:548) and
        // invokes PersonAnim(0.0, true, false), recorded here as the handoff.
        let mut human = HumanState::construct(seed());
        human.set_alive(true);
        human.action_state = 2;
        human.anim_id = 7;
        human.next_anim_id = 0x42;
        human.apply_do_stop_anim();
        assert_eq!(human.action_state(), 1);
        assert_eq!(human.anim_id(), 0);
        assert_eq!(human.next_anim_id(), ANIM_BREATH01A);
        assert_eq!(human.next_anim_id(), 1);
        assert_eq!(
            human.person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            })
        );
        // Repeating over the stopped state is a pure no-op (same words, same
        // handoff overwritten with an equal value).
        human.apply_do_stop_anim();
        assert_eq!(human.action_state(), 1);
        assert_eq!(human.anim_id(), 0);
        assert_eq!(human.next_anim_id(), 1);
        assert_eq!(
            human.person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            })
        );
        // The future PersonAnim owner takes the handoff exactly once.
        assert_eq!(
            human.take_person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            })
        );
        assert_eq!(human.person_anim_request(), None);
    }
    #[test]
    fn ghost_colls_push_empty_and_merge_follow_original_order() {
        // Marker-only contract for C_human::ghost_colls @0x698 and
        // C_human::next_coll_owners @0x6a8 (mafia-re 113b5b6
        // game/actors/C_human.h:970-976) with the GAME 0x57cfe0 merge
        // (game/actors/C_human.cpp:5308-5322): construction stages empty
        // vectors; GAME 0x52f920 pushes append; GAME 0x507b50 empties;
        // the merge reverses colls then ghosts, and the ghost-free path
        // leaves the staging empty (pass colls straight through).
        let mut human = HumanState::construct(seed());
        assert!(human.ghost_colls().is_empty());
        assert!(human.next_coll_owners().is_empty());
        human.push_ghost_coll(HumanDynCollId::from_raw(7));
        human.push_ghost_coll(HumanDynCollId::from_raw(9));
        assert_eq!(
            human.ghost_colls(),
            &[HumanDynCollId::from_raw(7), HumanDynCollId::from_raw(9)]
        );
        let colls = [
            HumanDynCollId::from_raw(1),
            HumanDynCollId::from_raw(2),
            HumanDynCollId::from_raw(3),
        ];
        human.rebuild_next_coll_owners(&colls);
        assert_eq!(
            human.next_coll_owners(),
            &[
                HumanDynCollId::from_raw(3),
                HumanDynCollId::from_raw(2),
                HumanDynCollId::from_raw(1),
                HumanDynCollId::from_raw(9),
                HumanDynCollId::from_raw(7),
            ]
        );
        human.empty_ghost_colls();
        assert!(human.ghost_colls().is_empty());
        human.rebuild_next_coll_owners(&colls);
        assert!(human.next_coll_owners().is_empty());
    }
    #[test]
    fn cb_coll_tester_restarts_bloody_tracks_only_on_high_effects() {
        use crate::mission_options::{OPTION_HIGH, OPTION_LOW};
        // Hand-derived from C_human::cbCollTester (mafia-re 113b5b6
        // game/actors/C_human.cpp:8167-8181) with TRACK_TEXTURE_BFOOTPRINT 6
        // (game/mission/game.h:92-94): below HIGH nothing happens even with
        // no steps; on HIGH empty steps restart to 10 of texture 6 with max
        // 10; nonzero steps publish the live count and keep the texture.
        let mut human = HumanState::construct(seed());
        assert_eq!(human.track_steps(), 0);
        human.cb_coll_tester(OPTION_LOW);
        assert_eq!(
            (
                human.track_steps(),
                human.track_steps_max(),
                human.track_texture()
            ),
            (0, 0, 0)
        );
        human.cb_coll_tester(OPTION_HIGH);
        assert_eq!(
            (
                human.track_steps(),
                human.track_steps_max(),
                human.track_texture()
            ),
            (10, 10, TRACK_TEXTURE_BFOOTPRINT)
        );
        human.track_steps = 7;
        human.track_steps_max = 3;
        human.track_texture = 9;
        human.cb_coll_tester(OPTION_HIGH);
        assert_eq!(
            (
                human.track_steps(),
                human.track_steps_max(),
                human.track_texture()
            ),
            (7, 7, 9)
        );
        human.cb_coll_tester(OPTION_LOW);
        assert_eq!(
            (
                human.track_steps(),
                human.track_steps_max(),
                human.track_texture()
            ),
            (7, 7, 9)
        );
    }
    fn speed_unit_seed() -> HumanSeed {
        // Hand-derived helper: a 1.0 Speed multiplier (mafia-re 113b5b6
        // game/actors/C_human.h:92 HUMAN_PROPERTY_SPEED 7) so the Go_*
        // expectations read as plain base speeds.
        let mut seed_record = [0u8; 64];
        seed_record[7 * 4..7 * 4 + 4].copy_from_slice(&1.0f32.to_le_bytes());
        HumanSeed {
            allocator_tag: 0xd7,
            animation_machine: HumanAnimationMachineSeed {
                untouched_word: 0xa5a5_a5a5,
            },
            previous_animation_code: 0,
            requested_animation_code: 0,
            human_type_mask: 0,
            current_properties: HumanProperties::from_record(seed_record),
            target_e: None,
            target_n: None,
            base_frame: None,
            auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
                untouched_word: 0,
                padding: [0; 3],
                untouched_tail: [0; 16],
            }),
        }
    }
    #[test]
    // GAME 0x57d670 (RVA 0x17d670) C_human::Go_FrontLeft (mafia-re 113b5b6
    // game/actors/C_human.cpp:5442): the seat guard refuses, crouching forces
    // the walk blend, and the run blend normalizes (side + dir) before the
    // 5.0 scaling.
    fn go_front_left_rva_17d670_walk_run_and_seat_guard() {
        use crate::script_scheduler::ActorReferenceId;
        let mut human = HumanState::construct(speed_unit_seed());
        human.set_dir([0.0, 0.0, 1.0]);
        human.set_car(Some(ActorReferenceId::from_existing(3)));
        human.seat = 0;
        assert!(!human.apply_go_front_left(true, true));
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        human.set_car(None);
        // dir (0,0,1): side (-1,0,0), blend (-1,0,1), |blend| = sqrt(2).
        assert!(human.apply_go_front_left(true, false));
        assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
        assert_eq!(human.turn_speed(), 0.0);
        assert_eq!(human.next_anim_id(), ANIM_RUNL1);
        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        for (got, want) in human
            .velocity()
            .iter()
            .zip([-5.0 * inv_sqrt2, 0.0, 5.0 * inv_sqrt2])
        {
            assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
        }
        // Crouching forces the 1.7 walk blend and the WALKL1 select.
        human.set_crouching(true);
        assert!(human.apply_go_front_left(true, false));
        assert_eq!(human.next_anim_id(), ANIM_WALKL1);
        for (got, want) in human
            .velocity()
            .iter()
            .zip([-1.7 * inv_sqrt2, 0.0, 1.7 * inv_sqrt2])
        {
            assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
        }
    }
    #[test]
    // GAME 0x57d860 (RVA 0x17d860) C_human::Go_FrontRight (mafia-re 113b5b6
    // game/actors/C_human.cpp:5458): the mirror blend (side + dir) with
    // side = (dir.z, dir.y, -dir.x) and the RUNR1/WALKR1 select.
    fn go_front_right_rva_17d860_mirrors_left_blend() {
        let mut human = HumanState::construct(speed_unit_seed());
        human.set_dir([0.0, 0.0, 1.0]);
        // dir (0,0,1): side (1,0,0), blend (1,0,1), |blend| = sqrt(2).
        assert!(human.apply_go_front_right(false, false));
        assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
        assert_eq!(human.turn_speed(), 0.0);
        assert_eq!(human.next_anim_id(), ANIM_WALKR1);
        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        for (got, want) in human
            .velocity()
            .iter()
            .zip([1.7 * inv_sqrt2, 0.0, 1.7 * inv_sqrt2])
        {
            assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
        }
        assert!(human.apply_go_front_right(true, false));
        assert_eq!(human.next_anim_id(), ANIM_RUNR1);
    }
    #[test]
    // GAME 0x57da50 (RVA 0x17da50) C_human::Go_BackLeft (mafia-re 113b5b6
    // game/actors/C_human.cpp:5474): no crouch arm, the normalized
    // (side + -dir) blend scaled by SPEED * 1.5 and the BACKL1 select; the
    // zero-dir degenerate arm of Normalize yields (0, 1, 0).
    fn go_back_left_rva_17da50_normalizes_reverse_blend() {
        let mut human = HumanState::construct(speed_unit_seed());
        human.set_dir([1.0, 0.0, 0.0]);
        // dir (1,0,0): side (0,0,1), blend (-1,0,1), |blend| = sqrt(2).
        assert!(human.apply_go_back_left(false));
        assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
        assert_eq!(human.turn_speed(), 0.0);
        assert_eq!(human.next_anim_id(), ANIM_BACKL1);
        let unit = 1.5 * std::f32::consts::FRAC_1_SQRT_2;
        for (got, want) in human.velocity().iter().zip([-unit, 0.0, unit]) {
            assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
        }
        // Crouching does not force anything here: the original has no such
        // arm on this path, so the blend is unchanged.
        human.set_crouching(true);
        assert!(human.apply_go_back_left(false));
        assert_eq!(human.next_anim_id(), ANIM_BACKL1);
        // Degenerate zero direction: side and blend are zero, Normalize maps
        // them to (0, 1, 0) (first-nonzero-axis arm with 0.0 as positive).
        human.set_dir([0.0, 0.0, 0.0]);
        assert!(human.apply_go_back_left(false));
        for (got, want) in human.velocity().iter().zip([0.0, 1.5, 0.0]) {
            assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
        }
    }
    #[test]
    // GAME 0x57dc10 (RVA 0x17dc10) C_human::Go_BackRight (mafia-re 113b5b6
    // game/actors/C_human.cpp:5488): same guard/entry/scaling as Go_BackLeft
    // with the mirrored blend and the BACKR1 select, but no normalization:
    // the raw blend scales directly (the IsMrgZeroLess probe result is
    // discarded in the original and has no observable effect).
    fn go_back_right_rva_17dc10_scales_raw_blend() {
        let mut human = HumanState::construct(speed_unit_seed());
        human.set_dir([1.0, 0.0, 0.0]);
        // dir (1,0,0): side (0,0,-1), raw blend (-1,0,-1) scaled by 1.5.
        assert!(human.apply_go_back_right(false));
        assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
        assert_eq!(human.turn_speed(), 0.0);
        assert_eq!(human.next_anim_id(), ANIM_BACKR1);
        for (got, want) in human.velocity().iter().zip([-1.5, 0.0, -1.5]) {
            assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
        }
    }
    #[test]
    // GAME 0x57f8a0 (RVA 0x17f8a0) C_human::Do_Crouched (mafia-re 113b5b6
    // game/actors/C_human.cpp:6098): carried box/dead body clears the latch;
    // standing up while crouched needs the headroom verdict; otherwise the
    // latch takes the request.
    fn do_crouched_rva_17f8a0_carry_hold_and_release() {
        let mut human = HumanState::construct(seed());
        assert!(!human.crouching());
        human.apply_do_crouched(true, true);
        assert!(human.crouching());
        // Standing up with headroom: the latch releases.
        human.apply_do_crouched(false, true);
        assert!(!human.crouching());
        // Standing up without headroom: the latch holds (probe hit).
        human.apply_do_crouched(true, true);
        human.apply_do_crouched(false, false);
        assert!(human.crouching());
        // A carried box clears the latch and returns, ignoring the request.
        human.set_carrying_box(true);
        human.apply_do_crouched(true, true);
        assert!(!human.crouching());
        human.set_carrying_box(false);
        // A carried dead body behaves like the box.
        human.set_carrying_dead_body(true);
        human.apply_do_crouched(true, true);
        assert!(!human.crouching());
        human.set_carrying_dead_body(false);
        assert!(!human.crouching());
    }
    #[test]
    // GAME 0x58ac50 (RVA 0x18ac50) C_human::Force_CanWorking (mafia-re
    // 113b5b6 game/actors/C_human.cpp:9028): unconditionally restores
    // HUMAN_ACTION_STAND.
    fn force_can_working_rva_18ac50_restores_stand() {
        let mut human = HumanState::construct(seed());
        human.action_state = HUMAN_ACTION_WALK;
        human.apply_force_can_working();
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        human.action_state = HUMAN_ACTION_JUMP;
        human.apply_force_can_working();
        assert_eq!(human.action_state(), 1);
    }
    #[test]
    // GAME 0x58ac60 (RVA 0x18ac60) C_human::Turn_Turn (mafia-re 113b5b6
    // game/actors/C_human.cpp:9034): selects ANIM_TURN1 and stages the
    // PersonAnim(0.0, true, false) handoff; velocity_ramp/last_velocity stay
    // with their future owners.
    fn turn_turn_rva_18ac60_selects_turn_and_hands_off() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.person_anim_request(), None);
        human.apply_turn_turn();
        assert_eq!(human.next_anim_id(), ANIM_TURN1);
        assert_eq!(human.next_anim_id(), 0xa);
        assert_eq!(
            human.person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            })
        );
    }
    #[test]
    // GAME 0x58a960 (RVA 0x18a960) C_human::Do_CornerBreath (mafia-re 113b5b6
    // game/actors/C_human.cpp:8922): the corner arms select the stat anims
    // and admit; CORNER_2 and carried loads refuse with the state untouched.
    fn corner_breath_rva_18a960_selects_stat_anims() {
        let mut human = HumanState::construct(seed());
        assert!(human.apply_do_corner_breath(CornerView::Corner0));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_L);
        assert!(human.apply_do_corner_breath(CornerView::Corner1));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_R);
        assert!(!human.apply_do_corner_breath(CornerView::Corner2));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_R);
        // No PersonAnim call on this path: only next_anim_id is armed.
        assert_eq!(human.person_anim_request(), None);
        human.set_carrying_box(true);
        assert!(!human.apply_do_corner_breath(CornerView::Corner0));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_R);
        human.set_carrying_box(false);
        human.set_carrying_dead_body(true);
        assert!(!human.apply_do_corner_breath(CornerView::Corner1));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_R);
    }
    #[test]
    // GAME 0x58a9a0 (RVA 0x18a9a0) C_human::Do_CornerView (mafia-re 113b5b6
    // game/actors/C_human.cpp:8939): the stand peeks admit with the
    // SetWaitAnim handoff; CORNER_2 needs the crouch and otherwise refuses;
    // carried loads refuse.
    fn corner_view_rva_18a9a0_gates_crouch_peek() {
        let mut human = HumanState::construct(seed());
        assert!(human.apply_do_corner_view(CornerView::Corner0));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_NAHL_L);
        assert_eq!(
            human.person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            })
        );
        assert!(human.apply_do_corner_view(CornerView::Corner1));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_NAHL_R);
        // Standing CORNER_2 refuses with the state untouched.
        assert!(!human.apply_do_corner_view(CornerView::Corner2));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_NAHL_R);
        human.set_crouching(true);
        assert!(human.apply_do_corner_view(CornerView::Corner2));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_DREP_NAHL_T);
        human.set_carrying_dead_body(true);
        assert!(!human.apply_do_corner_view(CornerView::Corner0));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_DREP_NAHL_T);
    }
    #[test]
    // GAME 0x587cb0 (RVA 0x187cb0) C_human::Do_ShockUp (mafia-re 113b5b6
    // game/actors/C_human.cpp:8143): only the three panic stativs advance by
    // one with the PersonAnim handoff; other anims and carried loads leave
    // the state untouched.
    fn shock_up_rva_187cb0_advances_only_stativs() {
        let mut human = HumanState::construct(seed());
        for (stativ, advanced) in [
            (ANIM_X_PANIKA_DREP_STATIV, 0x3f),
            (ANIM_X_PANIKA_NA4_STATIV, 0x42),
            (ANIM_X_PANIKA_LEH_STATIV, 0x45),
        ] {
            human.anim_id = stativ;
            human.next_anim_id = 0;
            human.apply_do_shock_up();
            assert_eq!(human.next_anim_id(), advanced);
            assert_eq!(
                human.person_anim_request(),
                Some(HumanPersonAnimRequest {
                    blend: 0.0,
                    stance: true,
                    play_once: false,
                })
            );
            human.take_person_anim_request();
        }
        // A non-stativ anim leaves the words and the handoff untouched.
        human.anim_id = ANIM_BREATH01A;
        human.next_anim_id = 0x42;
        human.apply_do_shock_up();
        assert_eq!(human.next_anim_id(), 0x42);
        assert_eq!(human.person_anim_request(), None);
        // Carried loads guard the whole body.
        human.anim_id = ANIM_X_PANIKA_DREP_STATIV;
        human.set_carrying_box(true);
        human.apply_do_shock_up();
        assert_eq!(human.next_anim_id(), 0x42);
        assert_eq!(human.person_anim_request(), None);
    }
    #[test]
    // GAME 0x587cf0 (RVA 0x187cf0) C_human::Do_ShockStumble (mafia-re 113b5b6
    // game/actors/C_human.cpp:8156): only the three panic runs advance by one
    // (verbatim anim_id + 1) with the PersonAnim handoff.
    fn shock_stumble_rva_187cf0_advances_only_panic_runs() {
        let mut human = HumanState::construct(seed());
        for (run, advanced) in [
            (ANIM_PANIKA_RUN01A, 0x47),
            (ANIM_PANIKA_RUN03A, 0x49),
            (ANIM_PANIKA_RUN02A, 0x4b),
        ] {
            human.anim_id = run;
            human.next_anim_id = 0;
            human.apply_do_shock_stumble();
            assert_eq!(human.next_anim_id(), advanced);
            assert_eq!(
                human.person_anim_request(),
                Some(HumanPersonAnimRequest {
                    blend: 0.0,
                    stance: true,
                    play_once: false,
                })
            );
            human.take_person_anim_request();
        }
        human.anim_id = ANIM_WALK1;
        human.next_anim_id = 0x42;
        human.apply_do_shock_stumble();
        assert_eq!(human.next_anim_id(), 0x42);
        assert_eq!(human.person_anim_request(), None);
        human.anim_id = ANIM_PANIKA_RUN01A;
        human.set_carrying_dead_body(true);
        human.apply_do_shock_stumble();
        assert_eq!(human.next_anim_id(), 0x42);
        assert_eq!(human.person_anim_request(), None);
    }
    #[test]
    // GAME 0x58b7e0 (RVA 0x18b7e0) C_human::Do_DeadBodyDrop (mafia-re 113b5b6
    // game/actors/C_human.cpp:9271): without a carried body this is a no-op;
    // otherwise anim_id clears, the shozeni anim selects and the
    // PersonAnim/SetWaitAnim handoff stages (the body release and the wait
    // timer stay with their owners).
    fn dead_body_drop_rva_18b7e0_guards_and_hands_off() {
        let mut human = HumanState::construct(seed());
        human.anim_id = 7;
        human.next_anim_id = 0x42;
        human.apply_do_dead_body_drop();
        assert_eq!(human.anim_id(), 7);
        assert_eq!(human.next_anim_id(), 0x42);
        assert_eq!(human.person_anim_request(), None);
        human.set_carrying_dead_body(true);
        human.apply_do_dead_body_drop();
        assert_eq!(human.anim_id(), 0);
        assert_eq!(human.next_anim_id(), ANIM_NOSENI_MRTVOLY_TOM_SHOZENI);
        assert_eq!(human.next_anim_id(), 0xa8);
        assert_eq!(
            human.person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            })
        );
        // The body release itself stays with the body owner: the latch is
        // not cleared by this slice.
        assert!(human.carrying_dead_body());
    }
}

#[cfg(test)]
mod human_state_flags_tests {
    use super::*;
    use crate::script_scheduler::ActorReferenceId;
    fn seed() -> HumanSeed {
        HumanSeed {
            allocator_tag: 0xd7,
            animation_machine: HumanAnimationMachineSeed {
                untouched_word: 0xa5a5_a5a5,
            },
            previous_animation_code: 0,
            requested_animation_code: 0,
            human_type_mask: 0,
            current_properties: HumanProperties::from_record([0; 64]),
            target_e: None,
            target_n: None,
            base_frame: None,
            auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
                untouched_word: 0xa5a5_a5a5,
                padding: [0xa5; 3],
                untouched_tail: [0xa5; 16],
            }),
        }
    }
    fn handoff() -> Option<HumanPersonAnimRequest> {
        Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        })
    }
    #[test]
    // GAME 0x47b810 (RVA 0x7b810) C_human::IsReady (mafia-re 113b5b6
    // game/actors/C_human.h:1147-1151): alive plus STAND/WALK/CAR without a
    // blocking animation; dead, other actions and blocking refuse.
    fn is_ready_rva_7b810_reads_alive_action_and_blocking() {
        let mut human = HumanState::construct(seed());
        assert!(!human.is_ready(false));
        human.set_alive(true);
        assert!(human.is_ready(false));
        assert!(!human.is_ready(true));
        human.action_state = HUMAN_ACTION_WALK;
        assert!(human.is_ready(false));
        human.action_state = HUMAN_ACTION_CAR;
        assert!(human.is_ready(false));
        human.action_state = HUMAN_ACTION_FALL;
        assert!(!human.is_ready(false));
        human.set_alive(false);
        assert!(!human.is_ready(false));
    }
    #[test]
    // GAME 0x57a630 (RVA 0x17a630) C_human::GetAnimIDForDeath (mafia-re
    // 113b5b6 game/actors/C_human.cpp:4723-4748): the crouch/head/range arms
    // with the caller draws added verbatim.
    fn death_anim_rva_17a630_selects_part_stance_and_range() {
        assert_eq!(
            HumanState::get_anim_id_for_death(HIT_PART_HEAD, false, true, 1, 0),
            0x89 + 2
        );
        assert_eq!(
            HumanState::get_anim_id_for_death(HIT_PART_HEAD, false, true, 0, 0),
            0x89
        );
        assert_eq!(
            HumanState::get_anim_id_for_death(HIT_PART_HEAD, false, false, 1, 0),
            0x8a + 1
        );
        assert_eq!(
            HumanState::get_anim_id_for_death(HIT_PART_HEAD, true, true, 1, 0),
            0x90 + 2
        );
        assert_eq!(
            HumanState::get_anim_id_for_death(HIT_PART_HEAD, true, false, 0, 0),
            0x91
        );
        assert_eq!(
            HumanState::get_anim_id_for_death(0, false, true, 1, 1),
            0x83 + 1
        );
        assert_eq!(
            HumanState::get_anim_id_for_death(0, true, false, 2, 0),
            0x8e + 2
        );
        assert_eq!(
            HumanState::get_anim_id_for_death(0, false, false, 0, 2),
            0x86 + 2
        );
    }
    #[test]
    // GAME 0x58e270 (RVA 0x18e270) C_human::Can_Hit_FilterHumanType (mafia-re
    // 113b5b6 game/actors/C_human.cpp:10083-10129): zero masks and
    // out-of-table bit numbers admit; the table cells refuse as evidenced;
    // the (1, 0) cell follows the caller anger verdict.
    fn hit_filter_rva_18e270_applies_table_and_gates() {
        assert!(HumanState::can_hit_filter_human_type(0, 5, false));
        assert!(HumanState::can_hit_filter_human_type(5, 0, false));
        assert!(HumanState::can_hit_filter_human_type(2, 1, true));
        assert!(!HumanState::can_hit_filter_human_type(2, 1, false));
        assert!(HumanState::can_hit_filter_human_type(4, 8, false));
        assert!(!HumanState::can_hit_filter_human_type(8, 8, false));
        assert!(!HumanState::can_hit_filter_human_type(8, 16, false));
        assert!(HumanState::can_hit_filter_human_type(16, 2, false));
        assert!(HumanState::can_hit_filter_human_type(0x800, 1, false));
        assert!(HumanState::can_hit_filter_human_type(1, 0x800, false));
    }
    #[test]
    // GAME 0x58b870 (RVA 0x18b870) C_human::ResetActions (mafia-re 113b5b6
    // game/actors/C_human.cpp:9282-9300): crouch/aim/held-shot latches drop
    // and the alive path re-arms the breath with the handoff; the dead path
    // leaves the anim words alone and a blocked headroom keeps the crouch.
    fn reset_actions_rva_18b870_drops_latches_and_rebreathes_alive() {
        let mut human = HumanState::construct(seed());
        human.set_alive(true);
        human.set_crouching(true);
        human.apply_do_aimed(true);
        human.set_fire_held(true);
        human.anim_id = 7;
        human.next_anim_id = 0x42;
        human.apply_reset_actions(true);
        assert!(!human.crouching());
        assert!(!human.aimed());
        assert!(!human.fire_held());
        assert_eq!(human.anim_id(), 0);
        assert_eq!(human.next_anim_id(), ANIM_BREATH01A);
        assert_eq!(human.person_anim_request(), handoff());
        let mut dead = HumanState::construct(seed());
        dead.anim_id = 7;
        dead.next_anim_id = 0x42;
        dead.apply_reset_actions(true);
        assert_eq!(dead.anim_id(), 7);
        assert_eq!(dead.next_anim_id(), 0x42);
        assert_eq!(dead.person_anim_request(), None);
        let mut low = HumanState::construct(seed());
        low.set_alive(true);
        low.set_crouching(true);
        low.apply_reset_actions(false);
        assert!(low.crouching());
    }
    #[test]
    // GAME 0x58a790 (RVA 0x18a790) C_human::Can_Aimed (mafia-re 113b5b6
    // game/actors/C_human.cpp:8911-8918): the probe verdict inverts.
    fn can_aimed_rva_18a790_inverts_wall_probe() {
        assert!(HumanState::can_aimed(false));
        assert!(!HumanState::can_aimed(true));
    }
    #[test]
    // Working-name seat default of C_human::Can_DropOutFromCar (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6328-6329; inlined, no RVA claimed):
    // a negative request resolves to the staged seat latch.
    fn can_drop_seat_default_working_name_resolves_negative() {
        assert_eq!(HumanState::can_drop_seat_default(-1, 2), 2);
        assert_eq!(HumanState::can_drop_seat_default(0, 2), 0);
        assert_eq!(HumanState::can_drop_seat_default(3, 2), 3);
    }
    #[test]
    // Working-name strength gate of C_human::Can_SpecialStroke (mafia-re
    // 113b5b6 game/actors/C_human.cpp:7199; inlined, no RVA claimed):
    // energy above ten times strength admits.
    fn special_stroke_strength_gate_working_name_scales_tenfold() {
        assert!(HumanState::special_stroke_strength_gate(2.0, 21.0));
        assert!(!HumanState::special_stroke_strength_gate(2.0, 20.0));
        assert!(!HumanState::special_stroke_strength_gate(0.0, 0.0));
    }
    #[test]
    // Working-name range gate of C_human::Can_SpecialStroke (mafia-re 113b5b6
    // game/actors/C_human.cpp:7203; inlined, no RVA claimed): squared
    // distance below one admits.
    fn special_stroke_in_range_working_name_bounds_one_metre() {
        assert!(HumanState::special_stroke_in_range(0.99));
        assert!(!HumanState::special_stroke_in_range(1.0));
        assert!(!HumanState::special_stroke_in_range(4.0));
    }
    #[test]
    // Working-name facing gates of C_human::Can_SpecialStroke (mafia-re
    // 113b5b6 game/actors/C_human.cpp:7203-7204; inlined, no RVA claimed):
    // ahead within 0.3 rad and turned away beyond 2.85 rad admits.
    fn special_stroke_angles_ok_working_name_checks_facing_pair() {
        assert!(HumanState::special_stroke_angles_ok(0.29, 2.86));
        assert!(!HumanState::special_stroke_angles_ok(0.3, 2.86));
        assert!(!HumanState::special_stroke_angles_ok(0.29, 2.85));
    }
    #[test]
    // Working-name seat-side sign of the drop/enter offsets (mafia-re 113b5b6
    // game/actors/C_human.cpp:6292-6293, :6336-6337, :6380-6381; inlined, no
    // RVA claimed): the flag side keeps the sign, otherwise it flips.
    fn drop_side_sign_working_name_mirrors_flag_side() {
        assert_eq!(HumanState::drop_side_sign(true), 1.0);
        assert_eq!(HumanState::drop_side_sign(false), -1.0);
    }
    #[test]
    // Working-name ground-height staging of the drop/enter probes (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6303-6307; inlined, no RVA claimed):
    // ground stages hit + 0.7, otherwise the position lifts by 1.0.
    fn drop_ground_adjust_working_name_lifts_or_settles() {
        assert_eq!(HumanState::drop_ground_adjust(true, 0.0, 10.0), 0.7);
        assert_eq!(HumanState::drop_ground_adjust(false, 0.0, 10.0), 11.0);
    }
    #[test]
    // Working-name line-check arm of C_human::Can_EnterToCar (mafia-re 113b5b6
    // game/actors/C_human.cpp:6410-6417; inlined, no RVA claimed): only a
    // requested check over a crossing car refuses.
    fn enter_test_line_blocks_working_name_gates_crossing() {
        assert!(HumanState::enter_test_line_blocks(true, true));
        assert!(!HumanState::enter_test_line_blocks(true, false));
        assert!(!HumanState::enter_test_line_blocks(false, true));
        assert!(!HumanState::enter_test_line_blocks(false, false));
    }
    #[test]
    // Working-name null-car guard of C_human::Can_DropOutFromCar_Free
    // (mafia-re 113b5b6 game/actors/C_human.cpp:6286-6287; inlined, no RVA
    // claimed): admission needs a staged car.
    fn can_drop_free_null_guard_working_name_needs_car() {
        assert!(HumanState::can_drop_free_null_guard(true));
        assert!(!HumanState::can_drop_free_null_guard(false));
    }
    #[test]
    // Working-name side offset of C_human::Can_DropOutFromCar_Free (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6291-6293; inlined 2.5 m vector, no RVA
    // claimed): the flag side keeps +2.5 on x, otherwise -2.5.
    fn drop_free_side_offset_working_name_scales_flag_side() {
        assert_eq!(HumanState::drop_free_side_offset(true), [2.5, 0.0, 0.0]);
        assert_eq!(HumanState::drop_free_side_offset(false), [-2.5, 0.0, 0.0]);
    }
    #[test]
    // Working-name side offset of C_human::Can_DropOutFromCar (mafia-re 113b5b6
    // game/actors/C_human.cpp:6336-6338; inlined 1.2 m vector, no RVA
    // claimed): the flag side keeps +1.2 on x, otherwise -1.2.
    fn drop_side_offset_working_name_scales_flag_side() {
        assert_eq!(HumanState::drop_side_offset(true), [1.2, 0.0, 0.0]);
        assert_eq!(HumanState::drop_side_offset(false), [-1.2, 0.0, 0.0]);
    }
    #[test]
    // Working-name side offset of C_human::Can_EnterToCar (mafia-re 113b5b6
    // game/actors/C_human.cpp:6380-6382; inlined 1.3 m vector, no RVA
    // claimed): the flag side keeps +1.3 on x, otherwise -1.3.
    fn enter_side_offset_working_name_scales_flag_side() {
        assert_eq!(HumanState::enter_side_offset(true), [1.3, 0.0, 0.0]);
        assert_eq!(HumanState::enter_side_offset(false), [-1.3, 0.0, 0.0]);
    }
    #[test]
    // Working-name GetSeatProperty gate shared by the drop/enter guards
    // (mafia-re 113b5b6 game/actors/C_human.cpp:6289, :6334, :6378; inlined,
    // no RVA claimed): admission needs a staged seat lookup hit.
    fn can_seat_property_admits_working_name_needs_lookup_hit() {
        assert!(HumanState::can_seat_property_admits(true));
        assert!(!HumanState::can_seat_property_admits(false));
    }
    #[test]
    // Working-name room-probe conjunction of the drop guards (mafia-re 113b5b6
    // game/actors/C_human.cpp:6308-6316, :6355-6363; two inlined TestSphereB
    // sweeps, no RVA claimed): both staged sweeps must miss.
    fn can_drop_room_clears_working_name_needs_both_misses() {
        assert!(HumanState::can_drop_room_clears(false, false));
        assert!(!HumanState::can_drop_room_clears(true, false));
        assert!(!HumanState::can_drop_room_clears(false, true));
        assert!(!HumanState::can_drop_room_clears(true, true));
    }
    #[test]
    // Working-name room-probe conjunction of C_human::Can_EnterToCar (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6400-6408; inlined TestLineH plus
    // TestSphereB, no RVA claimed): both staged probes must miss.
    fn enter_room_clears_working_name_needs_both_misses() {
        assert!(HumanState::enter_room_clears(false, false));
        assert!(!HumanState::enter_room_clears(true, false));
        assert!(!HumanState::enter_room_clears(false, true));
        assert!(!HumanState::enter_room_clears(true, true));
    }
    #[test]
    // Working-name test-line vector of C_human::Can_EnterToCar (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6412-6414; inlined arithmetic, no RVA
    // claimed): a metre above the frame world position minus the exit.
    fn enter_test_line_vector_working_name_lifts_frame_over_exit() {
        assert_eq!(
            HumanState::enter_test_line_vector([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]),
            [-3.0, -2.0, -3.0]
        );
        assert_eq!(
            HumanState::enter_test_line_vector([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            [0.0, 1.0, 0.0]
        );
    }
    #[test]
    // Working-name ground-probe legs shared by the drop/enter guards
    // (mafia-re 113b5b6 game/actors/C_human.cpp:6303, :6350, :6395; inlined
    // vectors, no RVA claimed): one metre up, two metres down.
    fn drop_line_probe_legs_working_name_stages_lift_and_fall() {
        assert_eq!(
            HumanState::drop_line_probe_legs(),
            ([0.0, 1.0, 0.0], [0.0, -2.0, 0.0])
        );
    }
    #[test]
    // Working-name sweep radius of the drop/enter room probes (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6308, :6355, :6404; inlined 0.3
    // literal, no RVA claimed).
    fn drop_sweep_radius_working_name_is_three_tenths() {
        assert_eq!(HumanState::drop_sweep_radius(), 0.3);
    }
    #[test]
    // Working-name exit-point shift of the drop/enter end probes (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6312, :6359, :6404; inlined addition,
    // no RVA claimed): component-wise sum of the adjusted position and the
    // side offset.
    fn drop_exit_point_working_name_adds_pos_and_off() {
        assert_eq!(
            HumanState::drop_exit_point([1.0, 2.0, 3.0], [0.5, -1.0, 2.0]),
            [1.5, 1.0, 5.0]
        );
        assert_eq!(
            HumanState::drop_exit_point([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            [0.0, 0.0, 0.0]
        );
    }
    #[test]
    // Working-name end-probe rise of the drop guards (mafia-re 113b5b6
    // game/actors/C_human.cpp:6312, :6359; inlined 0.3 vector, no RVA
    // claimed).
    fn drop_end_probe_up_working_name_rises_three_tenths() {
        assert_eq!(HumanState::drop_end_probe_up(), [0.0, 0.3, 0.0]);
    }
    #[test]
    // Working-name end-probe rise of C_human::Can_EnterToCar (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6404; inlined 0.5 vector, no RVA
    // claimed).
    fn enter_end_probe_up_working_name_rises_half() {
        assert_eq!(HumanState::enter_end_probe_up(), [0.0, 0.5, 0.0]);
    }
    #[test]
    // Working-name head-height staging of C_human::Can_Aimed (mafia-re
    // 113b5b6 game/actors/C_human.cpp:8914; inlined 1.5 lift, no RVA
    // claimed).
    fn can_aimed_probe_offset_working_name_lifts_head() {
        assert_eq!(HumanState::can_aimed_probe_offset(), [0.0, 1.5, 0.0]);
    }
    #[test]
    // Working-name exit-offset flattening of the drop/enter guards (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6296, :6341, :6386; inlined y clear,
    // no RVA claimed): the y lane is dropped, x/z pass through.
    fn drop_offset_flatten_y_working_name_zeroes_y_lane() {
        assert_eq!(
            HumanState::drop_offset_flatten_y([1.0, 2.0, 3.0]),
            [1.0, 0.0, 3.0]
        );
        assert_eq!(
            HumanState::drop_offset_flatten_y([-2.5, -0.5, 0.25]),
            [-2.5, 0.0, 0.25]
        );
    }
    #[test]
    // Working-name exclusion-list order of the drop/enter probes (mafia-re
    // 113b5b6 game/actors/C_human.cpp:6298-6300, :6343-6346, :6389-6392;
    // inlined list build, no RVA claimed): own collisions reversed, then
    // the car; empty own stages the Free car-only shape.
    fn drop_probe_owner_order_working_name_reverses_own_then_car() {
        let car = HumanDynCollId::from_raw(9);
        assert_eq!(HumanState::drop_probe_owner_order(&[], car), [car]);
        let own = [
            HumanDynCollId::from_raw(1),
            HumanDynCollId::from_raw(2),
            HumanDynCollId::from_raw(3),
        ];
        assert_eq!(
            HumanState::drop_probe_owner_order(&own, car),
            [
                HumanDynCollId::from_raw(3),
                HumanDynCollId::from_raw(2),
                HumanDynCollId::from_raw(1),
                car,
            ]
        );
    }
    #[test]
    // Working-name fire-latch staging (mafia-re 113b5b6
    // game/actors/C_human.h:739-741 0x1ed note_fire, :748-750 0x1fc
    // reloading, :751-753 0x1fd reload_forced, :754-757 0x1fe
    // loading_shells, :800-803 0x580 weapon_displaced, :905-908 0x581
    // reload_effects; inline words, no RVA claimed): all start clear and
    // round-trip through their setters.
    fn fire_latches_working_name_start_clear_and_round_trip() {
        let mut human = HumanState::construct(seed());
        assert!(!human.note_fire());
        assert!(!human.reloading());
        assert!(!human.reload_forced());
        assert!(!human.loading_shells());
        assert!(!human.weapon_displaced());
        assert!(!human.reload_effects());
        human.set_note_fire(true);
        human.set_reloading(true);
        human.set_reload_forced(true);
        human.set_loading_shells(true);
        human.set_weapon_displaced(true);
        human.set_reload_effects(true);
        assert!(human.note_fire());
        assert!(human.reloading());
        assert!(human.reload_forced());
        assert!(human.loading_shells());
        assert!(human.weapon_displaced());
        assert!(human.reload_effects());
        human.set_note_fire(false);
        human.set_reloading(false);
        human.set_reload_forced(false);
        human.set_loading_shells(false);
        human.set_weapon_displaced(false);
        human.set_reload_effects(false);
        assert!(!human.note_fire());
        assert!(!human.reloading());
        assert!(!human.reload_forced());
        assert!(!human.loading_shells());
        assert!(!human.weapon_displaced());
        assert!(!human.reload_effects());
    }
    #[test]
    // Working-name stance-latch staging (mafia-re 113b5b6
    // game/actors/C_human.h:784-786 0x22d sniper_mode, :787-790 0x22e
    // test_ground, :791-793 0x22f drowned, :773-775 0x224 backswing,
    // :777-779 0x228 strike_index, :801-803 0x238 tilt; inline words, no
    // RVA claimed): flags start clear, words at 0/0.0, and all round-trip.
    fn stance_latches_working_name_start_clear_and_round_trip() {
        let mut human = HumanState::construct(seed());
        assert!(!human.sniper_mode());
        assert!(!human.test_ground());
        assert!(!human.drowned());
        assert!(!human.backswing());
        assert_eq!(human.strike_index(), 0);
        assert_eq!(human.tilt(), 0.0);
        human.set_sniper_mode(true);
        human.set_test_ground(true);
        human.set_drowned(true);
        human.set_backswing(true);
        human.set_strike_index(2);
        human.set_tilt(-0.25);
        assert!(human.sniper_mode());
        assert!(human.test_ground());
        assert!(human.drowned());
        assert!(human.backswing());
        assert_eq!(human.strike_index(), 2);
        assert_eq!(human.tilt(), -0.25);
        human.set_sniper_mode(false);
        human.set_test_ground(false);
        human.set_drowned(false);
        human.set_backswing(false);
        human.set_strike_index(-1);
        human.set_tilt(0.5);
        assert!(!human.sniper_mode());
        assert!(!human.test_ground());
        assert!(!human.drowned());
        assert!(!human.backswing());
        assert_eq!(human.strike_index(), -1);
        assert_eq!(human.tilt(), 0.5);
    }
    #[test]
    // Working-name limiter/bonus staging (mafia-re 113b5b6
    // game/actors/C_human.h:1077-1078 0xa78 speed_limiter, :1080-1081 0xa79
    // score_bonus; inline words, no RVA claimed): both start clear and
    // round-trip through their setters.
    fn limiter_bonus_working_name_start_clear_and_round_trip() {
        let mut human = HumanState::construct(seed());
        assert!(!human.speed_limiter());
        assert!(!human.score_bonus());
        human.set_speed_limiter(true);
        human.set_score_bonus(true);
        assert!(human.speed_limiter());
        assert!(human.score_bonus());
        human.set_speed_limiter(false);
        human.set_score_bonus(false);
        assert!(!human.speed_limiter());
        assert!(!human.score_bonus());
    }
    #[test]
    // GAME 0x58cfb0 (RVA 0x18cfb0) C_human::IsThisCarStealing (mafia-re
    // 113b5b6 game/actors/C_human.cpp:9592-9610): only PLAYER/ENTITY
    // claimants holding the car in any latch count; NULL admits nothing.
    fn car_claim_rva_18cfb0_matches_player_entity_latches() {
        let car = ActorReferenceId::from_existing(11);
        let other = ActorReferenceId::from_existing(12);
        let holder = CarTheftClaimant {
            actor_type: ACTOR_PLAYER,
            stealing_car: Some(car),
            car: None,
            using_car: None,
        };
        let driver = CarTheftClaimant {
            actor_type: ACTOR_ENTITY,
            stealing_car: None,
            car: None,
            using_car: Some(car),
        };
        let traffic = CarTheftClaimant {
            actor_type: 4,
            stealing_car: None,
            car: Some(car),
            using_car: None,
        };
        let stranger = CarTheftClaimant {
            actor_type: ACTOR_PLAYER,
            stealing_car: Some(other),
            car: None,
            using_car: None,
        };
        assert!(!HumanState::car_has_human_claimant(None, &[holder]));
        assert!(HumanState::car_has_human_claimant(Some(car), &[holder]));
        assert!(HumanState::car_has_human_claimant(
            Some(car),
            &[traffic, stranger, driver]
        ));
        assert!(!HumanState::car_has_human_claimant(
            Some(car),
            &[traffic, stranger]
        ));
        assert!(!HumanState::car_has_human_claimant(Some(car), &[]));
    }
    #[test]
    // GAME 0x58aa60 (RVA 0x18aa60) C_human::Do_CornerFire (mafia-re 113b5b6
    // game/actors/C_human.cpp:8963-8993): rifles, fists, loads and standing
    // CORNER_2 refuse; the Thompson selects its own standing anims and the
    // admission latches aim with the handoff.
    fn corner_fire_rva_18aa60_selects_sides_and_thompson() {
        let mut human = HumanState::construct(seed());
        assert!(!human.apply_do_corner_fire(CornerView::Corner0));
        human.set_weapon_kind(1);
        assert!(human.apply_do_corner_fire(CornerView::Corner0));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_FIRE01_L);
        assert!(human.aimed());
        assert_eq!(human.person_anim_request(), handoff());
        human.set_right_hand_fire_anim(GUN_ANIM_THOMPSON);
        assert!(human.apply_do_corner_fire(CornerView::Corner0));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_SAP_STOJ_FIRE01_L);
        assert!(human.apply_do_corner_fire(CornerView::Corner1));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_SAP_STOJ_FIRE01_R);
        human.set_right_hand_fire_anim(0);
        assert!(human.apply_do_corner_fire(CornerView::Corner1));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_FIRE01_R);
        assert!(!human.apply_do_corner_fire(CornerView::Corner2));
        human.set_crouching(true);
        assert!(human.apply_do_corner_fire(CornerView::Corner2));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_DREP_FIRE01_T);
        human.set_weapon_kind(WEAPON_KIND_RIFLE);
        assert!(!human.apply_do_corner_fire(CornerView::Corner0));
        human.set_weapon_kind(1);
        human.set_carrying_box(true);
        assert!(!human.apply_do_corner_fire(CornerView::Corner0));
    }
    #[test]
    // GAME 0x58ab80 (RVA 0x18ab80) C_human::Do_CornerFireAimed (mafia-re
    // 113b5b6 game/actors/C_human.cpp:8995-9025): the FIRE02-side mirror of
    // Do_CornerFire with the direct PersonAnim handoff.
    fn corner_fire_aimed_rva_18ab80_selects_aimed_sides() {
        let mut human = HumanState::construct(seed());
        human.set_weapon_kind(1);
        assert!(human.apply_do_corner_fire_aimed(CornerView::Corner0));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_FIRE02_L);
        human.set_right_hand_fire_anim(GUN_ANIM_THOMPSON);
        assert!(human.apply_do_corner_fire_aimed(CornerView::Corner0));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_SAP_STOJ_FIRE02_L);
        human.set_right_hand_fire_anim(0);
        assert!(human.apply_do_corner_fire_aimed(CornerView::Corner1));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_FIRE02_R);
        assert!(!human.apply_do_corner_fire_aimed(CornerView::Corner2));
        human.set_crouching(true);
        assert!(human.apply_do_corner_fire_aimed(CornerView::Corner2));
        assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_DREP_FIRE02_T);
        assert!(human.aimed());
        assert_eq!(human.person_anim_request(), handoff());
        human.set_weapon_kind(WEAPON_KIND_FISTS);
        assert!(!human.apply_do_corner_fire_aimed(CornerView::Corner0));
    }
    #[test]
    // GAME 0x585f40 (RVA 0x185f40) C_human::GetBoundPoints2D (mafia-re
    // 113b5b6 game/actors/C_human.cpp:7630-7638): the four axis points 0.7 m
    // around the staged position.
    fn bound_points_rva_185f40_offsets_axes_by_seven_tenths() {
        let points = HumanState::bound_points_2d(1.0, 2.0);
        let want = [[1.7, 2.0], [0.3, 2.0], [1.0, 2.7], [1.0, 1.3]];
        for (got, want) in points.iter().flatten().zip(want.iter().flatten()) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
    }
    #[test]
    // GAME 0x584480 (RVA 0x184480) C_human::Do_Castrate (mafia-re 113b5b6
    // game/actors/C_human.cpp:7213-7234): missing/unready/cheated targets
    // refuse; admission selects both strike anims with handoffs and bills
    // strength * 10 energy to the target.
    fn castrate_rva_184480_bills_strike_energy() {
        let mut striker = HumanState::construct(seed());
        assert!(!striker.apply_do_castrate(None, true, false));
        let mut target = HumanState::construct(seed());
        assert!(!striker.apply_do_castrate(Some(&mut target), false, false));
        assert!(!striker.apply_do_castrate(Some(&mut target), true, true));
        striker
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_STRENGTH, 2.0f32.to_bits());
        target
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 100.0f32.to_bits());
        assert!(striker.apply_do_castrate(Some(&mut target), true, false));
        assert_eq!(striker.next_anim_id(), ANIM_BOJ_BOX_ROZKROK);
        assert_eq!(striker.person_anim_request(), handoff());
        assert_eq!(target.next_anim_id(), ANIM_BOJ_ZASAH_ROZKROK_SM);
        assert_eq!(target.person_anim_request(), handoff());
        assert_eq!(
            target
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY),
            80.0
        );
    }
    #[test]
    // GAME 0x584550 (RVA 0x184550) C_human::Do_HardHead (mafia-re 113b5b6
    // game/actors/C_human.cpp:7236-7257): the headbutt mirror of Do_Castrate.
    fn hard_head_rva_184550_bills_strike_energy() {
        let mut striker = HumanState::construct(seed());
        let mut target = HumanState::construct(seed());
        assert!(!striker.apply_do_castrate(None, true, false));
        assert!(!striker.apply_do_hard_head(Some(&mut target), false, false));
        assert!(!striker.apply_do_hard_head(Some(&mut target), true, true));
        striker
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_STRENGTH, 1.5f32.to_bits());
        target
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 50.0f32.to_bits());
        assert!(striker.apply_do_hard_head(Some(&mut target), true, false));
        assert_eq!(striker.next_anim_id(), ANIM_BOJ_BOX_HLAVICKA);
        assert_eq!(target.next_anim_id(), ANIM_BOJ_ZASAH_HLAVICKA);
        assert_eq!(striker.person_anim_request(), handoff());
        assert_eq!(target.person_anim_request(), handoff());
        assert_eq!(
            target
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY),
            35.0
        );
    }
    #[test]
    // GAME 0x587bc0 (RVA 0x187bc0) C_human::Do_ShockStart (mafia-re 113b5b6
    // game/actors/C_human.cpp:8107-8118): loads guard, the variant clamps to
    // 0..3, and the draw picks the startle id with the handoff.
    fn shock_start_rva_187bc0_clamps_variant_and_picks_draw() {
        let mut human = HumanState::construct(seed());
        human.next_anim_id = 0x42;
        human.set_carrying_box(true);
        human.apply_do_shock_start(2, 1);
        assert_eq!(human.next_anim_id(), 0x42);
        assert_eq!(human.person_anim_request(), None);
        human.set_carrying_box(false);
        human.apply_do_shock_start(-5, 1);
        assert_eq!(human.next_anim_id(), ANIM_PANIKA_LEKNUTI01L);
        assert_eq!(human.person_anim_request(), handoff());
        human.apply_do_shock_start(99, 0);
        assert_eq!(human.next_anim_id(), ANIM_PANIKA_LEKNUTI02L + 3);
        human.apply_do_shock_start(2, 7);
        assert_eq!(human.next_anim_id(), ANIM_PANIKA_LEKNUTI01L + 2);
    }
    #[test]
    // GAME 0x575fc0 (RVA 0x175fc0) C_human::ActivateColls (mafia-re 113b5b6
    // game/actors/C_human.cpp:3635): seated returns None with no latch
    // write; otherwise the latch sets and the mode arms select the insert
    // mask over the staged flag words (unknown modes insert nothing).
    fn activate_colls_rva_175fc0_gates_car_and_selects_by_mode() {
        let mut human = HumanState::construct(seed());
        human.set_alive(true);
        assert_eq!(
            human.apply_activate_colls(true, HUMAN_COLLS_ALL, &[DYNCOLLF_LOWER]),
            None
        );
        assert!(!human.colls_active());
        let flags = [DYNCOLLF_UPPER, DYNCOLLF_LOWER, 0];
        assert_eq!(
            human.apply_activate_colls(false, HUMAN_COLLS_ALL, &flags),
            Some(vec![true, true, true])
        );
        assert!(human.colls_active());
        assert_eq!(
            human.apply_activate_colls(false, HUMAN_COLLS_UPPER, &flags),
            Some(vec![true, false, false])
        );
        assert_eq!(
            human.apply_activate_colls(false, HUMAN_COLLS_LOWER, &flags),
            Some(vec![false, true, false])
        );
        assert_eq!(
            human.apply_activate_colls(false, 99, &flags),
            Some(vec![false, false, false])
        );
        human.set_alive(false);
        assert_eq!(
            human.apply_activate_colls(false, HUMAN_COLLS_ALL, &flags),
            Some(vec![true, false, false])
        );
        assert_eq!(
            human.apply_activate_colls(false, HUMAN_COLLS_UPPER, &flags),
            Some(vec![false, false, false])
        );
    }
    #[test]
    // GAME 0x575f60 (RVA 0x175f60) C_human::DeactivateColls (mafia-re 113b5b6
    // game/actors/C_human.cpp:3619): the latch clears and every staged flag
    // word selects erasure except an upper-flagged one while kept.
    fn deactivate_colls_rva_175f60_clears_latch_and_selects_erase() {
        let mut human = HumanState::construct(seed());
        let flags = [DYNCOLLF_UPPER, DYNCOLLF_LOWER];
        assert_eq!(
            human.apply_activate_colls(false, HUMAN_COLLS_ALL, &flags),
            Some(vec![true, false])
        );
        assert!(human.colls_active());
        assert_eq!(
            human.apply_deactivate_colls(false, &flags),
            vec![true, true]
        );
        assert!(!human.colls_active());
        assert_eq!(
            human.apply_deactivate_colls(true, &flags),
            vec![false, true]
        );
    }
    #[test]
    // GAME 0x587c20 (RVA 0x187c20) C_human::Do_ShockDown (mafia-re 113b5b6
    // game/actors/C_human.cpp:8121): carrying refuses; otherwise the variant
    // clamps to 0..2 and the two panic-down steps plus the end fill with the
    // STEPS action and a zeroed step index.
    fn shock_down_rva_187c20_clamps_variant_and_fills_steps() {
        let mut human = HumanState::construct(seed());
        human.set_carrying_box(true);
        human.apply_do_shock_down(1);
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        human.set_carrying_box(false);
        human.apply_do_shock_down(-5);
        assert_eq!(human.action_state(), HUMAN_ACTION_STEPS);
        assert_eq!(human.anim_step(), 0);
        assert_eq!(human.anim_steps()[0].anim_id, ANIM_X_PANIKA_DREP_DOLU);
        assert_eq!(human.anim_steps()[0].step_type, HUMAN_STEP_ANIM);
        assert!(!human.anim_steps()[0].stance);
        assert_eq!(human.anim_steps()[1].anim_id, ANIM_X_PANIKA_DREP_STATIV);
        assert_eq!(human.anim_steps()[1].step_type, HUMAN_STEP_ANIM);
        assert_eq!(human.anim_steps()[2].step_type, HUMAN_STEP_END);
        human.apply_do_shock_down(99);
        assert_eq!(
            human.anim_steps()[0].anim_id,
            2 * 3 + ANIM_X_PANIKA_DREP_DOLU
        );
        assert_eq!(
            human.anim_steps()[1].anim_id,
            2 * 3 + ANIM_X_PANIKA_DREP_STATIV
        );
    }
    #[test]
    // GAME 0x573ce0 (RVA 0x173ce0) C_human::ChangeDeadAnim (mafia-re 113b5b6
    // game/actors/C_human.cpp:2688): the carrier's masked next id selects
    // the dead's animation file plus the simple/unknown pair; set bits
    // above the mask select the same rows.
    fn dead_body_anim_rva_173ce0_maps_carrier_anim_to_dead_anim() {
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_WALK1),
            ("NoseniMrtvolyMrtWalk.I3D", false, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_WALKL1),
            ("NoseniMrtvolyMrtWalk.I3D", false, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_BACKR1),
            ("NoseniMrtvolyMrtBack.I3D", false, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_LEFT1),
            ("NoseniMrtvolyMrtLeft.I3D", false, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_RIGHT1),
            ("NoseniMrtvolyMrtRight.I3D", false, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_STRAFL1),
            ("NoseniMrtvolyMrtStrafL.I3D", false, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_STRAFR1),
            ("NoseniMrtvolyMrtStrafR.I3D", false, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_NOSENI_MRTVOLY_TOM_NAHOZENI),
            ("NoseniMrtvolyMrtNahozeni.I3D", true, true)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(ANIM_NOSENI_MRTVOLY_TOM_SHOZENI),
            ("NoseniMrtvolyMrtShozeni.I3D", true, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(0x42),
            ("NoseniMrtvolyMrtStat.I3D", false, false)
        );
        assert_eq!(
            HumanState::dead_body_anim_for_carrier(0x800 | ANIM_BACK1),
            ("NoseniMrtvolyMrtBack.I3D", false, false)
        );
    }
    #[test]
    // GAME 0x58df60 (RVA 0x18df60) C_human::ResetWeaponEffects (mafia-re
    // 113b5b6 game/actors/C_human.cpp:9998): the ready table selects and
    // the step and its time clear.
    fn reset_weapon_effects_rva_18df60_selects_ready_and_clears_words() {
        let mut human = HumanState::construct(seed());
        human.fire_step = 7;
        human.fire_time = 9;
        human.apply_reset_weapon_effects();
        assert_eq!(human.fire_action(), FireActionTable::Ready);
        assert_eq!(human.fire_step(), 0);
        assert_eq!(human.fire_time(), 0);
    }
    #[test]
    // GAME 0x584010 (RVA 0x184010) C_human::Can_SpecialStroke (mafia-re
    // 113b5b6 game/actors/C_human.cpp:7190): the tail-first scan admits a
    // close turned-away ready stranger of sufficient energy and refuses
    // wrong kinds, idle states, crouch, unreadiness, weak energy, distance
    // and facing misses.
    fn special_stroke_rva_184010_scans_tail_first_with_gates() {
        let mut searcher = HumanState::construct(seed());
        searcher.set_dir([0.0, 0.0, 1.0]);
        searcher
            .properties
            .set_component_bits(HUMAN_PROPERTY_STRENGTH, 1.0f32.to_bits());
        let candidate = SpecialStrokeCandidate {
            actor_type: ACTOR_ENTITY,
            active_state: true,
            crouching: false,
            alive: true,
            action_state: HUMAN_ACTION_STAND,
            anim_blocking: false,
            energy: 50.0,
            position: [0.0, 0.0, 0.5],
            facing: [0.0, 0.0, -1.0],
        };
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[candidate]),
            Some(0)
        );
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[candidate, candidate]),
            Some(1)
        );
        let mut bad = candidate;
        bad.actor_type = 7;
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
            None
        );
        bad = candidate;
        bad.active_state = false;
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
            None
        );
        bad = candidate;
        bad.crouching = true;
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
            None
        );
        bad = candidate;
        bad.action_state = HUMAN_ACTION_JUMP;
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
            None
        );
        bad = candidate;
        bad.anim_blocking = true;
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
            None
        );
        bad = candidate;
        bad.energy = 5.0;
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
            None
        );
        bad = candidate;
        bad.position = [0.0, 0.0, 2.0];
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
            None
        );
        bad = candidate;
        bad.facing = [0.0, 0.0, 1.0];
        assert_eq!(
            searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
            None
        );
    }
    #[test]
    // GAME 0x58b470 (RVA 0x18b470) C_human::NewScream (mafia-re 113b5b6
    // game/actors/C_human.cpp:9208): the gate admits and stores the
    // candidate priority; shut-up, voiceless, area, table, talk-over,
    // over-500 and soundless misses refuse without touching the word.
    fn scream_gate_rva_18b470_gates_and_stores_priority() {
        let mut human = HumanState::construct(seed());
        assert!(human.apply_new_scream_gate(true, 1, 1, 2, 7, false, 100, true));
        assert_eq!(human.voice_priority(), 100);
        assert!(!human.apply_new_scream_gate(true, 1, 1, 3, 7, true, 50, true));
        assert!(!human.apply_new_scream_gate(true, 1, 1, 3, 7, true, 100, true));
        human.voice_priority = 600;
        assert!(!human.apply_new_scream_gate(true, 1, 1, 3, 7, false, 100, true));
        human.voice_priority = -1;
        assert!(!human.apply_new_scream_gate(true, 1, 1, 1, 7, false, 100, true));
        assert!(!human.apply_new_scream_gate(true, 1, 1, 9, 7, false, 100, true));
        assert!(!human.apply_new_scream_gate(true, 1, 1, 2, 7, false, 100, false));
        assert!(!human.apply_new_scream_gate(true, 0, 1, 2, 7, false, 100, true));
        assert!(!human.apply_new_scream_gate(false, 1, 1, 2, 7, false, 100, true));
        human.set_shut_up(true);
        assert!(!human.apply_new_scream_gate(true, 1, 1, 2, 7, false, 100, true));
        assert_eq!(human.voice_priority(), -1);
    }
    #[test]
    // GAME 0x578e20 (RVA 0x178e20) C_human::SetCutsceneLink (mafia-re 113b5b6
    // game/actors/C_human.cpp:4539): unrecorded stages nothing; recorded
    // allocates once, then marks new with the kind, placement and name,
    // truncating overlong names to the link word.
    fn cutscene_link_rva_178e20_gates_recorded_and_fills_link() {
        let mut human = HumanState::construct(seed());
        human.apply_set_cutscene_link(3, Some("Tommy"), [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(human.cutscene_link(), None);
        human.set_cutscene_recorded(true);
        human.apply_set_cutscene_link(3, Some("Tommy"), [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]);
        let link = human.cutscene_link().expect("link staged while recorded");
        assert!(link.is_new);
        assert_eq!(link.kind, 3);
        assert_eq!(link.pos, [1.0, 2.0, 3.0]);
        assert_eq!(link.rot, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(&link.name[..6], b"Tommy\0");
        human.apply_set_cutscene_link(4, None, [0.0; 3], [0.0; 4]);
        let link = human.cutscene_link().expect("link allocation reused");
        assert_eq!(link.kind, 4);
        assert_eq!(link.name, [0u8; CUTSCENE_LINK_NAME_LEN]);
        let long = "x".repeat(100);
        human.apply_set_cutscene_link(1, Some(long.as_str()), [0.0; 3], [0.0; 4]);
        let link = human.cutscene_link().expect("link allocation reused");
        assert_eq!(link.name[CUTSCENE_LINK_NAME_LEN - 1], 0);
        assert_eq!(link.name[0], b'x');
    }
    #[test]
    // GAME 0x51af20 (RVA 0x11af20) C_human::GetActorSpeed (mafia-re 113b5b6
    // game/actors/C_human.h:678, inline): the staged walk velocity
    // publishes into the caller's speed word.
    fn actor_speed_rva_11af20_publishes_velocity() {
        let mut human = HumanState::construct(seed());
        human.velocity = [1.0, 2.0, 3.0];
        let mut speed = [9.0; 3];
        human.actor_speed_into(&mut speed);
        assert_eq!(speed, [1.0, 2.0, 3.0]);
    }
    #[test]
    // GAME 0x57a5f0 (RVA 0x17a5f0) C_human::PoseValidate (mafia-re 113b5b6
    // game/actors/C_human.cpp:4714): explicit unsupported stub, frame-only
    // body; invoking it touches no staged words.
    fn pose_validate_rva_17a5f0_stub_runs_without_state() {
        HumanState::pose_validate_unsupported(true);
        HumanState::pose_validate_unsupported(false);
    }
    type SphereProbeArgs = ([f32; 3], [f32; 3], f32, u32, u32);

    #[derive(Default)]
    struct MockCollisionProbe {
        line_v_hit: Option<CollisionLineHit>,
        line_h_hit: Option<CollisionLineHit>,
        sphere_hits: Vec<bool>,
        sphere_calls: usize,
        recorded_owners: Vec<Vec<HumanDynCollId>>,
        cleared_owners: usize,
        line_v_calls: Vec<([f32; 3], [f32; 3], u32, u32)>,
        line_h_calls: Vec<([f32; 3], [f32; 3], u32, u32)>,
        sphere_args: Vec<SphereProbeArgs>,
    }
    impl HumanCollisionProbe for MockCollisionProbe {
        fn test_line_v(
            &mut self,
            from: [f32; 3],
            dir: [f32; 3],
            dyn_flags: u32,
            flags2: u32,
        ) -> Option<CollisionLineHit> {
            self.line_v_calls.push((from, dir, dyn_flags, flags2));
            self.line_v_hit
        }
        fn test_line_h(
            &mut self,
            from: [f32; 3],
            dir: [f32; 3],
            dyn_flags: u32,
            flags2: u32,
        ) -> Option<CollisionLineHit> {
            self.line_h_calls.push((from, dir, dyn_flags, flags2));
            self.line_h_hit
        }
        fn test_sphere_b(
            &mut self,
            from: [f32; 3],
            dir: [f32; 3],
            radius: f32,
            dyn_flags: u32,
            flags2: u32,
        ) -> bool {
            self.sphere_args
                .push((from, dir, radius, dyn_flags, flags2));
            let idx = self.sphere_calls;
            self.sphere_calls += 1;
            self.sphere_hits.get(idx).copied().unwrap_or(false)
        }
        fn set_next_coll_owners(&mut self, owners: &[HumanDynCollId]) {
            self.recorded_owners.push(owners.to_vec());
        }
        fn clear_next_coll_owner(&mut self) {
            self.cleared_owners += 1;
        }
    }

    #[test]
    // GAME 0x5802f0 (RVA 0x1802f0) C_human::Can_DropOutFromCar_Free
    fn drop_out_free_rva_1802f0_probes_ground_and_spheres_and_clears_owners() {
        let mut human = HumanState::construct(seed());
        let mut coll = MockCollisionProbe::default();
        assert!(!human.can_drop_out_from_car_free(None, &mut coll));

        let invalid = CarDropOutFreeContext {
            seat_valid: false,
            seat_right: true,
            car_matrix: mat4_identity(),
            car_dyn_coll: HumanDynCollId(99),
            seat_local_pos: [0.5, 0.2, 0.0],
        };
        assert!(!human.can_drop_out_from_car_free(Some(&invalid), &mut coll));

        let ctx = CarDropOutFreeContext {
            seat_valid: true,
            seat_right: false,
            car_matrix: mat4_identity(),
            car_dyn_coll: HumanDynCollId(42),
            seat_local_pos: [-0.5, 0.5, 1.0],
        };
        coll.line_v_hit = Some(CollisionLineHit {
            pos: [-3.0, 0.2, 1.0],
            normal: [0.0, 1.0, 0.0],
            material: 0,
        });
        assert!(human.can_drop_out_from_car_free(Some(&ctx), &mut coll));
        assert_eq!(coll.recorded_owners, vec![vec![HumanDynCollId(42)]]);
        assert_eq!(coll.cleared_owners, 1);
        assert_eq!(coll.sphere_args.len(), 2);
        // First sphere starts at seat pos with y = hit.y + 0.7 = 0.9, swept by off = [-2.5, 0, 0]
        assert!((coll.sphere_args[0].0[1] - 0.9).abs() < 1e-5);
        assert_eq!(coll.sphere_args[0].1, [-2.5, 0.0, 0.0]);
        assert_eq!(coll.sphere_args[0].2, 0.3);
        assert_eq!(coll.sphere_args[0].3, DYNCOLLF_HUMAN | DYNCOLLF_UPPER);

        // Blocked on first sphere still clears collision owners
        let mut blocked = MockCollisionProbe {
            sphere_hits: vec![true],
            ..Default::default()
        };
        assert!(!human.can_drop_out_from_car_free(Some(&ctx), &mut blocked));
        assert_eq!(blocked.cleared_owners, 1);
        assert_eq!(blocked.sphere_args.len(), 1);
        // Missed ground probe falls back to pos.y + 1.0 = 1.5
        assert!((blocked.sphere_args[0].0[1] - 1.5).abs() < 1e-5);

        // Blocked on second sphere
        let mut blocked2 = MockCollisionProbe {
            sphere_hits: vec![false, true],
            ..Default::default()
        };
        assert!(!human.can_drop_out_from_car_free(Some(&ctx), &mut blocked2));
        assert_eq!(blocked2.cleared_owners, 1);
        assert_eq!(blocked2.sphere_args.len(), 2);
    }
    #[test]
    // GAME 0x5805c0 (RVA 0x1805c0) C_human::Can_DropOutFromCar
    fn drop_out_rva_1805c0_defaults_seat_and_excludes_human_and_car_colls() {
        let mut human = HumanState::construct(seed());
        let seats = [Some(false), Some(true)];
        let human_colls = [HumanDynCollId(10), HumanDynCollId(11)];
        let ctx = CarDropOutContext {
            seat_right_for_seat: &seats,
            frame_matrix: mat4_identity(),
            frame_world_pos: [2.0, 1.0, 3.0],
            human_colls: &human_colls,
            car_dyn_coll: HumanDynCollId(77),
        };
        let mut coll = MockCollisionProbe::default();
        // Not in a car -> false
        assert!(!human.can_drop_out_from_car(-1, &ctx, &mut coll));

        human.car = Some(ActorReferenceId::from_existing(5));
        human.seat = 1;
        assert!(human.can_drop_out_from_car(-1, &ctx, &mut coll));
        // Human colls pushed in reverse order followed by car coll
        assert_eq!(
            coll.recorded_owners,
            vec![vec![
                HumanDynCollId(11),
                HumanDynCollId(10),
                HumanDynCollId(77)
            ]]
        );
        assert_eq!(coll.cleared_owners, 1);
        assert_eq!(coll.sphere_args[0].1, [1.2, 0.0, 0.0]);

        // Explicit seat override to seat 0 (left side -> -1.2)
        let mut coll_left = MockCollisionProbe {
            sphere_hits: vec![false, true],
            ..Default::default()
        };
        assert!(!human.can_drop_out_from_car(0, &ctx, &mut coll_left));
        assert_eq!(coll_left.sphere_args[0].1, [-1.2, 0.0, 0.0]);
        assert_eq!(coll_left.cleared_owners, 1);

        // Out of range seat -> false
        assert!(!human.can_drop_out_from_car(5, &ctx, &mut coll_left));
    }
    fn test_sound_key(id: u32) -> SoundKey {
        SoundKey::for_test(FrameKey(id), FrameReferenceId::from_existing(id))
    }

    #[test]
    // GAME 0x5706a0 (RVA 0x1706a0) C_human::SoundsChange
    fn sounds_change_rva_1706a0_turns_off_all_present_sounds_and_player_horn() {
        struct SoundRec(Vec<(SoundKey, bool, bool)>);
        impl HumanSoundControlBackend for SoundRec {
            fn set_sound_on(&mut self, key: SoundKey, on: bool, immediately: bool) {
                self.0.push((key, on, immediately));
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.step_sound = Some(test_sound_key(1));
        human.runtime.weapon_sound = Some(test_sound_key(2));
        human.runtime.reload_sound = None;
        human.runtime.pump_sound = Some(test_sound_key(4));
        human.runtime.voice = Some(test_sound_key(5));

        let mut rec = SoundRec(Vec::new());
        assert_eq!(
            human.apply_sounds_change(0, false, Some(test_sound_key(9)), &mut rec),
            4
        );
        assert_eq!(
            rec.0,
            vec![
                (test_sound_key(1), false, true),
                (test_sound_key(2), false, true),
                (test_sound_key(4), false, true),
                (test_sound_key(5), false, true),
            ]
        );

        let mut rec_player = SoundRec(Vec::new());
        assert_eq!(
            human.apply_sounds_change(1, true, Some(test_sound_key(9)), &mut rec_player),
            5
        );
        assert_eq!(rec_player.0.last(), Some(&(test_sound_key(9), false, true)));
    }
    #[test]
    // GAME 0x5877a0 (RVA 0x1877a0) C_human::InitFFEffects & 0x587880 DoneFFEffects
    fn init_and_done_ff_effects_rva_1877a0_187880_configure_and_delete_four_effects() {
        #[derive(Default)]
        struct FfRec {
            next: i32,
            created: Vec<(u32, f32, u32, f32, u16, bool)>,
            constants: Vec<(i32, f32)>,
            periodics: Vec<(i32, f32, f32, u32, u32)>,
            ramps: Vec<(i32, f32, f32)>,
            deleted: Vec<i32>,
        }
        impl HumanForceFeedbackBackend for FfRec {
            fn create_effect(
                &mut self,
                effect_type: u32,
                direction: f32,
                duration: u32,
                gain: f32,
                priority: u16,
                human: bool,
            ) -> i32 {
                self.next += 1;
                self.created
                    .push((effect_type, direction, duration, gain, priority, human));
                self.next
            }
            fn set_constant_force(&mut self, handle: i32, magnitude: f32) {
                self.constants.push((handle, magnitude));
            }
            fn set_periodic_force(
                &mut self,
                handle: i32,
                magnitude: f32,
                offset: f32,
                phase: u32,
                period: u32,
            ) {
                self.periodics
                    .push((handle, magnitude, offset, phase, period));
            }
            fn set_ramp_force(&mut self, handle: i32, start: f32, end: f32) {
                self.ramps.push((handle, start, end));
            }
            fn delete_effect(&mut self, handle: i32) {
                self.deleted.push(handle);
            }
        }
        let mut ff = FfRec::default();
        let handles = HumanState::init_ff_effects(&mut ff);
        assert_eq!(
            handles,
            HumanForceFeedbackHandles {
                shot: 1,
                jump: 2,
                hit: 3,
                fall: 4,
            }
        );
        assert_eq!(ff.created.len(), 4);
        assert_eq!(
            ff.created[0],
            (FF_CONSTANT_FORCE, 0.0, 120_000, 1.0, 30, true)
        );
        assert_eq!(ff.created[1].0, FF_SINE);
        assert_eq!(ff.created[1].2, 500_000);
        assert_eq!(
            ff.created[2],
            (FF_CONSTANT_FORCE, 0.0, 200_000, 1.0, 50, true)
        );
        assert_eq!(ff.created[3], (FF_RAMP_FORCE, 0.0, 400_000, 1.0, 40, true));
        assert_eq!(ff.constants, vec![(1, 1.0), (3, 1.0)]);
        assert_eq!(ff.periodics, vec![(2, 1.0, 0.0, 0, 500_000)]);
        assert_eq!(ff.ramps, vec![(4, 1.0, -1.0)]);

        HumanState::done_ff_effects(handles, &mut ff);
        assert_eq!(ff.deleted, vec![1, 2, 3, 4]);
    }
    #[test]
    // GAME 0x578ee0 (RVA 0x178ee0) C_human::PoseInterpolate
    fn pose_interpolate_rva_178ee0_eases_towards_target_and_detaches_when_dead_settled() {
        struct PoseRec {
            rots: [Option<[f32; 4]>; 3],
            set_dirs: Vec<(usize, [f32; 3], f32)>,
            detached: Vec<String>,
        }
        impl HumanPoseInterpolateBackend for PoseRec {
            fn pose_rot1(&self, slot: usize) -> Option<[f32; 4]> {
                self.rots[slot]
            }
            fn set_pose_dir(&mut self, slot: usize, dir: [f32; 3], roll: f32) {
                self.set_dirs.push((slot, dir, roll));
            }
            fn detach_pose(&mut self, bone_name: &str) {
                self.detached.push(bone_name.to_string());
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.poses = [Some(PoseId(1)), Some(PoseId(2)), Some(PoseId(3))];
        human.runtime.pose_back1_dir = [1.0, 0.0, 0.0];
        human.runtime.pose_back2_dir = [0.0, 0.0, 1.0];
        human.runtime.pose_neck_dir = [0.0, 0.0, 1.0];
        human.runtime.dead = true;

        // Identity quat has z-dir = [0, 0, 1]; angle to [1, 0, 0] is PI/2 (> max for 100ms)
        let mut rec = PoseRec {
            rots: [
                Some([1.0, 0.0, 0.0, 0.0]),
                Some([1.0, 0.0, 0.0, 0.0]),
                Some([1.0, 0.0, 0.0, 0.0]),
            ],
            set_dirs: Vec::new(),
            detached: Vec::new(),
        };
        human.pose_interpolate(100, &mut rec);
        assert!(human.runtime.pose_moving);
        assert!(rec.detached.is_empty());
        assert_eq!(rec.set_dirs.len(), 3);
        assert!(rec.set_dirs[0].1[0] > 0.0 && rec.set_dirs[0].1[2] > 0.0);

        // Large step (1000ms -> PI rad) snaps all poses and detaches dead human's poses
        rec.set_dirs.clear();
        human.pose_interpolate(1000, &mut rec);
        assert!(!human.runtime.pose_moving);
        assert_eq!(rec.set_dirs[0].1, [1.0, 0.0, 0.0]);
        assert_eq!(rec.detached, vec!["back1", "back2", "neck"]);
    }
    #[test]
    // GAME 0x570570 (RVA 0x170570) C_human::Death
    fn death_rva_170570_clears_motion_unlocks_cars_and_latches_dead() {
        #[derive(Default)]
        struct DeathMock {
            is_player: bool,
            shadow_del: usize,
            deact_keep_upper: Vec<bool>,
            ext_blends: Vec<f32>,
            police_del: usize,
            cam_modes: Vec<(i32, bool)>,
            lightness_del: usize,
            unlocked_cars: Vec<ActorReferenceId>,
            unlocked_vehicles: Vec<ActorReferenceId>,
        }
        impl HumanDeathBackend for DeathMock {
            fn del_human_shadow(&mut self) {
                self.shadow_del += 1;
            }
            fn deactivate_colls(&mut self, keep_upper: bool) {
                self.deact_keep_upper.push(keep_upper);
            }
            fn del_extended_anim(&mut self, blend: f32) {
                self.ext_blends.push(blend);
            }
            fn shvestky_del_person(&mut self) {
                self.police_del += 1;
            }
            fn is_player(&self) -> bool {
                self.is_player
            }
            fn camera_set_mode(&mut self, mode: i32, immediate: bool) {
                self.cam_modes.push((mode, immediate));
            }
            fn lightness_del(&mut self) {
                self.lightness_del += 1;
            }
            fn unlock_car(&mut self, car: ActorReferenceId) {
                self.unlocked_cars.push(car);
            }
            fn unlock_vehicle(&mut self, car: ActorReferenceId) {
                self.unlocked_vehicles.push(car);
            }
        }
        let mut human = HumanState::construct(seed());
        human.velocity = [1.0, 2.0, 3.0];
        human.runtime.last_velocity = [4.0, 5.0, 6.0];
        human.runtime.velocity_ramp = 0.8;
        human.base_frame = Some(FrameReferenceId::from_existing(9));
        human.runtime.locked_car = Some(ActorReferenceId::from_existing(11));
        human.runtime.locked_vehicle = Some(ActorReferenceId::from_existing(12));
        let mut mock = DeathMock {
            is_player: true,
            ..Default::default()
        };
        human.death(&mut mock);
        assert_eq!(human.velocity, [0.0; 3]);
        assert_eq!(human.runtime.last_velocity, [0.0; 3]);
        assert_eq!(human.runtime.velocity_ramp, 0.0);
        assert!(human.runtime.dead);
        assert!(!human.colls_active);
        assert!(human.runtime.locked_car.is_none());
        assert!(human.runtime.locked_vehicle.is_none());
        assert_eq!(mock.shadow_del, 1);
        assert_eq!(mock.deact_keep_upper, vec![true]);
        assert_eq!(mock.ext_blends, vec![4.0]);
        assert_eq!(mock.police_del, 1);
        assert_eq!(mock.cam_modes, vec![(CAMERA_DEATH, true)]);
        assert_eq!(mock.lightness_del, 1);
        assert_eq!(
            mock.unlocked_cars,
            vec![ActorReferenceId::from_existing(11)]
        );
        assert_eq!(
            mock.unlocked_vehicles,
            vec![ActorReferenceId::from_existing(12)]
        );
    }

    #[test]
    // GAME 0x570660 (RVA 0x170660) C_human::Extern_AI_Update
    fn extern_ai_update_rva_170660_ticks_machine_when_active_then_frame_and_colls() {
        struct ExtMock {
            active: bool,
            events: Vec<(&'static str, u32)>,
        }
        impl HumanExternAiUpdateBackend for ExtMock {
            fn anim_machine_is_active(&self) -> bool {
                self.active
            }
            fn anim_machine_tick(&mut self, time_ms: u32) {
                self.events.push(("anim", time_ms));
            }
            fn frame_tick(&mut self, time_ms: u32) {
                self.events.push(("frame", time_ms));
            }
            fn update_dyn_coll(&mut self) {
                self.events.push(("coll", 0));
            }
        }
        let mut human = HumanState::construct(seed());
        let mut m1 = ExtMock {
            active: true,
            events: Vec::new(),
        };
        human.extern_ai_update(33, &mut m1);
        assert_eq!(m1.events, vec![("anim", 33), ("frame", 33), ("coll", 0)]);

        let mut m2 = ExtMock {
            active: false,
            events: Vec::new(),
        };
        human.extern_ai_update(16, &mut m2);
        assert_eq!(m2.events, vec![("frame", 16), ("coll", 0)]);
    }

    #[test]
    // GAME 0x5716d0 (RVA 0x1716d0) C_human::Intern_UseCar(bool)
    fn intern_use_car_flag_rva_1716d0_seats_and_exits_faithfully() {
        #[derive(Default)]
        struct CarFlagMock {
            is_player: bool,
            formula: bool,
            speed_limits: Vec<i32>,
            engine_starts: usize,
            legs_hidden: Vec<bool>,
            dropped_count: usize,
            player_enter: usize,
            player_exit: usize,
            weapon_on: Vec<bool>,
        }
        impl HumanInternUseCarFlagBackend for CarFlagMock {
            fn is_player(&self) -> bool {
                self.is_player
            }
            fn game_initialized(&self) -> bool {
                true
            }
            fn car_is_formula(&self, _: ActorReferenceId) -> bool {
                self.formula
            }
            fn car_seat_pos(&self, _: ActorReferenceId, _: i32) -> [f32; 3] {
                [1.0, 2.0, 3.0]
            }
            fn person_anim(&mut self, _: f32, _: bool, _: bool) {}
            fn car_enable_sounds(&mut self, _: ActorReferenceId, _: bool) {}
            fn car_set_engine_on(&mut self, _: ActorReferenceId, on: bool, _: bool) {
                if on {
                    self.engine_starts += 1;
                }
            }
            fn car_set_speed_limit(&mut self, _: ActorReferenceId, limit: i32) {
                self.speed_limits.push(limit);
            }
            fn car_lock_vehicle(&mut self, _: ActorReferenceId, _: bool) {}
            fn car_set_enter_protect1(&mut self, _: ActorReferenceId, _: i32, _: bool) {}
            fn frame_set_pos_dir_update_and_link(
                &mut self,
                _: [f32; 3],
                _: [f32; 3],
                _: ActorReferenceId,
            ) {
            }
            fn player_enter_car_setup(&mut self, _: ActorReferenceId, _: i32, _: bool) {
                self.player_enter += 1;
            }
            fn police_move_person(&mut self, _: Option<ActorReferenceId>) {}
            fn hide_legs(&mut self, hide: bool) {
                self.legs_hidden.push(hide);
            }
            fn add_human_shadow(&mut self) -> Option<FrameKey> {
                Some(FrameKey(77))
            }
            fn player_exit_car_cleanup(&mut self) {
                self.player_exit += 1;
            }
            fn inventory_set_in_car_false_dropped(
                &mut self,
                _: &mut HumanInventory,
            ) -> Vec<HumanInventoryItem> {
                vec![HumanInventoryItem::from_weapon_parts(
                    GAMEITEM_THOMPSON,
                    10,
                    20,
                )]
            }
            fn drop_out_items(&mut self, items: &[HumanInventoryItem]) {
                self.dropped_count += items.len();
            }
            fn change_weapon_model(&mut self) {}
            fn set_weapon_model_on(&mut self, _: ModelKey, on: bool) {
                self.weapon_on.push(on);
            }
        }
        let mut human = HumanState::construct(seed());
        human.using_car = Some(ActorReferenceId::from_existing(5));
        human.seat = 0;
        human.speed_limiter = true;
        human.runtime.next_car_action = HUMAN_CAR_ACTION_CLIMB_OVER;
        human.runtime.weapon_model = Some(ModelKey(FrameKey(3)));
        let mut mock = CarFlagMock {
            is_player: true,
            formula: true,
            ..Default::default()
        };
        human.intern_use_car_flag(true, &mut mock);
        assert_eq!(human.car, Some(ActorReferenceId::from_existing(5)));
        assert_eq!(human.using_car, None);
        assert_eq!(human.action_state, HUMAN_ACTION_CAR);
        assert_eq!(human.next_anim_id, ANIM_FORMULE_STATIV);
        assert_eq!(
            human.runtime.next_car_action,
            HUMAN_CAR_ACTION_CLIMB_OVER + HUMAN_CAR_ACTION_DUE
        );
        assert_eq!(mock.speed_limits, vec![16]);
        assert_eq!(mock.legs_hidden, vec![true]);
        assert_eq!(mock.player_enter, 1);

        human.using_car = Some(ActorReferenceId::from_existing(5));
        human.intern_use_car_flag(false, &mut mock);
        assert_eq!(human.car, None);
        assert_eq!(human.runtime.fall, 0.1);
        assert_eq!(human.runtime.shadow_frame, Some(FrameKey(77)));
        assert_eq!(mock.dropped_count, 1);
        assert_eq!(mock.player_exit, 1);
        assert_eq!(mock.weapon_on, vec![true]);
    }

    #[test]
    // GAME 0x571b90 (RVA 0x171b90) C_human::Intern_UseRailway
    fn intern_use_railway_rva_171b90_transforms_into_and_out_of_wagon() {
        #[derive(Default)]
        struct RailMock {
            in_slots: Vec<usize>,
            out_slots: Vec<usize>,
            rain_states: Vec<bool>,
            recompiled: usize,
            unlocked: usize,
            swaps: Vec<bool>,
        }
        impl HumanInternUseRailwayBackend for RailMock {
            fn is_player(&self) -> bool {
                true
            }
            fn game_initialized(&self) -> bool {
                true
            }
            fn wagon_matrix(&self, _: ActorReferenceId, _: i32) -> [[f32; 4]; 4] {
                let mut m = mat4_identity();
                m[3][0] = 10.0;
                m
            }
            fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]) {
                ([2.0, 0.0, 0.0], [0.0, 0.0, 1.0])
            }
            fn frame_link_to_wagon(&mut self, _: ActorReferenceId, _: i32) {}
            fn frame_link_to_primary_sector(&mut self) {}
            fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
            fn base_frame_world_pos(&self) -> Option<[f32; 3]> {
                Some([12.0, 0.0, 0.0])
            }
            fn scene_set_frame_sector_pos(&mut self, _: [f32; 3]) {}
            fn dyn_get_in_railway(&mut self, slot: usize, _: ActorReferenceId, _: i32) {
                self.in_slots.push(slot);
            }
            fn dyn_get_out_railway(&mut self, slot: usize, _: ActorReferenceId, _: i32) {
                self.out_slots.push(slot);
            }
            fn anim_machine_recompile_matrix(&mut self, _: &[[f32; 4]; 4]) {
                self.recompiled += 1;
            }
            fn camera_link_wagon(&mut self, _: ActorReferenceId, _: i32) {}
            fn camera_unlink(&mut self) {}
            fn camera_is_inside_view(&self) -> bool {
                false
            }
            fn frame_set_on(&mut self, _: bool) {}
            fn rail_swap_entries(&mut self, _: ActorReferenceId, entering: bool) {
                self.swaps.push(entering);
            }
            fn rail_unlock(&mut self, _: ActorReferenceId) {
                self.unlocked += 1;
            }
            fn police_move_person(&mut self, _: Option<ActorReferenceId>) {}
            fn rail_set_rain_dummy(&mut self, _: ActorReferenceId, _: i32, on: bool) {
                self.rain_states.push(on);
            }
            fn add_human_shadow(&mut self) -> Option<FrameKey> {
                Some(FrameKey(88))
            }
        }
        let mut human = HumanState::construct(seed());
        human.using_car = Some(ActorReferenceId::from_existing(20));
        human.wagon = 1;
        human.runtime.pos = [12.0, 0.0, 0.0];
        human.dir = [0.0, 0.0, 1.0];
        let mut mock = RailMock::default();
        human.intern_use_railway(true, &mut mock);
        assert_eq!(human.car, Some(ActorReferenceId::from_existing(20)));
        assert!((human.runtime.pos[0] - 2.0).abs() < 1e-4);
        assert_eq!(mock.rain_states, vec![true]);
        assert_eq!(mock.swaps, vec![true]);

        human.intern_use_railway(false, &mut mock);
        assert_eq!(human.car, None);
        assert!((human.runtime.pos[0] - 12.0).abs() < 1e-4);
        assert_eq!(human.runtime.shadow_frame, Some(FrameKey(88)));
        assert_eq!(mock.rain_states, vec![true, false]);
        assert_eq!(mock.recompiled, 2);
        assert_eq!(mock.unlocked, 2);
    }

    #[test]
    // GAME 0x5721b0 (RVA 0x1721b0) C_human::_intern_UseCarTruck
    fn intern_use_car_truck_rva_1721b0_mounts_and_dismounts_truck_bed() {
        #[derive(Default)]
        struct TruckMock {
            can_use: bool,
            added: usize,
            removed: usize,
            cam_modes: Vec<i32>,
            shadow_del: usize,
        }
        impl HumanCollisionProbe for TruckMock {
            fn test_line_v(
                &mut self,
                _: [f32; 3],
                _: [f32; 3],
                _: u32,
                _: u32,
            ) -> Option<CollisionLineHit> {
                Some(CollisionLineHit {
                    pos: [0.0, 0.0, 0.0],
                    normal: [0.0, 1.0, 0.0],
                    material: 0,
                })
            }
        }
        impl HumanInternUseCarTruckBackend for TruckMock {
            fn is_player(&self) -> bool {
                true
            }
            fn game_initialized(&self) -> bool {
                true
            }
            fn can_use_truck(&self, _: ActorReferenceId) -> bool {
                self.can_use
            }
            fn truck_pos_dir(&self, _: ActorReferenceId) -> ([f32; 3], [f32; 3]) {
                ([0.0, 1.2, -2.0], [0.0, 0.0, 1.0])
            }
            fn truck_matrix(&self, _: ActorReferenceId) -> [[f32; 4]; 4] {
                let mut m = mat4_identity();
                m[3][2] = 5.0;
                m
            }
            fn truck_world_dir(&self, _: ActorReferenceId) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn truck_nav_exit_pos(&self, _: ActorReferenceId, _: f32) -> [f32; 3] {
                [2.0, 0.0, 0.0]
            }
            fn frame_link_to_truck(&mut self, _: ActorReferenceId) {}
            fn frame_link_to_primary_sector(&mut self) {}
            fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
            fn truck_dc_add_person(&mut self, _: ActorReferenceId) {
                self.added += 1;
            }
            fn truck_dc_del_person(&mut self, _: ActorReferenceId) {
                self.removed += 1;
            }
            fn dyn_get_in_truck(&mut self, _: usize, _: ActorReferenceId) {}
            fn dyn_get_out_truck(&mut self, _: usize, _: ActorReferenceId) {}
            fn del_human_shadow(&mut self) {
                self.shadow_del += 1;
            }
            fn add_human_shadow(&mut self) -> Option<FrameKey> {
                Some(FrameKey(9))
            }
            fn anim_machine_reset(&mut self) {}
            fn camera_link_truck(&mut self, _: ActorReferenceId) {}
            fn camera_set_mode(&mut self, mode: i32, _: bool) {
                self.cam_modes.push(mode);
            }
            fn camera_unlink(&mut self) {}
            fn police_move_person(&mut self, _: Option<ActorReferenceId>) {}
        }
        let mut human = HumanState::construct(seed());
        let mut mock = TruckMock {
            can_use: true,
            ..Default::default()
        };
        human.intern_use_car_truck(Some(ActorReferenceId::from_existing(33)), true, &mut mock);
        assert_eq!(human.car, Some(ActorReferenceId::from_existing(33)));
        assert_eq!(human.seat, HUMAN_SEAT_NONE);
        assert_eq!(human.action_state, HUMAN_ACTION_STAND);
        assert_eq!(mock.added, 1);
        assert_eq!(mock.cam_modes, vec![CAMERA_P_BEHIND_TRUCK]);

        human.intern_use_car_truck(Some(ActorReferenceId::from_existing(33)), false, &mut mock);
        assert_eq!(human.car, None);
        assert_eq!(human.runtime.pos, [2.0, 0.0, 5.0]);
        assert_eq!(mock.removed, 1);
    }

    #[test]
    // GAME 0x572530 (RVA 0x172530) C_human::ThrowFromCarTruck
    fn throw_from_car_truck_rva_172530_applies_damage_death_and_hit_fall() {
        #[derive(Default)]
        struct ThrowMock {
            death_talks: usize,
            drops: usize,
            free_hands: usize,
            screams: Vec<u32>,
            movements: usize,
        }
        impl HumanThrowFromCarTruckBackend for ThrowMock {
            fn is_player(&self) -> bool {
                false
            }
            fn game_initialized(&self) -> bool {
                true
            }
            fn actor_is_car(&self, _: ActorReferenceId) -> bool {
                true
            }
            fn frame_link_to_primary_sector_upd(&mut self) {}
            fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]) {
                ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
            }
            fn frame_set_dir_update(&mut self, _: [f32; 3]) {}
            fn truck_dc_del_person(&mut self, _: ActorReferenceId) {}
            fn dyn_get_out_truck(&mut self, _: usize, _: ActorReferenceId) {}
            fn add_human_shadow(&mut self) -> Option<FrameKey> {
                Some(FrameKey(4))
            }
            fn camera_unlink(&mut self) {}
            fn police_move_person(&mut self, _: Option<ActorReferenceId>) {}
            fn death_human_talk(&mut self) {
                self.death_talks += 1;
            }
            fn do_weapon_drop(&mut self) {
                self.drops += 1;
            }
            fn free_hand(&mut self) {
                self.free_hands += 1;
            }
            fn rnd(&mut self, _: u32) -> u32 {
                1
            }
            fn movement_1(&mut self) {
                self.movements += 1;
            }
            fn new_scream(&mut self, voice_id: u32) {
                self.screams.push(voice_id);
            }
        }
        let mut human = HumanState::construct(seed());
        human.alive = true;
        human.car = Some(ActorReferenceId::from_existing(40));
        human.seat = HUMAN_SEAT_NONE;
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 15.0f32.to_bits());
        let mut mock = ThrowMock::default();
        human.throw_from_car_truck([0.0, 0.0, 1.0], 20.0, &mut mock);
        assert_eq!(human.car, None);
        assert!(!human.alive);
        assert_eq!(
            human
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY),
            0.0
        );
        assert_eq!(human.action_state, HUMAN_ACTION_STEPS);
        assert_eq!(human.anim_steps[0].anim_id, ANIM_SMRT_PAD_DOPREDU_A);
        assert_eq!(mock.death_talks, 1);
        assert_eq!(mock.drops, 1);
        assert_eq!(mock.free_hands, 1);
        assert_eq!(mock.movements, 1);
        assert_eq!(mock.screams, vec![VOICE_DEATH + 1]);
    }

    #[test]
    // GAME 0x5757c0 (RVA 0x1757c0) C_human::GameDone
    fn human_game_done_rva_1757c0_releases_resources_and_restores_traffic() {
        #[derive(Default)]
        struct DoneMock {
            orig_restored: Vec<String>,
            poses_detached: Vec<String>,
            sounds_stopped: usize,
            models_released: usize,
            traffic_restored: Vec<u32>,
            scene_added: usize,
        }
        impl HumanGameDoneBackend for DoneMock {
            fn car_is_truck(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn dyn_get_out_truck(&mut self, _: usize, _: ActorReferenceId) {}
            fn intern_change_model(&mut self, orig_model: &str, _: bool) {
                self.orig_restored.push(orig_model.to_string());
            }
            fn hide_legs(&mut self, _: bool) {}
            fn unlink_and_release_frame(&mut self, _: FrameKey) {}
            fn del_using_object(&mut self, _: usize) {}
            fn actor_game_done(&mut self) {}
            fn lightness_del(&mut self) {}
            fn del_human_shadow(&mut self) {}
            fn anim_machine_stop_anims(&mut self) {}
            fn has_frame(&self) -> bool {
                true
            }
            fn frame_set_on(&mut self, _: bool) {}
            fn scene_add_frame(&mut self) {
                self.scene_added += 1;
            }
            fn release_main_frame(&mut self) {}
            fn detach_and_release_pose(&mut self, bone: &str, _: PoseId) {
                self.poses_detached.push(bone.to_string());
            }
            fn erase_dyn_colls(&mut self) {}
            fn stop_and_release_sound(&mut self, _: SoundKey) {
                self.sounds_stopped += 1;
            }
            fn clear_notify_callback(&mut self) {}
            fn unlink_and_release_model(&mut self, _: ModelKey) {
                self.models_released += 1;
            }
            fn relink_target_to_frame(&mut self, _: FrameReferenceId) {}
            fn is_game_done(&self) -> bool {
                false
            }
            fn restore_traffic_element(&mut self, element: u32, _: [f32; 3], _: [f32; 3]) {
                self.traffic_restored.push(element);
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.orig_model = Some("tommy.4ds".to_string());
        human.runtime.poses = [Some(PoseId(1)), None, Some(PoseId(3))];
        human.runtime.step_sound = Some(SoundKey::for_test(
            FrameKey(1),
            FrameReferenceId::from_existing(1),
        ));
        human.runtime.voice = Some(SoundKey::for_test(
            FrameKey(2),
            FrameReferenceId::from_existing(2),
        ));
        human.runtime.weapon_model = Some(ModelKey(FrameKey(4)));
        human.runtime.traffic_element = Some(99);
        human.runtime.move_anims.push(MoveAnimSlot {
            id: 6,
            name: "w.i3d".into(),
        });
        let mut mock = DoneMock::default();
        human.human_game_done(&mut mock);
        assert_eq!(mock.orig_restored, vec!["tommy.4ds"]);
        assert_eq!(mock.poses_detached, vec!["back1", "neck"]);
        assert_eq!(mock.sounds_stopped, 2);
        assert_eq!(mock.models_released, 1);
        assert_eq!(mock.traffic_restored, vec![99]);
        assert_eq!(mock.scene_added, 1);
        assert!(human.runtime.move_anims.is_empty());
        assert!(human.runtime.orig_model.is_none());
    }

    #[test]
    // GAME 0x584620 (RVA 0x184620) C_human::Shooting
    fn shooting_rva_184620_fires_spread_consumes_ammo_and_triggers_colt_effect() {
        #[derive(Default)]
        struct ShootMock {
            shoots: Vec<(i32, f32)>,
            lights: usize,
            effects: Vec<i32>,
            fire_anims: Vec<String>,
            reloads: usize,
        }
        impl HumanShootingBackend for ShootMock {
            fn is_player(&self) -> bool {
                true
            }
            fn fire_step_is_end(&self, _: FireActionTable, _: i32) -> bool {
                true
            }
            fn change_weapon_model(&mut self) {}
            fn do_reload(&mut self) {
                self.reloads += 1;
            }
            fn actor_is_car(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn actor_is_railway(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
                true
            }
            fn repair_weapon_position(&mut self) {}
            fn rnd(&mut self, _: u32) -> u32 {
                100
            }
            fn rnd_float(&mut self) -> f32 {
                0.0
            }
            fn game_cheats(&self) -> u32 {
                0
            }
            fn game_time(&self) -> u32 {
                5555
            }
            fn game_effects_option(&self) -> u32 {
                OPTION_HIGH as u32
            }
            fn weapon_def(&self) -> ShootingWeaponDef {
                ShootingWeaponDef {
                    accuracy: 1.0,
                    range: 80.0,
                    power: 25.0,
                    flags: 0,
                    fire_anim: 1,
                    fire_table: FireActionTable::Custom,
                }
            }
            fn shot_frame_world_pos(&self) -> [f32; 3] {
                [0.0, 1.5, 0.0]
            }
            fn frame_world_dir(&self) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn fire_target_world_pos(&self, _: FrameReferenceId) -> [f32; 3] {
                [0.0, 1.5, 10.0]
            }
            fn active_camera_world_pos(&self) -> [f32; 3] {
                [0.0, 1.7, 0.0]
            }
            fn spawn_grenade_shot(&mut self, _: [f32; 3], _: [f32; 3]) {}
            fn shvestky_active(&self) -> bool {
                false
            }
            fn shvestky_firing(&mut self) {}
            fn player_recoil(&self) -> f32 {
                0.0
            }
            fn player_shoot_de_aimed(&mut self) {}
            fn railway_hit_wagon(
                &mut self,
                _: ActorReferenceId,
                _: i32,
                _: [f32; 3],
                _: [f32; 3],
                _: f32,
            ) -> bool {
                false
            }
            fn new_shoot(&mut self, _: [f32; 3], _: [f32; 3], power: f32, _: i32, count: i32) {
                self.shoots.push((count, power));
            }
            fn add_shoot_light(&mut self, _: [f32; 3], _: f32, _: u32, _: u32) {
                self.lights += 1;
            }
            fn inventory_vystrel(&mut self, inv: &mut HumanInventory) {
                let l = inv.right_hand().ammo_loaded().saturating_sub(1);
                let s = inv.right_hand().ammo_spare();
                inv.right_hand_mut().set_ammo(l, s);
            }
            fn inventory_muze_nabit_jeden(&self, _: &HumanInventory) -> bool {
                false
            }
            fn start_weapon_effect(&mut self, effect: i32) {
                self.effects.push(effect);
            }
            fn ff_shot(&mut self) {}
            fn weapon_sound_fire(&mut self, _: SoundKey, _: [f32; 3], _: bool) {}
            fn play_fire_extended_anim(&mut self, name: &str) {
                self.fire_anims.push(name.to_string());
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.actor_type = ACTOR_PLAYER;
        human.runtime.shot_frame = Some(FrameKey(1));
        human.runtime.throw_dir = [0.0, 1.5, 20.0];
        human
            .inventory
            .set_right_hand(HumanInventoryItem::from_weapon_parts(
                GAMEITEM_COLT_1911 as u16,
                1,
                7,
            ));
        let mut mock = ShootMock::default();
        human.shooting(&mut mock);
        assert_eq!(mock.shoots, vec![(1, 25.0)]);
        assert_eq!(mock.lights, 1);
        assert_eq!(mock.effects, vec![WEAPON_EFFECT_LAST_SHOT]);
        assert!(human.reload_effects);
        assert_eq!(mock.fire_anims, vec!["gun01 stoj Fire.i3d"]);
        // Empty clip with spare triggers player auto-reload.
        human.shooting(&mut mock);
        assert_eq!(mock.reloads, 1);
    }

    #[test]
    // GAME 0x58b8d0 (RVA 0x18b8d0) C_human::RecompileDeathPos
    fn recompile_death_pos_rva_18b8d0_settles_body_and_sets_death_length() {
        struct RecompileMock {
            stopped: bool,
            rot_updates: usize,
            pos_updates: usize,
        }
        impl HumanCollisionProbe for RecompileMock {
            fn test_line_v(
                &mut self,
                from: [f32; 3],
                _: [f32; 3],
                _: u32,
                _: u32,
            ) -> Option<CollisionLineHit> {
                Some(CollisionLineHit {
                    pos: [from[0], 0.0, from[2]],
                    normal: [0.0, 1.0, 0.0],
                    material: 0,
                })
            }
        }
        impl HumanRecompileDeathPosBackend for RecompileMock {
            fn lookup_anim_name(&self, _: i32) -> Option<String> {
                Some("death?.i3d".into())
            }
            fn load_and_pose_last_frame(&mut self, name: &str) -> Option<u32> {
                assert_eq!(name, "deathL.i3d");
                Some(901)
            }
            fn stop_last_frame_channel(&mut self) {
                self.stopped = true;
            }
            fn child_world_pos(&self, name: &str) -> Option<[f32; 3]> {
                Some(match name {
                    "neck" => [0.0, 0.2, 0.8],
                    "r_foot" => [0.2, 0.1, -0.8],
                    "l_foot" => [-0.2, 0.1, -0.8],
                    "base" => [0.0, 0.15, 0.0],
                    _ => return None,
                })
            }
            fn frame_pos(&self) -> [f32; 3] {
                [0.0, 0.5, 0.0]
            }
            fn frame_rot(&self) -> [f32; 4] {
                [1.0, 0.0, 0.0, 0.0]
            }
            fn frame_dir(&self) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn frame_world_matrix(&self) -> [[f32; 4]; 4] {
                let mut m = mat4_identity();
                m[3][1] = 0.5;
                m
            }
            fn frame_parent_matrix(&self) -> [[f32; 4]; 4] {
                mat4_identity()
            }
            fn frame_set_rot_update(&mut self, _: [f32; 4]) {
                self.rot_updates += 1;
            }
            fn frame_set_pos_update(&mut self, _: [f32; 3]) {
                self.pos_updates += 1;
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.anim_left = true;
        let mut mock = RecompileMock {
            stopped: false,
            rot_updates: 0,
            pos_updates: 0,
        };
        human.recompile_death_pos(&mut mock);
        assert!(human.runtime.death_pos_set);
        assert_eq!(human.runtime.death_length, 300);
        assert!(mock.stopped);
        assert_eq!(mock.rot_updates, 1);
    }

    #[test]
    // GAME 0x56b8d0 (RVA 0x16b8d0) C_human::PlayStep
    fn play_step_rva_16b8d0_blends_position_channels_and_ticks_model() {
        #[derive(Default)]
        struct StepMock {
            scaled_time: i32,
            stopped: Vec<u32>,
            blends: Vec<(u32, f32)>,
            ticks: Vec<i32>,
            placed_pos: Option<[f32; 3]>,
            sector_pos: Option<[f32; 3]>,
        }
        impl HumanPlayStepBackend for StepMock {
            fn cutscene_scaled_time(&self) -> i32 {
                self.scaled_time
            }
            fn call_person_anim(&mut self, _: f32, _: bool, _: bool) {}
            fn cutscene_get_anim_by_index(&self, _: usize) -> Option<HumanCutsceneAnim> {
                None
            }
            fn model_stop_animation(&mut self, channel: u32) {
                self.stopped.push(channel);
            }
            fn model_set_anim_blend(&mut self, channel: u32, blend: f32) {
                self.blends.push((channel, blend));
            }
            fn model_tick(&mut self, dt_ms: i32) {
                self.ticks.push(dt_ms);
            }
            fn model_update(&mut self) {}
            fn frame_set_pos_rot_update(&mut self, pos: [f32; 3], _: [f32; 4]) {
                self.placed_pos = Some(pos);
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                self.placed_pos.unwrap_or([0.0; 3])
            }
            fn base_frame_world_pos(&self) -> Option<[f32; 3]> {
                None
            }
            fn scene_set_frame_sector_pos(&mut self, pos: [f32; 3]) {
                self.sector_pos = Some(pos);
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 0,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [0.0, 0.0, 0.0],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: 6,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 100,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [10.0, 0.0, 0.0],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: 6,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        human.runtime.cutscene_records.cur = Some(0);
        human.runtime.cutscene_step = 300;
        human.runtime.cutscene_blending = true;
        human.runtime.cutscene_channel_0 = true;
        human.runtime.cutscene_blend = 0.0;
        let mut mock = StepMock {
            scaled_time: 50,
            ..Default::default()
        };
        human.play_step(16, &mut mock);
        assert_eq!(human.runtime.cutscene_step, -1);
        assert!(!human.runtime.cutscene_blending);
        assert_eq!(mock.stopped, vec![1]);
        assert_eq!(mock.ticks, vec![300]);
        assert_eq!(mock.placed_pos, Some([5.0, 0.0, 0.0]));
        assert_eq!(mock.sector_pos, Some([5.0, 0.5, 0.0]));
    }

    #[test]
    // GAME 0x56c6e0 (RVA 0x16c6e0) C_human::DumpRecords
    fn dump_records_rva_16c6e0_formats_exact_native_dump() {
        let mut human = HumanState::construct(seed());
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 100,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [0.0; 3],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: 0x0006 | HUMAN_REC_ANIM_LOOP,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 250,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [1.0, 0.0, 0.0],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: 0x0401 | HUMAN_REC_ANIM_TCK,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        let dump = human.dump_records("tommy");
        assert_eq!(dump.filename, "tommy.dump");
        assert_eq!(
            dump.content,
            "lastKeyTime = 250\n\
             key[0](100):   animid = 6      animflags = 8192\n\
             key[1](250):   animid = 1025      animflags = 4096\n"
        );
    }
    #[test]
    // GAME 0x5747d0 (RVA 0x1747d0) C_human::ShiftAnimation
    fn rva_1747d0_shift_animation_substitutes_side_and_ticks_matching_notes() {
        struct ShiftRec {
            resolved_names: Vec<String>,
            ticks: Vec<i32>,
        }
        impl HumanShiftAnimationBackend for ShiftRec {
            fn lookup_anim_name(&self, anim_id: i32) -> Option<String> {
                if anim_id == 42 {
                    Some("AutoSmNas F?.i3d".to_string())
                } else {
                    None
                }
            }
            fn note_keys_for_anim(
                &mut self,
                resolved_name: &str,
                link_name: &str,
            ) -> Option<Vec<(i32, i16)>> {
                assert_eq!(link_name, "notify");
                self.resolved_names.push(resolved_name.to_string());
                Some(vec![(120, 0x56), (300, 0x10), (450, 0x56)])
            }
            fn tick_anim_machine_and_frame(&mut self, time: i32) {
                self.ticks.push(time);
            }
        }
        let mut human = HumanState::construct(seed());
        let mut rec = ShiftRec {
            resolved_names: Vec::new(),
            ticks: Vec::new(),
        };
        // Unknown anim_id -> 0 ticks
        assert_eq!(human.shift_animation(NOTE_SKIP_DOOR, &mut rec), 0);

        human.anim_id = 42;
        human.runtime.anim_left = true;
        assert_eq!(human.shift_animation(NOTE_SKIP_DOOR, &mut rec), 2);
        assert_eq!(rec.resolved_names, vec!["AutoSmNas FL.i3d"]);
        assert_eq!(rec.ticks, vec![120, 450]);

        human.runtime.anim_left = false;
        rec.ticks.clear();
        assert_eq!(human.shift_animation(0x10, &mut rec), 1);
        assert_eq!(rec.resolved_names[1], "AutoSmNas FR.i3d");
        assert_eq!(rec.ticks, vec![300]);
    }
    #[test]
    // GAME 0x5748f0 (RVA 0x1748f0) C_human::ChangeState
    fn rva_1748f0_change_state_handles_active_dead_none_fallthrough_and_inactive() {
        #[derive(Default)]
        struct StateRec {
            is_entity: bool,
            has_use_ab: bool,
            activated: Vec<i32>,
            deactivated: Vec<bool>,
            added_entity_uo: usize,
            deleted_entity_uo: usize,
            added_shadows: usize,
            deleted_shadows: usize,
            frame_ticks: Vec<u32>,
            dead_uos: Vec<HumanDeadBodyUsingObject>,
            pose_validates: Vec<bool>,
        }
        impl HumanChangeStateBackend for StateRec {
            fn is_entity(&self) -> bool {
                self.is_entity
            }
            fn has_event_use_ab(&self) -> bool {
                self.has_use_ab
            }
            fn activate_colls(&mut self, mode: i32) {
                self.activated.push(mode);
            }
            fn deactivate_colls(&mut self, keep_upper: bool) {
                self.deactivated.push(keep_upper);
            }
            fn add_entity_using_object(&mut self) {
                self.added_entity_uo += 1;
            }
            fn del_entity_using_object(&mut self) {
                self.deleted_entity_uo += 1;
            }
            fn add_human_shadow(&mut self) -> Option<FrameKey> {
                self.added_shadows += 1;
                Some(FrameKey(700))
            }
            fn del_human_shadow(&mut self) {
                self.deleted_shadows += 1;
            }
            fn channel_anim_state(&self, channel: usize) -> Option<(u32, u32, f32)> {
                match channel {
                    0 => Some((1000, 400, 0.8)),
                    1 => Some((500, 200, 0.3)), // blend <= 0.5 skipped
                    _ => None,
                }
            }
            fn tick_frame(&mut self, delta_ms: u32) {
                self.frame_ticks.push(delta_ms);
            }
            fn find_back1_world_pos(&self) -> Option<[f32; 3]> {
                Some([1.0, 2.0, 3.0])
            }
            fn add_dead_body_using_object(&mut self, obj: HumanDeadBodyUsingObject) {
                self.dead_uos.push(obj);
            }
            fn pose_validate(&mut self, valid: bool) {
                self.pose_validates.push(valid);
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.act_state = ACTSTATE_ACTIVE;
        human.runtime.ab_created = true;
        let mut rec = StateRec {
            is_entity: true,
            has_use_ab: true,
            ..Default::default()
        };
        human.change_state(&mut rec);
        assert!(human.colls_active);
        assert_eq!(rec.activated, vec![HUMAN_COLLS_ALL]);
        assert_eq!(rec.added_entity_uo, 1);
        assert_eq!(human.runtime.shadow_frame, Some(FrameKey(700)));

        // ACTSTATE_NONE while dead finishes channel 0, stages both dead-body using objects,
        // calls PoseValidate(false), and falls through into ACTSTATE_INACTIVE cleanup.
        human.runtime.dead = true;
        human.runtime.act_state = ACTSTATE_NONE;
        human.change_state(&mut rec);
        assert_eq!(rec.frame_ticks, vec![600]);
        assert_eq!(rec.dead_uos.len(), 1);
        assert_eq!(rec.dead_uos[0].pos, [1.0, 2.5, 3.0]);
        assert_eq!(rec.dead_uos[0].ammo_loaded, USING_ACTION_SEARCH_DEAD_BODY);
        assert_eq!(
            human.runtime.using_objects[1].unwrap().ammo_loaded,
            USING_ACTION_MOVE_DEAD_BODY
        );
        assert_eq!(rec.pose_validates, vec![false]);
        assert!(!human.colls_active);
        assert_eq!(rec.deactivated, vec![true]);
        assert_eq!(rec.deleted_entity_uo, 1);
        assert_eq!(rec.deleted_shadows, 1);
        assert_eq!(human.runtime.shadow_frame, None);
    }
    #[test]
    // GAME 0x575ca0 (RVA 0x175ca0) C_human::CreateDynColls (mafia-re 113b5b6
    // game/actors/C_human.cpp:3561): explicit unsupported stub, frame/
    // collision owners; invoking it files no owner.
    fn rva_175ca0_create_dyn_colls_stub_runs_without_state() {
        HumanState::create_dyn_colls_unsupported();
    }
    #[test]
    // GAME 0x575ed0 (RVA 0x175ed0) C_human::EraseDynColls (mafia-re 113b5b6
    // game/actors/C_human.cpp:3598): explicit unsupported stub, collision
    // owner; invoking it touches no staged words.
    fn rva_175ed0_erase_dyn_colls_stub_runs_without_state() {
        HumanState::erase_dyn_colls_unsupported();
    }
    #[test]
    // GAME 0x576040 (RVA 0x176040) C_human::UpdateDynColl
    fn rva_176040_update_dyn_coll_handles_on_foot_rail_and_dead_upper() {
        let mut human = HumanState::construct(seed());
        human.colls_active = true;
        let mut slots = [
            Some(DynCollUpdateSlot {
                flags: DYNCOLLF_LOWER,
                frame_world_pos: [1.0, 2.0, 3.0],
                sphere_pos: [0.0; 3],
            }),
            Some(DynCollUpdateSlot {
                flags: DYNCOLLF_UPPER,
                frame_world_pos: [4.0, 5.0, 6.0],
                sphere_pos: [0.0; 3],
            }),
        ];
        // On foot with lower_coll_off -> only upper updated
        human.runtime.lower_coll_off = true;
        let mut updates = Vec::new();
        human.update_dyn_coll(&mut slots, None, None, &mut |i, p| updates.push((i, p)));
        assert_eq!(updates, vec![(1, [4.0, 4.7, 6.0])]);
        assert_eq!(slots[0].unwrap().sphere_pos, [0.0; 3]);

        // On train: transforms into inverse parent matrix without calling DynUpdate
        human.car = Some(ActorReferenceId::from_existing(9));
        let mut parent = mat4_identity();
        parent[3] = [10.0, 0.0, 0.0, 1.0];
        updates.clear();
        human.update_dyn_coll(
            &mut slots,
            Some(ACTOR_RAILWAY),
            Some(parent),
            &mut |i, p| updates.push((i, p)),
        );
        assert!(updates.is_empty());
        assert!((slots[0].unwrap().sphere_pos[0] - (-9.0)).abs() < 1e-5);
        assert!((slots[0].unwrap().sphere_pos[1] - 2.8).abs() < 1e-5);
        assert!((slots[1].unwrap().sphere_pos[0] - (-6.0)).abs() < 1e-5);

        // Inactive & dead on foot -> updates only upper sphere
        human.car = None;
        human.colls_active = false;
        human.runtime.dead = true;
        human.update_dyn_coll(&mut slots, None, None, &mut |i, p| updates.push((i, p)));
        assert_eq!(updates, vec![(1, [4.0, 4.7, 6.0])]);
    }
    #[test]
    // GAME 0x579630 (RVA 0x179630) C_human::PoseSetPoseNormal
    fn rva_179630_pose_set_pose_normal_blends_back_and_head_within_half_pi() {
        let mut human = HumanState::construct(seed());
        human.dir = [0.0, 0.0, 1.0];
        human.base_frame = Some(FrameReferenceId::from_existing(1));
        human.runtime.pose_flags = HUMAN_POSEF_AIMED | HUMAN_POSEF_NULL_ROTATE;
        let ctx = HumanPoseTargetContext {
            car_is_car: false,
            neck_world_pos: Some([0.0, 1.5, 0.0]),
            frame_world_dir: [0.0, 0.0, 1.0],
            frame_matrix: mat4_identity(),
        };
        // Behind human (> PI/2) -> rejected
        assert!(!human.pose_set_pose_normal([0.0, 1.5, -5.0], &ctx));
        // Ahead and to the right (45 deg <= PI/2) -> accepted
        assert!(human.pose_set_pose_normal([1.0, 1.5, 1.0], &ctx));
        assert_eq!(human.runtime.pose_back1_dir, human.runtime.pose_back2_dir);
        assert!(human.runtime.pose_neck_dir[0] > human.runtime.pose_back1_dir[0]);
        assert_eq!(human.runtime.pose_flags & HUMAN_POSEF_AIMED, 0);
        assert_eq!(human.runtime.pose_flags & HUMAN_POSEF_NULL_ROTATE, 0);
        assert_eq!(human.runtime.pose_flags & HUMAN_POSEF_NEW, HUMAN_POSEF_NEW);
        assert!(human.runtime.pose_moving);
        assert_eq!(human.runtime.pose_pos, [1.0, 1.5, 1.0]);
    }
    #[test]
    // GAME 0x579ea0 (RVA 0x179ea0) C_human::PoseSetPoseAimed
    fn rva_179ea0_pose_set_pose_aimed_enforces_pi_over_3_and_keeps_neck_straight() {
        let mut human = HumanState::construct(seed());
        human.dir = [0.0, 0.0, 1.0];
        human.base_frame = Some(FrameReferenceId::from_existing(1));
        let ctx = HumanPoseTargetContext {
            car_is_car: false,
            neck_world_pos: Some([0.0, 1.5, 0.0]),
            frame_world_dir: [0.0, 0.0, 1.0],
            frame_matrix: mat4_identity(),
        };
        // 75 deg (> PI/3) -> rejected
        assert!(!human.pose_set_pose_aimed([3.732, 1.5, 1.0], &ctx));
        // 30 deg (<= PI/3) -> accepted
        assert!(human.pose_set_pose_aimed([0.5, 1.5, 1.0], &ctx));
        assert_eq!(human.runtime.pose_neck_dir, [0.0, 0.0, 1.0]);
        assert_eq!(
            human.runtime.pose_flags & (HUMAN_POSEF_NEW | HUMAN_POSEF_AIMED),
            HUMAN_POSEF_NEW | HUMAN_POSEF_AIMED
        );
        assert_eq!(human.runtime.pose_flags & HUMAN_POSEF_NULL_ROTATE, 0);
    }
    #[test]
    // GAME 0x57ec20 (RVA 0x17ec20) C_human::ChangeWeaponModel (mafia-re
    // 113b5b6 game/actors/C_human.cpp:5773): explicit unsupported stub,
    // model/animation owners; invoking it touches no staged words.
    fn rva_17ec20_change_weapon_model_stub_runs_without_state() {
        HumanState::change_weapon_model_unsupported();
    }
    #[test]
    // GAME 0x57faa0 (RVA 0x17faa0) C_human::DropOutItems
    fn rva_17faa0_drop_out_items_spawns_truncated_weapons_with_hit_sounds() {
        #[derive(Default)]
        struct DropRec {
            cleared_ind: u32,
            spawns: Vec<DroppedWeaponSpawn>,
        }
        impl HumanDropOutItemsBackend for DropRec {
            fn rnd(&mut self, _max: u32) -> u32 {
                1234
            }
            fn is_player(&self) -> bool {
                true
            }
            fn clear_indicator_flags(&mut self, mask: u32) {
                self.cleared_ind |= mask;
            }
            fn right_hand_world_pos(&self) -> [f32; 3] {
                [1.0, 1.4, 2.0]
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                [1.0, 0.0, 2.0]
            }
            fn item_model_name(&self, item_id: u16) -> Option<String> {
                match item_id {
                    9 => Some("colt1911.i3d".to_string()),
                    11 => Some("shotgun.i3d".to_string()),
                    _ => None,
                }
            }
            fn item_ammo_limits(&self, item_id: u16) -> Option<(u32, u32)> {
                match item_id {
                    9 => Some((7, 28)),
                    11 => Some((8, 24)),
                    _ => None,
                }
            }
            fn num_game_items(&self) -> u32 {
                40
            }
            fn spawn_dropped_weapon(&mut self, spawn: DroppedWeaponSpawn) -> bool {
                self.spawns.push(spawn);
                true
            }
        }
        let mut human = HumanState::construct(seed());
        human.dir = [0.0, 0.0, 1.0];
        let mut rec = DropRec::default();
        let mut colt = HumanInventoryItem::from_weapon_parts(9, 0, 99);
        colt.set_clip_out(1);
        let shotgun = HumanInventoryItem::from_weapon_parts(11, 20, 50);
        // Missing hands -> false
        assert!(!human.drop_out_items(&[colt, shotgun], &mut rec));

        human.runtime.right_hand = Some(FrameKey(1));
        human.runtime.left_hand = Some(FrameKey(2));
        human.crouching = true;
        human.aimed = true;
        human.fire_held = true;
        assert!(human.drop_out_items(&[colt, shotgun], &mut rec));
        assert_eq!(human.runtime.idle_time, 6234);
        assert_eq!(human.runtime.breath_time, -1);
        assert!(!human.aimed);
        assert!(!human.fire_held);
        assert_eq!(rec.cleared_ind, INDF_THIEF);
        assert_eq!(rec.spawns.len(), 2);
        // Reverse iteration: shotgun first, then colt
        assert_eq!(rec.spawns[0].hit_sound, HITSOUND_LONG_GUN);
        assert_eq!(rec.spawns[0].item.ammo_loaded(), 8);
        assert_eq!(rec.spawns[0].item.ammo_spare(), 24);
        assert_eq!(rec.spawns[0].pos, [1.0, 0.6, 2.0]);
        assert_eq!(rec.spawns[1].hit_sound, HITSOUND_PISTOL);
        assert_eq!(rec.spawns[1].item.ammo_spare(), 28);
        assert!(rec.spawns[1].fake_weapon_effect);
        assert!(rec.spawns[1].bez_zasobniku_effect);
        assert_eq!(rec.spawns[1].velocity, [1.0, 0.2, 0.0]);
    }

    #[derive(Default)]
    struct EmergencyExitRec {
        engine_off: usize,
        shvestky_cleared: usize,
        police_exits: usize,
        set_pos: Option<[f32; 3]>,
        linked: usize,
        owner_cleared: Vec<i32>,
        colls_activated: usize,
        cleared_ind: u32,
        camera_pushed: usize,
        camera_car_cleared: usize,
        weapon_changed: usize,
        stage_blending: usize,
        anim_len: u32,
    }
    impl HumanCarEmergencyExitBackend for EmergencyExitRec {
        fn set_car_engine_on(&mut self, _on: bool, _immediate: bool) {
            self.engine_off += 1;
        }
        fn shvestky_drive_car_none(&mut self) {
            self.shvestky_cleared += 1;
        }
        fn police_human_car_exit(&mut self, _car: Option<ActorReferenceId>) {
            self.police_exits += 1;
        }
        fn set_frame_pos_dir_update(&mut self, pos: [f32; 3], _dir: [f32; 3]) {
            self.set_pos = Some(pos);
        }
        fn link_frame_to_primary_sector(&mut self, _flags: u32) {
            self.linked += 1;
        }
        fn set_frame_sector_pos_from_base(&mut self) {}
        fn set_car_owner_none(&mut self, seat: i32, _mass: f32) {
            self.owner_cleared.push(seat);
        }
        fn activate_colls(&mut self, _mode: i32) {
            self.colls_activated += 1;
        }
        fn add_human_shadow(&mut self) -> Option<FrameKey> {
            Some(FrameKey(88))
        }
        fn indicator_set_aimed(&mut self) {}
        fn clear_indicator_flags(&mut self, mask: u32) {
            self.cleared_ind |= mask;
        }
        fn camera_push_mode_and_look_to_frame(&mut self) {
            self.camera_pushed += 1;
        }
        fn camera_set_car_none(&mut self) {
            self.camera_car_cleared += 1;
        }
        fn inventory_set_in_car_false_dropped(&mut self) -> Vec<HumanInventoryItem> {
            Vec::new()
        }
        fn drop_out_items(&mut self, _items: &[HumanInventoryItem]) {}
        fn change_weapon_model(&mut self) {
            self.weapon_changed += 1;
        }
        fn set_weapon_model_on(&mut self, _key: ModelKey, _on: bool) {}
        fn set_stage_blending_dir(&mut self) {
            self.stage_blending += 1;
        }
        fn active_anim_length(&self) -> u32 {
            self.anim_len
        }
    }

    #[test]
    // GAME 0x580ca0 (RVA 0x180ca0) C_human::ZasrateLezeniZAuta_ve2rano
    fn rva_180ca0_zasrate_lezeni_crawls_out_of_upside_down_car() {
        let mut human = HumanState::construct(seed());
        human.car = Some(ActorReferenceId::from_existing(3));
        human.seat = 0;

        // Upright car -> returns false (normal exit path applies)
        let upright_ctx = CarEmergencyExitContext {
            is_car: true,
            car_matrix: mat4_identity(),
            car_world_pos: [0.0, 0.0, 0.0],
            car_world_dir: [0.0, 0.0, 1.0],
            ai_front: [0.0, 0.0, 3.0],
            ai_back: [0.0, 0.0, -3.0],
            seat_local_pos: [-0.5, 0.5, 0.0],
            seat_left: true,
            shvestky_active: true,
            game_initialized: true,
            is_player: true,
        };
        let mut coll = MockCollisionProbe::default();
        let mut rec = EmergencyExitRec {
            anim_len: 1000,
            ..Default::default()
        };
        assert!(!human.zasrate_lezeni_ve2rano(&upright_ctx, &mut coll, &mut rec));
        assert!(human.car.is_some());

        // Upside-down car (180 deg around Z -> row 1 is [0, -1, 0]) -> crawls out!
        let mut upside_down = mat4_identity();
        upside_down[0][0] = -1.0;
        upside_down[1][1] = -1.0;
        let inverted_ctx = CarEmergencyExitContext {
            car_matrix: upside_down,
            ..upright_ctx
        };
        assert!(human.zasrate_lezeni_ve2rano(&inverted_ctx, &mut coll, &mut rec));
        assert_eq!(human.car, None);
        assert_eq!(human.next_anim_id, ANIM_AUTO_LEZENI_Z_VRAKU);
        assert_eq!(human.action_state, HUMAN_ACTION_WAIT);
        assert_eq!(human.runtime.action_time, 750);
        assert_eq!(rec.engine_off, 1);
        assert_eq!(rec.shvestky_cleared, 1);
        assert_eq!(rec.camera_pushed, 1);
        assert_eq!(rec.weapon_changed, 1);
    }
    #[test]
    // GAME 0x581220 (RVA 0x181220) C_human::ZasrateVybliknutiZAuta_ve3rano
    fn rva_181220_zasrate_vybliknuti_falls_back_from_front_to_back_to_roof() {
        let mut human = HumanState::construct(seed());
        human.car = Some(ActorReferenceId::from_existing(4));
        human.seat = 0;
        let ctx = CarEmergencyExitContext {
            is_car: true,
            car_matrix: mat4_identity(),
            car_world_pos: [0.0, 0.0, 0.0],
            car_world_dir: [0.0, 0.0, 1.0],
            ai_front: [0.0, 0.0, 2.0],
            ai_back: [0.0, 0.0, -2.0],
            seat_local_pos: [-0.5, 0.5, 0.0],
            seat_left: true,
            shvestky_active: false,
            game_initialized: true,
            is_player: true,
        };
        // Both front and back sphere checks blocked -> falls back to roof (seat_y + 1.5 = 2.0)
        let mut coll = MockCollisionProbe {
            sphere_hits: vec![true, false, true, false],
            ..Default::default()
        };
        let mut rec = EmergencyExitRec::default();
        human.zasrate_vybliknuti_ve3rano(&ctx, &mut coll, &mut rec);
        assert_eq!(human.car, None);
        assert_eq!(human.action_state, HUMAN_ACTION_STAND);
        assert_eq!(rec.camera_car_cleared, 1);
        assert!((rec.set_pos.unwrap()[1] - 2.0).abs() < 1e-5);
        assert_eq!(rec.owner_cleared, vec![0]);
    }
    #[test]
    // GAME 0x56b1a0 (RVA 0x16b1a0) C_human::RecordKey
    fn rva_16b1a0_record_key_records_plain_posed_links_and_throttles() {
        struct RecMock {
            pos: [f32; 3],
            rot: [f32; 4],
            names: Vec<String>,
        }
        impl HumanRecordKeyBackend for RecMock {
            fn frame_pos(&self) -> [f32; 3] {
                self.pos
            }
            fn frame_rot(&self) -> [f32; 4] {
                self.rot
            }
            fn cutscene_add_anim_name(&mut self, name: &str) -> i32 {
                self.names.push(name.to_string());
                7
            }
        }
        let mut human = HumanState::construct(seed());
        human.anim_id = 6;
        let mut mock = RecMock {
            pos: [1.0, 2.0, 3.0],
            rot: [1.0, 0.0, 0.0, 0.0],
            names: Vec::new(),
        };
        assert_eq!(human.record_key(100, &mut mock), HUMAN_REC_TYPE_PLAIN);
        // Too soon (<100ms) without pose/link => -1
        assert_eq!(human.record_key(150, &mut mock), -1);
        // Pose NEW allows recording after 40ms as POSED and clears NEW bit
        human.runtime.pose_flags = HUMAN_POSEF_NEW;
        human.runtime.pose_pos = [4.0, 5.0, 6.0];
        assert_eq!(human.record_key(145, &mut mock), HUMAN_REC_TYPE_POSED);
        assert_eq!(human.runtime.pose_flags, 0);
        assert_eq!(
            human.runtime.cutscene_records.records[1].pose_pos,
            [4.0, 5.0, 6.0]
        );
        // New cutscene link forces immediate record and packs id=7, kind=2
        let mut name_buf = [0u8; CUTSCENE_LINK_NAME_LEN];
        name_buf[..4].copy_from_slice(b"car1");
        human.cutscene_link = Some(HumanCutsceneLink {
            is_new: true,
            kind: 2,
            name: name_buf,
            pos: [0.0; 3],
            rot: [1.0, 0.0, 0.0, 0.0],
        });
        assert_eq!(human.record_key(150, &mut mock), HUMAN_REC_TYPE_PLAIN);
        assert_eq!(mock.names, vec!["car1"]);
        let packed = human.runtime.cutscene_records.records[2].anim;
        assert_eq!(
            (packed >> HUMAN_REC_LINK_KIND_SHIFT) & HUMAN_REC_LINK_KIND_MASK,
            2
        );
        assert_eq!(
            (packed >> HUMAN_REC_LINK_ID_SHIFT) & HUMAN_REC_LINK_ID_MASK,
            7
        );
    }

    #[test]
    // GAME 0x56b670 (RVA 0x16b670) C_human::PlayRecord
    fn rva_16b670_play_record_switches_channels_and_sets_anim_time() {
        #[derive(Default)]
        struct PlayRecMock {
            resets: usize,
            person_anims: usize,
            set_anims: Vec<(u32, u32, bool)>,
            set_times: Vec<(u32, u32)>,
            cleared_base: Vec<u32>,
        }
        impl HumanPlayRecordBackend for PlayRecMock {
            fn anim_machine_reset(&mut self) {
                self.resets += 1;
            }
            fn call_person_anim(&mut self, _: f32, _: bool, _: bool) {
                self.person_anims += 1;
            }
            fn cutscene_get_anim_by_index(&self, _: usize) -> Option<HumanCutsceneAnim> {
                Some(HumanCutsceneAnim {
                    anim_set_id: 42,
                    end_time: 1000,
                    tck: Some(HumanCutsceneTck {
                        length: 500,
                        key_time: 100,
                        positions: vec![[0.0; 3], [1.0, 0.0, 0.0]],
                        directions: Vec::new(),
                        has_directions: false,
                    }),
                })
            }
            fn model_set_animation(&mut self, id: u32, ch: u32, _: f32, looping: bool) {
                self.set_anims.push((id, ch, looping));
            }
            fn model_set_anim_time(&mut self, ch: u32, t: u32) {
                self.set_times.push((ch, t));
            }
            fn model_clear_base_interpolators(&mut self, other_ch: u32) {
                self.cleared_base.push(other_ch);
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.cutscene_channel_0 = true;
        // Human animation with RESET flag
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 0,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [0.0; 3],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: 6 | HUMAN_REC_ANIM_RESET,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        let mut mock = PlayRecMock::default();
        human.play_record(50, &mut mock);
        assert_eq!(mock.resets, 1);
        assert_eq!(mock.person_anims, 1);

        // Cutscene timed animation with TCK + LOOP + BASE
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 100,
            rec_type: HUMAN_REC_TYPE_TIMED,
            pos: [0.0; 3],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: (HUMAN_REC_ANIM_CUTSCENE as u32 + 1)
                | HUMAN_REC_ANIM_TCK
                | HUMAN_REC_ANIM_LOOP
                | HUMAN_REC_ANIM_BASE,
            anim_pos: 5,
            pose_pos: [0.0; 3],
        });
        human.play_record(140, &mut mock);
        assert!(!human.runtime.cutscene_channel_0);
        assert!(human.runtime.tck_on);
        assert!(human.runtime.cutscene_blending);
        assert_eq!(human.runtime.cutscene_step, 40);
        assert_eq!(mock.set_anims, vec![(42, 1, true)]);
        assert_eq!(mock.set_times, vec![(1, 200)]);
        assert_eq!(mock.cleared_base, vec![0]);
    }

    #[test]
    // GAME 0x56bec0 (RVA 0x16bec0) C_human::PlaceAtTime
    fn rva_16bec0_place_at_time_seeks_interpolates_links_and_poses() {
        #[derive(Default)]
        struct PlaceMock {
            placed_pos: Option<[f32; 3]>,
            links: Vec<(Option<ActorReferenceId>, i32)>,
            aimed_poses: Vec<[f32; 3]>,
        }
        impl HumanPlaceAtTimeBackend for PlaceMock {
            fn cutscene_get_anim_by_index(&self, _: usize) -> Option<HumanCutsceneAnim> {
                None
            }
            fn model_stop_animation(&mut self, _: u32) {}
            fn model_set_animation(&mut self, _: u32, _: u32, _: f32, _: u32) {}
            fn model_set_anim_time(&mut self, _: u32, _: i32) {}
            fn model_tick(&mut self, _: i32) {}
            fn model_update(&mut self) {}
            fn frame_set_pos_rot_update(&mut self, pos: [f32; 3], _: [f32; 4]) {
                self.placed_pos = Some(pos);
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                self.placed_pos.unwrap_or([0.0; 3])
            }
            fn base_frame_world_pos(&self) -> Option<[f32; 3]> {
                None
            }
            fn scene_set_frame_sector_pos(&mut self, _: [f32; 3]) {}
            fn resolve_cutscene_link_actor(&mut self, anim_id: i32) -> Option<ActorReferenceId> {
                assert_eq!(anim_id, 0x105);
                Some(ActorReferenceId::from_existing(55))
            }
            fn set_cutscene_link(&mut self, actor: Option<ActorReferenceId>, kind: i32) {
                self.links.push((actor, kind));
            }
            fn pose_set_pose_normal(&mut self, _: [f32; 3]) {}
            fn pose_set_pose_aimed(&mut self, pos: [f32; 3]) {
                self.aimed_poses.push(pos);
            }
        }
        let mut human = HumanState::construct(seed());
        let anim_word = 6
            | (1u32 << HUMAN_REC_LINK_KIND_SHIFT)
            | (5u32 << HUMAN_REC_LINK_ID_SHIFT)
            | ((HUMAN_POSEF_AIMED | HUMAN_POSEF_NEW) << HUMAN_REC_POSE_SHIFT);
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 0,
            rec_type: HUMAN_REC_TYPE_POSED,
            pos: [0.0, 0.0, 0.0],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: anim_word,
            anim_pos: 0,
            pose_pos: [7.0, 8.0, 9.0],
        });
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 100,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [20.0, 0.0, 0.0],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: 6,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        let mut mock = PlaceMock::default();
        assert!(human.place_at_time(25, &mut mock));
        assert_eq!(mock.placed_pos, Some([5.0, 0.0, 0.0]));
        assert_eq!(
            mock.links,
            vec![(Some(ActorReferenceId::from_existing(55)), 1)]
        );
        assert_eq!(mock.aimed_poses, vec![[7.0, 8.0, 9.0]]);
    }

    #[test]
    // GAME 0x56c7c0 (RVA 0x16c7c0) C_human::GetRecordPos
    fn rva_16c7c0_get_record_pos_interpolates_and_applies_tck_offset() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.get_record_pos(100, &|_| None), [0.0; 3]);
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 0,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [0.0, 0.0, 0.0],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: (HUMAN_REC_ANIM_CUTSCENE as u32) | HUMAN_REC_ANIM_TCK,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 200,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [10.0, 0.0, 0.0],
            rot: [1.0, 0.0, 0.0, 0.0],
            anim: (HUMAN_REC_ANIM_CUTSCENE as u32) | HUMAN_REC_ANIM_TCK,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        let pos = human.get_record_pos(100, &|_| {
            Some(HumanCutsceneAnim {
                anim_set_id: 1,
                end_time: 200,
                tck: Some(HumanCutsceneTck {
                    length: 200,
                    key_time: 100,
                    positions: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [0.0, 0.0, 8.0]],
                    directions: Vec::new(),
                    has_directions: false,
                }),
            })
        });
        // Blended resets to prev.pos ([0,0,0]) then adds tck offset ([0,0,4]).
        assert!((pos[2] - 4.0).abs() < 1e-4);
    }

    #[test]
    // GAME 0x56cc70 (RVA 0x16cc70) C_human::GetRecordRot
    fn rva_16cc70_get_record_rot_slerps_and_applies_tck_direction() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.get_record_rot(100, &|_| None), [0.0; 4]);
        let q0 = [1.0, 0.0, 0.0, 0.0];
        let q1 = quat_make_axis_angle([0.0, 1.0, 0.0], std::f32::consts::FRAC_PI_2);
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 0,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [0.0; 3],
            rot: q0,
            anim: 6,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        human.runtime.cutscene_records.push_checked(HumanRecord {
            time: 100,
            rec_type: HUMAN_REC_TYPE_PLAIN,
            pos: [0.0; 3],
            rot: q1,
            anim: 6,
            anim_pos: 0,
            pose_pos: [0.0; 3],
        });
        let mid = human.get_record_rot(50, &|_| None);
        let expected = quat_make_axis_angle([0.0, 1.0, 0.0], std::f32::consts::FRAC_PI_4);
        for i in 0..4 {
            assert!((mid[i] - expected[i]).abs() < 1e-4);
        }
    }

    #[test]
    // GAME 0x56e3b0 (RVA 0x16e3b0) ai_loc::Update
    fn rva_16e3b0_ai_loc_update_finds_connection_records_specials_and_prunes_stale() {
        struct LocMock {
            pos: [f32; 3],
            time: u32,
            in_conn: bool,
        }
        impl HumanAiLocUpdateBackend for LocMock {
            fn web_path_num_nodes(&self) -> usize {
                4
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                self.pos
            }
            fn game_time(&self) -> u32 {
                self.time
            }
            fn wayfind_get_position(&mut self, _: [f32; 3], _: u32) -> (u32, u32) {
                (2, 1)
            }
            fn node_num_conns(&self, _: u32) -> usize {
                1
            }
            fn node_conn_other(&self, _: u32, _: usize) -> u32 {
                3
            }
            fn is_in_connection(&self, _: u32, _: usize, _: [f32; 3]) -> bool {
                self.in_conn
            }
            fn num_segments(&self) -> usize {
                1
            }
            fn segment_num_indexes(&self, _: usize) -> usize {
                2
            }
            fn segment_exist_index(&self, _: usize, node: u32) -> bool {
                node == 3
            }
            fn segment_num_specials(&self, _: usize) -> usize {
                1
            }
            fn segment_get_special(&self, _: usize, _: usize) -> (u32, u32) {
                (9, 777)
            }
            fn segment_is_in_special(&self, _: usize, _: [f32; 3]) -> bool {
                true
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.loc = Some(ai_loc_init(1, [0.0, 0.0, 0.0]));
        human.runtime.loc_segs.push(AiSegStat {
            seg_type: 1,
            time: 100,
            count: 1,
            special: 55,
        });
        let mut mock = LocMock {
            pos: [5.0, 0.0, 0.0],
            time: 6000,
            in_conn: true,
        };
        human.ai_loc_update(&mut mock);
        let loc = human.runtime.loc.unwrap();
        assert_eq!(loc.node, 2);
        assert_eq!(loc.other_node, 3);
        assert_eq!(loc.flags, AILOC_CONN | AILOC_UPDATED);
        // Old special (55 @ 100ms) pruned (>4000ms old); new special (777 @ 6000ms) kept.
        assert_eq!(human.runtime.loc_segs.len(), 1);
        assert_eq!(human.runtime.loc_segs[0].special, 777);
    }

    #[test]
    // GAME 0x56efd0 (RVA 0x16efd0) C_human::C_human
    fn rva_16efd0_ctor_sets_human_type_voice_and_16_default_properties() {
        let mut human = HumanState::construct(seed());
        human.voice_index = 0;
        human.ctor();
        assert_eq!(human.runtime.actor_type, ACTOR_HUMAN);
        assert_eq!(human.runtime.actor_subtype, ACTORSUB_HUMAN);
        assert_eq!(human.voice_index, HUMAN_VOICE_DEFAULT);
        assert_eq!(
            human.properties.float_component(HUMAN_PROPERTY_ENERGY),
            100.0
        );
        assert_eq!(human.properties.float_component(HUMAN_PROPERTY_SPEED), 1.0);
        assert_eq!(human.properties.float_component(HUMAN_PROPERTY_MASS), 80.0);
        assert_eq!(human.properties.float_component(15), 0.5);
    }

    #[test]
    // GAME 0x56f350 (RVA 0x16f350) C_human::Init
    fn rva_16f350_init_rejects_non_model_and_disables_targets() {
        #[derive(Default)]
        struct InitMock {
            actor_ok: bool,
            disabled: Vec<FrameReferenceId>,
        }
        impl HumanInitBackend for InitMock {
            fn actor_init(&mut self) -> bool {
                self.actor_ok
            }
            fn find_child_target(&self, name: &str) -> Option<FrameReferenceId> {
                match name {
                    "targetE" => Some(FrameReferenceId::from_existing(10)),
                    "targetN" => Some(FrameReferenceId::from_existing(11)),
                    _ => None,
                }
            }
            fn find_child_frame(&self, name: &str) -> Option<FrameReferenceId> {
                (name == "base").then_some(FrameReferenceId::from_existing(12))
            }
            fn set_frame_on(&mut self, frame: FrameReferenceId, on: bool) {
                if !on {
                    self.disabled.push(frame);
                }
            }
        }
        let mut human = HumanState::construct(seed());
        human.human_type_mask = 99;
        let mut mock = InitMock {
            actor_ok: true,
            ..Default::default()
        };
        assert!(!human.init(true, false, &mut mock));
        assert!(human.init(true, true, &mut mock));
        assert_eq!(human.human_type_mask, 0);
        assert_eq!(human.target_e, Some(FrameReferenceId::from_existing(10)));
        assert_eq!(human.target_n, Some(FrameReferenceId::from_existing(11)));
        assert_eq!(human.base_frame, Some(FrameReferenceId::from_existing(12)));
        assert_eq!(
            mock.disabled,
            vec![
                FrameReferenceId::from_existing(10),
                FrameReferenceId::from_existing(11)
            ]
        );
    }

    #[test]
    // GAME 0x56f4e0 (RVA 0x16f4e0) C_human::LoadData
    fn rva_16f4e0_load_data_parses_v1_through_v6_and_rejects_truncated() {
        let mut human = HumanState::construct(seed());
        assert!(!human.load_data(&[]));
        // Truncated v6 rejected atomically
        assert!(!human.load_data(&[HUMAN_DATA_VERSION, 1, 0, 0, 0]));
        // Full v6 payload
        let mut v6 = Vec::new();
        v6.push(HUMAN_DATA_VERSION);
        v6.extend_from_slice(&HUMAN_TYPE_POLICE.to_le_bytes());
        v6.extend_from_slice(&10u32.to_le_bytes());
        for i in 0..16 {
            v6.extend_from_slice(&(i as f32 + 1.0).to_le_bytes());
        }
        assert!(human.load_data(&v6));
        assert_eq!(human.human_type_mask, HUMAN_TYPE_POLICE);
        assert_eq!(human.voice_index, 10);
        assert_eq!(human.properties.float_component(1), 2.0);
        // Version 4 (15 floats -> 16th fixed to 0.5)
        let mut v4 = Vec::new();
        v4.push(4);
        v4.extend_from_slice(&HUMAN_TYPE_FRIEND.to_le_bytes());
        for i in 0..15 {
            v4.extend_from_slice(&(i as f32 * 2.0).to_le_bytes());
        }
        assert!(human.load_data(&v4));
        assert_eq!(human.human_type_mask, HUMAN_TYPE_FRIEND);
        assert_eq!(human.properties.float_component(15), 0.5);
        // Unknown version returns true leaving data untouched
        assert!(human.load_data(&[99]));
        assert_eq!(human.human_type_mask, HUMAN_TYPE_FRIEND);
    }

    #[test]
    // GAME 0x56fa20 (RVA 0x16fa20) C_human::SaveGameSave & 0x56fd30 (RVA 0x16fd30) C_human::SaveGameLoad
    fn rva_16fa20_and_16fd30_savegame_round_trips_and_rejects_bad_version_or_truncation() {
        #[derive(Default)]
        struct SaveMock;
        impl HumanSaveGameSaveBackend for SaveMock {
            fn actor_save_game_save(&mut self, out: &mut Vec<u8>) -> bool {
                out.extend_from_slice(&0x1234_5678u32.to_le_bytes());
                true
            }
            fn save_actor_ref(&mut self, out: &mut Vec<u8>, actor: Option<ActorReferenceId>) {
                out.extend_from_slice(
                    &actor.map_or(0u32, ActorReferenceId::identity).to_le_bytes(),
                );
            }
            fn save_inventory(&mut self, out: &mut Vec<u8>, _: &HumanInventory) {
                out.push(0xaa);
            }
        }
        #[derive(Default)]
        struct LoadMock {
            wingman_lives: Vec<(i32, i32)>,
            stolen: Vec<ActorReferenceId>,
            forced_deaths: usize,
            use_cars: Vec<(ActorReferenceId, i32)>,
        }
        impl HumanSaveGameLoadBackend for LoadMock {
            fn actor_save_game_load(&mut self, data: &[u8], cursor: &mut usize) -> bool {
                if *cursor + 4 > data.len() {
                    return false;
                }
                *cursor += 4;
                true
            }
            fn is_player(&self) -> bool {
                true
            }
            fn actor_type(&self, _: ActorReferenceId) -> u32 {
                ACTOR_CAR
            }
            fn do_aimed(&mut self, _: bool) {}
            fn set_car_free_look(&mut self, _: bool) {}
            fn camera_enable_free_look(&mut self, _: bool, _: bool) {}
            fn camera_leze_do_toyoty(&mut self, _: bool) {}
            fn camera_set_car_none(&mut self) {}
            fn camera_link(&mut self, _: Option<FrameKey>) {}
            fn frame_link_to_primary_sector(&mut self, _: u32) {}
            fn load_actor_ref(
                &mut self,
                data: &[u8],
                cursor: &mut usize,
            ) -> Option<ActorReferenceId> {
                let end = cursor.checked_add(4)?;
                let b = data.get(*cursor..end)?;
                *cursor = end;
                let id = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                (id != 0).then_some(ActorReferenceId::from_existing(id))
            }
            fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
            fn frame_set_pos_update(&mut self, _: [f32; 3]) {}
            fn person_anim(&mut self, _: f32, _: bool, _: bool) {}
            fn intern_use_car(&mut self, car: ActorReferenceId, seat: i32) {
                self.use_cars.push((car, seat));
            }
            fn car_speed_limit(&self, _: ActorReferenceId) -> f32 {
                16.0
            }
            fn set_indicator_flag(&mut self, _: u32, _: bool) {}
            fn intern_use_railway(&mut self, _: bool) {}
            fn car_lock_vehicle(&mut self, _: ActorReferenceId, _: bool) {}
            fn car_open_door(&mut self, _: ActorReferenceId, _: i32, _: f32, _: bool) {}
            fn car_rot_matrix(&self, _: ActorReferenceId) -> [[f32; 4]; 4] {
                mat4_identity()
            }
            fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
                true
            }
            fn load_inventory(&mut self, data: &[u8], cursor: &mut usize, _: &mut HumanInventory) {
                if *cursor < data.len() {
                    *cursor += 1;
                }
            }
            fn change_weapon_model(&mut self) {}
            fn player_set_wingman_name(&mut self, _: i32, _: u32) {}
            fn player_set_wingman_lives(&mut self, w: i32, l: i32) {
                self.wingman_lives.push((w, l));
            }
            fn intern_force_death(&mut self) {
                self.forced_deaths += 1;
            }
            fn activate_colls(&mut self, _: i32) {}
            fn deactivate_colls(&mut self, _: bool) {}
            fn car_is_stolen(&mut self, car: ActorReferenceId) {
                self.stolen.push(car);
            }
        }

        let mut src = HumanState::construct(seed());
        src.runtime.pos = [1.5, 2.5, 3.5];
        src.dir = [0.0, 0.0, 1.0];
        src.anim_id = 0x12;
        src.seat = 2;
        src.crouching = true;
        src.wingman = 1;
        src.wingman_name = 4;
        src.track_texture = 6;
        src.car = Some(ActorReferenceId::from_existing(77));
        src.current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 50.0f32.to_bits());
        let mut buf = Vec::new();
        assert!(src.save_game_save(&mut buf, &mut SaveMock));
        assert_eq!(buf.len(), 4 + HUMAN_SAVEGAME_STRUCT_SIZE + 8 + 1);

        let mut dst = HumanState::construct(seed());
        dst.alive = true;
        let mut cursor = 0usize;
        let mut load_mock = LoadMock::default();
        assert!(dst.save_game_load(&buf, &mut cursor, &mut load_mock));
        assert_eq!(cursor, buf.len());
        assert_eq!(dst.runtime.pos, [1.5, 2.5, 3.5]);
        assert_eq!(dst.next_anim_id, 0x12);
        assert_eq!(dst.anim_id, 0);
        assert_eq!(dst.seat, 2);
        assert!(dst.crouching);
        assert_eq!(dst.track_texture, 6);
        assert_eq!(
            load_mock.use_cars,
            vec![(ActorReferenceId::from_existing(77), 2)]
        );
        assert_eq!(load_mock.stolen, vec![ActorReferenceId::from_existing(77)]);
        assert_eq!(load_mock.wingman_lives, vec![(1, 50)]);

        // Truncated buffer rejected
        let mut bad_cur = 0;
        assert!(!dst.save_game_load(&buf[..20], &mut bad_cur, &mut load_mock));
        // Wrong version rejected
        let mut bad_ver = buf.clone();
        bad_ver[4] = 99;
        let mut bad_cur2 = 0;
        assert!(!dst.save_game_load(&bad_ver, &mut bad_cur2, &mut load_mock));
    }

    #[test]
    // GAME 0x570740 (RVA 0x170740) C_human::AI
    fn rva_170740_ai_advances_fire_steps_reloads_and_resolves_backstab_strike() {
        #[derive(Default)]
        struct AiMock {
            reloaded: usize,
            hits_dealt: Vec<f32>,
            sounds: Vec<i32>,
            debris: usize,
        }
        impl HumanAiBackend for AiMock {
            fn is_player(&self) -> bool {
                true
            }
            fn actor_is_car(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn do_climb_in_car_lr(&mut self) {}
            fn use_actor_out(&mut self, _: ActorReferenceId) {}
            fn anim_machine_ext_id(&self) -> i32 {
                0
            }
            fn anim_machine_del_extended_anim(&mut self, _: f32) {}
            fn fire_step_info(&self, _: FireActionTable, step: i32) -> FireActionStep {
                match step {
                    0 => FireActionStep {
                        action: FIRE_ACTION_NONE,
                        time_ms: 10,
                    },
                    1 => FireActionStep {
                        action: FIRE_ACTION_RELOAD,
                        time_ms: 10,
                    },
                    _ => FireActionStep {
                        action: FIRE_ACTION_END,
                        time_ms: 0,
                    },
                }
            }
            fn clear_indicator_flags(&mut self, _: u32) {}
            fn set_weapon_model_on(&mut self, _: ModelKey, _: bool) {}
            fn stop_3d_sound(&mut self, _: i32, _: bool, _: f32) {}
            fn shvestky_car_steal(&mut self, _: bool, _: bool) {}
            fn camera_enable_free_look(&mut self, _: bool, _: bool) {}
            fn rnd(&mut self, _: u32) -> u32 {
                0
            }
            fn sound_set_on(&mut self, _: SoundKey, _: bool) {}
            fn right_hand_gun_anim(&self) -> i32 {
                1
            }
            fn right_hand_is_close_range(&self) -> bool {
                false
            }
            fn play_reload_extended_anim(&mut self, _: &str, _: bool) {}
            fn new_cartridge(&mut self, _: FrameKey, _: [f32; 3], _: bool, _: bool) {}
            fn game_cheats(&self) -> u32 {
                0
            }
            fn inventory_nabij_jeden(&mut self, _: &mut HumanInventory) {}
            fn inventory_nabij(&mut self, inv: &mut HumanInventory) {
                self.reloaded += 1;
                inv.right_hand_mut().set_ammo(7, 7);
            }
            fn inventory_muze_nabit_jeden(&self, _: &HumanInventory) -> bool {
                false
            }
            fn player_set_ammo(&mut self, _: u32, _: i32) {}
            fn do_reload(&mut self) {}
            fn strike_frame_world_pos(&self, _: usize) -> [f32; 3] {
                [0.0, 1.0, 1.0]
            }
            fn world_pos(&self) -> [f32; 3] {
                [0.0, 0.0, 0.0]
            }
            fn world_dir(&self) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn set_next_coll_owners(&mut self) {}
            fn clear_next_coll_owner(&mut self) {}
            fn test_line_v_inner_dyn(&mut self, _: [f32; 3], _: [f32; 3]) -> Option<StrikeRayHit> {
                Some(StrikeRayHit {
                    is_dynamic: true,
                    hit_pos: [0.0, 1.0, 1.0],
                    normal: [0.0, 0.0, -1.0],
                    material: 0,
                    owner: Some(ActorReferenceId::from_existing(88)),
                    owner_type: ACTOR_ENTITY,
                    owner_material: -1,
                    owner_human_type: HUMAN_TYPE_POLICE,
                    owner_angry_focus: false,
                    owner_world_pos: [0.0, 0.0, 1.5],
                    owner_world_dir: [0.0, 0.0, 1.0],
                    owner_energy: 100.0,
                    frame: None,
                })
            }
            fn test_shot_collision(
                &mut self,
                _: ActorReferenceId,
                _: [f32; 3],
                _: [f32; 3],
            ) -> bool {
                true
            }
            fn player_set_car_damage(&mut self, _: ActorReferenceId) {}
            fn material_shot_sound(&self, _: i32) -> i32 {
                -1
            }
            fn material_strike_sound(&self, _: u8, _: usize) -> i32 {
                -1
            }
            fn particles_option(&self) -> u32 {
                OPTION_HIGH as u32
            }
            fn create_particle(&mut self, _: u32, _: [f32; 3], _: [f32; 3]) {}
            fn hit_actor(
                &mut self,
                _: ActorReferenceId,
                _: i32,
                _: [f32; 3],
                _: [f32; 3],
                _: [f32; 3],
                damage: f32,
                _: u32,
                _: Option<FrameKey>,
            ) {
                self.hits_dealt.push(damage);
            }
            fn shvestky_active(&self) -> bool {
                false
            }
            fn shvestky_human_boxing(&mut self) {}
            fn create_crash_model(
                &mut self,
                _: Option<FrameKey>,
                _: [f32; 3],
                _: [f32; 3],
                _: f32,
            ) {
            }
            fn break_glass(&mut self, _: Option<FrameKey>, _: [f32; 3], _: &str, _: bool) {}
            fn generate_debris(&mut self, _: [f32; 3], _: i32, _: f32, _: f32, _: f32) {
                self.debris += 1;
            }
            fn play_shoot_sound(&mut self, sound_id: i32, _: [f32; 3]) {
                self.sounds.push(sound_id);
            }
        }
        let mut human = HumanState::construct(seed());
        human
            .inventory
            .set_right_hand(HumanInventoryItem::from_weapon_parts(
                GAMEITEM_BASEBALL_BAT,
                0,
                14,
            ));
        human.fire_action = FireActionTable::Custom;
        human.fire_step = 0;
        human.fire_time = 0;
        human.runtime.striking = true;
        human.runtime.num_strike_frames = 1;
        human.strike_index = -1;
        human.runtime.ratio_time = 100;
        human.runtime.shots = 4.0;
        human.runtime.hits = 2.0;
        let mut mock = AiMock::default();
        human.ai(25, &mut mock);
        assert_eq!(mock.reloaded, 1);
        assert!(!human.reloading);
        assert!(!human.runtime.striking);
        assert_eq!(human.runtime.hit_ratio, 0.5);
        // Backstab with baseball bat deals target_energy + 1.0 and plays SOUND_STRIKE_BACK
        assert_eq!(mock.hits_dealt, vec![101.0]);
        assert_eq!(mock.sounds, vec![SOUND_STRIKE_BACK]);
    }

    #[test]
    // GAME 0x572b80 (RVA 0x172b80) C_human::Update
    fn rva_172b80_update_ramps_velocity_turns_dir_and_triggers_death_settle() {
        #[derive(Default)]
        struct UpdMock {
            movements: usize,
            recompiles: usize,
            dyn_colls: usize,
            guard_anims: Vec<String>,
        }
        impl HumanUpdateBackend for UpdMock {
            fn is_player(&self) -> bool {
                false
            }
            fn call_ai(&mut self, _: u32) {}
            fn call_shooting(&mut self) {}
            fn call_movement(&mut self, _: u32) {
                self.movements += 1;
            }
            fn call_tick_weapon_effect(&mut self, _: u32) {}
            fn call_person_anim(&mut self, _: f32, _: bool, _: bool) {}
            fn call_intern_use_car(&mut self, _: bool) {}
            fn call_intern_use_railway(&mut self, _: bool) {}
            fn call_pose_set_pose_normal(&mut self, _: [f32; 3]) {}
            fn call_pose_interpolate(&mut self, _: u32) {}
            fn call_update_dyn_coll(&mut self) {
                self.dyn_colls += 1;
            }
            fn call_process_death_pos(&mut self, _: u32) {}
            fn call_recompile_death_pos(&mut self) {
                self.recompiles += 1;
            }
            fn dead_body_extern_ai_update(&mut self, _: u32, _: u32) {}
            fn game_time(&self) -> u32 {
                1000
            }
            fn ai_loc_update(&mut self) {}
            fn actor_is_car(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn car_is_formula(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
                true
            }
            fn car_seat_pos(&self, _: ActorReferenceId, _: i32) -> [f32; 3] {
                [0.0; 3]
            }
            fn car_seat_change_apply(&mut self, _: ActorReferenceId, _: i32, _: bool) {}
            fn play_extended_anim(&mut self, name: &str, _: f32, _: f32, _: bool) -> bool {
                self.guard_anims.push(name.to_string());
                true
            }
            fn anim_machine_is_active(&self) -> bool {
                false
            }
            fn anim_machine_is_blocking(&self) -> bool {
                false
            }
            fn anim_machine_is_ext_on(&self) -> bool {
                false
            }
            fn anim_machine_tick(&mut self, _: u32) -> u32 {
                0
            }
            fn anim_machine_active_anim_time(&self) -> (u32, u32) {
                (0, 0)
            }
            fn anim_machine_anim_index(&self) -> i32 {
                0
            }
            fn anim_machine_tracks(&self) -> (i32, i32, bool) {
                (-1, -1, false)
            }
            fn anim_machine_add_track_offset(&mut self, _: [f32; 3]) {}
            fn shvestky_active(&self) -> bool {
                false
            }
            fn shvestky_car_steal(&mut self, _: bool, _: bool) {}
            fn frame_tick(&mut self, _: u32) {}
            fn frame_world_pos(&self) -> [f32; 3] {
                [0.0; 3]
            }
            fn frame_world_dir(&self) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn base_frame_world_pos(&self) -> Option<[f32; 3]> {
                None
            }
            fn scene_set_frame_sector_pos(&mut self, _: [f32; 3]) {}
            fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
            fn frame_set_pos_update(&mut self, _: [f32; 3]) {}
            fn set_weapon_model_on(&mut self, _: ModelKey, _: bool) {}
            fn rnd(&mut self, _: u32) -> u32 {
                0
            }
            fn game_effects_option(&self) -> u32 {
                OPTION_HIGH as u32
            }
            fn add_blood(&mut self, _: [f32; 3], _: [f32; 3], _: f32, _: i32, _: bool) {}
            fn look_frame_world_pos(&self, _: FrameReferenceId) -> [f32; 3] {
                [0.0; 3]
            }
            fn test_move_coll(&mut self, from: [f32; 3], _: [f32; 3], _: bool) -> (bool, [f32; 3]) {
                (false, from)
            }
        }
        let mut human = HumanState::construct(seed());
        human.velocity = [0.0, 0.0, 2.0];
        human.dir = [0.0, 0.0, 1.0];
        human.turn_speed = std::f32::consts::FRAC_PI_2;
        human.weapon_kind = WEAPON_KIND_KNIFE;
        human.aimed = true;
        human.runtime.dead = true;
        let mut mock = UpdMock::default();
        human.update(100, &mut mock);
        assert!((human.runtime.velocity_ramp - 0.4).abs() < 1e-4);
        assert!(human.guarding);
        assert_eq!(mock.guard_anims, vec!["boj HPT nuz kryt.i3d"]);
        assert_eq!(mock.movements, 1);
        assert_eq!(mock.dyn_colls, 1);
        assert_eq!(mock.recompiles, 1);
    }

    #[test]
    // GAME 0x573e50 (RVA 0x173e50) C_human::PersonAnim
    fn rva_173e50_person_anim_applies_stance_anim_set_walk_half_and_track() {
        #[derive(Default)]
        struct AnimMock {
            played: Vec<(String, f32, Option<[f32; 3]>)>,
            land_heights: Vec<f32>,
        }
        impl HumanCollisionProbe for AnimMock {
            fn test_line_v(
                &mut self,
                from: [f32; 3],
                _: [f32; 3],
                _: u32,
                _: u32,
            ) -> Option<CollisionLineHit> {
                Some(CollisionLineHit {
                    pos: [from[0], -0.5, from[2]],
                    normal: [0.0, 1.0, 0.0],
                    material: 0,
                })
            }
        }
        impl HumanPersonAnimBackend for AnimMock {
            fn is_player(&self) -> bool {
                false
            }
            fn rnd(&mut self, _: u32) -> u32 {
                10
            }
            fn repair_weapon_position(&mut self) {}
            fn camera_pop_mode_and_clear_car(&mut self) {}
            fn activate_colls(&mut self, _: i32) {}
            fn change_dead_anim(&mut self) {}
            fn lookup_anim_name(&self, anim_id: i32) -> Option<String> {
                match anim_id {
                    id if id == (ANIM_SET_SMG | ANIM_ENM_KLID_WALK) => {
                        Some("enm klid sap walk?.i3d".into())
                    }
                    ANIM_JUMP1 => Some("jump1.i3d".into()),
                    _ => None,
                }
            }
            fn anim_machine_set_anim(
                &mut self,
                name: &str,
                _: bool,
                start: f32,
                scale: Option<[f32; 3]>,
                _: u32,
            ) -> i32 {
                self.played.push((name.to_string(), start, scale));
                if name == "jump1.i3d" {
                    1
                } else {
                    -1
                }
            }
            fn anim_machine_del_extended_anim(&mut self, _: f32) {}
            fn anim_machine_set_land_height(&mut self, h: f32) {
                self.land_heights.push(h);
            }
            fn anim_machine_active_anim_time(&self) -> (u32, u32) {
                (0, 600)
            }
            fn get_placement_from_tck(&self, _: &str) -> Option<([f32; 3], [f32; 3])> {
                Some(([0.0, 0.0, -2.0], [0.0, 0.0, 1.0]))
            }
            fn frame_world_matrix(&self) -> [[f32; 4]; 4] {
                mat4_identity()
            }
        }
        let mut human = HumanState::construct(seed());
        human.weapon_kind = WEAPON_KIND_SMG;
        human.aimed = false;
        human.runtime.anim_set = HUMAN_ANIMSET_CALM;
        human.runtime.anim_left = true;
        human.runtime.human_flags = HUMANF_WALK_HALF;
        human.next_anim_id = ANIM_WALK1;
        let mut mock = AnimMock::default();
        human.person_anim(0.0, true, false, &mut mock);
        assert_eq!(human.anim_id, ANIM_SET_SMG | ANIM_ENM_KLID_WALK);
        assert_eq!(mock.played[0].0, "enm klid sap walkL.i3d");
        assert_eq!(mock.played[0].1, 0.5);

        // Tracked jump arms track_test and computes land_height from .tck
        human.runtime.anim_set = 0;
        human.next_anim_id = ANIM_JUMP1;
        human.person_anim(0.0, false, true, &mut mock);
        assert_eq!(human.action_state, HUMAN_ACTION_TRACK);
        assert_eq!(human.runtime.track_test, 1);
        assert_eq!(mock.land_heights, vec![-0.5]);
    }

    #[test]
    // GAME 0x5762a0 (RVA 0x1762a0) C_human::Hit
    fn rva_1762a0_hit_applies_headshot_multiplier_kills_and_respects_invulnerability() {
        #[derive(Default)]
        struct HitMock {
            cheats: u32,
            is_player: bool,
            score_deltas: Vec<i32>,
            drops: usize,
            screams: Vec<u32>,
            hpt_anims: Vec<i32>,
            tick: u32,
            render: u32,
        }
        impl HumanHitInCarBackend for HitMock {
            fn actor_is_entity(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn actor_cb_hit_info(&mut self, _: ActorReferenceId, _: i32, _: f32) {}
            fn car_set_driver_killed(&mut self, _: ActorReferenceId, _: bool) {}
            fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
                true
            }
            fn person_anim(&mut self, _: f32, _: bool, _: bool) {}
            fn anim_machine_active_anim_time(&self) -> (u32, u32) {
                (0, 500)
            }
            fn is_score_on(&self) -> bool {
                true
            }
            fn is_hit_by_player(&self, _: ActorReferenceId) -> bool {
                true
            }
            fn add_score(&mut self, delta: i32) {
                self.score_deltas.push(delta);
            }
            fn inventory_truncate(&mut self) {}
            fn rnd(&mut self, _: u32) -> u32 {
                1
            }
            fn new_scream(&mut self, voice_id: u32) {
                self.screams.push(voice_id);
            }
            fn player_set_wingman_lives(&mut self, _: i32, _: i32) {}
        }
        impl HumanHitBackend for HitMock {
            fn is_self(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn is_player(&self) -> bool {
                self.is_player
            }
            fn is_entity(&self) -> bool {
                !self.is_player
            }
            fn racing_damage_enabled(&self) -> bool {
                true
            }
            fn game_cheats(&self) -> u32 {
                self.cheats
            }
            fn actor_is_player(&self, _: ActorReferenceId) -> bool {
                true
            }
            fn actor_is_car(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn actor_is_railway(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn entity_set_event_hit_from_player(&mut self) {}
            fn call_death(&mut self) {}
            fn clear_indicator_flags(&mut self, _: u32) {}
            fn do_fucking_box_drop(&mut self) {}
            fn do_dead_body_drop(&mut self) {}
            fn anim_machine_del_extended_anim(&mut self, _: f32) {}
            fn reset_weapon_effects(&mut self) {}
            fn change_weapon_model(&mut self) {}
            fn set_weapon_model_on(&mut self, _: ModelKey, _: bool) {}
            fn stop_3d_sound(&mut self, _: i32, _: bool, _: f32) {}
            fn shvestky_car_steal(&mut self, _: bool, _: bool) {}
            fn camera_enable_free_look(&mut self, _: bool, _: bool) {}
            fn anim_machine_track(&self) -> i32 {
                -1
            }
            fn anim_machine_tick(&mut self, _: u32) {}
            fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
            fn frame_set_dir_update(&mut self, _: [f32; 3]) {}
            fn call_intern_use_car(&mut self, _: bool) {}
            fn call_intern_use_railway(&mut self, _: bool) {}
            fn particles_option(&self) -> u32 {
                OPTION_HIGH as u32
            }
            fn game_effects_option(&self) -> u32 {
                OPTION_HIGH as u32
            }
            fn create_particle(&mut self, _: u32, _: [f32; 3], _: [f32; 3], _: bool) {}
            fn attacker_weapon_close_range(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                [0.0; 3]
            }
            fn frame_world_dir(&self) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn actor_world_pos(&self, _: ActorReferenceId) -> [f32; 3] {
                [0.0, 0.0, 10.0]
            }
            fn add_blood_splash(&mut self, _: i32, _: i32, _: i32) {}
            fn rnd_float(&mut self) -> f32 {
                0.5
            }
            fn add_blood(&mut self, _: [f32; 3], _: [f32; 3], _: f32, _: i32, _: bool) {}
            fn actor_inc_hits(&mut self, _: ActorReferenceId) {}
            fn death_human_talk(&mut self) {}
            fn do_weapon_drop(&mut self) {
                self.drops += 1;
            }
            fn free_hand(&mut self) {}
            fn ff_hit(&mut self, _: f32, _: f32) {}
            fn tick_count(&self) -> u32 {
                self.tick
            }
            fn render_number(&self) -> u32 {
                self.render
            }
            fn call_recompile_death_pos(&mut self) {}
            fn call_movement(&mut self, _: u32) {}
            fn play_hpt_extended_anim(&mut self, anim_id: i32) {
                self.hpt_anims.push(anim_id);
            }
            fn model_set_active_anim_time(&mut self, _: u32) {}
        }
        let mut human = HumanState::construct(seed());
        human.alive = true;
        human.dir = [0.0, 0.0, 1.0];
        human.score_bonus = true;
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 100.0f32.to_bits());
        let mut invuln = HitMock {
            cheats: GAMEF_INVULNERABLE,
            is_player: true,
            tick: 500,
            render: 1,
            ..Default::default()
        };
        assert!(!human.hit(
            HIT_SHOT,
            [0.0, 0.0, -1.0],
            [0.0; 3],
            [0.0; 3],
            80.0,
            Some(ActorReferenceId::from_existing(1)),
            HIT_PART_HEAD,
            &mut invuln
        ));

        let mut mock = HitMock {
            tick: 500,
            render: 1,
            ..Default::default()
        };
        assert!(human.hit(
            HIT_SHOT,
            [0.0, 0.0, -1.0],
            [0.0; 3],
            [0.0; 3],
            70.0,
            Some(ActorReferenceId::from_existing(1)),
            HIT_PART_HEAD,
            &mut mock
        ));
        // 70 * 1.5 = 105 > 100 => killed by shot + 500 bonus
        assert!(!human.alive);
        assert!(human.killed_by_shot);
        assert_eq!(mock.score_deltas, vec![500]);
        assert_eq!(mock.drops, 1);
        assert_eq!(mock.screams, vec![VOICE_DEATH + 1]);
    }

    #[test]
    // GAME 0x578290 (RVA 0x178290) C_human::HitInCar
    fn rva_178290_hit_in_car_kills_driver_selects_anim_and_updates_wingman() {
        #[derive(Default)]
        struct InCarMock {
            driver_killed: bool,
            truncated: usize,
            wingman: Vec<(i32, i32)>,
        }
        impl HumanHitInCarBackend for InCarMock {
            fn actor_is_entity(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn actor_cb_hit_info(&mut self, _: ActorReferenceId, _: i32, _: f32) {}
            fn car_set_driver_killed(&mut self, _: ActorReferenceId, killed: bool) {
                self.driver_killed = killed;
            }
            fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
                true
            }
            fn person_anim(&mut self, _: f32, _: bool, _: bool) {}
            fn anim_machine_active_anim_time(&self) -> (u32, u32) {
                (0, 900)
            }
            fn is_score_on(&self) -> bool {
                false
            }
            fn is_hit_by_player(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn add_score(&mut self, _: i32) {}
            fn inventory_truncate(&mut self) {
                self.truncated += 1;
            }
            fn rnd(&mut self, _: u32) -> u32 {
                0
            }
            fn new_scream(&mut self, _: u32) {}
            fn player_set_wingman_lives(&mut self, w: i32, l: i32) {
                self.wingman.push((w, l));
            }
        }
        let mut human = HumanState::construct(seed());
        human.alive = true;
        human.car = Some(ActorReferenceId::from_existing(3));
        human.seat = 0;
        human.wingman = 0;
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 10.0f32.to_bits());
        let mut mock = InCarMock::default();
        assert!(human.hit_in_car(
            HIT_SHOT,
            [0.0; 3],
            [0.0; 3],
            [0.0; 3],
            15.0,
            None,
            HIT_PART_BODY,
            &mut mock
        ));
        assert!(!human.alive);
        assert!(mock.driver_killed);
        assert_eq!(human.next_anim_id, ANIM_SMRT_AUTO_RIDIC01);
        assert_eq!(human.action_state, HUMAN_ACTION_DEAD);
        assert_eq!(human.runtime.dead_time, 900);
        assert_eq!(mock.truncated, 1);
        assert_eq!(mock.wingman, vec![(0, 0)]);
    }

    #[test]
    // GAME 0x5784a0 (RVA 0x1784a0) C_human::Collision
    fn rva_1784a0_collision_dispatches_fast_car_hit_side_jump_and_wagon_lethal() {
        #[derive(Default)]
        struct CollMock {
            hits: Vec<(i32, f32)>,
            side_jumps: usize,
            run_over_sounds: usize,
            police_kills: usize,
        }
        impl HumanCollisionProbe for CollMock {
            fn test_line_v(
                &mut self,
                _: [f32; 3],
                _: [f32; 3],
                _: u32,
                _: u32,
            ) -> Option<CollisionLineHit> {
                None
            }
        }
        impl HumanCollisionBackend for CollMock {
            fn anim_machine_track(&self) -> i32 {
                -1
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                [0.0; 3]
            }
            fn actor_world_pos(&self, _: ActorReferenceId) -> [f32; 3] {
                [2.0, 0.0, 0.0]
            }
            fn test_col_hierarchy(
                &mut self,
                _: [f32; 3],
                _: [f32; 3],
                _: ActorReferenceId,
            ) -> Option<f32> {
                None
            }
            fn frame_set_pos_update(&mut self, _: [f32; 3]) {}
            fn call_hit(
                &mut self,
                hit_type: i32,
                _: [f32; 3],
                _: [f32; 3],
                _: [f32; 3],
                damage: f32,
                _: ActorReferenceId,
            ) {
                self.hits.push((hit_type, damage));
            }
            fn do_side_jump(&mut self, _: [f32; 3], _: [f32; 3]) {
                self.side_jumps += 1;
            }
            fn game_sounds_option(&self) -> u32 {
                OPTION_HIGH as u32
            }
            fn play_3d_sound(&mut self, sound_id: u32, _: [f32; 3]) {
                if sound_id == SOUND_RUN_OVER {
                    self.run_over_sounds += 1;
                }
            }
            fn shvestky_active(&self) -> bool {
                true
            }
            fn car_driver(&self, _: ActorReferenceId) -> Option<ActorReferenceId> {
                Some(ActorReferenceId::from_existing(1))
            }
            fn shvestky_next_na_sracky(&mut self, _: Option<ActorReferenceId>) {
                self.police_kills += 1;
            }
        }
        let mut human = HumanState::construct(seed());
        human.alive = false;
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 80.0f32.to_bits());
        let mut mock = CollMock::default();
        // Slow car => side jump
        assert!(!human.collision(
            Some(ActorReferenceId::from_existing(5)),
            ACTOR_CAR,
            [0.0; 3],
            [2.0, 0.0, 0.0],
            [0.0; 3],
            0.0,
            &mut mock
        ));
        assert_eq!(mock.side_jumps, 1);
        assert_eq!(mock.police_kills, 1);
        // Fast car (speed 8.0 -> 5.5 -> >5.0 plays SOUND_RUN_OVER, damage 5.5*4.2=23.1)
        assert!(!human.collision(
            Some(ActorReferenceId::from_existing(5)),
            ACTOR_CAR,
            [0.0; 3],
            [8.0, 0.0, 0.0],
            [0.0; 3],
            0.0,
            &mut mock
        ));
        assert_eq!(mock.hits[0].0, HIT_CAR);
        assert!((mock.hits[0].1 - 23.1).abs() < 1e-3);
        assert_eq!(mock.run_over_sounds, 1);
        // Fast wagon => instant lethal (energy + 1.0) * 4.2
        assert!(!human.collision(
            Some(ActorReferenceId::from_existing(6)),
            ACTOR_WAGON,
            [0.0; 3],
            [4.0, 0.0, 0.0],
            [0.0; 3],
            0.0,
            &mut mock
        ));
        assert_eq!(mock.hits[1].0, HIT_EXPLOSION);
        assert!((mock.hits[1].1 - 81.0 * 4.2).abs() < 1e-2);
    }
    #[test]
    // GAME 0x5878d0 (RVA 0x1878d0) C_human::_intern_ForceDeath
    fn rva_1878d0_intern_force_death_kills_plays_last_frame_and_spawns_blood() {
        #[derive(Default)]
        struct DeathRec {
            played: Vec<String>,
            disabled: Vec<bool>,
            death_calls: usize,
            act_states: Vec<i32>,
            pose_valid: Vec<bool>,
            truncated: usize,
            dropped: usize,
            blood: Vec<([f32; 3], [f32; 3])>,
        }
        impl HumanForceDeathBackend for DeathRec {
            fn rnd(&mut self, max: u32) -> u32 {
                if max == 9 {
                    4
                } else {
                    2
                }
            }
            fn rnd_float(&mut self) -> f32 {
                0.5
            }
            fn lookup_anim_name(&self, anim_id: i32) -> Option<String> {
                Some(format!("death_{anim_id}.i3d"))
            }
            fn play_anim_to_last_frame(&mut self, anim_name: &str) {
                self.played.push(anim_name.to_string());
            }
            fn set_anim_machine_disabled(&mut self, disabled: bool) {
                self.disabled.push(disabled);
            }
            fn call_death(&mut self) {
                self.death_calls += 1;
            }
            fn set_act_state(&mut self, state: i32) {
                self.act_states.push(state);
            }
            fn pose_validate(&mut self, valid: bool) {
                self.pose_valid.push(valid);
            }
            fn inventory_truncate(&mut self) {
                self.truncated += 1;
            }
            fn do_weapon_drop(&mut self) {
                self.dropped += 1;
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                [5.0, 1.0, 2.0]
            }
            fn game_effects_level(&self) -> u32 {
                OPTION_MEDIUM
            }
            fn add_blood(
                &mut self,
                pos: [f32; 3],
                dir: [f32; 3],
                _size: f32,
                _kind: i32,
                _flag: bool,
            ) {
                self.blood.push((pos, dir));
            }
        }
        let mut human = HumanState::construct(seed());
        human.alive = true;
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 100.0f32.to_bits());
        let mut rec = DeathRec::default();
        human.intern_force_death(&mut rec);
        assert_eq!(human.anim_id, ANIM_SMRT_STOJ_ZADA_A + 4);
        assert_eq!(human.next_anim_id, ANIM_SMRT_STOJ_ZADA_A + 4);
        assert!(!human.alive);
        assert!(human.runtime.dead);
        assert_eq!(
            human
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY),
            0.0
        );
        assert_eq!(
            rec.played,
            vec![format!("death_{}.i3d", ANIM_SMRT_STOJ_ZADA_A + 4)]
        );
        assert_eq!(rec.disabled, vec![true]);
        assert_eq!(rec.death_calls, 1);
        assert_eq!(rec.act_states, vec![ACTSTATE_NONE]);
        assert_eq!(rec.pose_valid, vec![false]);
        assert_eq!(rec.truncated, 1);
        assert_eq!(rec.dropped, 1);
        assert_eq!(rec.blood.len(), 3);
        assert_eq!(rec.blood[0].0, [5.0, 2.0, 2.0]);
    }
    #[test]
    // GAME 0x588b40 (RVA 0x188b40) C_human::_intern_ThrowMeFromCar
    fn rva_188b40_intern_throw_me_from_car_selects_anim_and_land_height() {
        #[derive(Default)]
        struct ThrowRec {
            power_zeroed: bool,
            brake_zeroed: bool,
            door_lock_ms: u32,
            land_heights: Vec<f32>,
            cleared_ind: u32,
            free_look_off: bool,
            dead_ticks: usize,
        }
        impl HumanThrowFromCarBackend for ThrowRec {
            fn set_car_power(&mut self, power: f32, _flag: bool) {
                self.power_zeroed = power == 0.0;
            }
            fn set_car_brake(&mut self, brake: f32) {
                self.brake_zeroed = brake == 0.0;
            }
            fn shvestky_drive_car_none(&mut self) {}
            fn set_car_owner_none(&mut self, _seat: i32, _mass: f32) {}
            fn set_car_door_lock_time(&mut self, time_ms: u32) {
                self.door_lock_ms = time_ms;
            }
            fn set_frame_pos_dir_update(&mut self, _pos: [f32; 3], _dir: [f32; 3]) {}
            fn link_frame_to_primary_sector(&mut self, _flags: u32) {}
            fn set_frame_sector_pos_from_base(&mut self) {}
            fn activate_colls(&mut self, _mode: i32) {}
            fn add_dead_human_for_tick(&mut self) {
                self.dead_ticks += 1;
            }
            fn lookup_anim_name(&self, _anim_id: i32) -> Option<String> {
                Some("VyhozFrontL.i3d".to_string())
            }
            fn get_tck_end_point(&self, tck_name: &str, _start_pos: [f32; 3]) -> [f32; 3] {
                assert_eq!(tck_name, "VyhozFrontL.tck");
                [0.0, 2.0, 0.0]
            }
            fn set_land_height(&mut self, height: f32) {
                self.land_heights.push(height);
            }
            fn clear_indicator_flags(&mut self, mask: u32) {
                self.cleared_ind |= mask;
            }
            fn camera_set_car_none(&mut self) {}
            fn set_car_free_look(&mut self, on: bool) {
                self.free_look_off = !on;
            }
            fn camera_enable_free_look(&mut self, _enable: bool, _flag: bool) {}
            fn police_human_car_exit(&mut self, _car: Option<ActorReferenceId>) {}
            fn inventory_set_in_car_false_dropped(&mut self) -> Vec<HumanInventoryItem> {
                Vec::new()
            }
            fn drop_out_items(&mut self, _items: &[HumanInventoryItem]) {}
            fn change_weapon_model(&mut self) {}
        }
        let mut human = HumanState::construct(seed());
        human.car = Some(ActorReferenceId::from_existing(7));
        human.seat = 0;
        human.alive = true;
        human.aimed = true;
        let ctx = ThrowFromCarContext {
            is_car: true,
            seat_valid: true,
            seat_right: false,
            seat_front: true,
            car_matrix: mat4_identity(),
            frame_local_pos: [1.0, 0.5, 2.0],
            frame_local_dir: [0.0, 0.0, 1.0],
            frame_world_matrix_after: mat4_identity(),
            shvestky_active: false,
            game_initialized: true,
            is_player: true,
        };
        let mut coll = MockCollisionProbe {
            line_v_hit: Some(CollisionLineHit {
                pos: [0.0, 0.5, 0.0],
                normal: [0.0, 1.0, 0.0],
                material: 0,
            }),
            ..Default::default()
        };
        let mut rec = ThrowRec::default();
        human.intern_throw_me_from_car(&ctx, &mut coll, &mut rec);
        assert_eq!(human.car, None);
        assert_eq!(human.using_car, Some(ActorReferenceId::from_existing(7)));
        assert_eq!(human.next_anim_id, ANIM_VYHOZ_FRONT_L);
        assert_eq!(human.vehicle_action, HUMAN_VEHICLE_CAR_THROWN_OUT);
        assert!(rec.power_zeroed && rec.brake_zeroed);
        assert_eq!(rec.door_lock_ms, 2500);
        assert!(rec.free_look_off);
        assert!(!human.aimed);
        assert_eq!(rec.land_heights, vec![-1.5]);

        // Dead passenger back-right -> ANIM_VYHOZ_MRT_BACK_R and dead tick queued
        human.car = Some(ActorReferenceId::from_existing(8));
        human.seat = 3;
        human.alive = false;
        let ctx_dead = ThrowFromCarContext {
            seat_right: true,
            seat_front: false,
            is_player: false,
            ..ctx
        };
        human.intern_throw_me_from_car(&ctx_dead, &mut coll, &mut rec);
        assert_eq!(human.next_anim_id, ANIM_VYHOZ_MRT_BACK_R);
        assert_eq!(rec.dead_ticks, 1);
    }
    #[test]
    // GAME 0x58ac90 (RVA 0x18ac90) C_human::Activate
    fn rva_18ac90_activate_resets_state_and_snaps_to_ground() {
        #[derive(Default)]
        struct ActRec {
            frame_on: Vec<bool>,
            init_anim: usize,
            pose_valid: Vec<bool>,
            lightness_added: usize,
        }
        impl HumanActivateBackend for ActRec {
            fn actor_id(&self) -> u32 {
                77
            }
            fn set_frame_on(&mut self, on: bool) {
                self.frame_on.push(on);
            }
            fn frame_pos(&self) -> [f32; 3] {
                [10.0, 5.0, 20.0]
            }
            fn frame_dir(&self) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn init_anim_machine(&mut self) {
                self.init_anim += 1;
            }
            fn create_dyn_colls(&mut self) -> Vec<HumanDynCollId> {
                vec![HumanDynCollId(1), HumanDynCollId(2)]
            }
            fn add_human_shadow(&mut self) -> Option<FrameKey> {
                Some(FrameKey(55))
            }
            fn change_weapon_model(&mut self) {}
            fn pose_validate(&mut self, valid: bool) {
                self.pose_valid.push(valid);
            }
            fn lightness_add(&mut self, _dir: [f32; 3]) {
                self.lightness_added += 1;
            }
        }
        let mut human = HumanState::construct(seed());
        human.base_frame = Some(FrameReferenceId::from_existing(2));
        human.runtime.dead = true;
        human.alive = false;
        human.crouching = true;
        human.drowned = true;
        human.runtime.move_anims.push(MoveAnimSlot {
            id: 1,
            name: "x".to_string(),
        });
        let mut coll = MockCollisionProbe {
            line_v_hit: Some(CollisionLineHit {
                pos: [10.0, 3.25, 20.0],
                normal: [0.0, 1.0, 0.0],
                material: 7,
            }),
            ..Default::default()
        };
        let mut rec = ActRec::default();
        human.activate(&mut coll, &mut rec);
        assert!(human.alive);
        assert!(!human.runtime.dead);
        assert_eq!(human.runtime.act_state, ACTSTATE_ACTIVE);
        assert_eq!(human.action_state, HUMAN_ACTION_STAND);
        assert_eq!(human.next_anim_id, ANIM_BREATH01A);
        assert_eq!(human.runtime.dead_time, 1500);
        assert_eq!(human.tilt, 0.5);
        assert_eq!(human.runtime.pos, [10.0, 3.25, 20.0]);
        assert_eq!(human.runtime.ground_material, 7);
        assert!(human.runtime.move_anims.is_empty());
        assert_eq!(human.current_properties, human.properties);
        assert_eq!(human.runtime.loc.unwrap().actor, 77);
        assert_eq!(human.runtime.blob_log.last, -1);
        assert_eq!(rec.frame_on, vec![true]);
        assert_eq!(rec.pose_valid, vec![true]);
        assert_eq!(rec.lightness_added, 1);
    }
    #[test]
    // GAME 0x58b330 (RVA 0x18b330) C_human::Deactivate
    fn rva_18b330_deactivate_tears_down_model_shadow_poses_and_weapons() {
        #[derive(Default)]
        struct DeactRec {
            frame_on: Vec<bool>,
            del_uo: Vec<usize>,
            restored: Vec<String>,
            lightness_del: usize,
            shadow_del: usize,
            stop_anims: usize,
            erase_colls: usize,
            reset_weapons: usize,
            released_clips: Vec<FrameKey>,
        }
        impl HumanDeactivateBackend for DeactRec {
            fn set_frame_on(&mut self, on: bool) {
                self.frame_on.push(on);
            }
            fn del_using_object(&mut self, slot: usize) {
                self.del_uo.push(slot);
            }
            fn restore_orig_model(&mut self, orig_model: &str) {
                self.restored.push(orig_model.to_string());
            }
            fn lightness_del(&mut self) {
                self.lightness_del += 1;
            }
            fn del_human_shadow(&mut self) {
                self.shadow_del += 1;
            }
            fn stop_anims(&mut self) {
                self.stop_anims += 1;
            }
            fn erase_dyn_colls(&mut self) {
                self.erase_colls += 1;
            }
            fn reset_weapon_effects(&mut self) {
                self.reset_weapons += 1;
            }
            fn unlink_and_release_hand_clip(&mut self, clip: FrameKey) {
                self.released_clips.push(clip);
            }
        }
        let mut human = HumanState::construct(seed());
        human.base_frame = Some(FrameReferenceId::from_existing(1));
        human.runtime.orig_model = Some("tommy.i3d".to_string());
        human.runtime.hand_clip = Some(FrameKey(33));
        human.car = Some(ActorReferenceId::from_existing(5));
        human.reload_effects = true;
        let mut rec = DeactRec::default();
        human.deactivate(&mut rec);
        assert_eq!(rec.frame_on, vec![false]);
        assert_eq!(rec.del_uo, vec![0, 1]);
        assert_eq!(rec.restored, vec!["tommy.i3d"]);
        assert_eq!(human.runtime.orig_model, None);
        assert_eq!(rec.lightness_del, 1);
        assert_eq!(rec.shadow_del, 1);
        assert_eq!(rec.stop_anims, 1);
        assert_eq!(rec.erase_colls, 1);
        assert_eq!(rec.reset_weapons, 1);
        assert_eq!(rec.released_clips, vec![FrameKey(33)]);
        assert!(!human.reload_effects);
        assert_eq!(human.car, None);
        assert_eq!(human.using_car, None);
        assert_eq!(
            human.runtime.pose_flags & (HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW),
            HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW
        );
    }
    #[test]
    // GAME 0x58d020 (RVA 0x18d020) C_human::FreeHand
    fn rva_18d020_free_hand_drops_hand_models_and_hides_failed_physics() {
        #[derive(Default)]
        struct FreeRec {
            holstered: Vec<bool>,
            placed: Vec<FrameKey>,
            hidden: Vec<FrameKey>,
        }
        impl HumanFreeHandBackend for FreeRec {
            fn do_holster(&mut self, requires_carry_drop: bool) {
                self.holstered.push(requires_carry_drop);
            }
            fn hand_child_models(&self, child_name: &str) -> Vec<FrameKey> {
                match child_name {
                    "r_hand" => vec![FrameKey(1), FrameKey(2)],
                    "l_hand" => vec![FrameKey(3)],
                    _ => Vec::new(),
                }
            }
            fn add_frame_placement(&mut self, frame: FrameKey) {
                self.placed.push(frame);
            }
            fn link_to_primary_sector(&mut self, _frame: FrameKey, _flags: u32) {}
            fn set_frame_sector(&mut self, _frame: FrameKey) {}
            fn init_public_physics(
                &mut self,
                frame: FrameKey,
                weight: f32,
                friction: f32,
                velocity: [f32; 3],
                coll_flags: u32,
            ) -> bool {
                assert_eq!(weight, 5.0);
                assert_eq!(friction, 0.45);
                assert_eq!(velocity, [0.0, -0.1, 0.0]);
                assert_eq!(coll_flags, DYNCOLLF_DROPPED);
                frame != FrameKey(2)
            }
            fn set_frame_on(&mut self, frame: FrameKey, on: bool) {
                if !on {
                    self.hidden.push(frame);
                }
            }
        }
        let mut human = HumanState::construct(seed());
        human.set_carrying_box(true);
        let mut rec = FreeRec::default();
        assert_eq!(human.free_hand(&mut rec), 3);
        assert_eq!(rec.holstered, vec![true]);
        // r_hand rev = [2, 1], l_hand rev = [3], then loop rev -> [3, 1, 2]
        assert_eq!(rec.placed, vec![FrameKey(3), FrameKey(1), FrameKey(2)]);
        assert_eq!(rec.hidden, vec![FrameKey(2)]);
    }
    #[test]
    // GAME 0x58d2c0 (RVA 0x18d2c0) C_human::StartWeaponEffect & 0x58da70 TickWeaponEffect
    fn rva_18d2c0_18da70_weapon_effects_start_and_tick_all_weapons() {
        #[derive(Default)]
        struct WepRec {
            dropped_clips: Vec<WeaponClipDropSpec>,
            released_clips: Vec<FrameKey>,
            sounds_on: Vec<SoundKey>,
            cartridges: usize,
            new_clip_poses: Vec<NewHandClipPose>,
            rots: Vec<(FrameKey, [f32; 4])>,
            poss: Vec<(FrameKey, [f32; 3])>,
        }
        impl HumanStartWeaponEffectBackend for WepRec {
            fn find_weapon_child(&self, name: &str) -> Option<(FrameKey, bool)> {
                match name {
                    "cylinder" => Some((FrameKey(10), false)),
                    "clip" => Some((FrameKey(11), true)),
                    "zaver1" => Some((FrameKey(12), false)),
                    "foregrip" => Some((FrameKey(13), false)),
                    "hlavne" => Some((FrameKey(14), false)),
                    _ => None,
                }
            }
            fn set_frame_on(&mut self, _frame: FrameKey, _on: bool) {}
            fn spawn_dropped_clip(&mut self, spec: WeaponClipDropSpec) -> bool {
                self.dropped_clips.push(spec);
                true
            }
            fn unlink_and_release_hand_clip(&mut self, clip: FrameKey) {
                self.released_clips.push(clip);
            }
            fn set_sound_on(&mut self, sound: SoundKey, on: bool) {
                if on {
                    self.sounds_on.push(sound);
                }
            }
            fn frame_matrix_row1(&self, _frame: FrameKey) -> [f32; 3] {
                [0.0, 1.0, 0.0]
            }
            fn new_cartridge(&mut self, _frame: FrameKey, dir: [f32; 3], f1: bool, f2: bool) {
                assert!((dir[1] - 0.1).abs() < 1e-6);
                assert!(!f1 && f2);
                self.cartridges += 1;
            }
            fn create_left_hand_clip(
                &mut self,
                _source_clip: FrameKey,
                _left_hand: Option<FrameKey>,
                pose: NewHandClipPose,
            ) -> Option<FrameKey> {
                self.new_clip_poses.push(pose);
                Some(FrameKey(99))
            }
        }
        impl HumanTickWeaponEffectBackend for WepRec {
            fn set_frame_rot_and_update(&mut self, frame: FrameKey, rot: [f32; 4]) {
                self.rots.push((frame, rot));
            }
            fn set_frame_pos_and_update(&mut self, frame: FrameKey, pos: [f32; 3]) {
                self.poss.push((frame, pos));
            }
        }
        let mut human = HumanState::construct(seed());
        let mut rec = WepRec::default();

        // Colt 1911: clip drop sets clip_out=1, second OPEN is ignored, NEW_CLIP attaches hand_clip,
        // SHOT cycles 0..1..2 and resets step to 0.
        human
            .inventory
            .set_right_hand(HumanInventoryItem::from_weapon_parts(9, 7, 14));
        human.start_weapon_effect(WEAPON_EFFECT_OPEN, &mut rec);
        assert_eq!(rec.dropped_clips.len(), 1);
        assert_eq!(human.inventory.right_hand().clip_out(), 1);
        human.start_weapon_effect(WEAPON_EFFECT_OPEN, &mut rec);
        assert_eq!(rec.dropped_clips.len(), 1);

        human.start_weapon_effect(WEAPON_EFFECT_NEW_CLIP, &mut rec);
        assert_eq!(human.runtime.hand_clip, Some(FrameKey(99)));
        human.start_weapon_effect(WEAPON_EFFECT_CLOSE, &mut rec);
        assert_eq!(rec.released_clips, vec![FrameKey(99)]);
        assert_eq!(human.runtime.effect_step, WEAPON_EFFECT_CLOSE);
        human.tick_weapon_effect(100, &mut rec);
        assert_eq!(human.runtime.effect_step, 0);
        assert_eq!(rec.poss.last().unwrap().1, [0.0, 0.0, 0.0]);

        human.start_weapon_effect(WEAPON_EFFECT_SHOT, &mut rec);
        human.tick_weapon_effect(50, &mut rec); // step clamped to 1.0 -> z = -0.04
        assert!((rec.poss.last().unwrap().1[2] - (-0.04)).abs() < 1e-6);
        human.tick_weapon_effect(50, &mut rec); // reaches 2.0 -> z = 0.0, step = 0
        assert_eq!(human.runtime.effect_step, 0);
        assert!((rec.poss.last().unwrap().1[2]).abs() < 1e-6);

        // Revolver shells & cylinder open
        human
            .inventory
            .set_right_hand(HumanInventoryItem::from_weapon_parts(
                GAMEITEM_SW_MAGNUM,
                6,
                12,
            ));
        human.start_weapon_effect(WEAPON_EFFECT_SHELLS, &mut rec);
        assert_eq!(rec.cartridges, 6);
        human.start_weapon_effect(WEAPON_EFFECT_OPEN, &mut rec);
        human.tick_weapon_effect(100, &mut rec);
        assert_eq!(human.runtime.effect_step, 0);
        assert_eq!(rec.rots.len(), 1);

        // Shotgun pump: both foregrip move and pump sound
        human.runtime.pump_sound = Some(test_sound_key(50));
        human
            .inventory
            .set_right_hand(HumanInventoryItem::from_weapon_parts(11, 5, 10));
        human.start_weapon_effect(WEAPON_EFFECT_PUMP, &mut rec);
        assert_eq!(rec.sounds_on, vec![test_sound_key(50)]);
        human.tick_weapon_effect(100, &mut rec); // effect_pos=1.0 -> z = -0.1
        assert!((rec.poss.last().unwrap().1[2] - (-0.1)).abs() < 1e-6);
        human.tick_weapon_effect(100, &mut rec); // effect_pos=2.0 -> z = 0.0, step=0
        assert_eq!(human.runtime.effect_step, 0);
    }
    #[test]
    // GAME 0x58a5a0 (RVA 0x18a5a0) C_human::EineMeineKleineAutoInLuft
    fn rva_18a5a0_eine_meine_burns_and_kills_seated_human() {
        #[derive(Default)]
        struct ExpRec {
            linked_wreck: Option<ActorReferenceId>,
            talk: usize,
            models: Vec<(String, bool)>,
            death: usize,
            wingman_lives: Vec<(i32, i32)>,
            player_lives: Vec<i32>,
            played: Vec<String>,
        }
        impl HumanCarExplosionBackend for ExpRec {
            fn link_frame_to_wreck(&mut self, wreck: ActorReferenceId) {
                self.linked_wreck = Some(wreck);
            }
            fn death_human_talk(&mut self) {
                self.talk += 1;
            }
            fn intern_change_model(&mut self, model_name: &str, restore: bool) {
                self.models.push((model_name.to_string(), restore));
            }
            fn set_anim_machine_disabled(&mut self, _disabled: bool) {}
            fn call_death(&mut self) {
                self.death += 1;
            }
            fn set_act_state(&mut self, _state: i32) {}
            fn player_set_wingman_lives(&mut self, wingman: i32, lives: i32) {
                self.wingman_lives.push((wingman, lives));
            }
            fn lookup_anim_name(&self, anim_id: i32) -> Option<String> {
                Some(format!("car_death_{anim_id}.i3d"))
            }
            fn play_anim_to_last_frame(&mut self, anim_name: &str) {
                self.played.push(anim_name.to_string());
            }
            fn player_set_lives(&mut self, lives: i32) {
                self.player_lives.push(lives);
            }
        }
        let mut human = HumanState::construct(seed());
        human.car = Some(ActorReferenceId::from_existing(10));
        human.seat = 0;
        human.alive = true;
        human.wingman = 2;
        let ctx = CarExplosionContext {
            in_car_is_car: true,
            wreck_actor: ActorReferenceId::from_existing(99),
            wreck_has_frame: true,
            seat_left: true,
            is_player: true,
        };
        let mut rec = ExpRec::default();
        human.eine_meine_kleine_auto_in_luft(&ctx, &mut rec);
        assert_eq!(human.car, Some(ActorReferenceId::from_existing(99)));
        assert_eq!(rec.linked_wreck, Some(ActorReferenceId::from_existing(99)));
        assert_eq!(rec.models, vec![("ohorelec01.i3d".to_string(), false)]);
        assert!(!human.alive);
        assert_eq!(human.action_state, HUMAN_ACTION_DEAD);
        assert_eq!(human.next_anim_id, ANIM_SMRT_AUTO_RIDIC01);
        assert_eq!(rec.wingman_lives, vec![(2, 0)]);
        assert_eq!(rec.player_lives, vec![0]);
    }
    #[test]
    // GAME 0x587190 (RVA 0x187190) C_human::_intern_ChangeModel
    fn rva_187190_intern_change_model_preserves_orig_and_rebuilds_handles() {
        #[derive(Default)]
        struct ModelRec {
            open_ok: bool,
            invalidated_actor: usize,
            restored_player: usize,
            detached_poses: Vec<String>,
            created_poses: Vec<String>,
            created_colls: usize,
            changed_weapon: usize,
        }
        impl HumanChangeModelBackend for ModelRec {
            fn has_frame(&self) -> bool {
                true
            }
            fn frame_is_model(&self) -> bool {
                true
            }
            fn current_model_filename(&self) -> String {
                "models\\Tommy.i3d".to_string()
            }
            fn is_player(&self) -> bool {
                true
            }
            fn is_entity(&self) -> bool {
                false
            }
            fn invalidate_actor(&mut self, _flag: bool) {
                self.invalidated_actor += 1;
            }
            fn restore_player_pointer(&mut self) {
                self.restored_player += 1;
            }
            fn del_human_shadow(&mut self) {}
            fn stop_anims(&mut self) {}
            fn erase_dyn_colls(&mut self) {}
            fn detach_and_release_pose(&mut self, bone_name: &str, _pose: PoseId) {
                self.detached_poses.push(bone_name.to_string());
            }
            fn find_child_frame(&self, name: &str) -> Option<FrameKey> {
                match name {
                    "base" => Some(FrameKey(10)),
                    "notify" => Some(FrameKey(11)),
                    "gun1" => Some(FrameKey(12)),
                    "l_hand" => Some(FrameKey(13)),
                    _ => None,
                }
            }
            fn clear_notify_callback(&mut self, _notify: FrameKey) {}
            fn install_notify_callback(&mut self, _notify: FrameKey) {}
            fn release_frame(&mut self, _frame: FrameKey) {}
            fn disable_and_link_target(&mut self, _target: FrameReferenceId) {}
            fn stop_model_animation_0(&mut self) {}
            fn lightness_del(&mut self) {}
            fn invalidate_frame(&mut self) {}
            fn open_model(&mut self, _name: &str) -> bool {
                self.open_ok
            }
            fn player_intern_change_model(&mut self) {}
            fn entity_invalidate_self(&mut self) {}
            fn find_target_frame(&self, _name: &str) -> Option<FrameReferenceId> {
                None
            }
            fn set_target_frame_on(&mut self, _target: FrameReferenceId, _on: bool) {}
            fn clear_projector_flags_on_visual_children(&mut self) {}
            fn init_anim_machine(&mut self) {}
            fn create_and_set_pose(&mut self, bone_name: &str) -> Option<PoseId> {
                self.created_poses.push(bone_name.to_string());
                Some(PoseId(1))
            }
            fn create_dyn_colls(&mut self) {
                self.created_colls += 1;
            }
            fn add_human_shadow(&mut self) -> Option<FrameKey> {
                Some(FrameKey(77))
            }
            fn create_hand_target(&mut self, hand: FrameKey) -> Option<FrameKey> {
                Some(FrameKey(hand.0 + 100))
            }
            fn lightness_add(&mut self, _dir: [f32; 3]) {}
            fn change_weapon_model(&mut self) {
                self.changed_weapon += 1;
            }
        }
        let mut human = HumanState::construct(seed());
        human.alive = true;
        human.runtime.poses = [Some(PoseId(1)), Some(PoseId(2)), Some(PoseId(3))];
        let mut rec = ModelRec {
            open_ok: true,
            ..Default::default()
        };
        assert!(human.intern_change_model("ohorelec01.i3d", false, &mut rec));
        assert_eq!(human.runtime.orig_model.as_deref(), Some("Tommy.i3d"));
        assert_eq!(rec.invalidated_actor, 1);
        assert_eq!(rec.restored_player, 1);
        assert_eq!(rec.detached_poses, vec!["back1", "back2", "neck"]);
        assert_eq!(rec.created_poses, vec!["back1", "back2", "neck"]);
        assert_eq!(rec.created_colls, 1);
        assert_eq!(rec.changed_weapon, 1);
        assert_eq!(human.runtime.right_hand, Some(FrameKey(12)));
        assert_eq!(human.runtime.right_hand_target, Some(FrameKey(112)));
        // gun2 missing -> fell back to l_hand
        assert_eq!(human.runtime.left_hand, Some(FrameKey(13)));
        assert_eq!(human.runtime.left_hand_target, None);
        assert!(human.runtime.cutscene_channel_0);
        assert_eq!(human.runtime.cutscene_blend, 1.0);
    }
    #[test]
    // GAME 0x582180 (RVA 0x182180) C_human::Use_Actor
    fn rva_182180_use_actor_dispatches_door_turnout_car_and_railway() {
        #[derive(Default)]
        struct UseRec {
            door_states: Vec<i32>,
            turnout_starts: usize,
            sniper_off: usize,
            skip_door_notes: Vec<i32>,
            climbs: usize,
            vyblik: usize,
            can_drop_seats: Vec<i32>,
            locked_rails: Vec<ActorReferenceId>,
        }
        impl HumanUseActorBackend for UseRec {
            fn is_player(&self) -> bool {
                true
            }
            fn is_entity(&self) -> bool {
                false
            }
            fn game_initialized(&self) -> bool {
                true
            }
            fn shvestky_active(&self) -> bool {
                false
            }
            fn player_is_manual_gearing(&self) -> bool {
                false
            }
            fn set_door_state(&mut self, state: i32, _f1: bool, _f2: bool) {
                self.door_states.push(state);
            }
            fn turnout_start(&mut self) {
                self.turnout_starts += 1;
            }
            fn player_set_sniper_mode(&mut self, on: bool) {
                if !on {
                    self.sniper_off += 1;
                }
            }
            fn clear_indicator_flags(&mut self, _mask: u32) {}
            fn can_enter_to_car(&mut self, _car: ActorReferenceId, _seat: i32) -> bool {
                true
            }
            fn get_seat_property(
                &self,
                _car: ActorReferenceId,
                _seat: i32,
            ) -> Option<CarSeatProperties> {
                Some(CarSeatProperties {
                    right: false,
                    front: true,
                    big: false,
                    door_open: true,
                })
            }
            fn claim_traffic_car(&mut self, car: ActorReferenceId) -> Option<ActorReferenceId> {
                Some(car)
            }
            fn open_car_door(&mut self, _car: ActorReferenceId, _seat: i32, _r: f32, _f: bool) {}
            fn shvestky_dezo_car(&mut self, _car: ActorReferenceId) {}
            fn shvestky_rename_police_car(&mut self, _car: ActorReferenceId) {}
            fn car_is_formula(&self, _car: ActorReferenceId) -> bool {
                false
            }
            fn get_placement_from_tck(
                &self,
                _car: ActorReferenceId,
                _seat: i32,
                _anim_id: i32,
            ) -> Option<([f32; 3], [f32; 3])> {
                Some(([1.0, 0.0, 2.0], [0.0, 0.0, 1.0]))
            }
            fn player_in_taxi(&mut self, _car: Option<ActorReferenceId>) {}
            fn console_add_car_name(&mut self, _car: ActorReferenceId, _color: u32) {}
            fn traffic_vyfun(&mut self, _car: ActorReferenceId) {}
            fn pose_interpolate_1000(&mut self) {}
            fn deactivate_colls(&mut self, _keep_upper: bool) {}
            fn set_frame_pos_dir_update(&mut self, _pos: [f32; 3], _dir: [f32; 3]) {}
            fn shift_animation_skip_door(&mut self, note: i32) {
                self.skip_door_notes.push(note);
            }
            fn set_land_height(&mut self, _height: f32, _snap: bool) {}
            fn set_car_owner(&mut self, _car: ActorReferenceId, _s: i32, _occ: bool, _m: f32) {}
            fn lock_vehicle(&mut self, _car: ActorReferenceId, _locked: bool) {}
            fn set_enter_protect1(&mut self, _car: ActorReferenceId, _s: i32, _p: bool) {}
            fn del_human_shadow(&mut self) {}
            fn player_enter_car_hooks(&mut self, _car: ActorReferenceId) {}
            fn inventory_set_in_car(&mut self, _in_car: bool) {}
            fn car_is_seat_left(&self, _car: ActorReferenceId, _seat: i32) -> bool {
                true
            }
            fn change_weapon_model(&mut self) {}
            fn set_weapon_model_on(&mut self, _key: ModelKey, _on: bool) {}
            fn set_auto_gearing(&mut self, _car: ActorReferenceId, _auto: bool) {}
            fn shvestky_drive_car(&mut self, _car: Option<ActorReferenceId>) {}
            fn on_high_bridge(&self) -> bool {
                false
            }
            fn set_car_free_look(&mut self, _on: bool) {}
            fn camera_enable_free_look(&mut self, _enable: bool, _flag: bool) {}
            fn try_zasrate_lezeni(&mut self) -> bool {
                false
            }
            fn can_drop_out_from_car(&mut self, seat_override: i32) -> bool {
                self.can_drop_seats.contains(&seat_override)
            }
            fn set_car_engine_on(&mut self, _car: ActorReferenceId, _on: bool, _imm: bool) {}
            fn set_car_door_lock_time(&mut self, _car: ActorReferenceId, _time_ms: u32) {}
            fn police_human_car_exit(&mut self, _car: ActorReferenceId) {}
            fn car_matrix(&self, _car: ActorReferenceId) -> [[f32; 4]; 4] {
                mat4_identity()
            }
            fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]) {
                ([0.0; 3], [0.0, 0.0, 1.0])
            }
            fn frame_world_matrix(&self) -> [[f32; 4]; 4] {
                mat4_identity()
            }
            fn link_frame_to_primary_sector(&mut self, _flags: u32) {}
            fn set_frame_sector_pos_from_base(&mut self) {}
            fn activate_colls(&mut self, _mode: i32) {}
            fn lookup_anim_name(&self, _anim_id: i32) -> Option<String> {
                None
            }
            fn get_tck_end_point(&self, _tck_name: &str, start_pos: [f32; 3]) -> [f32; 3] {
                start_pos
            }
            fn camera_leze_do_toyoty(&mut self, _on: bool) {}
            fn car_num_seats(&self, _car: ActorReferenceId) -> i32 {
                2
            }
            fn car_seat_occupied(&self, _car: ActorReferenceId, _seat: i32) -> bool {
                false
            }
            fn do_climb_in_car_lr(&mut self) {
                self.climbs += 1;
            }
            fn call_zasrate_vybliknuti(&mut self) {
                self.vyblik += 1;
            }
            fn railway_get_entry(
                &self,
                _rail: ActorReferenceId,
            ) -> Option<([f32; 3], [f32; 3], i32)> {
                Some(([3.0, 0.0, 4.0], [0.0, 5.0, 1.0], 2))
            }
            fn railway_lock(&mut self, rail: ActorReferenceId) {
                self.locked_rails.push(rail);
            }
        }
        let mut human = HumanState::construct(seed());
        let mut coll = MockCollisionProbe::default();
        let mut rec = UseRec::default();

        // Door closed -> OPENING
        human.use_actor(
            UseActorTarget::Door {
                state: DOOR_STATE_CLOSED,
            },
            0,
            0,
            0,
            &mut coll,
            &mut rec,
        );
        assert_eq!(rec.door_states, vec![DOOR_STATE_OPENING]);

        // Turnout
        human.use_actor(UseActorTarget::Turnout, 0, 0, 0, &mut coll, &mut rec);
        assert_eq!(rec.turnout_starts, 1);

        // Car IN with open door skips door note
        let car_id = ActorReferenceId::from_existing(15);
        human.use_actor(
            UseActorTarget::Car {
                actor: Some(car_id),
                current_car_is_car: false,
            },
            HUMAN_USE_IN,
            0,
            1,
            &mut coll,
            &mut rec,
        );
        assert_eq!(human.using_car, Some(car_id));
        assert_eq!(human.vehicle_action, HUMAN_VEHICLE_CAR_IN);
        assert_eq!(human.runtime.next_car_action, 1);
        assert_eq!(rec.skip_door_notes, vec![NOTE_SKIP_DOOR]);

        // Car OUT blocked on seat 0, free on seat 1 -> climb over + GET_OUT
        human.car = Some(car_id);
        human.seat = 0;
        rec.can_drop_seats = vec![1];
        human.use_actor(
            UseActorTarget::Car {
                actor: Some(car_id),
                current_car_is_car: true,
            },
            HUMAN_USE_OUT,
            0,
            0,
            &mut coll,
            &mut rec,
        );
        assert_eq!(rec.climbs, 1);
        assert_eq!(human.runtime.next_car_action, HUMAN_CAR_ACTION_GET_OUT);

        // Railway metro IN sets WAIT 800ms and WALK1
        let rail_id = ActorReferenceId::from_existing(22);
        human.use_actor(
            UseActorTarget::Railway {
                actor: rail_id,
                is_metro: true,
            },
            HUMAN_USE_IN,
            0,
            0,
            &mut coll,
            &mut rec,
        );
        assert_eq!(human.wagon, 2);
        assert_eq!(human.next_anim_id, ANIM_WALK1);
        assert_eq!(human.action_state, HUMAN_ACTION_WAIT);
        assert_eq!(human.runtime.action_time, 800);
        assert_eq!(human.vehicle_action, HUMAN_VEHICLE_RAILWAY_IN);
        assert_eq!(rec.locked_rails, vec![rail_id]);
    }
    #[test]
    // GAME 0x58bf30 (RVA 0x18bf30) SettleOnGround
    fn rva_18bf30_settle_on_ground_averages_height_and_aligns_normal() {
        assert_eq!(SETTLE_ON_GROUND_ENTRY, 0x58bf30);
        let mut frame = DeathFrameState {
            pos: [0.0, 2.0, 0.0],
            world_pos: [0.0, 2.0, 0.0],
            dir: [0.0, 0.0, 1.0],
            frm_flags: FRMFLAGS_WMAT_VALID | FRMFLAGS_ROT_VALID,
            ..Default::default()
        };
        let mut coll = MockCollisionProbe {
            line_v_hit: Some(CollisionLineHit {
                pos: [0.0, 0.5, 0.0],
                normal: [0.0, 1.0, 0.0],
                material: 0,
            }),
            ..Default::default()
        };
        let pts = [[0.0, 0.2, 0.0], [0.0, 0.4, 1.0]];
        settle_on_ground(&mut frame, &pts, &mut coll);
        assert!(frame.updated);
        // Each point: hit.y (0.5) - world_y (pts[i].y) + pts[i].y = 0.5 -> mean height = 0.5
        assert!((frame.pos[1] - 2.5).abs() < 1e-5);
        assert_eq!(frame.frm_flags & FRMFLAGS_UPDATE, FRMFLAGS_UPDATE);
        assert_eq!(frame.frm_flags & FRMFLAGS_MAT_VALID, FRMFLAGS_MAT_VALID);
        assert_eq!(frame.frm_flags & FRMFLAGS_WMAT_VALID, 0);
    }
    #[test]
    // GAME 0x58c980 (RVA 0x18c980) SlideOffEdge
    fn rva_18c980_slide_off_edge_handles_supported_floating_and_overhang() {
        assert_eq!(SLIDE_OFF_EDGE_ENTRY, 0x58c980);
        // Supported on all three -> returns false
        let mut frame = DeathFrameState::default();
        let mut all_ground = MockCollisionProbe {
            line_v_hit: Some(CollisionLineHit {
                pos: [0.0, -0.1, 0.0],
                normal: [0.0, 1.0, 0.0],
                material: 0,
            }),
            ..Default::default()
        };
        assert!(!slide_off_edge(
            &mut frame,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            &mut all_ground,
        ));

        // Floating above ground at y = -4.0 -> lowers by 4.0
        struct FloatProbe;
        impl HumanCollisionProbe for FloatProbe {
            fn test_line_v(
                &mut self,
                from: [f32; 3],
                dir: [f32; 3],
                _dyn_flags: u32,
                _flags2: u32,
            ) -> Option<CollisionLineHit> {
                if dir[1] < -1.0 {
                    Some(CollisionLineHit {
                        pos: [from[0], -4.0, from[2]],
                        normal: [0.0, 1.0, 0.0],
                        material: 0,
                    })
                } else {
                    None
                }
            }
        }
        let mut float_frame = DeathFrameState {
            pos: [0.0, 10.0, 0.0],
            ..Default::default()
        };
        assert!(slide_off_edge(
            &mut float_frame,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            &mut FloatProbe,
        ));
        assert!((float_frame.pos[1] - 6.0).abs() < 1e-5);
        assert!(float_frame.updated);

        // Overhang: only neck supported -> shifts along neck - feet = [0, 0, 2]
        struct OverhangProbe;
        impl HumanCollisionProbe for OverhangProbe {
            fn test_line_v(
                &mut self,
                from: [f32; 3],
                _dir: [f32; 3],
                _dyn_flags: u32,
                _flags2: u32,
            ) -> Option<CollisionLineHit> {
                if from[2] > 0.5 {
                    Some(CollisionLineHit {
                        pos: from,
                        normal: [0.0, 1.0, 0.0],
                        material: 0,
                    })
                } else {
                    None
                }
            }
        }
        let mut over_frame = DeathFrameState::default();
        assert!(slide_off_edge(
            &mut over_frame,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            &mut OverhangProbe,
        ));
        assert_eq!(over_frame.pos, [0.0, 0.0, 2.0]);
    }
    #[test]
    // GAME 0x56d130 (RVA 0x16d130) human_notify_callback
    fn rva_16d130_human_notify_callback_dispatches_steps_doors_weapons_and_screams() {
        #[derive(Default)]
        struct NotifyMock {
            game_time: u32,
            offences: i32,
            emitted: usize,
            tracks: usize,
            doors: Vec<f32>,
            effects: Vec<i32>,
            screams: Vec<u32>,
            grenades: Vec<i32>,
        }
        impl HumanNotifyBackend for NotifyMock {
            fn has_frame(&self) -> bool {
                true
            }
            fn actor_type(&self) -> u32 {
                ACTOR_PLAYER
            }
            fn game_time(&self) -> u32 {
                self.game_time
            }
            fn game_sounds_option(&self) -> u32 {
                OPTION_HIGH as u32
            }
            fn particles_option(&self) -> u32 {
                OPTION_HIGH as u32
            }
            fn camera_world_pos(&self) -> [f32; 3] {
                [0.0, 0.0, 0.0]
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                [0.0, 0.0, 5.0]
            }
            fn frame_world_dir(&self) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn notify_frame_world_pos(&self) -> [f32; 3] {
                [0.0, 0.0, 5.0]
            }
            fn material_step_sound(&self, _: u8) -> u32 {
                12
            }
            fn sound_is_playing(&self, _: SoundKey) -> bool {
                false
            }
            fn sound_set_on(&mut self, _: SoundKey, _: bool, _: bool) {}
            fn sound_construct(&mut self, _: SoundKey, _: u32) -> bool {
                true
            }
            fn sound_set_volume(&mut self, _: SoundKey, _: f32) {}
            fn sound_set_pos_and_update(&mut self, _: SoundKey, _: [f32; 3]) {}
            fn sound_arena_emit(&mut self, _: [f32; 3], _: f32, _: f32, _: i32) {
                self.emitted += 1;
            }
            fn child_world_pos(&self, _: &str) -> Option<[f32; 3]> {
                Some([0.0, 0.0, 5.0])
            }
            fn create_track_effect(
                &mut self,
                _: [f32; 3],
                _: [f32; 3],
                _: [f32; 3],
                _: [f32; 3],
                _: u8,
                _: f32,
            ) {
                self.tracks += 1;
            }
            fn play_3d_sound(&mut self, _: u32, _: [f32; 3], _: f32) {}
            fn do_snd_car_door(&self) -> bool {
                true
            }
            fn actor_is_car(&self, _: ActorReferenceId) -> bool {
                true
            }
            fn car_is_formula(&self, _: ActorReferenceId) -> bool {
                false
            }
            fn open_car_door(&mut self, _: ActorReferenceId, _: i32, ratio: f32, _: bool) {
                self.doors.push(ratio);
            }
            fn target_add_weapon(&mut self, _: FrameKey, _: Option<ModelKey>) {}
            fn target_delete_weapon(&mut self, _: FrameKey, _: Option<ModelKey>) {}
            fn link_weapon_to_left_hand(&mut self, _: ModelKey, _: Option<FrameKey>, _: u32) {}
            fn reset_and_link_weapon_to_right_hand(&mut self, _: ModelKey, _: Option<FrameKey>) {}
            fn change_weapon_model(&mut self) {}
            fn strike_frame_world_pos(&self, _: usize) -> [f32; 3] {
                [1.0, 2.0, 3.0]
            }
            fn right_hand_weapon_sound_id(&self) -> u32 {
                7
            }
            fn weapon_model_world_pos(&self, _: ModelKey) -> [f32; 3] {
                [0.0, 1.0, 0.0]
            }
            fn spawn_thrown_grenade(&mut self, kind: i32, _: [f32; 3], _: [f32; 3]) {
                self.grenades.push(kind);
            }
            fn remove_right_hand_item(&mut self) {}
            fn anim_machine_stage_blending(&self) -> (bool, f32) {
                (true, 1.0)
            }
            fn anim_machine_set_blend(&mut self, _: f32) {}
            fn start_weapon_effect(&mut self, effect: i32) {
                self.effects.push(effect);
            }
            fn create_particle(&mut self, _: u32, _: [f32; 3], _: [f32; 3]) {}
            fn police_offence_count(&self) -> i32 {
                self.offences
            }
            fn new_scream(&mut self, voice_id: u32) {
                self.screams.push(voice_id);
            }
        }
        let mut human = HumanState::construct(seed());
        human.runtime.step_sound = Some(SoundKey::for_test(
            FrameKey(1),
            FrameReferenceId::from_existing(1),
        ));
        human.track_steps = 2;
        human.track_steps_max = 10;
        human.using_car = Some(ActorReferenceId::from_existing(5));
        human.runtime.weapon_model = Some(ModelKey(FrameKey(2)));
        human.runtime.throw_dir = [0.0, 0.0, 10.0];
        human
            .inventory
            .set_right_hand(HumanInventoryItem::from_weapon_parts(
                GAMEITEM_GRENADE as u16,
                1,
                0,
            ));
        let mut mock = NotifyMock {
            game_time: 1000,
            offences: 3,
            ..Default::default()
        };
        assert_eq!(
            human_notify_callback(Some(&mut human), 0, NOTE_STEP_R, 0, &mut mock),
            0
        );
        // Cooldown <= 300 ms suppresses second step
        mock.game_time = 1200;
        assert_eq!(
            human_notify_callback(Some(&mut human), 0, NOTE_STEP_L, 0, &mut mock),
            0
        );
        assert_eq!(mock.emitted, 1);
        assert_eq!(mock.tracks, 1);
        assert_eq!(human.track_steps, 1);

        human_notify_callback(Some(&mut human), 0, NOTE_DOOR_OPEN, 0, &mut mock);
        human_notify_callback(Some(&mut human), 0, NOTE_DOOR_CLOSE, 0, &mut mock);
        assert_eq!(mock.doors, vec![1.0, 0.0]);

        human_notify_callback(Some(&mut human), 0, NOTE_FIRE_HOLD, 0, &mut mock);
        assert!(human.fire_held && human.note_fire);
        human_notify_callback(Some(&mut human), 0, NOTE_FIRE_RELEASE, 0, &mut mock);
        assert!(!human.fire_held && !human.note_fire);

        human_notify_callback(Some(&mut human), 0, WEAPON_EFFECT_PUMP as u32, 0, &mut mock);
        assert_eq!(mock.effects, vec![WEAPON_EFFECT_PUMP]);

        human_notify_callback(Some(&mut human), 0, NOTE_THROW, 0, &mut mock);
        assert_eq!(mock.grenades, vec![NEWGRENADE_GRENADE]);

        human_notify_callback(Some(&mut human), 0, NOTE_POLICE_SCREAM_1, 0, &mut mock);
        human_notify_callback(Some(&mut human), 0, NOTE_POLICE_SCREAM_2, 0, &mut mock);
        human_notify_callback(Some(&mut human), 0, NOTE_SCREAM_88, 0, &mut mock);
        assert_eq!(
            mock.screams,
            vec![
                VOICE_POLICE_SCREAM1_OFFENCES3,
                VOICE_POLICE_SCREAM2_OFFENCES2,
                VOICE_UNKNOWN_88
            ]
        );
    }
    #[test]
    // GAME 0x58d270 (RVA 0x18d270) C_human::BezZasobnikuWeaponEffect (mafia-re
    // 113b5b6 game/actors/C_human.cpp:9660): only ids 9-10 hide a present
    // visual clip; missing or non-visual clips stay untouched.
    fn clip_gate_rva_18d270_hides_only_ranged_visual_clip() {
        assert!(clip_hidden_without_mag(9, true, true));
        assert!(clip_hidden_without_mag(10, true, true));
        assert!(!clip_hidden_without_mag(8, true, true));
        assert!(!clip_hidden_without_mag(11, true, true));
        assert!(!clip_hidden_without_mag(9, false, true));
        assert!(!clip_hidden_without_mag(9, true, false));
        assert!(!clip_hidden_without_mag(0, false, false));
    }
    #[test]
    // GAME 0x58e210 (RVA 0x18e210) C_human::FakeWeaponEffect (mafia-re 113b5b6
    // game/actors/C_human.cpp:10061-10070): only the Colt 1911 (id 9) with a
    // present slide repositions it to (0, 0, -0.04); other ids, a missing
    // slide and the trailing bool leave the frame alone.
    fn colt_slide_rva_18e210_shifts_only_present_colt_slide() {
        assert_eq!(
            colt_slide_recoil_shift(GAMEITEM_COLT_1911, true),
            Some([0.0, 0.0, -0.04])
        );
        assert_eq!(colt_slide_recoil_shift(GAMEITEM_COLT_1911, false), None);
        assert_eq!(colt_slide_recoil_shift(10, true), None);
        assert_eq!(colt_slide_recoil_shift(0, false), None);
    }
    #[test]
    // GAME 0x587d70 (RVA 0x187d70) C_human::Do_ThrowCocotFromCar (mafia-re
    // 113b5b6 game/actors/C_human.cpp:8199-8228): the side vector from the car
    // direction (negated on the seat-side flag, normalized) plus the door
    // offset table over (door flag, seat).
    fn cocot_door_rva_187d70_selects_side_and_offset() {
        let front = throw_cocot_door_placement([0.0, 0.0, 1.0], false, true, 1);
        assert_eq!(front.side, [1.0, 0.0, 0.0]);
        assert_eq!(front.offset, [1.581, 0.0, 0.251]);
        let flipped = throw_cocot_door_placement([0.0, 0.0, 1.0], true, true, 3);
        assert_eq!(flipped.side, [-1.0, 0.0, 0.0]);
        assert_eq!(flipped.offset, [1.581, 0.0, 0.251]);
        let rear = throw_cocot_door_placement([1.0, 0.0, 0.0], false, true, 2);
        assert_eq!(rear.side, [0.0, 0.0, -1.0]);
        assert_eq!(rear.offset, [-1.2517, 0.0, -0.6723]);
        let plain = throw_cocot_door_placement([0.0, 0.0, 1.0], false, false, 1);
        assert_eq!(plain.offset, [1.343, 0.0, 1.148]);
        let other = throw_cocot_door_placement([0.0, 0.0, 1.0], true, false, 0);
        assert_eq!(other.side, [-1.0, 0.0, 0.0]);
        assert_eq!(other.offset, [-1.364, 0.0, 0.231]);
    }
    #[test]
    // GAME 0x5801f0 (RVA 0x1801f0) high-bridge scan (mafia-re 113b5b6
    // game/actors/C_human.cpp:6261-6276): outside the car nothing matches; in
    // the car the reverse-scan first bridge within 100 units of kind 3-5 wins.
    fn high_bridge_rva_1801f0_matches_reverse_in_range_kind() {
        let near = BridgeCandidate {
            position: [3.0, 0.0, 4.0],
            kind: 4,
        };
        let far = BridgeCandidate {
            position: [1000.0, 0.0, 0.0],
            kind: 4,
        };
        let wrong_kind = BridgeCandidate {
            position: [3.0, 0.0, 4.0],
            kind: 6,
        };
        assert_eq!(
            find_nearby_high_bridge([0.0, 0.0, 0.0], false, &[near]),
            None
        );
        assert_eq!(
            find_nearby_high_bridge([0.0, 0.0, 0.0], true, &[far, wrong_kind]),
            None
        );
        assert_eq!(
            find_nearby_high_bridge([0.0, 0.0, 0.0], true, &[near, far]),
            Some(0)
        );
        // Reverse scan: the later slice entry wins over the earlier one.
        assert_eq!(
            find_nearby_high_bridge([0.0, 0.0, 0.0], true, &[near, near]),
            Some(1)
        );
        // Squared distance is strict: exactly 100 units out is no match.
        let edge = BridgeCandidate {
            position: [100.0, 0.0, 0.0],
            kind: 3,
        };
        assert_eq!(
            find_nearby_high_bridge([0.0, 0.0, 0.0], true, &[edge]),
            None
        );
    }
    #[test]
    // GAME 0x57dd00 (RVA 0x17dd00) C_human::ChangeAnim (mafia-re 113b5b6
    // game/actors/C_human.cpp:5509-5537): case-insensitive table lookup,
    // swap-remove of the matching slot, optional replacement staging, and the
    // animation id zeroed in every arm.
    fn change_anim_rva_17dd00_replaces_case_insensitive_slot() {
        let table = [(5, "walk1.i3d"), (6, "run1.i3d")];
        let mut slots = vec![
            MoveAnimSlot {
                id: 5,
                name: "old".to_string(),
            },
            MoveAnimSlot {
                id: 7,
                name: "keep".to_string(),
            },
        ];
        let mut anim_id = 42;
        replace_move_anim(
            &table,
            &mut slots,
            "WALK1.I3D",
            Some("walk2.i3d"),
            &mut anim_id,
        );
        assert_eq!(anim_id, 0);
        assert_eq!(
            slots,
            vec![
                MoveAnimSlot {
                    id: 7,
                    name: "keep".to_string(),
                },
                MoveAnimSlot {
                    id: 5,
                    name: "walk2.i3d".to_string(),
                },
            ]
        );
        // Unknown name: no slot touched, id still zeroed.
        replace_move_anim(&table, &mut slots, "nope.i3d", Some("x.i3d"), &mut anim_id);
        assert_eq!(slots.len(), 2);
        // No replacement: the slot is removed without a push.
        let mut anim_id = 9;
        replace_move_anim(&table, &mut slots, "run1.i3d", None, &mut anim_id);
        assert_eq!(anim_id, 0);
        assert_eq!(
            slots,
            vec![
                MoveAnimSlot {
                    id: 7,
                    name: "keep".to_string(),
                },
                MoveAnimSlot {
                    id: 5,
                    name: "walk2.i3d".to_string(),
                },
            ]
        );
    }
    #[test]
    // GAME 0x57e980 (RVA 0x17e980) C_human::RepairWeaponPosition (mafia-re
    // 113b5b6 game/actors/C_human.cpp:5719-5731): the guard chain order is
    // shells, then the fire-table gate, then the displaced latch.
    fn repair_gate_rva_17e980_orders_shells_fire_and_latch() {
        assert_eq!(
            repair_weapon_position_gate(true, true, true),
            RepairWeaponGate::LoadingShells
        );
        assert_eq!(
            repair_weapon_position_gate(false, false, true),
            RepairWeaponGate::FireBusy
        );
        assert_eq!(
            repair_weapon_position_gate(false, true, false),
            RepairWeaponGate::Settled
        );
        assert_eq!(
            repair_weapon_position_gate(false, true, true),
            RepairWeaponGate::Proceed
        );
    }
    #[test]
    // GAME 0x585c60 (RVA 0x185c60) C_human::Do_Holster (mafia-re 113b5b6
    // game/actors/C_human.cpp:7557-7561): a carried box or dead body diverts
    // to the box drop first; free hands run the inventory program.
    fn holster_rva_185c60_diverts_only_while_carrying() {
        let mut human = HumanState::construct(seed());
        assert!(!human.holster_requires_carry_drop());
        human.set_carrying_box(true);
        assert!(human.holster_requires_carry_drop());
        human.set_carrying_box(false);
        human.set_carrying_dead_body(true);
        assert!(human.holster_requires_carry_drop());
    }
    #[test]
    // GAME 0x585d90 (RVA 0x185d90) C_human::Do_WeaponDrop (mafia-re 113b5b6
    // game/actors/C_human.cpp:7583-7592): the box arm wins over the dead-body
    // arm; free hands run the inventory program.
    fn weapon_drop_rva_185d90_selects_carry_arm_in_order() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.weapon_drop_carry_action(), WeaponDropCarry::Inventory);
        human.set_carrying_dead_body(true);
        assert_eq!(
            human.weapon_drop_carry_action(),
            WeaponDropCarry::CarryDeadBodyDrop
        );
        human.set_carrying_box(true);
        assert_eq!(
            human.weapon_drop_carry_action(),
            WeaponDropCarry::CarryBoxDrop
        );
    }
    #[test]
    // GAME 0x56b180 (RVA 0x16b180) C_human::AddToCutscene (mafia-re 113b5b6
    // game/actors/C_human.cpp:42-48): three record kinds of 0x28, 0x2c and
    // 0x38 bytes, verdict true.
    fn add_to_cutscene_rva_16b180_stages_three_kind_sizes() {
        let human = HumanState::construct(seed());
        assert_eq!(human.add_to_cutscene(), ([0x28, 0x2c, 0x38], true));
    }
    #[test]
    // Static C_human::HideLegs (mafia-re 113b5b6
    // game/actors/C_human.h:672-673; working name, no RVA claimed: empty on
    // the PC): hiding or showing touches no state.
    fn hide_legs_working_name_is_empty_noop() {
        HumanState::hide_legs_empty(true);
        HumanState::hide_legs_empty(false);
    }
    #[test]
    // GAME 0x58b690 (RVA 0x18b690) C_human::Do_FuckingBoxDrop (mafia-re 113b5b6
    // game/actors/C_human.cpp:9245-9250): without a box the leaf ends at
    // once; otherwise the staged box-cancel verdict selects the arm.
    fn box_drop_rva_18b690_gates_box_then_cancel() {
        let mut human = HumanState::construct(seed());
        assert_eq!(human.box_drop_after_cancel(false), BoxDropNext::NoBox);
        assert_eq!(human.box_drop_after_cancel(true), BoxDropNext::NoBox);
        human.set_carrying_box(true);
        assert_eq!(human.box_drop_after_cancel(true), BoxDropNext::Cancelled);
        assert_eq!(
            human.box_drop_after_cancel(false),
            BoxDropNext::StageSceneDrop
        );
    }
}

/// Original track-playing action value (mafia-re 113b5b6
/// game/actors/C_human.h:140 HUMAN_ACTION_TRACK 4): written by
/// C_human::Do_PlayAnim when the staged animation has a track.
pub const HUMAN_ACTION_TRACK: i32 = 4;
/// Original car actor kind (mafia-re 113b5b6 game/actors/C_actor.h:21
/// ACTOR_CAR 4): read by the Do_ClimbInCarLR seat gate.
pub const ACTOR_CAR: u32 = 4;
/// Original pistol weapon kind (mafia-re 113b5b6 game/g_material.h:171
/// WEAPON_KIND_PISTOL 1): admitted by the Do_Reload gate.
pub const WEAPON_KIND_PISTOL: u32 = 1;
/// Original submachine-gun weapon kind (mafia-re 113b5b6
/// game/g_material.h:173 WEAPON_KIND_SMG 3, the Thompson and the shotguns):
/// upper bound admitted by the Do_Reload gate.
pub const WEAPON_KIND_SMG: u32 = 3;
/// Original thrown-weapon kind (mafia-re 113b5b6 game/g_material.h:174
/// WEAPON_KIND_THROWN 4, the Molotov cocktail and the grenade): the
/// Do_ThrowGrenade/Do_Shoot thrown path.
pub const WEAPON_KIND_THROWN: u32 = 4;
/// Original knuckleduster kind (mafia-re 113b5b6 game/g_material.h:175
/// WEAPON_KIND_KNUCKLEDUSTER 5, boxes, as the fists): admitted by the
/// Do_Shoot melee arm.
pub const WEAPON_KIND_KNUCKLEDUSTER: u32 = 5;
/// Original knife kind (mafia-re 113b5b6 game/g_material.h:176
/// WEAPON_KIND_KNIFE 6, the knife and the bottle): admitted by the Do_Shoot
/// melee arm.
pub const WEAPON_KIND_KNIFE: u32 = 6;
/// Original bat kind (mafia-re 113b5b6 game/g_material.h:177
/// WEAPON_KIND_BAT 7, the bat, the bar, the crowbar, the board): admitted by
/// the Do_Shoot melee arm.
pub const WEAPON_KIND_BAT: u32 = 7;
/// Original fire-action end marker (mafia-re 113b5b6 game/g_material.h:158
/// FIRE_ACTION_END 3): the Do_Reload gate only runs at the end step.
pub const FIRE_ACTION_END: i32 = 3;
/// Original fire-action reload marker (mafia-re 113b5b6 game/g_material.h:163
/// FIRE_ACTION_RELOAD 1): the Do_Reload scan target.
pub const FIRE_ACTION_RELOAD: i32 = 1;
/// Original pump-shotgun game-item id (mafia-re 113b5b6 game/g_material.h:129
/// GAMEITEM_SHOTGUN 11): reloads a shell at a time.
pub const GAMEITEM_SHOTGUN: i32 = 11;
/// Original Molotov cocktail game-item id (mafia-re 113b5b6
/// game/g_material.h:123 GAMEITEM_MOLOTOV 5): admitted by Do_ThrowGrenade.
pub const GAMEITEM_MOLOTOV: i32 = 5;
/// Original grenade game-item id (mafia-re 113b5b6 game/g_material.h:133
/// GAMEITEM_GRENADE 15): admitted by Do_ThrowGrenade.
pub const GAMEITEM_GRENADE: i32 = 15;
/// Original take-out/put-away weapon program (mafia-re 113b5b6
/// game/actors/C_human.h:316 HUMAN_WEAPON_ON_OFF 0).
pub const HUMAN_WEAPON_ON_OFF: i32 = 0;
/// Original jump-from-stance animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:623 ANIM_JUMP1 0x5f).
pub const ANIM_JUMP1: i32 = 0x5f;
/// Original running-jump animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:625 ANIM_JUMPSTAT 0x61).
pub const ANIM_JUMPSTAT: i32 = 0x61;
/// Original left side-jump animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:626 ANIM_JUMPL1 0x62, "jumpL1.i3d"). Selected by the
/// Do_Jump left-strafe arm without a rifle or SMG; the animation owner stays
/// DEFERRED.
pub const ANIM_JUMPL1: i32 = 0x62;
/// Original right side-jump animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:627 ANIM_JUMPR1 0x63, "jumpR1.i3d"). Selected by the
/// Do_Jump right-strafe arm without a rifle or SMG; the animation owner stays
/// DEFERRED.
pub const ANIM_JUMPR1: i32 = 0x63;
/// Original left side-jump animation id with a rifle or SMG (mafia-re 113b5b6
/// game/actors/C_actor.h:628 ANIM_JUMPL3 0x64, "jumpL3.i3d"). Selected by the
/// Do_Jump left-strafe arm with a rifle or SMG; the animation owner stays
/// DEFERRED.
pub const ANIM_JUMPL3: i32 = 0x64;
/// Original right side-jump animation id with a rifle or SMG (mafia-re 113b5b6
/// game/actors/C_actor.h:629 ANIM_JUMPR3 0x65, "jumpR3.i3d"). Selected by the
/// Do_Jump right-strafe arm with a rifle or SMG; the animation owner stays
/// DEFERRED.
pub const ANIM_JUMPR3: i32 = 0x65;
/// Original low-climb animation id (mafia-re 113b5b6 game/actors/C_actor.h:632
/// ANIM_NA_BEDNU_06M 0x68, "na bednu 06m.i3d"). Selected by the Do_Climb
/// low-wall arm below 0.8 m; the animation owner stays DEFERRED.
pub const ANIM_NA_BEDNU_06M: i32 = 0x68;
/// Original high-climb animation id (mafia-re 113b5b6 game/actors/C_actor.h:633
/// ANIM_NA_BEDNU_1M 0x69, "na bednu 1m.i3d"). Selected by the Do_Climb
/// high-wall arm at or above 0.8 m; the animation owner stays DEFERRED.
pub const ANIM_NA_BEDNU_1M: i32 = 0x69;
/// Original overhand-throw animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:656 ANIM_HOD_VRCHEM_HOD 0xa3): played by
/// Do_ThrowGrenade through the animation owner.
pub const ANIM_HOD_VRCHEM_HOD: i32 = 0xa3;
/// Original side-jump animation ids (mafia-re 113b5b6
/// game/actors/C_actor.h:749-753): Do_SideJump reads the 0x142..=0x149
/// busy window and writes one of the four bases below.
pub const ANIM_USKOK_RIGHT_FRONT: i32 = 0x142;
/// Original side-jump animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:750 ANIM_USKOK_LEFT_BACK 0x144).
pub const ANIM_USKOK_LEFT_BACK: i32 = 0x144;
/// Original side-jump animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:751 ANIM_USKOK_FRONT_LEFT 0x146).
pub const ANIM_USKOK_FRONT_LEFT: i32 = 0x146;
/// Original side-jump animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:752 ANIM_USKOK_BACK_RIGHT 0x148).
pub const ANIM_USKOK_BACK_RIGHT: i32 = 0x148;
/// Original side-jump animation upper bound (mafia-re 113b5b6
/// game/actors/C_actor.h:753 ANIM_USKOK_FRONT_RIGHT 0x149).
pub const ANIM_USKOK_FRONT_RIGHT: i32 = 0x149;
/// Original fists direct-strike base animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:665 ANIM_BOJ_BOX_L_DIRECT 0xb9,
/// "boj box L direct.i3d"). The Do_Shoot fists STAND arm adds the staged
/// strike index to this base; the animation owner stays DEFERRED.
pub const ANIM_BOJ_BOX_L_DIRECT: i32 = 0xb9;
/// Original knife direct-strike base animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:662 ANIM_BOJ_NUZ_BOD 0xb2, "boj nuz bod.i3d").
/// The Do_Shoot knife STAND arm adds the staged strike index to this base;
/// the animation owner stays DEFERRED.
pub const ANIM_BOJ_NUZ_BOD: i32 = 0xb2;
/// Original bat strike base animation id (mafia-re 113b5b6
/// game/actors/C_actor.h:659 ANIM_BOJ_BASB_Z_LH 0xa9,
/// "boj basb z LH.i3d"). The Do_Shoot bat STAND arm adds the staged strike
/// index to this base; the animation owner stays DEFERRED.
pub const ANIM_BOJ_BASB_Z_LH: i32 = 0xa9;

/// Entry verdict of the C_human::Do_ChangeWeapon latch (mafia-re 113b5b6
/// game/actors/C_human.cpp:5990-5994 and :6074-6076).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChangeWeaponEntry {
    AlreadyChanging,
    StartChange,
    DirectModel,
}

/// GAME 0x57f550 (RVA 0x17f550) C_human::Do_ChangeWeapon entry latch
/// (mafia-re 113b5b6 game/actors/C_human.cpp:5987-6076): in a car the model
/// just changes; on foot a running change returns at once, otherwise the
/// changing latch is claimed. The weapon-model visibility, ResetWeaponEffects,
/// DelExtendedAnim, idle/breath timers, fire-table select, animation-cache
/// program, skip-frames path and the camera/sound program past the latch stay
/// DEFERRED with the weapon/animation/scene/sound owners.
pub fn change_weapon_entry(car_present: bool, changing_weapon: bool) -> ChangeWeaponEntry {
    if car_present {
        ChangeWeaponEntry::DirectModel
    } else if changing_weapon {
        ChangeWeaponEntry::AlreadyChanging
    } else {
        ChangeWeaponEntry::StartChange
    }
}

/// Reload-table cursor selected by C_human::Do_Reload (mafia-re 113b5b6
/// game/actors/C_human.cpp:7528-7538): the fire step to resume from and the
/// step time carried with it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReloadFirePlan {
    pub step: usize,
    pub time: i32,
    pub shell_by_shell: bool,
}

/// GAME 0x585b40 (RVA 0x185b40) C_human::Do_Reload fire-table scan
/// (mafia-re 113b5b6 game/actors/C_human.cpp:7515-7551): carrying refuses,
/// the fire must sit at its end step, the weapon kind must be pistol through
/// SMG with spare ammunition, then the staged right-hand fire table
/// (`(action, time)` pairs) is scanned forward to the reload step and stepped
/// one back with its time. `shell_by_shell_staged` carries the
/// shotgun-plus-MuzeNabitJeden verdict because the inventory/left-hand-target
/// owners stay DEFERRED; the fire-table swap, forced/effects latches and the
/// pump-shotgun hand release are reported through the returned plan.
pub fn reload_fire_plan(
    carrying_box: bool,
    carrying_dead_body: bool,
    at_end: bool,
    weapon_kind: u32,
    spare: i32,
    fire_table: &[(i32, i32)],
    shell_by_shell_staged: bool,
) -> Option<ReloadFirePlan> {
    if carrying_box || carrying_dead_body {
        return None;
    }
    if !at_end {
        return None;
    }
    if weapon_kind == WEAPON_KIND_FISTS || weapon_kind > WEAPON_KIND_SMG {
        return None;
    }
    if spare <= 0 {
        return None;
    }
    let mut step = 0usize;
    while step < fire_table.len()
        && fire_table[step].0 != FIRE_ACTION_END
        && fire_table[step].0 != FIRE_ACTION_RELOAD
    {
        step += 1;
    }
    if step >= fire_table.len() {
        return None;
    }
    let mut time = 0i32;
    if fire_table[step].0 == FIRE_ACTION_RELOAD && step > 0 {
        step -= 1;
        time = fire_table[step].1;
    }
    Some(ReloadFirePlan {
        step,
        time,
        shell_by_shell: shell_by_shell_staged,
    })
}

/// Original throw-away weapon program (mafia-re 113b5b6
/// game/actors/C_human.h:317 HUMAN_WEAPON_THROW_AWAY 1): drops the weapon
/// instead of holstering it.
pub const HUMAN_WEAPON_THROW_AWAY: i32 = 1;

/// Working-name animation-name select of C_human::Do_ChangeWeapon (no RVA
/// claimed: inline switch at mafia-re 113b5b6
/// game/actors/C_human.cpp:6021-6040 inside Do_ChangeWeapon 0x57f550, with no
/// standalone FUNCTION copy). Returns the staged animation-cache name for the
/// take-out/throw-away program, or None where the program just changes the
/// model. The animation-cache/model owners stay DEFERRED.
pub fn change_weapon_anim_name(how: i32, crouching: bool) -> Option<&'static str> {
    match how {
        HUMAN_WEAPON_ON_OFF => {
            if crouching {
                Some("gun drep on off.i3d")
            } else {
                Some("gun stoj on off.i3d")
            }
        }
        HUMAN_WEAPON_THROW_AWAY => {
            if crouching {
                Some("gun drep zahozeni.i3d")
            } else {
                Some("gun stoj zahozeni.i3d")
            }
        }
        _ => None,
    }
}

/// Deterministic latch words staged by the C_human::Do_ChangeWeapon reset
/// core (mafia-re 113b5b6 game/actors/C_human.cpp:5992-6013).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeWeaponLatchReset {
    pub changing: bool,
    pub aimed: bool,
    pub fire_held: bool,
    pub throw_swung: bool,
    pub reloading: bool,
    pub reload_forced: bool,
    pub loading_shells: bool,
    pub reload_effects: bool,
    pub strike_anim_time: i32,
    pub fire_step: i32,
    pub fire_time: i32,
}

/// Working-name latch reset of C_human::Do_ChangeWeapon (no RVA claimed:
/// inline clears at mafia-re 113b5b6 game/actors/C_human.cpp:5992-6013 inside
/// Do_ChangeWeapon 0x57f550, with no standalone FUNCTION copy). Reports the
/// deterministic words the core stages on foot; the random idle time, the
/// weapon-model visibility, ResetWeaponEffects, DelExtendedAnim, fire-table
/// select, animation-cache program, skip-frames path and camera/sound program
/// stay DEFERRED with their owners.
pub fn change_weapon_latch_reset() -> ChangeWeaponLatchReset {
    ChangeWeaponLatchReset {
        changing: true,
        aimed: false,
        fire_held: false,
        throw_swung: false,
        reloading: false,
        reload_forced: false,
        loading_shells: false,
        reload_effects: false,
        strike_anim_time: -1,
        fire_step: 0,
        fire_time: 0,
    }
}

/// Latch words staged by the C_human::Do_Reload tail (mafia-re 113b5b6
/// game/actors/C_human.cpp:7539-7549).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReloadLatchWords {
    pub reload_forced: bool,
    pub reload_effects: bool,
    pub loading_shells: bool,
    pub weapon_displaced: bool,
}

/// Working-name latch select of C_human::Do_Reload (no RVA claimed: inline
/// writes at mafia-re 113b5b6 game/actors/C_human.cpp:7539-7549 inside
/// Do_Reload 0x585b40, with no standalone FUNCTION copy). The forced/effects
/// latches are always claimed; the shell-by-shell and displacement latches
/// follow the staged shotgun verdict (`is_shotgun && can_load_one`) and the
/// staged left-hand-target hit. The inventory/model owners stay DEFERRED.
pub fn reload_latch_select(
    is_shotgun: bool,
    can_load_one: bool,
    left_hand_present: bool,
) -> ReloadLatchWords {
    let shell = is_shotgun && can_load_one;
    ReloadLatchWords {
        reload_forced: true,
        reload_effects: true,
        loading_shells: shell,
        weapon_displaced: shell && left_hand_present,
    }
}

/// Working-name invulnerability-cheat refusal shared by C_human::Do_Castrate
/// and C_human::Do_HardHead (no RVA claimed: inline gates at mafia-re 113b5b6
/// game/actors/C_human.cpp:7221-7227 and :7244-7250 inside Do_Castrate
/// 0x584480 and Do_HardHead 0x584550, with no standalone FUNCTION copy; only
/// the strike bodies carry those addresses). While the staged
/// invulnerability-cheat word is set, a player or friend target is spared.
/// The game/player/type owners stay DEFERRED.
pub fn strike_cheat_refusal(
    cheats_invulnerable: bool,
    target_is_player: bool,
    target_is_friend: bool,
) -> bool {
    cheats_invulnerable && (target_is_player || target_is_friend)
}

/// Working-name fire-table swap of C_human::Do_ChangeWeapon (no RVA claimed:
/// inline swap at mafia-re 113b5b6 game/actors/C_human.cpp:6017-6019 inside
/// Do_ChangeWeapon 0x57f550, with no standalone FUNCTION copy; only the
/// entry latch above carries that address). The caller runs this on the
/// admitted on-foot path while the game runs: the table swaps to the
/// take-out/put-away program with a zeroed step, and the step time clears.
/// The game/animation owners stay DEFERRED.
pub fn change_weapon_fire_select() -> (FireActionTable, i32) {
    (FireActionTable::OnOff, 0)
}

/// Working-name strike-index advance of C_human::Do_Shoot (no RVA claimed:
/// inline update at mafia-re 113b5b6 game/actors/C_human.cpp:7015-7022
/// inside Do_Shoot 0x583590, with no standalone FUNCTION copy). Advances the
/// staged series while strikes arrive within 1200 ms, restarting at zero
/// past the gap and wrapping past index 3. The game clock arrives staged as
/// `dt_ms`; the weapon/animation owners stay DEFERRED.
pub fn shoot_strike_index_next(prev_index: i32, dt_ms: u32) -> i32 {
    let next = if dt_ms < 1200 { prev_index + 1 } else { 0 };
    if next > 3 {
        0
    } else {
        next
    }
}

/// Working-name backswing-start gate of C_human::Do_Shoot (no RVA claimed:
/// inline gate at mafia-re 113b5b6 game/actors/C_human.cpp:7025-7037 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy). Starts the bat
/// backswing only past 200 ms with a bat in hand and no backswing yet. The
/// game clock arrives staged as `dt_since_strike_ms`; the animation owner
/// stays DEFERRED.
pub fn shoot_backswing_gate(is_bat: bool, backswing: bool, dt_since_strike_ms: u32) -> bool {
    dt_since_strike_ms > 200 && is_bat && !backswing
}

/// Working-name throw-hold clamp of C_human::Do_Shoot (no RVA claimed: inline
/// window at mafia-re 113b5b6 game/actors/C_human.cpp:7053-7056 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy). Releases the throw
/// past 400 ms, clamping the held time at 2000 ms for the force scale. The
/// strength scale, direction normalize and animation owners stay DEFERRED;
/// the game clock arrives staged as `dt_ms`.
pub fn throw_hold_clamp(dt_ms: u32) -> Option<u32> {
    if dt_ms > 400 {
        Some(dt_ms.min(2000))
    } else {
        None
    }
}

/// State words staged by the C_human::Do_Shoot gun press arm (mafia-re 113b5b6
/// game/actors/C_human.cpp:6973-6987).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShootGunPressWords {
    /// The held-shot latch always claims on the press.
    pub fire_held: bool,
    /// The aim arm taken when not aimed yet (the aimed fire table plus its
    /// zeroed step); None falls through to the deferred Shooting program.
    pub aim_table: Option<FireActionTable>,
    /// The zeroed fire step carried with the aim arm; None leaves it alone.
    pub fire_step: Option<i32>,
    /// The latched throw direction when the caller staged one.
    pub throw_dir: Option<[f32; 3]>,
}

/// Working-name gun-arm words of C_human::Do_Shoot (no RVA claimed: inline
/// writes at mafia-re 113b5b6 game/actors/C_human.cpp:6979-6986 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy). The changing-weapon
/// handoff, the extended-anim clear, the throw timing, the aim-time stamp
/// and the Shooting program stay DEFERRED with the weapon/animation owners.
pub fn shoot_press_gun_words(aimed: bool, dir: Option<[f32; 3]>) -> ShootGunPressWords {
    ShootGunPressWords {
        fire_held: true,
        aim_table: if aimed {
            None
        } else {
            Some(FireActionTable::Aimed)
        },
        fire_step: if aimed { None } else { Some(0) },
        throw_dir: dir,
    }
}

/// State words staged by the C_human::Do_Shoot thrown-weapon press arm
/// (mafia-re 113b5b6 game/actors/C_human.cpp:6990-7003).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShootThrownPress {
    /// The swing start time latched on the first press; None keeps the old
    /// stamp on a held press.
    pub throw_time: Option<u32>,
    /// The throw always counts as swung after the press.
    pub throw_swung: bool,
}

/// Working-name thrown-arm words of C_human::Do_Shoot (no RVA claimed:
/// inline writes at mafia-re 113b5b6 game/actors/C_human.cpp:6991-7003
/// inside Do_Shoot 0x583590, with no standalone FUNCTION copy). The
/// extended-anim throw program stays DEFERRED with the animation owner;
/// `game_time` is the staged clock.
pub fn shoot_press_thrown_words(throw_swung: bool, game_time: u32) -> ShootThrownPress {
    ShootThrownPress {
        throw_time: if throw_swung { None } else { Some(game_time) },
        throw_swung: true,
    }
}

/// Release program of the C_human::Do_Shoot thrown-weapon arm (mafia-re
/// 113b5b6 game/actors/C_human.cpp:7048-7066).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShootThrownRelease {
    /// Nothing is swung, the release is a no-op.
    Idle,
    /// A swung throw released too early: only the swing clears.
    CancelSwing,
    /// A swung throw released in time, with the clamped hold for the force.
    ThrowStrike { clamped_dt_ms: u32 },
}

/// Working-name release program of C_human::Do_Shoot (no RVA claimed:
/// inline branch at mafia-re 113b5b6 game/actors/C_human.cpp:7049-7065
/// inside Do_Shoot 0x583590, with no standalone FUNCTION copy). Reuses the
/// [`throw_hold_clamp`] window (past 400 ms, clamped at 2000 ms). The thief
/// indicator clear, the direction normalize, the strength force scale, the
/// HOD animation select and the game-time stamp stay DEFERRED with the
/// indicator/animation owners.
pub fn shoot_release_thrown_program(throw_swung: bool, dt_ms: u32) -> ShootThrownRelease {
    if !throw_swung {
        return ShootThrownRelease::Idle;
    }
    match throw_hold_clamp(dt_ms) {
        None => ShootThrownRelease::CancelSwing,
        Some(clamped_dt_ms) => ShootThrownRelease::ThrowStrike { clamped_dt_ms },
    }
}

/// Working-name force magnitude of the C_human::Do_Shoot thrown release (no
/// RVA claimed: inline scale at mafia-re 113b5b6 game/actors/C_human.cpp
/// :7054-7058 inside Do_Shoot 0x583590, with no standalone FUNCTION copy).
/// `clamped_dt_ms` is the staged [`throw_hold_clamp`] output and `strength`
/// the staged HUMAN_PROPERTY_STRENGTH word; the direction normalize stays
/// with the vector owner.
pub fn throw_force_scale(clamped_dt_ms: u32, strength: f32) -> f32 {
    clamped_dt_ms as f32 * 0.015 * strength
}

/// Working-name kind test of the C_human::Do_Shoot press (no RVA claimed:
/// inline case list at mafia-re 113b5b6 game/actors/C_human.cpp:7006-7009
/// inside Do_Shoot 0x583590, with no standalone FUNCTION copy; only the
/// [`shoot_entry_gate`] gate carries that address). True for the four melee
/// kinds (fists, knuckleduster, knife, bat) whose press runs the strike
/// program.
pub fn shoot_is_melee_kind(weapon_kind: u32) -> bool {
    matches!(
        weapon_kind,
        WEAPON_KIND_FISTS | WEAPON_KIND_KNUCKLEDUSTER | WEAPON_KIND_KNIFE | WEAPON_KIND_BAT
    )
}

/// Working-name release verdict of C_human::Do_Shoot (no RVA claimed: inline
/// switch at mafia-re 113b5b6 game/actors/C_human.cpp:7043-7159 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy; only the
/// [`shoot_entry_gate`] gate carries that address). Every release arm clears
/// the held-shot latch except the thrown arm, which runs its own swing
/// program instead.
pub fn shoot_release_clears_fire(weapon_kind: u32) -> bool {
    weapon_kind != WEAPON_KIND_THROWN
}

/// Working-name model-change verdict of C_human::Do_Holster (no RVA claimed:
/// inline compare at mafia-re 113b5b6 game/actors/C_human.cpp:7563-7565
/// inside Do_Holster 0x585c60, with no standalone FUNCTION copy). Reports
/// whether the staged right-hand item id changed across the Holster call.
/// The inventory/ChangeWeaponModel/DropOutItems owners stay DEFERRED.
pub fn holster_needs_model_change(prev_id: u32, next_id: u32) -> bool {
    prev_id != next_id
}

/// Model step selected by C_human::Do_Holster after an item change (mafia-re
/// 113b5b6 game/actors/C_human.cpp:7565-7574).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolsterModelStep {
    /// The right-hand item is unchanged: no model program runs.
    Idle,
    /// Skip-frames are pending: one is consumed and the model changes at
    /// once.
    SkipDecrementAndModel,
    /// No skip-frames: the take-out/put-away change-weapon program runs; its
    /// hide flag rides [`HolsterModelProgram::drop_out`].
    ChangeWeapon,
}

/// Model program plus drop verdict of C_human::Do_Holster (mafia-re 113b5b6
/// game/actors/C_human.cpp:7563-7576).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HolsterModelProgram {
    /// The model step for a changed right-hand item; Idle without a change.
    pub model: HolsterModelStep,
    /// Dropped items leave the hands through DropOutItems.
    pub drop_out: bool,
}

/// Working-name model program of C_human::Do_Holster (no RVA claimed: inline
/// branch at mafia-re 113b5b6 game/actors/C_human.cpp:7565-7576 inside
/// Do_Holster 0x585c60, with no standalone FUNCTION copy). `skip_frames` is
/// the staged mission skip counter; the Holster inventory call, the
/// ChangeWeaponModel/ChangeWeapon/DropOutItems effects and the thief
/// indicator clear stay DEFERRED with their owners.
pub fn holster_model_program(
    id_changed: bool,
    skip_frames: u32,
    dropped_any: bool,
) -> HolsterModelProgram {
    HolsterModelProgram {
        model: if !id_changed {
            HolsterModelStep::Idle
        } else if skip_frames > 0 {
            HolsterModelStep::SkipDecrementAndModel
        } else {
            HolsterModelStep::ChangeWeapon
        },
        drop_out: dropped_any,
    }
}

/// Working-name entry guard of C_human::DropOutItems (no RVA claimed: inline
/// guard at mafia-re 113b5b6 game/actors/C_human.cpp:6148-6151 inside
/// DropOutItems 0x57faa0, with no standalone FUNCTION copy). Requires both
/// staged hand frames and at least one staged item; the frame/game-drop
/// owners stay DEFERRED.
pub fn drop_out_items_gate(has_right_hand: bool, has_left_hand: bool, item_count: usize) -> bool {
    has_right_hand && has_left_hand && item_count > 0
}

/// Working-name throw-away verdict of C_human::Do_WeaponDrop (no RVA claimed:
/// inline chain at mafia-re 113b5b6 game/actors/C_human.cpp:7593-7604 inside
/// Do_WeaponDrop 0x585d90, with no standalone FUNCTION copy). The right-hand
/// item drops through the deferred Remove/DropOutItems owners; only when the
/// staged drop succeeds does the throw-away change-weapon program run.
/// `item_present` stages the right-hand item hit, `drop_succeeded` the
/// DropOutItems verdict.
pub fn weapon_drop_throw_away(item_present: bool, drop_succeeded: bool) -> bool {
    item_present && drop_succeeded
}

/// State words cleared by C_human::Do_PlayAnim (mafia-re 113b5b6
/// game/actors/C_human.cpp:7612-7619).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayAnimReset {
    pub idle_time: i32,
    pub breath_time: i32,
    pub velocity: [f32; 3],
    pub velocity_ramp: f32,
    pub test_ground: bool,
    pub fall: f32,
    pub throw_swung: bool,
}

/// Outcome of the C_human::Do_PlayAnim leaf: the cleared words, the track
/// action (Some(HUMAN_ACTION_TRACK) while the staged SetAnim track is live,
/// None when the action word is left untouched) and the staged active-anim
/// length passthrough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayAnimOutcome {
    pub reset: PlayAnimReset,
    pub action: Option<i32>,
    pub length: u32,
}

/// GAME 0x585e80 (RVA 0x185e80) C_human::Do_PlayAnim reset leaf (mafia-re
/// 113b5b6 game/actors/C_human.cpp:7609-7627): clears the idle/breath timers,
/// velocity, ramp, ground test, fall and throw-swing words, then selects the
/// track action from the staged SetAnim track and passes the staged active
/// length through. The indicator clear, SetAnim call and PersonAnim handoff
/// stay DEFERRED with the indicator/animation owners; `track` and `length`
/// are the values those owners produce.
pub fn do_play_anim_leaf(track: i32, length: u32) -> PlayAnimOutcome {
    PlayAnimOutcome {
        reset: PlayAnimReset {
            idle_time: -1,
            breath_time: -1,
            velocity: [0.0, 0.0, 0.0],
            velocity_ramp: 0.0,
            test_ground: false,
            fall: 0.0,
            throw_swung: false,
        },
        action: if track != -1 {
            Some(HUMAN_ACTION_TRACK)
        } else {
            None
        },
        length,
    }
}

/// GAME 0x586190 (RVA 0x186190) C_human::Do_Jump entry gate (mafia-re 113b5b6
/// game/actors/C_human.cpp:7644-7648): a carried box, a carried body or a
/// car seat refuses at once. The run/stance/strafe anim-id select, the
/// Do_Climb fallback, the PersonAnim/DelExtendedAnim/ResetWeaponEffects
/// program and the force-feedback/indicator effects stay DEFERRED.
pub fn jump_entry_gate(carrying_box: bool, carrying_dead_body: bool, in_car: bool) -> bool {
    !carrying_box && !carrying_dead_body && !in_car
}

/// Jump program selected by C_human::Do_Jump (mafia-re 113b5b6
/// game/actors/C_human.cpp:7650-7710).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JumpAnimSelect {
    /// No arm matches the masked id, or crouching blocks the run/stance arm.
    NoJump,
    /// Run arm: the caller attempts Do_Climb, then the JUMPSTAT program.
    RunClimbAttempt,
    /// Stance/walk arm: the caller attempts Do_Climb, then the JUMP1 program.
    StanceClimbAttempt,
    /// Left side-step arm with its animation and force-feedback direction.
    LeftStrafe { anim_id: i32, ff_direction: f32 },
    /// Right side-step arm with its animation and force-feedback direction.
    RightStrafe { anim_id: i32, ff_direction: f32 },
}

/// Working-name arm select of C_human::Do_Jump (no RVA claimed: inline
/// branch at mafia-re 113b5b6 game/actors/C_human.cpp:7650-7710 inside
/// Do_Jump 0x586190, with no standalone FUNCTION copy; only the entry gate
/// above carries that address). `masked_anim_id` is already masked with
/// ANIM_BASE, `weapon_kind` is the staged WEAPON_KIND_* word. The Do_Climb
/// fallback, the PersonAnim/SetWaitAnim/DelExtendedAnim handoffs, the
/// velocity write and the player force-feedback/indicator effects stay
/// DEFERRED with the collision/animation/device owners; `ff_direction`
/// stages the shake direction (0.0 run/stance, PI/2 left, 3PI/2 right) for
/// the deferred effect.
pub fn jump_anim_select(masked_anim_id: i32, weapon_kind: u32, crouching: bool) -> JumpAnimSelect {
    use core::f32::consts::PI;
    if masked_anim_id == ANIM_RUN1 {
        if crouching {
            return JumpAnimSelect::NoJump;
        }
        return JumpAnimSelect::RunClimbAttempt;
    }
    if (ANIM_BREATH01A..=ANIM_BREATH01D).contains(&masked_anim_id)
        || masked_anim_id == ANIM_WALK1
        || masked_anim_id == ANIM_LEFT1
        || masked_anim_id == ANIM_RIGHT1
    {
        if crouching {
            return JumpAnimSelect::NoJump;
        }
        return JumpAnimSelect::StanceClimbAttempt;
    }
    if masked_anim_id == ANIM_STRAFL1 || masked_anim_id == ANIM_STRAFRL1 {
        let anim_id = if weapon_kind == WEAPON_KIND_RIFLE || weapon_kind == WEAPON_KIND_SMG {
            ANIM_JUMPL3
        } else {
            ANIM_JUMPL1
        };
        return JumpAnimSelect::LeftStrafe {
            anim_id,
            ff_direction: PI / 2.0,
        };
    }
    if masked_anim_id == ANIM_STRAFR1 || masked_anim_id == ANIM_STRAFRR1 {
        let anim_id = if weapon_kind == WEAPON_KIND_RIFLE || weapon_kind == WEAPON_KIND_SMG {
            ANIM_JUMPR3
        } else {
            ANIM_JUMPR1
        };
        return JumpAnimSelect::RightStrafe {
            anim_id,
            ff_direction: PI * 3.0 / 2.0,
        };
    }
    JumpAnimSelect::NoJump
}

/// State words staged when C_human::Do_Jump takes a new jump animation
/// (mafia-re 113b5b6 game/actors/C_human.cpp:7712-7719).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JumpChangedWords {
    /// A new jump never counts as thrown.
    pub throw_swung: bool,
    /// The idle timer restarts.
    pub idle_time: i32,
    /// The breath timer restarts.
    pub breath_time: i32,
    /// The reload-effects latch clears with the weapon reset.
    pub reload_effects: bool,
}

/// Working-name change latch of C_human::Do_Jump (no RVA claimed: inline
/// clears at mafia-re 113b5b6 game/actors/C_human.cpp:7712-7719 inside
/// Do_Jump 0x586190, with no standalone FUNCTION copy; only the
/// [`jump_entry_gate`] gate carries that address). The thief indicator
/// clear, the DelExtendedAnim/ResetWeaponEffects/PersonAnim handoffs stay
/// DEFERRED with their owners.
pub fn jump_changed_words() -> JumpChangedWords {
    JumpChangedWords {
        throw_swung: false,
        idle_time: -1,
        breath_time: -1,
        reload_effects: false,
    }
}

/// Run-arm words staged by C_human::Do_Jump (mafia-re 113b5b6
/// game/actors/C_human.cpp:7655-7662).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JumpRunWords {
    /// The left-side flag from the active animation time (`time < length/2`).
    pub anim_left: bool,
    /// The run takeoff upward velocity.
    pub velocity_y: f32,
}

/// Working-name run-arm words of C_human::Do_Jump (no RVA claimed: inline
/// writes at mafia-re 113b5b6 game/actors/C_human.cpp:7655-7662 inside
/// Do_Jump 0x586190, with no standalone FUNCTION copy; only the
/// [`jump_entry_gate`] gate carries that address). The staged times are the
/// GetActiveAnimTime outputs; the Do_Climb fallback, the
/// PersonAnim/SetWaitAnim program and the force-feedback effect stay
/// DEFERRED with their owners.
pub fn jump_run_words(time_ms: u32, length_ms: u32) -> JumpRunWords {
    JumpRunWords {
        anim_left: time_ms < length_ms / 2,
        velocity_y: 6.0,
    }
}

/// GAME 0x586400 (RVA 0x186400) C_human::Do_Climb entry gate (mafia-re 113b5b6
/// game/actors/C_human.cpp:7730-7734): a carried box or a carried body
/// refuses at once. The knee/waist/head wall probes, the top-line descent,
/// the room checks and the climb animation stay DEFERRED with the collision
/// and animation owners.
pub fn climb_entry_gate(carrying_box: bool, carrying_dead_body: bool) -> bool {
    !carrying_box && !carrying_dead_body
}

/// Waiting action-state value staged by the SetWaitAnim select (mafia-re
/// 113b5b6 game/actors/C_human.h:141 HUMAN_ACTION_WAIT 5).
pub const HUMAN_ACTION_WAIT: i32 = 5;

/// Outcome of the inline C_human::SetWaitAnim select (working name, no RVA
/// claimed: mafia-re 113b5b6 game/actors/C_human.h:1158-1172 keeps no
/// standalone copy of this inline body): the wait words staged when the
/// produced animation runs past 250 ms, else no write. The PersonAnim
/// handoff and the GetActiveAnimTime length producer stay DEFERRED with
/// the animation owner; `length` is the staged active length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaitAnimWords {
    pub action_time: u32,
    pub last_velocity: [f32; 3],
    pub velocity_ramp: f32,
    pub action_state: i32,
}

/// Inline C_human::SetWaitAnim select (working name, no RVA claimed: no
/// standalone copy exists, see WaitAnimWords): stage the wait words past a
/// 250 ms active length, else keep the action word untouched.
pub fn set_wait_anim_select(length: u32) -> Option<WaitAnimWords> {
    if length > 250 {
        Some(WaitAnimWords {
            action_time: length - 250,
            last_velocity: [0.0, 0.0, 0.0],
            velocity_ramp: 0.0,
            action_state: HUMAN_ACTION_WAIT,
        })
    } else {
        None
    }
}

/// Inline C_human::SetFreeBoxingAnim (working name, no RVA claimed: no
/// standalone copy exists, mafia-re 113b5b6 game/actors/C_human.h:606 and
/// game/actors/C_human.cpp:7260-7276) EXPLICIT UNSUPPORTED STUB: the
/// strike-animation lookup and extended-anim handoff need the
/// animation-cache/model owners, so no strike time is staged and no guard
/// latch changes.
pub fn set_free_boxing_anim_unsupported() {}

/// Inline C_human::ShootingInCar (working name, no RVA claimed: no
/// standalone copy exists, mafia-re 113b5b6 game/actors/C_human.h:608 and
/// game/actors/C_human.cpp:7279-7293) EXPLICIT UNSUPPORTED STUB: the
/// seat-side throw-direction select needs the car, frame, shot-frame and
/// collision owners, so no throw direction is staged.
pub fn shooting_in_car_unsupported() {}

/// Inline C_human::TestShotCollision (working name, no RVA claimed: no
/// standalone copy exists, mafia-re 113b5b6 game/actors/C_human.h:683-688)
/// EXPLICIT UNSUPPORTED STUB: the bone-line test needs the shot-skeleton
/// owner, so no hit verdict is staged.
pub fn test_shot_collision_unsupported() {}

/// GAME 0x56f9e0 (RVA 0x16f9e0) C_human::SaveGameGetSize staged sum
/// (mafia-re 113b5b6 game/actors/C_human.cpp:1417-1425): the staged base
/// size plus sizeof(S_human_savegame) (0x17e per
/// game/actors/C_human.h:332-385, packed) plus the staged car and
/// using-car actor-reference sizes (C_actor::Actor_SaveGameGetSize cores)
/// plus the staged inventory size. The car/inventory owners stay DEFERRED;
/// the caller stages the four words.
pub fn human_savegame_size(
    base_size: u32,
    car_ref: u32,
    using_car_ref: u32,
    inventory_size: u32,
) -> u32 {
    const HUMAN_SAVEGAME_WORDS: u32 = 0x17e;
    base_size + HUMAN_SAVEGAME_WORDS + car_ref + using_car_ref + inventory_size
}

/// Signed atan2 difference wrapped into -PI..PI, replicating the game
/// C_actor.cpp AngleTo2 helper (mafia-re 113b5b6 game/actors/C_actor.cpp:1748-1760).
fn angle_to_2d(a: [f32; 2], b: [f32; 2]) -> f32 {
    use core::f32::consts::PI;
    let angle = b[1].atan2(b[0]) - a[1].atan2(a[0]);
    if angle < -PI {
        angle + PI * 2.0
    } else if angle > PI {
        angle - PI * 2.0
    } else {
        angle
    }
}

/// Signed S_vector2::DistanceToLine replica (mafia-re 113b5b6
/// ls3df/I3D/I3d_math.h:579-584): the normal (-dir.y, dir.x) normalized,
/// then the point projection difference. A zero direction yields zero.
fn distance_to_line_2d(point: [f32; 2], line_point: [f32; 2], line_dir: [f32; 2]) -> f32 {
    let mut normal = [-line_dir[1], line_dir[0]];
    let len = (normal[0] * normal[0] + normal[1] * normal[1]).sqrt();
    if len > 1e-8 {
        normal[0] /= len;
        normal[1] /= len;
    }
    (point[0] * normal[0] + point[1] * normal[1])
        - (line_point[0] * normal[0] + line_point[1] * normal[1])
}

/// GAME 0x587040 (RVA 0x187040) C_human::Do_SideJump select (mafia-re 113b5b6
/// game/actors/C_human.cpp:7849-7875): carrying refuses, as does an
/// in-flight side-jump id in 0x142..=0x149; otherwise the 3D angle between
/// the staged facing and target directions selects the back/front pair, the
/// 2D atan2 verdict breaks the tie, and the line side through the staged
/// position bumps the id by one. Frame/collision/animation owners stay
/// DEFERRED; every vector arrives staged.
pub fn side_jump_select(
    dir: [f32; 3],
    dir2: [f32; 3],
    pos: [f32; 3],
    pos2: [f32; 3],
    anim_id: i32,
    carrying_box: bool,
    carrying_dead_body: bool,
) -> Option<i32> {
    use core::f32::consts::PI;
    if carrying_box || carrying_dead_body {
        return None;
    }
    if (ANIM_USKOK_RIGHT_FRONT..=ANIM_USKOK_FRONT_RIGHT).contains(&anim_id) {
        return None;
    }
    let dot = dir[0] * dir2[0] + dir[1] * dir2[1] + dir[2] * dir2[2];
    let mag = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt()
        * (dir2[0] * dir2[0] + dir2[1] * dir2[1] + dir2[2] * dir2[2]).sqrt();
    let angle = if mag < 1e-8 {
        0.0
    } else {
        (dot / mag).clamp(-1.0, 1.0).acos()
    };
    let mut next = if angle < PI / 4.0 {
        ANIM_USKOK_LEFT_BACK
    } else if angle > PI * 3.0 / 4.0 {
        ANIM_USKOK_RIGHT_FRONT
    } else if angle_to_2d([dir[0], dir[2]], [dir2[0], dir2[2]]) > 0.0 {
        ANIM_USKOK_BACK_RIGHT
    } else {
        ANIM_USKOK_FRONT_LEFT
    };
    let side = distance_to_line_2d([pos[0], pos[2]], [pos2[0], pos2[2]], [dir[0], dir2[2]]);
    if side < 0.0 {
        next += 1;
    }
    Some(next)
}

/// GAME 0x581eb0 (RVA 0x181eb0) C_human::Do_ClimbInCarLR seat gate (mafia-re
/// 113b5b6 game/actors/C_human.cpp:6617-6629): without a car, outside a car
/// actor, without a seat, or onto an occupied neighbour seat the leaf
/// refuses; otherwise it yields the paired seat (0<->1, 2<->3). The engine
/// hand-off, indicator clear, seat animation/mixing-point program,
/// PersonAnim handoff and ChangeWeaponModel calls stay DEFERRED with the
/// car/animation owners; `other_occupied` is the staged GetOwner verdict.
pub fn climb_seat_target(
    seat: i32,
    car_present: bool,
    is_car_actor: bool,
    other_occupied: bool,
) -> Option<i32> {
    if !car_present || !is_car_actor || seat < 0 {
        return None;
    }
    let other = if (seat & 1) != 0 { seat - 1 } else { seat + 1 };
    if other_occupied {
        None
    } else {
        Some(other)
    }
}

/// Working-name seat scale of C_human::Do_ClimbInCarLR (no RVA claimed: inline
/// ratio at mafia-re 113b5b6 game/actors/C_human.cpp:6653-6661 inside
/// Do_ClimbInCarLR 0x581eb0, with no standalone FUNCTION copy). `seat_gap_x`
/// is the staged seats' x distance, `mix_x` the staged TCK mixing-point x;
/// a mixing point at most 0.1 wide leaves the scale at one. The seat
/// animation/mixing-point program stays DEFERRED with the animation owner.
pub fn climb_seat_scale(seat_gap_x: f32, mix_x: f32) -> f32 {
    let len = mix_x.abs();
    if len > 0.1 {
        seat_gap_x.abs() / len
    } else {
        1.0
    }
}

/// Working-name reach select of C_human::Do_Climb (no RVA claimed: inline
/// select at mafia-re 113b5b6 game/actors/C_human.cpp:7818-7819 inside
/// Do_Climb 0x586400, with no standalone FUNCTION copy). The track stretch
/// along x doubles the reach only past half a metre; the wall probes stay
/// DEFERRED with the collision owner.
pub fn climb_reach_select(dist: f32) -> f32 {
    if dist < 0.5 {
        1.0
    } else {
        dist * 2.5
    }
}

/// Climb animation plus track scale selected by C_human::Do_Climb (mafia-re
/// 113b5b6 game/actors/C_human.cpp:7820-7826).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClimbAnimSelect {
    /// The low (0x68) or high (0x69) climb animation.
    pub anim_id: i32,
    /// The track stretch along x: the height over 0.6 low, the height high.
    pub scale: f32,
}

/// Working-name animation select of C_human::Do_Climb (no RVA claimed:
/// inline select at mafia-re 113b5b6 game/actors/C_human.cpp:7820-7826
/// inside Do_Climb 0x586400, with no standalone FUNCTION copy). Walls below
/// 0.8 m climb low, higher walls climb high. The climb animation itself
/// stays DEFERRED with the animation owner.
pub fn climb_anim_select(height: f32) -> ClimbAnimSelect {
    if height < 0.8 {
        ClimbAnimSelect {
            anim_id: ANIM_NA_BEDNU_06M,
            scale: height / 0.6,
        }
    } else {
        ClimbAnimSelect {
            anim_id: ANIM_NA_BEDNU_1M,
            scale: height,
        }
    }
}

/// Working-name wall-height gate of C_human::Do_Climb (no RVA claimed: inline
/// refuses at mafia-re 113b5b6 game/actors/C_human.cpp:7787-7790 inside
/// Do_Climb 0x586400, with no standalone FUNCTION copy; only the
/// [`climb_entry_gate`] gate carries that address). The wall must rise 0.3
/// to 1.1 m above the feet; the probes and the climb program stay DEFERRED
/// with the collision/animation owners.
pub fn climb_wall_height_gate(height: f32) -> bool {
    (0.3..=1.1).contains(&height)
}

/// State words cleared when C_human::Do_Climb takes a new climb animation
/// (mafia-re 113b5b6 game/actors/C_human.cpp:7827-7843).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClimbChangedWords {
    pub throw_swung: bool,
    pub idle_time: i32,
    pub breath_time: i32,
    pub velocity_ramp: f32,
    pub last_velocity: [f32; 3],
    pub velocity: [f32; 3],
}

/// Working-name latch reset of C_human::Do_Climb (no RVA claimed: inline
/// clears at mafia-re 113b5b6 game/actors/C_human.cpp:7827-7843 inside
/// Do_Climb 0x586400, with no standalone FUNCTION copy). Only an animation
/// change stages the words; otherwise None leaves the state alone. The thief
/// indicator clear, the extended-anim clear, ResetWeaponEffects, the reload
/// sounds and the PersonAnim handoff stay DEFERRED with their owners.
pub fn climb_changed_reset(anim_id: i32, next_anim_id: i32) -> Option<ClimbChangedWords> {
    if anim_id == next_anim_id {
        return None;
    }
    Some(ClimbChangedWords {
        throw_swung: false,
        idle_time: -1,
        breath_time: -1,
        velocity_ramp: 0.0,
        last_velocity: [0.0; 3],
        velocity: [0.0; 3],
    })
}

/// Working-name seat-climb animation base of C_human::Do_ClimbInCarLR (no RVA
/// claimed: inline OR at mafia-re 113b5b6 game/actors/C_human.cpp:6644
/// inside Do_ClimbInCarLR 0x581eb0, with no standalone FUNCTION copy; only
/// the [`climb_seat_target`] gate carries that address). The seat parity
/// picks the climb-over direction off [`ANIM_AUTO_PRELEZ_L_TO_R`]; the seat
/// animation program stays DEFERRED with the animation owner.
pub fn climb_car_anim_base(seat: i32) -> i32 {
    (seat & 1) | ANIM_AUTO_PRELEZ_L_TO_R
}

/// Working-name model-change gate of C_human::Do_ClimbInCarLR (no RVA
/// claimed: inline gates at mafia-re 113b5b6 game/actors/C_human.cpp:6667
/// and :6669 inside Do_ClimbInCarLR 0x581eb0, with no standalone FUNCTION
/// copy; only the [`climb_seat_target`] gate carries that address). Rifles
/// and SMGs always change the model after a climb-over; pistols only from
/// the driver's seat. The ChangeWeaponModel call stays DEFERRED with the
/// weapon owner.
pub fn climb_car_weapon_model_gate(weapon_kind: u32, seat: i32) -> bool {
    weapon_kind == WEAPON_KIND_RIFLE
        || weapon_kind == WEAPON_KIND_SMG
        || (seat == 0 && weapon_kind == WEAPON_KIND_PISTOL)
}

/// GAME 0x583590 (RVA 0x183590) C_human::Do_Shoot entry gate (mafia-re 113b5b6
/// game/actors/C_human.cpp:6962-6966): a carried box or a carried body
/// refuses the press at once. The pistol/rifle/SMG/thrown/melee programs,
/// the changing-weapon handoff, the extended-anim clear, the throw timing
/// and the indicator/player-time effects stay DEFERRED.
pub fn shoot_entry_gate(carrying_box: bool, carrying_dead_body: bool) -> bool {
    !carrying_box && !carrying_dead_body
}

/// GAME 0x583f40 (RVA 0x183f40) C_human::Do_ThrowGrenade throw latch
/// (mafia-re 113b5b6 game/actors/C_human.cpp:7166-7183): while not ready, or
/// holding neither a Molotov nor a grenade, the leaf refuses; otherwise the
/// staged throw direction is latched and the swing cleared. The IsReady
/// verdict and the held-item id arrive staged (`is_ready`, `item_id`); the
/// DelExtendedAnim/PersonAnim calls, the HOD animation select, the indicator
/// clear and the game-time stamp stay DEFERRED with the animation/indicator
/// owners.
pub fn throw_grenade_throw_dir(is_ready: bool, item_id: i32, dir: [f32; 3]) -> Option<[f32; 3]> {
    if !is_ready {
        return None;
    }
    if item_id != GAMEITEM_MOLOTOV && item_id != GAMEITEM_GRENADE {
        return None;
    }
    Some(dir)
}

/// State words staged by the admitted C_human::Do_ThrowGrenade path (mafia-re
/// 113b5b6 game/actors/C_human.cpp:7174-7181).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrenadeThrowWords {
    /// The throw never counts as swung on the grenade path.
    pub throw_swung: bool,
    /// The overhand-throw animation selected through the animation owner.
    pub next_anim_id: i32,
    /// The game time stamped as the last fire time.
    pub last_fire_time: u32,
}

/// Working-name word latch of C_human::Do_ThrowGrenade (no RVA claimed:
/// inline writes at mafia-re 113b5b6 game/actors/C_human.cpp:7174-7181
/// inside Do_ThrowGrenade 0x583f40, with no standalone FUNCTION copy; only
/// the [`throw_grenade_throw_dir`] gate carries that address). The
/// DelExtendedAnim/PersonAnim calls and the indicator clear stay DEFERRED
/// with the animation/indicator owners; `game_time` is the staged clock.
pub fn grenade_throw_words(game_time: u32) -> GrenadeThrowWords {
    GrenadeThrowWords {
        throw_swung: false,
        next_anim_id: ANIM_HOD_VRCHEM_HOD,
        last_fire_time: game_time,
    }
}

/// Working-name melee-press gate of C_human::Do_Shoot (no RVA claimed:
/// inline gate at mafia-re 113b5b6 game/actors/C_human.cpp:7010 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy; only the entry gate
/// [`shoot_entry_gate`] carries that address). The press reaches the
/// fists/knuckle/knife/bat arm only outside a car seat and while no strike
/// animation runs (`strike_anim_time < 0`). `in_car_seat` stages whether the
/// caller rides a car actor seat; the game/animation owners stay DEFERRED.
pub fn shoot_melee_press_gate(in_car_seat: bool, strike_anim_time: i32) -> bool {
    !in_car_seat && strike_anim_time < 0
}

/// Working-name fists-release arm select of C_human::Do_Shoot (no RVA
/// claimed: inline branch at mafia-re 113b5b6 game/actors/C_human.cpp:7072
/// inside Do_Shoot 0x583590, with no standalone FUNCTION copy). True takes
/// the direct-strike arm (next id from the strike index), false the combo
/// reset arm. `action_state` is the staged HUMAN_ACTION_* word.
pub fn fists_release_continues(dt_ms: u32, strike_index: i32, action_state: i32) -> bool {
    dt_ms <= 500 && (strike_index != 3 || action_state != HUMAN_ACTION_STAND)
}

/// Working-name fists STAND strike id of C_human::Do_Shoot (no RVA claimed:
/// inline add at mafia-re 113b5b6 game/actors/C_human.cpp:7076 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy). Adds the staged
/// strike index to [`ANIM_BOJ_BOX_L_DIRECT`]. The SetWaitAnim/DelExtendedAnim
/// handoff stays DEFERRED with the animation owner.
pub fn fists_stand_strike_anim(strike_index: i32) -> i32 {
    strike_index + ANIM_BOJ_BOX_L_DIRECT
}

/// Working-name knife-release arm select of C_human::Do_Shoot (no RVA
/// claimed: inline branch at mafia-re 113b5b6 game/actors/C_human.cpp:7112
/// inside Do_Shoot 0x583590, with no standalone FUNCTION copy). True takes
/// the bod arm, false the kombo arm.
pub fn knife_release_continues(dt_ms: u32, strike_index: i32) -> bool {
    dt_ms <= 500 && strike_index != 3
}

/// Working-name knife STAND strike id of C_human::Do_Shoot (no RVA claimed:
/// inline add at mafia-re 113b5b6 game/actors/C_human.cpp:7116 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy). Adds the staged
/// strike index to [`ANIM_BOJ_NUZ_BOD`]. The SetWaitAnim/DelExtendedAnim
/// handoff stays DEFERRED with the animation owner.
pub fn knife_stand_strike_anim(strike_index: i32) -> i32 {
    strike_index + ANIM_BOJ_NUZ_BOD
}

/// Working-name bat-release arm select of C_human::Do_Shoot (no RVA claimed:
/// inline branch at mafia-re 113b5b6 game/actors/C_human.cpp:7138 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy). True takes the
/// left-hand strike arm, false the right-hand kombo arm.
pub fn bat_release_continues(dt_ms: u32, strike_index: i32) -> bool {
    dt_ms <= 500 && strike_index != 3
}

/// Working-name bat STAND strike id of C_human::Do_Shoot (no RVA claimed:
/// inline add at mafia-re 113b5b6 game/actors/C_human.cpp:7142 inside
/// Do_Shoot 0x583590, with no standalone FUNCTION copy). Adds the staged
/// strike index to [`ANIM_BOJ_BASB_Z_LH`]. The SetWaitAnim/DelExtendedAnim
/// handoff stays DEFERRED with the animation owner.
pub fn bat_stand_strike_anim(strike_index: i32) -> i32 {
    strike_index + ANIM_BOJ_BASB_Z_LH
}

/// Working-name strike damage of C_human::Do_Castrate/Do_HardHead (no RVA
/// claimed: inline expression at mafia-re 113b5b6
/// game/actors/C_human.cpp:7232 and :7255 inside Do_Castrate 0x584480 and
/// Do_HardHead 0x584550, with no standalone FUNCTION copy; only the strike
/// slices carry those addresses). The target energy drops by ten times the
/// striker strength. Both words arrive staged as f32; the PersonAnim
/// handoffs and property owners stay DEFERRED.
pub fn strike_energy_after(energy: f32, strength: f32) -> f32 {
    energy - strength * 10.0
}

/// Working-name target readiness gate shared by C_human::Do_Castrate and
/// C_human::Do_HardHead (no RVA claimed: inline null/IsReady gates at
/// mafia-re 113b5b6 game/actors/C_human.cpp:7216-7219 and :7240-7242 inside
/// Do_Castrate 0x584480 and Do_HardHead 0x584550, with no standalone
/// FUNCTION copy). The invulnerability-cheat refusal arrives staged through
/// [`strike_cheat_refusal`]; the IsReady verdict arrives staged as
/// `target_ready`.
pub fn strike_target_gate(human_present: bool, target_ready: bool) -> bool {
    human_present && target_ready
}

/// Working-name variant clamp of C_human::Do_ShockStart (no RVA claimed:
/// inline clamp at mafia-re 113b5b6 game/actors/C_human.cpp:8112-8115 inside
/// Do_ShockStart 0x587bc0, with no standalone FUNCTION copy; only the owned
/// select slice carries that address). Clamps the staged variant to 0..3.
pub fn shock_start_variant_clamp(variant: i32) -> i32 {
    variant.clamp(0, 3)
}

/// Working-name variant clamp of C_human::Do_ShockDown (no RVA claimed:
/// inline clamp at mafia-re 113b5b6 game/actors/C_human.cpp:8125-8128 inside
/// Do_ShockDown 0x587c20, with no standalone FUNCTION copy; only the owned
/// step slice carries that address). Clamps the staged variant to 0..2.
pub fn shock_down_variant_clamp(variant: i32) -> i32 {
    variant.clamp(0, 2)
}

/// Latch words staged by the C_human::Do_FuckingBox pickup arm (mafia-re
/// 113b5b6 game/actors/C_human.cpp:8570-8577).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxPickupLatchReset {
    /// The pickup never counts as thrown.
    pub throw_swung: bool,
    /// The pickup clears the reload-effects latch.
    pub reload_effects: bool,
    /// The pickup clears the held-shot latch.
    pub fire_held: bool,
}

/// Working-name latch reset of the C_human::Do_FuckingBox pickup arm (no RVA
/// claimed: inline clears at mafia-re 113b5b6 game/actors/C_human.cpp:8570,
/// :8575 and :8577 inside Do_FuckingBox 0x589140, with no standalone FUNCTION
/// copy; only the [`fucking_box_entry_gate`] gate carries that address). The
/// ChangeAnim program, the frame link/sector/pose program, the weapon-model
/// visibility, DelExtendedAnim/ResetWeaponEffects/Do_Aimed handoffs and the
/// using-object bookkeeping stay DEFERRED with their owners.
pub fn box_pickup_latch_reset() -> BoxPickupLatchReset {
    BoxPickupLatchReset {
        throw_swung: false,
        reload_effects: false,
        fire_held: false,
    }
}

/// Words staged by the C_human::Do_DeadBody pickup arm (mafia-re 113b5b6
/// game/actors/C_human.cpp:8754-8755 and :8821-8828).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeadBodyPickupWords {
    /// No carrier animation runs yet on pickup.
    pub dead_body_time: i32,
    /// The pickup animation selected through the animation owner.
    pub next_anim_id: i32,
    /// The pickup never counts as thrown.
    pub throw_swung: bool,
    /// The pickup clears the reload-effects latch.
    pub reload_effects: bool,
    /// The pickup clears the held-shot latch.
    pub fire_held: bool,
}

/// Working-name word latch of the C_human::Do_DeadBody pickup arm (no RVA
/// claimed: inline writes at mafia-re 113b5b6 game/actors/C_human.cpp:8754,
/// :8755, :8821 and :8826-8828 inside Do_DeadBody 0x589c20, with no standalone
/// FUNCTION copy; only the [`dead_body_entry_gate`] gate carries that
/// address). The ChangeAnim program, the carrier-human lookup, the frame
/// link/sector/pose program, the pickup sound, DelExtendedAnim/
/// ResetWeaponEffects/Do_Aimed handoffs and the using-object bookkeeping stay
/// DEFERRED with their owners.
pub fn dead_body_pickup_words() -> DeadBodyPickupWords {
    DeadBodyPickupWords {
        dead_body_time: -1,
        next_anim_id: ANIM_NOSENI_MRTVOLY_TOM_NAHOZENI,
        throw_swung: false,
        reload_effects: false,
        fire_held: false,
    }
}

/// Working-name animation-base list restored by the C_human::Do_FuckingBox
/// put-down arm (no RVA claimed: inline ChangeAnim restores at mafia-re
/// 113b5b6 game/actors/C_human.cpp:8476-8502 inside Do_FuckingBox 0x589140,
/// with no standalone FUNCTION copy; only the [`fucking_box_entry_gate`]
/// gate carries that address). Each base is restored with a NULL replacement
/// through the animation owner, which stays DEFERRED.
pub fn box_put_down_anim_bases() -> [&'static str; 14] {
    [
        "breath01a.i3d",
        "breath01b.i3d",
        "breath01c.i3d",
        "breath01d.i3d",
        "walk1.i3d",
        "back1.i3d",
        "left1.i3d",
        "right1.i3d",
        "strafL1.i3d",
        "strafR1.i3d",
        "walkL1.i3d",
        "walkR1.i3d",
        "backL1.i3d",
        "backR1.i3d",
    ]
}

/// GAME 0x589140 (RVA 0x189140) C_human::Do_FuckingBox entry gate (mafia-re
/// 113b5b6 game/actors/C_human.cpp:8459-8469; `FuckingBox` is the upstream
/// working-name family for the carried box, NOT original): a carried dead
/// body, a frame while already carrying, no frame while carrying nothing, or
/// an empty right hand refuses at once. The ChangeAnim programs, the frame
/// link/sector/pose program and the using-object bookkeeping stay DEFERRED.
pub fn fucking_box_entry_gate(
    frm_present: bool,
    carrying_box: bool,
    carrying_dead_body: bool,
    right_hand_present: bool,
) -> bool {
    if carrying_dead_body {
        return false;
    }
    if frm_present && carrying_box {
        return false;
    }
    if !frm_present && !carrying_box {
        return false;
    }
    if !right_hand_present {
        return false;
    }
    true
}

/// GAME 0x589680 (RVA 0x189680) C_human::Do_FuckingBoxCancel entry gate
/// (mafia-re 113b5b6 game/actors/C_human.cpp:8598-8602; `FuckingBox` is the
/// upstream working-name family for the carried box, NOT original): without
/// a box or without a right hand there is nothing to cancel. The car-volume
/// scan, the destination/start-point program and the ChangeAnim/model/invalid
/// -item program stay DEFERRED with the actor/scene/animation owners.
pub fn fucking_box_cancel_entry_gate(carrying_box: bool, right_hand_present: bool) -> bool {
    carrying_box && right_hand_present
}

/// GAME 0x589c20 (RVA 0x189c20) C_human::Do_DeadBody entry gate (mafia-re
/// 113b5b6 game/actors/C_human.cpp:8689-8699): a carried box, a frame while
/// already carrying, no frame while carrying nothing, or an empty right hand
/// refuses at once. The ChangeAnim programs, the frame link/sector/pose
/// program, the carrier-human lookup and the using-object bookkeeping stay
/// DEFERRED.
pub fn dead_body_entry_gate(
    frm_present: bool,
    carrying_box: bool,
    carrying_dead_body: bool,
    right_hand_present: bool,
) -> bool {
    if carrying_box {
        return false;
    }
    if frm_present && carrying_dead_body {
        return false;
    }
    if !frm_present && !carrying_dead_body {
        return false;
    }
    if !right_hand_present {
        return false;
    }
    true
}

/// Original front-seat using action (mafia-re 113b5b6 game/tools.h:51
/// USING_ACTION_GET_IN_FRONT 0x7d3): turned off while the player carries a
/// box or a dead body.
pub const USING_ACTION_GET_IN_FRONT: u32 = 0x7d3;
/// Original back-seat using action (mafia-re 113b5b6 game/tools.h:52
/// USING_ACTION_GET_IN_BACK 0x7d4): turned off while the player carries a
/// box or a dead body.
pub const USING_ACTION_GET_IN_BACK: u32 = 0x7d4;
/// Original board-train using action (mafia-re 113b5b6 game/tools.h:53
/// USING_ACTION_BOARD_TRAIN 0x7d7): turned off while the player carries a
/// box or a dead body.
pub const USING_ACTION_BOARD_TRAIN: u32 = 0x7d7;
/// Original hijack-car using action (mafia-re 113b5b6 game/tools.h:54
/// USING_ACTION_HIJACK_CAR 0x7d9): turned off while the player carries a
/// box or a dead body.
pub const USING_ACTION_HIJACK_CAR: u32 = 0x7d9;
/// Original pick-up-box using action (mafia-re 113b5b6 game/tools.h:55
/// USING_ACTION_PICK_UP_BOX 0x7da): turned off while the player carries a
/// box or a dead body.
pub const USING_ACTION_PICK_UP_BOX: u32 = 0x7da;
/// Original search-dead-body using action (mafia-re 113b5b6 game/tools.h:56
/// USING_ACTION_SEARCH_DEAD_BODY 0x7dc): turned off while the player carries
/// a box or a dead body.
pub const USING_ACTION_SEARCH_DEAD_BODY: u32 = 0x7dc;
/// Original move-dead-body using action (mafia-re 113b5b6 game/tools.h:57
/// USING_ACTION_MOVE_DEAD_BODY 0x7dd): turned off while the player carries a
/// box or a dead body.
pub const USING_ACTION_MOVE_DEAD_BODY: u32 = 0x7dd;
/// Original get-in-as-driver using action (mafia-re 113b5b6 game/tools.h:58
/// USING_ACTION_GET_IN_AS_DRIVER 0x7df): turned off while the player carries
/// a box or a dead body.
pub const USING_ACTION_GET_IN_AS_DRIVER: u32 = 0x7df;

/// Carried-load invalid actions shared by C_human::Do_FuckingBox,
/// C_human::Do_FuckingBoxCancel and C_human::Do_DeadBody (mafia-re 113b5b6
/// game/tools.h:51-58; turned off while the player carries at
/// game/actors/C_human.cpp:8510-8517, :8670-8677 and :8737-8744, back on at
/// :8580-8587 and :8829-8836).
/// Working name: the list is inlined at each site with no standalone
/// FUNCTION copy.
pub fn box_carry_invalid_actions() -> [u32; 8] {
    [
        USING_ACTION_GET_IN_FRONT,
        USING_ACTION_GET_IN_BACK,
        USING_ACTION_BOARD_TRAIN,
        USING_ACTION_HIJACK_CAR,
        USING_ACTION_PICK_UP_BOX,
        USING_ACTION_SEARCH_DEAD_BODY,
        USING_ACTION_MOVE_DEAD_BODY,
        USING_ACTION_GET_IN_AS_DRIVER,
    ]
}

/// Working-name pickup animation pairs of C_human::Do_FuckingBox (no RVA
/// claimed: inline ChangeAnim pairs at mafia-re 113b5b6
/// game/actors/C_human.cpp:8529-8563 inside Do_FuckingBox 0x589140, with no
/// standalone FUNCTION copy; only the [`fucking_box_entry_gate`] gate
/// carries that address). Each base animation is replaced with its
/// box-carry ("Bedna") variant through the animation owner, which stays
/// DEFERRED.
pub fn box_pickup_anim_pairs() -> [(&'static str, &'static str); 14] {
    [
        ("breath01a.i3d", "BednaStativ.i3d"),
        ("breath01b.i3d", "BednaStativ.i3d"),
        ("breath01c.i3d", "BednaStativ.i3d"),
        ("breath01d.i3d", "BednaStativ.i3d"),
        ("walk1.i3d", "BednaWalk.i3d"),
        ("back1.i3d", "BednaBack.i3d"),
        ("left1.i3d", "BednaLeft.i3d"),
        ("right1.i3d", "BednaRight.i3d"),
        ("strafL1.i3d", "BednaStrafL.i3d"),
        ("strafR1.i3d", "BednaStrafR.i3d"),
        ("walkL1.i3d", "BednaWalkL.i3d"),
        ("walkR1.i3d", "BednaWalkR.i3d"),
        ("backL1.i3d", "BednaBackL.i3d"),
        ("backR1.i3d", "BednaBackR.i3d"),
    ]
}

/// Latch words staged when the carried box is put down (mafia-re 113b5b6
/// game/actors/C_human.cpp:8503-8517, same tail in the
/// C_human::Do_FuckingBoxCancel found arm at :8662-8677 and the
/// C_human::Do_DeadBody drop arm at :8729-8744).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxPutDownLatchReset {
    /// The carrier animation id clears.
    pub anim_id: i32,
    /// Both weapon models switch back on.
    pub weapon_models_on: bool,
}

/// Working-name put-down words of the box carry (no RVA claimed: inline
/// writes shared by C_human::Do_FuckingBox 0x589140,
/// C_human::Do_FuckingBoxCancel 0x589680 and C_human::Do_DeadBody 0x589c20,
/// with no standalone FUNCTION copy; only the entry gates carry those
/// addresses). The ChangeAnim programs, the frame/sector/shadow program and
/// the using-object bookkeeping stay DEFERRED with their owners.
pub fn box_put_down_latch_reset() -> BoxPutDownLatchReset {
    BoxPutDownLatchReset {
        anim_id: 0,
        weapon_models_on: true,
    }
}

/// Destination program of the C_human::Do_FuckingBoxCancel found arm
/// (mafia-re 113b5b6 game/actors/C_human.cpp:8634-8643).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxCancelDestination {
    /// The box lies farther from its start than from the enemy destination:
    /// the destination advances.
    AdvanceNextDest,
    /// Otherwise the placement info is restored and the box re-added.
    RestoreAndRecompile,
}

/// Working-name destination select of C_human::Do_FuckingBoxCancel (no RVA
/// claimed: inline compare at mafia-re 113b5b6
/// game/actors/C_human.cpp:8634-8643 inside Do_FuckingBoxCancel 0x589680,
/// with no standalone FUNCTION copy; only the
/// [`fucking_box_cancel_entry_gate`] gate carries that address). `farther`
/// stages whether the squared box-to-start distance beats the squared
/// box-to-destination distance; the placement/scene owners stay DEFERRED.
pub fn box_cancel_destination_pick(farther: bool) -> BoxCancelDestination {
    if farther {
        BoxCancelDestination::AdvanceNextDest
    } else {
        BoxCancelDestination::RestoreAndRecompile
    }
}

/// Working-name pickup animation pairs of C_human::Do_DeadBody (no RVA
/// claimed: inline ChangeAnim pairs at mafia-re 113b5b6
/// game/actors/C_human.cpp:8764-8798 inside Do_DeadBody 0x589c20, with no
/// standalone FUNCTION copy; only the [`dead_body_entry_gate`] gate carries
/// that address). Each base animation is replaced with its body-carry
/// ("NoseniMrtvolyTom") variant through the animation owner, which stays
/// DEFERRED.
pub fn dead_body_pickup_anim_pairs() -> [(&'static str, &'static str); 14] {
    [
        ("breath01a.i3d", "NoseniMrtvolyTomStat.I3D"),
        ("breath01b.i3d", "NoseniMrtvolyTomStat.I3D"),
        ("breath01c.i3d", "NoseniMrtvolyTomStat.I3D"),
        ("breath01d.i3d", "NoseniMrtvolyTomStat.I3D"),
        ("walk1.i3d", "NoseniMrtvolyTomWalk.I3D"),
        ("back1.i3d", "NoseniMrtvolyTomBack.I3D"),
        ("left1.i3d", "NoseniMrtvolyTomLeft.I3D"),
        ("right1.i3d", "NoseniMrtvolyTomRight.I3D"),
        ("strafL1.i3d", "NoseniMrtvolyTomStrafL.I3D"),
        ("strafR1.i3d", "NoseniMrtvolyTomStrafR.I3D"),
        ("walkL1.i3d", "NoseniMrtvolyTomWalkL.I3D"),
        ("walkR1.i3d", "NoseniMrtvolyTomWalkR.I3D"),
        ("backL1.i3d", "NoseniMrtvolyTomBackL.I3D"),
        ("backR1.i3d", "NoseniMrtvolyTomBackR.I3D"),
    ]
}

/// Working-name pickup-sound gate of C_human::Do_DeadBody (no RVA claimed:
/// inline gate at mafia-re 113b5b6 game/actors/C_human.cpp:8807 inside
/// Do_DeadBody 0x589c20, with no standalone FUNCTION copy; only the
/// [`dead_body_entry_gate`] gate carries that address). The pickup sound
/// plays at high game sounds within 20 m (squared distance below 400);
/// `game_sounds` is the staged options word. The sound/scene owners stay
/// DEFERRED.
pub fn dead_body_pickup_sound_gate(game_sounds: i32, dist2: f32) -> bool {
    game_sounds >= OPTION_HIGH && dist2 < 400.0
}

#[cfg(test)]
mod do_small_actions_rva_tests {
    use super::*;

    #[test]
    fn change_weapon_rva_17f550_selects_entry_arm() {
        // GAME 0x57f550 (RVA 0x17f550).
        assert_eq!(
            change_weapon_entry(false, true),
            ChangeWeaponEntry::AlreadyChanging
        );
        assert_eq!(
            change_weapon_entry(false, false),
            ChangeWeaponEntry::StartChange
        );
        assert_eq!(
            change_weapon_entry(true, false),
            ChangeWeaponEntry::DirectModel
        );
        assert_eq!(
            change_weapon_entry(true, true),
            ChangeWeaponEntry::DirectModel
        );
    }

    #[test]
    fn reload_rva_185b40_guards_then_scans_to_reload() {
        // GAME 0x585b40 (RVA 0x185b40).
        let table = [(0, 100), (FIRE_ACTION_RELOAD, 200), (FIRE_ACTION_END, 0)];
        assert_eq!(
            reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 3, &table, false),
            Some(ReloadFirePlan {
                step: 0,
                time: 100,
                shell_by_shell: false,
            })
        );
        assert_eq!(
            reload_fire_plan(false, false, true, WEAPON_KIND_SMG, 1, &table, true),
            Some(ReloadFirePlan {
                step: 0,
                time: 100,
                shell_by_shell: true,
            })
        );
        // Guards refuse.
        assert_eq!(
            reload_fire_plan(true, false, true, WEAPON_KIND_PISTOL, 3, &table, false),
            None
        );
        assert_eq!(
            reload_fire_plan(false, true, true, WEAPON_KIND_PISTOL, 3, &table, false),
            None
        );
        assert_eq!(
            reload_fire_plan(false, false, false, WEAPON_KIND_PISTOL, 3, &table, false),
            None
        );
        assert_eq!(
            reload_fire_plan(false, false, true, WEAPON_KIND_FISTS, 3, &table, false),
            None
        );
        assert_eq!(
            reload_fire_plan(false, false, true, 4, 3, &table, false),
            None
        );
        assert_eq!(
            reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 0, &table, false),
            None
        );
        assert_eq!(
            reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 3, &[], false),
            None
        );
        // Reload at step zero keeps step zero with zero time.
        let leading = [(FIRE_ACTION_RELOAD, 50), (FIRE_ACTION_END, 0)];
        assert_eq!(
            reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 2, &leading, false),
            Some(ReloadFirePlan {
                step: 0,
                time: 0,
                shell_by_shell: false,
            })
        );
        // No reload step: the end index is kept with zero time.
        let plain = [(0, 100), (0, 150), (FIRE_ACTION_END, 0)];
        assert_eq!(
            reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 2, &plain, false),
            Some(ReloadFirePlan {
                step: 2,
                time: 0,
                shell_by_shell: false,
            })
        );
    }

    #[test]
    fn play_anim_rva_185e80_clears_words_and_passes_track() {
        // GAME 0x585e80 (RVA 0x185e80).
        let live = do_play_anim_leaf(7, 1234);
        assert_eq!(live.reset.idle_time, -1);
        assert_eq!(live.reset.breath_time, -1);
        assert_eq!(live.reset.velocity, [0.0, 0.0, 0.0]);
        assert_eq!(live.reset.velocity_ramp, 0.0);
        assert!(!live.reset.test_ground);
        assert_eq!(live.reset.fall, 0.0);
        assert!(!live.reset.throw_swung);
        assert_eq!(live.action, Some(HUMAN_ACTION_TRACK));
        assert_eq!(live.length, 1234);
        let kept = do_play_anim_leaf(-1, 9);
        assert_eq!(kept.action, None);
        assert_eq!(kept.length, 9);
    }

    #[test]
    fn jump_rva_186190_refuses_carry_and_car() {
        // GAME 0x586190 (RVA 0x186190).
        assert!(jump_entry_gate(false, false, false));
        assert!(!jump_entry_gate(true, false, false));
        assert!(!jump_entry_gate(false, true, false));
        assert!(!jump_entry_gate(false, false, true));
    }

    #[test]
    fn climb_rva_186400_refuses_carry() {
        // GAME 0x586400 (RVA 0x186400).
        assert!(climb_entry_gate(false, false));
        assert!(!climb_entry_gate(true, false));
        assert!(!climb_entry_gate(false, true));
    }

    #[test]
    fn set_wait_anim_inline_select_stages_wait_past_250ms() {
        // Inline C_human::SetWaitAnim (mafia-re 113b5b6
        // game/actors/C_human.h:1158-1172, working name, no RVA): only a
        // length past 250 ms stages the wait words.
        assert_eq!(set_wait_anim_select(250), None);
        assert_eq!(set_wait_anim_select(0), None);
        assert_eq!(
            set_wait_anim_select(251),
            Some(WaitAnimWords {
                action_time: 1,
                last_velocity: [0.0, 0.0, 0.0],
                velocity_ramp: 0.0,
                action_state: HUMAN_ACTION_WAIT,
            })
        );
        assert_eq!(
            set_wait_anim_select(1000),
            Some(WaitAnimWords {
                action_time: 750,
                last_velocity: [0.0, 0.0, 0.0],
                velocity_ramp: 0.0,
                action_state: HUMAN_ACTION_WAIT,
            })
        );
        assert_eq!(HUMAN_ACTION_WAIT, 5);
    }

    #[test]
    fn inline_strike_car_shot_stubs_pin_working_names() {
        // Inline C_human::SetFreeBoxingAnim, C_human::ShootingInCar and
        // C_human::TestShotCollision (mafia-re 113b5b6
        // game/actors/C_human.h:606-608 and :683-688, working names, no
        // RVA): explicit unsupported stubs while the animation-cache,
        // car/frame/shot and shot-skeleton owners stay DEFERRED.
        set_free_boxing_anim_unsupported();
        shooting_in_car_unsupported();
        test_shot_collision_unsupported();
    }

    #[test]
    fn human_savegame_rva_16f9e0_sums_staged_words() {
        // GAME 0x56f9e0 (RVA 0x16f9e0) C_human::SaveGameGetSize (mafia-re
        // 113b5b6 game/actors/C_human.cpp:1417-1425): base + 0x17e human
        // words + staged car/using-car/inventory words.
        assert_eq!(human_savegame_size(13, 8, 8, 0), 13 + 0x17e + 16);
        assert_eq!(human_savegame_size(0, 0, 0, 0), 0x17e);
        assert_eq!(
            human_savegame_size(100, 9, 10, 11),
            100 + 0x17e + 9 + 10 + 11
        );
    }

    #[test]
    fn side_jump_rva_187040_selects_base_and_side() {
        // GAME 0x587040 (RVA 0x187040).
        assert_eq!(
            side_jump_select(
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                0,
                false,
                false
            ),
            Some(ANIM_USKOK_LEFT_BACK)
        );
        assert_eq!(
            side_jump_select(
                [1.0, 0.0, 0.0],
                [-1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                0,
                false,
                false
            ),
            Some(ANIM_USKOK_RIGHT_FRONT)
        );
        assert_eq!(
            side_jump_select(
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                0,
                false,
                false
            ),
            Some(ANIM_USKOK_BACK_RIGHT)
        );
        assert_eq!(
            side_jump_select(
                [1.0, 0.0, 0.0],
                [0.0, 0.0, -1.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                0,
                false,
                false
            ),
            Some(ANIM_USKOK_FRONT_LEFT)
        );
        // Line side below the track bumps the id by one.
        assert_eq!(
            side_jump_select(
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, -1.0],
                [0.0, 0.0, 0.0],
                0,
                false,
                false
            ),
            Some(ANIM_USKOK_LEFT_BACK + 1)
        );
        // Carry and in-flight ids refuse.
        assert_eq!(
            side_jump_select(
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                0,
                true,
                false
            ),
            None
        );
        assert_eq!(
            side_jump_select(
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                0,
                false,
                true
            ),
            None
        );
        assert_eq!(
            side_jump_select(
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                ANIM_USKOK_LEFT_BACK,
                false,
                false
            ),
            None
        );
    }

    #[test]
    fn climb_seat_rva_181eb0_pairs_and_gates_occupancy() {
        // GAME 0x581eb0 (RVA 0x181eb0).
        assert_eq!(climb_seat_target(0, true, true, false), Some(1));
        assert_eq!(climb_seat_target(1, true, true, false), Some(0));
        assert_eq!(climb_seat_target(2, true, true, false), Some(3));
        assert_eq!(climb_seat_target(3, true, true, false), Some(2));
        assert_eq!(climb_seat_target(0, true, true, true), None);
        assert_eq!(climb_seat_target(0, false, true, false), None);
        assert_eq!(climb_seat_target(0, true, false, false), None);
        assert_eq!(climb_seat_target(-1, true, true, false), None);
    }

    #[test]
    fn shoot_rva_183590_refuses_carry() {
        // GAME 0x583590 (RVA 0x183590).
        assert!(shoot_entry_gate(false, false));
        assert!(!shoot_entry_gate(true, false));
        assert!(!shoot_entry_gate(false, true));
    }

    #[test]
    fn throw_grenade_rva_183f40_gates_ready_item_and_latches_dir() {
        // GAME 0x583f40 (RVA 0x183f40).
        let dir = [0.0, 1.0, 0.0];
        assert_eq!(throw_grenade_throw_dir(false, GAMEITEM_MOLOTOV, dir), None);
        assert_eq!(throw_grenade_throw_dir(true, 0, dir), None);
        assert_eq!(
            throw_grenade_throw_dir(true, GAMEITEM_MOLOTOV, dir),
            Some(dir)
        );
        assert_eq!(
            throw_grenade_throw_dir(true, GAMEITEM_GRENADE, dir),
            Some(dir)
        );
    }

    #[test]
    fn fucking_box_rva_189140_gates_frame_carry_and_hand() {
        // GAME 0x589140 (RVA 0x189140).
        assert!(fucking_box_entry_gate(true, false, false, true));
        assert!(fucking_box_entry_gate(false, true, false, true));
        assert!(!fucking_box_entry_gate(true, false, true, true));
        assert!(!fucking_box_entry_gate(true, true, false, true));
        assert!(!fucking_box_entry_gate(false, false, false, true));
        assert!(!fucking_box_entry_gate(true, false, false, false));
    }

    #[test]
    fn fucking_box_cancel_rva_189680_needs_box_and_hand() {
        // GAME 0x589680 (RVA 0x189680).
        assert!(fucking_box_cancel_entry_gate(true, true));
        assert!(!fucking_box_cancel_entry_gate(false, true));
        assert!(!fucking_box_cancel_entry_gate(true, false));
    }

    #[test]
    fn dead_body_rva_189c20_gates_frame_carry_and_hand() {
        // GAME 0x589c20 (RVA 0x189c20).
        assert!(dead_body_entry_gate(true, false, false, true));
        assert!(dead_body_entry_gate(false, false, true, true));
        assert!(!dead_body_entry_gate(true, true, false, true));
        assert!(!dead_body_entry_gate(true, false, true, true));
        assert!(!dead_body_entry_gate(false, false, false, true));
        assert!(!dead_body_entry_gate(true, false, false, false));
    }
}

#[cfg(test)]
mod working_name_small_leaves_tests {
    use super::*;

    #[test]
    fn change_weapon_anim_names_cover_how_and_stance() {
        // Working names: no RVA claimed (inline switch, C_human.cpp:6021-6040).
        assert_eq!(
            change_weapon_anim_name(HUMAN_WEAPON_ON_OFF, false),
            Some("gun stoj on off.i3d")
        );
        assert_eq!(
            change_weapon_anim_name(HUMAN_WEAPON_ON_OFF, true),
            Some("gun drep on off.i3d")
        );
        assert_eq!(
            change_weapon_anim_name(HUMAN_WEAPON_THROW_AWAY, false),
            Some("gun stoj zahozeni.i3d")
        );
        assert_eq!(
            change_weapon_anim_name(HUMAN_WEAPON_THROW_AWAY, true),
            Some("gun drep zahozeni.i3d")
        );
        assert_eq!(change_weapon_anim_name(2, false), None);
        assert_eq!(change_weapon_anim_name(-1, true), None);
    }

    #[test]
    fn change_weapon_latch_reset_clears_deterministic_words() {
        // Working name: no RVA claimed (inline clears, C_human.cpp:5992-6013).
        let reset = change_weapon_latch_reset();
        assert!(reset.changing);
        assert!(!reset.aimed);
        assert!(!reset.fire_held);
        assert!(!reset.throw_swung);
        assert!(!reset.reloading);
        assert!(!reset.reload_forced);
        assert!(!reset.loading_shells);
        assert!(!reset.reload_effects);
        assert_eq!(reset.strike_anim_time, -1);
        assert_eq!(reset.fire_step, 0);
        assert_eq!(reset.fire_time, 0);
    }

    #[test]
    fn reload_latch_select_claims_forced_and_shell_gates() {
        // Working name: no RVA claimed (inline writes, C_human.cpp:7539-7549).
        let plain = reload_latch_select(false, false, false);
        assert!(plain.reload_forced);
        assert!(plain.reload_effects);
        assert!(!plain.loading_shells);
        assert!(!plain.weapon_displaced);
        let shell = reload_latch_select(true, true, false);
        assert!(shell.loading_shells);
        assert!(!shell.weapon_displaced);
        let displaced = reload_latch_select(true, true, true);
        assert!(displaced.loading_shells);
        assert!(displaced.weapon_displaced);
        assert!(!reload_latch_select(true, false, true).loading_shells);
        assert!(!reload_latch_select(false, true, true).loading_shells);
    }

    #[test]
    fn strike_index_advances_within_window_and_wraps() {
        // Working name: no RVA claimed (inline update, C_human.cpp:7015-7022).
        assert_eq!(shoot_strike_index_next(0, 0), 1);
        assert_eq!(shoot_strike_index_next(2, 1199), 3);
        assert_eq!(shoot_strike_index_next(3, 0), 0);
        assert_eq!(shoot_strike_index_next(1, 1200), 0);
        assert_eq!(shoot_strike_index_next(3, 5000), 0);
        assert_eq!(shoot_strike_index_next(-1, 0), 0);
    }

    #[test]
    fn backswing_gate_needs_bat_and_fresh_strike() {
        // Working name: no RVA claimed (inline gate, C_human.cpp:7025-7037).
        assert!(shoot_backswing_gate(true, false, 201));
        assert!(!shoot_backswing_gate(true, false, 200));
        assert!(!shoot_backswing_gate(true, true, 500));
        assert!(!shoot_backswing_gate(false, false, 500));
        assert!(!shoot_backswing_gate(true, false, 0));
    }

    #[test]
    fn throw_hold_clamps_between_release_and_cap() {
        // Working name: no RVA claimed (inline window, C_human.cpp:7053-7056).
        assert_eq!(throw_hold_clamp(0), None);
        assert_eq!(throw_hold_clamp(400), None);
        assert_eq!(throw_hold_clamp(401), Some(401));
        assert_eq!(throw_hold_clamp(2000), Some(2000));
        assert_eq!(throw_hold_clamp(5000), Some(2000));
    }

    #[test]
    fn holster_model_change_tracks_item_id() {
        // Working name: no RVA claimed (inline compare, C_human.cpp:7563-7565).
        assert!(!holster_needs_model_change(7, 7));
        assert!(holster_needs_model_change(7, 8));
        assert!(holster_needs_model_change(0, 1));
    }

    #[test]
    fn drop_out_guard_needs_hands_and_items() {
        // Working name: no RVA claimed (inline guard, C_human.cpp:6148-6151).
        assert!(drop_out_items_gate(true, true, 1));
        assert!(!drop_out_items_gate(false, true, 1));
        assert!(!drop_out_items_gate(true, false, 1));
        assert!(!drop_out_items_gate(true, true, 0));
    }

    #[test]
    fn jump_anim_select_covers_run_stance_strafe_and_miss() {
        // Working name: no RVA claimed (inline branch, C_human.cpp:7650-7710).
        assert_eq!(
            jump_anim_select(ANIM_RUN1, WEAPON_KIND_PISTOL, false),
            JumpAnimSelect::RunClimbAttempt
        );
        assert_eq!(
            jump_anim_select(ANIM_RUN1, WEAPON_KIND_PISTOL, true),
            JumpAnimSelect::NoJump
        );
        assert_eq!(
            jump_anim_select(ANIM_WALK1, WEAPON_KIND_FISTS, false),
            JumpAnimSelect::StanceClimbAttempt
        );
        assert_eq!(
            jump_anim_select(ANIM_BREATH01C, WEAPON_KIND_FISTS, false),
            JumpAnimSelect::StanceClimbAttempt
        );
        assert_eq!(
            jump_anim_select(ANIM_WALK1, WEAPON_KIND_FISTS, true),
            JumpAnimSelect::NoJump
        );
        assert_eq!(
            jump_anim_select(ANIM_STRAFL1, WEAPON_KIND_PISTOL, false),
            JumpAnimSelect::LeftStrafe {
                anim_id: ANIM_JUMPL1,
                ff_direction: core::f32::consts::PI / 2.0,
            }
        );
        assert_eq!(
            jump_anim_select(ANIM_STRAFRL1, WEAPON_KIND_SMG, false),
            JumpAnimSelect::LeftStrafe {
                anim_id: ANIM_JUMPL3,
                ff_direction: core::f32::consts::PI / 2.0,
            }
        );
        assert_eq!(
            jump_anim_select(ANIM_STRAFR1, WEAPON_KIND_RIFLE, false),
            JumpAnimSelect::RightStrafe {
                anim_id: ANIM_JUMPR3,
                ff_direction: core::f32::consts::PI * 3.0 / 2.0,
            }
        );
        assert_eq!(
            jump_anim_select(ANIM_STRAFRR1, WEAPON_KIND_FISTS, true),
            JumpAnimSelect::RightStrafe {
                anim_id: ANIM_JUMPR1,
                ff_direction: core::f32::consts::PI * 3.0 / 2.0,
            }
        );
        assert_eq!(
            jump_anim_select(ANIM_JUMP1, WEAPON_KIND_PISTOL, false),
            JumpAnimSelect::NoJump
        );
        assert_eq!(
            jump_anim_select(0x7f, WEAPON_KIND_PISTOL, false),
            JumpAnimSelect::NoJump
        );
    }

    #[test]
    fn climb_reach_select_threshold_at_half_metre() {
        // Working name: no RVA claimed (inline select, C_human.cpp:7818-7819).
        assert_eq!(climb_reach_select(0.0), 1.0);
        assert_eq!(climb_reach_select(0.49), 1.0);
        assert_eq!(climb_reach_select(0.5), 1.25);
        assert_eq!(climb_reach_select(1.0), 2.5);
    }

    #[test]
    fn climb_anim_select_splits_at_zero_point_eight() {
        // Working name: no RVA claimed (inline select, C_human.cpp:7820-7826).
        assert_eq!(
            climb_anim_select(0.5),
            ClimbAnimSelect {
                anim_id: ANIM_NA_BEDNU_06M,
                scale: 0.5 / 0.6,
            }
        );
        assert_eq!(
            climb_anim_select(0.79),
            ClimbAnimSelect {
                anim_id: ANIM_NA_BEDNU_06M,
                scale: 0.79 / 0.6,
            }
        );
        assert_eq!(
            climb_anim_select(0.8),
            ClimbAnimSelect {
                anim_id: ANIM_NA_BEDNU_1M,
                scale: 0.8,
            }
        );
        assert_eq!(
            climb_anim_select(1.1),
            ClimbAnimSelect {
                anim_id: ANIM_NA_BEDNU_1M,
                scale: 1.1,
            }
        );
    }

    #[test]
    fn climb_seat_scale_dead_zone_and_ratio() {
        // Working name: no RVA claimed (inline ratio, C_human.cpp:6653-6661).
        assert_eq!(climb_seat_scale(2.0, 0.05), 1.0);
        assert_eq!(climb_seat_scale(2.0, -0.1), 1.0);
        assert_eq!(climb_seat_scale(1.5, 0.5), 3.0);
        assert_eq!(climb_seat_scale(-1.5, 0.5), 3.0);
    }

    #[test]
    fn climb_changed_reset_gates_on_animation_change() {
        // Working name: no RVA claimed (inline clears, C_human.cpp:7827-7843).
        assert_eq!(climb_changed_reset(3, 3), None);
        let words = climb_changed_reset(3, 4).expect("changed anim stages words");
        assert!(!words.throw_swung);
        assert_eq!(words.idle_time, -1);
        assert_eq!(words.breath_time, -1);
        assert_eq!(words.velocity_ramp, 0.0);
        assert_eq!(words.last_velocity, [0.0; 3]);
        assert_eq!(words.velocity, [0.0; 3]);
    }

    #[test]
    fn shoot_press_gun_words_cover_both_aim_arms() {
        // Working name: no RVA claimed (inline writes, C_human.cpp:6979-6986).
        let fresh = shoot_press_gun_words(false, Some([1.0, 2.0, 3.0]));
        assert!(fresh.fire_held);
        assert_eq!(fresh.aim_table, Some(FireActionTable::Aimed));
        assert_eq!(fresh.fire_step, Some(0));
        assert_eq!(fresh.throw_dir, Some([1.0, 2.0, 3.0]));
        let held = shoot_press_gun_words(true, None);
        assert!(held.fire_held);
        assert_eq!(held.aim_table, None);
        assert_eq!(held.fire_step, None);
        assert_eq!(held.throw_dir, None);
    }

    #[test]
    fn shoot_press_thrown_words_latch_first_swing() {
        // Working name: no RVA claimed (inline writes, C_human.cpp:6991-7003).
        assert_eq!(
            shoot_press_thrown_words(false, 1200),
            ShootThrownPress {
                throw_time: Some(1200),
                throw_swung: true,
            }
        );
        assert_eq!(
            shoot_press_thrown_words(true, 1200),
            ShootThrownPress {
                throw_time: None,
                throw_swung: true,
            }
        );
    }

    #[test]
    fn shoot_release_thrown_program_covers_idle_cancel_and_strike() {
        // Working name: no RVA claimed (inline branch, C_human.cpp:7049-7065).
        assert_eq!(
            shoot_release_thrown_program(false, 1000),
            ShootThrownRelease::Idle
        );
        assert_eq!(
            shoot_release_thrown_program(true, 400),
            ShootThrownRelease::CancelSwing
        );
        assert_eq!(
            shoot_release_thrown_program(true, 1000),
            ShootThrownRelease::ThrowStrike {
                clamped_dt_ms: 1000,
            }
        );
        assert_eq!(
            shoot_release_thrown_program(true, 5000),
            ShootThrownRelease::ThrowStrike {
                clamped_dt_ms: 2000,
            }
        );
    }

    #[test]
    fn throw_force_scale_matches_native_factor() {
        // Working name: no RVA claimed (inline scale, C_human.cpp:7054-7058).
        assert_eq!(throw_force_scale(1000, 2.0), 1000.0 * 0.015 * 2.0);
        assert_eq!(throw_force_scale(0, 5.0), 0.0);
        assert_eq!(throw_force_scale(2000, 0.0), 0.0);
    }

    #[test]
    fn holster_model_program_covers_all_branches() {
        // Working name: no RVA claimed (inline branch, C_human.cpp:7565-7576).
        assert_eq!(
            holster_model_program(false, 0, false),
            HolsterModelProgram {
                model: HolsterModelStep::Idle,
                drop_out: false,
            }
        );
        assert_eq!(
            holster_model_program(true, 2, true),
            HolsterModelProgram {
                model: HolsterModelStep::SkipDecrementAndModel,
                drop_out: true,
            }
        );
        assert_eq!(
            holster_model_program(true, 0, false),
            HolsterModelProgram {
                model: HolsterModelStep::ChangeWeapon,
                drop_out: false,
            }
        );
    }

    #[test]
    fn grenade_throw_words_latch_time_and_animation() {
        // Working name: no RVA claimed (inline writes, C_human.cpp:7174-7181).
        assert_eq!(
            grenade_throw_words(4321),
            GrenadeThrowWords {
                throw_swung: false,
                next_anim_id: ANIM_HOD_VRCHEM_HOD,
                last_fire_time: 4321,
            }
        );
    }

    #[test]
    fn weapon_drop_throw_away_needs_item_and_drop() {
        // Working name: no RVA claimed (inline chain, C_human.cpp:7593-7604).
        assert!(weapon_drop_throw_away(true, true));
        assert!(!weapon_drop_throw_away(false, true));
        assert!(!weapon_drop_throw_away(true, false));
        assert!(!weapon_drop_throw_away(false, false));
    }

    #[test]
    fn strike_cheat_refusal_spares_player_and_friend() {
        // Working name: no RVA claimed (inline gates, C_human.cpp:7221-7227
        // and :7244-7250).
        assert!(!strike_cheat_refusal(false, true, true));
        assert!(!strike_cheat_refusal(true, false, false));
        assert!(strike_cheat_refusal(true, true, false));
        assert!(strike_cheat_refusal(true, false, true));
    }

    #[test]
    fn change_weapon_fire_select_swaps_to_on_off() {
        // Working name: no RVA claimed (inline swap, C_human.cpp:6017-6019).
        assert_eq!(change_weapon_fire_select(), (FireActionTable::OnOff, 0));
    }

    #[test]
    fn melee_press_gate_needs_open_seat_and_idle_strike() {
        // Working name: no RVA claimed (inline gate, C_human.cpp:7010).
        assert!(shoot_melee_press_gate(false, -1));
        assert!(!shoot_melee_press_gate(true, -1));
        assert!(!shoot_melee_press_gate(false, 0));
        assert!(!shoot_melee_press_gate(true, 100));
    }

    #[test]
    fn fists_release_selects_direct_or_combo_arm() {
        // Working name: no RVA claimed (inline branch, C_human.cpp:7072).
        assert!(fists_release_continues(0, 0, HUMAN_ACTION_STAND));
        assert!(fists_release_continues(500, 2, HUMAN_ACTION_STAND));
        assert!(!fists_release_continues(501, 0, HUMAN_ACTION_STAND));
        assert!(fists_release_continues(100, 3, HUMAN_ACTION_WALK));
        assert!(!fists_release_continues(100, 3, HUMAN_ACTION_STAND));
    }

    #[test]
    fn fists_stand_anim_adds_index_to_direct_base() {
        // Working name: no RVA claimed (inline add, C_human.cpp:7076).
        assert_eq!(fists_stand_strike_anim(0), ANIM_BOJ_BOX_L_DIRECT);
        assert_eq!(fists_stand_strike_anim(2), ANIM_BOJ_BOX_L_DIRECT + 2);
        assert_eq!(fists_stand_strike_anim(-1), ANIM_BOJ_BOX_L_DIRECT - 1);
    }

    #[test]
    fn knife_release_selects_bod_or_kombo_arm() {
        // Working name: no RVA claimed (inline branch, C_human.cpp:7112).
        assert!(knife_release_continues(0, 0));
        assert!(knife_release_continues(500, 2));
        assert!(!knife_release_continues(501, 0));
        assert!(!knife_release_continues(100, 3));
    }

    #[test]
    fn knife_stand_anim_adds_index_to_bod_base() {
        // Working name: no RVA claimed (inline add, C_human.cpp:7116).
        assert_eq!(knife_stand_strike_anim(0), ANIM_BOJ_NUZ_BOD);
        assert_eq!(knife_stand_strike_anim(1), ANIM_BOJ_NUZ_BOD + 1);
    }

    #[test]
    fn bat_release_selects_left_or_right_arm() {
        // Working name: no RVA claimed (inline branch, C_human.cpp:7138).
        assert!(bat_release_continues(0, 0));
        assert!(bat_release_continues(500, 3 - 1));
        assert!(!bat_release_continues(501, 0));
        assert!(!bat_release_continues(0, 3));
    }

    #[test]
    fn bat_stand_anim_adds_index_to_left_base() {
        // Working name: no RVA claimed (inline add, C_human.cpp:7142).
        assert_eq!(bat_stand_strike_anim(0), ANIM_BOJ_BASB_Z_LH);
        assert_eq!(bat_stand_strike_anim(3), ANIM_BOJ_BASB_Z_LH + 3);
    }

    #[test]
    fn strike_damage_subtracts_tenfold_strength() {
        // Working name: no RVA claimed (inline expr, C_human.cpp:7232/:7255).
        assert_eq!(strike_energy_after(100.0, 2.0), 80.0);
        assert_eq!(strike_energy_after(0.0, 0.0), 0.0);
        assert_eq!(strike_energy_after(50.0, 0.5), 45.0);
    }

    #[test]
    fn strike_target_gate_needs_presence_and_readiness() {
        // Working name: no RVA claimed (inline gates, C_human.cpp:7216-7219).
        assert!(strike_target_gate(true, true));
        assert!(!strike_target_gate(false, true));
        assert!(!strike_target_gate(true, false));
        assert!(!strike_target_gate(false, false));
    }

    #[test]
    fn shock_start_variant_clamp_matches_native_bounds() {
        // Working name: no RVA claimed (inline clamp, C_human.cpp:8112-8115).
        assert_eq!(shock_start_variant_clamp(-5), 0);
        assert_eq!(shock_start_variant_clamp(0), 0);
        assert_eq!(shock_start_variant_clamp(3), 3);
        assert_eq!(shock_start_variant_clamp(9), 3);
    }

    #[test]
    fn shock_down_variant_clamp_matches_native_bounds() {
        // Working name: no RVA claimed (inline clamp, C_human.cpp:8125-8128).
        assert_eq!(shock_down_variant_clamp(-1), 0);
        assert_eq!(shock_down_variant_clamp(2), 2);
        assert_eq!(shock_down_variant_clamp(3), 2);
    }

    #[test]
    fn box_pickup_latch_clears_throw_reload_and_hold() {
        // Working name: no RVA claimed (inline clears, C_human.cpp:8570-8577).
        assert_eq!(
            box_pickup_latch_reset(),
            BoxPickupLatchReset {
                throw_swung: false,
                reload_effects: false,
                fire_held: false,
            }
        );
    }

    #[test]
    fn dead_body_pickup_words_stage_time_anim_and_latches() {
        // Working name: no RVA claimed (inline writes, C_human.cpp:8754-8755
        // and :8821-8828).
        assert_eq!(
            dead_body_pickup_words(),
            DeadBodyPickupWords {
                dead_body_time: -1,
                next_anim_id: ANIM_NOSENI_MRTVOLY_TOM_NAHOZENI,
                throw_swung: false,
                reload_effects: false,
                fire_held: false,
            }
        );
    }

    #[test]
    fn box_put_down_restores_fourteen_base_slots() {
        // Working name: no RVA claimed (inline restores, C_human.cpp:8476-8502).
        let bases = box_put_down_anim_bases();
        assert_eq!(bases.len(), 14);
        assert_eq!(bases[0], "breath01a.i3d");
        assert_eq!(bases[4], "walk1.i3d");
        assert_eq!(bases[13], "backR1.i3d");
    }

    #[test]
    fn net_direct_empty_runs_without_state() {
        // Working name: no RVA claimed (linker-folded empty, C_human.h:509-510
        // into 0x4ab130, whose RVA 0xab130 the frozen ledger already retains).
        HumanState::net_direct_empty();
    }

    #[test]
    fn universal_use_empty_runs_without_state() {
        // Working name: no RVA claimed (empty on the PC, C_human.h:594-595 and
        // C_human.cpp:10078-10081, folded into 0x4aabe0, whose RVA 0xaabe0 the
        // frozen ledger already retains).
        HumanState::universal_use_empty();
    }

    #[test]
    fn box_pickup_anim_pairs_map_bases_to_bedna() {
        // Working names: no RVA claimed (inline pairs, C_human.cpp:8529-8563).
        let pairs = box_pickup_anim_pairs();
        assert_eq!(pairs.len(), 14);
        assert_eq!(pairs[0], ("breath01a.i3d", "BednaStativ.i3d"));
        assert_eq!(pairs[4], ("walk1.i3d", "BednaWalk.i3d"));
        assert_eq!(pairs[13], ("backR1.i3d", "BednaBackR.i3d"));
    }

    #[test]
    fn box_carry_invalid_actions_lists_eight_ids() {
        // Working names: no RVA claimed (tools.h:51-58).
        let actions = box_carry_invalid_actions();
        assert_eq!(actions.len(), 8);
        assert_eq!(actions[0], 0x7d3);
        assert_eq!(actions[4], 0x7da);
        assert_eq!(actions[7], 0x7df);
    }

    #[test]
    fn box_put_down_latch_clears_anim_and_shows_models() {
        // Working names: no RVA claimed (inline words, C_human.cpp:8503-8517).
        let words = box_put_down_latch_reset();
        assert_eq!(
            words,
            BoxPutDownLatchReset {
                anim_id: 0,
                weapon_models_on: true,
            }
        );
    }

    #[test]
    fn box_cancel_destination_pick_splits_on_farther() {
        // Working name: no RVA claimed (inline compare, C_human.cpp:8634-8643).
        assert_eq!(
            box_cancel_destination_pick(true),
            BoxCancelDestination::AdvanceNextDest
        );
        assert_eq!(
            box_cancel_destination_pick(false),
            BoxCancelDestination::RestoreAndRecompile
        );
    }

    #[test]
    fn dead_body_pickup_anim_pairs_map_bases_to_tom() {
        // Working names: no RVA claimed (inline pairs, C_human.cpp:8764-8798).
        let pairs = dead_body_pickup_anim_pairs();
        assert_eq!(pairs.len(), 14);
        assert_eq!(pairs[0], ("breath01a.i3d", "NoseniMrtvolyTomStat.I3D"));
        assert_eq!(pairs[4], ("walk1.i3d", "NoseniMrtvolyTomWalk.I3D"));
        assert_eq!(pairs[13], ("backR1.i3d", "NoseniMrtvolyTomBackR.I3D"));
    }

    #[test]
    fn dead_body_pickup_sound_gate_needs_high_sounds_nearby() {
        use crate::mission_options::OPTION_MEDIUM;
        // Working name: no RVA claimed (inline gate, C_human.cpp:8807).
        assert!(dead_body_pickup_sound_gate(OPTION_HIGH, 399.0));
        assert!(!dead_body_pickup_sound_gate(OPTION_HIGH, 400.0));
        assert!(!dead_body_pickup_sound_gate(OPTION_MEDIUM, 0.0));
    }

    #[test]
    fn jump_changed_words_clear_throw_idle_breath_and_effects() {
        // Working name: no RVA claimed (inline clears, C_human.cpp:7712-7719).
        assert_eq!(
            jump_changed_words(),
            JumpChangedWords {
                throw_swung: false,
                idle_time: -1,
                breath_time: -1,
                reload_effects: false,
            }
        );
    }

    #[test]
    fn jump_run_words_flag_left_and_stage_takeoff() {
        // Working name: no RVA claimed (inline writes, C_human.cpp:7655-7662).
        assert_eq!(
            jump_run_words(100, 300),
            JumpRunWords {
                anim_left: true,
                velocity_y: 6.0,
            }
        );
        assert_eq!(
            jump_run_words(150, 300),
            JumpRunWords {
                anim_left: false,
                velocity_y: 6.0,
            }
        );
    }

    #[test]
    fn climb_wall_height_gate_splits_at_point_three_and_one_one() {
        // Working name: no RVA claimed (inline refuses, C_human.cpp:7787-7790).
        assert!(climb_wall_height_gate(0.3));
        assert!(climb_wall_height_gate(1.1));
        assert!(!climb_wall_height_gate(0.29));
        assert!(!climb_wall_height_gate(1.11));
    }

    #[test]
    fn climb_car_anim_base_ors_seat_parity_with_prelez() {
        // Working names: no RVA claimed (inline OR, C_human.cpp:6644:
        // `seat & 1 | ANIM_AUTO_PRELEZ_L_TO_R`, & binds tighter than |).
        assert_eq!(climb_car_anim_base(0), 0x130);
        assert_eq!(climb_car_anim_base(1), 0x131);
        assert_eq!(climb_car_anim_base(2), 0x130);
        assert_eq!(climb_car_anim_base(3), 0x131);
    }

    #[test]
    fn climb_car_weapon_model_gate_matches_kind_and_seat() {
        // Working names: no RVA claimed (inline gates, C_human.cpp:6667-6669).
        assert!(climb_car_weapon_model_gate(WEAPON_KIND_RIFLE, 3));
        assert!(climb_car_weapon_model_gate(WEAPON_KIND_SMG, 2));
        assert!(climb_car_weapon_model_gate(WEAPON_KIND_PISTOL, 0));
        assert!(!climb_car_weapon_model_gate(WEAPON_KIND_PISTOL, 1));
        assert!(!climb_car_weapon_model_gate(WEAPON_KIND_FISTS, 0));
    }

    #[test]
    fn shoot_is_melee_kind_admits_four_strike_kinds() {
        // Working names: no RVA claimed (inline cases, C_human.cpp:7006-7009).
        assert!(shoot_is_melee_kind(WEAPON_KIND_FISTS));
        assert!(shoot_is_melee_kind(WEAPON_KIND_KNUCKLEDUSTER));
        assert!(shoot_is_melee_kind(WEAPON_KIND_KNIFE));
        assert!(shoot_is_melee_kind(WEAPON_KIND_BAT));
        assert!(!shoot_is_melee_kind(WEAPON_KIND_PISTOL));
        assert!(!shoot_is_melee_kind(WEAPON_KIND_RIFLE));
        assert!(!shoot_is_melee_kind(WEAPON_KIND_SMG));
        assert!(!shoot_is_melee_kind(WEAPON_KIND_THROWN));
    }

    #[test]
    fn shoot_release_clears_fire_except_for_thrown() {
        // Working names: no RVA claimed (inline switch, C_human.cpp:7043-7159).
        assert!(shoot_release_clears_fire(WEAPON_KIND_PISTOL));
        assert!(shoot_release_clears_fire(WEAPON_KIND_RIFLE));
        assert!(shoot_release_clears_fire(WEAPON_KIND_SMG));
        assert!(shoot_release_clears_fire(WEAPON_KIND_FISTS));
        assert!(shoot_release_clears_fire(WEAPON_KIND_KNIFE));
        assert!(shoot_release_clears_fire(WEAPON_KIND_BAT));
        assert!(!shoot_release_clears_fire(WEAPON_KIND_THROWN));
    }
}

/// GAME 0x56e370 (RVA 0x16e370, VA 0x56e370) ai_loc::Init (mafia-re
/// 113b5b6 game/actors/C_human.cpp:1068-1075): stages the owning actor and
/// its staged world position, clears flags and time. The frame world-position
/// owner stays DEFERRED; the caller stages `world_pos`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiLoc {
    pub actor: u32,
    pub pos: [f32; 3],
    pub node: u32,
    pub other_node: u32,
    pub conn: u32,
    pub flags: u32,
    pub time: u32,
}

/// GAME 0x56e370 (RVA 0x16e370, VA 0x56e370) ai_loc::Init leaf.
pub fn ai_loc_init(actor: u32, world_pos: [f32; 3]) -> AiLoc {
    AiLoc {
        actor,
        pos: world_pos,
        node: 0,
        other_node: 0,
        conn: 0,
        flags: 0,
        time: 0,
    }
}

/// One staged ai_loc segment record (mafia-re 113b5b6
/// game/actors/C_human.h:221-229 ai_seg_stat 0x10 bytes): the special type,
/// the game time it was last found, the find count and the opaque special
/// identity. The segment owner stays DEFERRED; identity is never dereferenced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiSegStat {
    pub seg_type: u32,
    pub time: u32,
    pub count: i32,
    pub special: u32,
}

/// GAME 0x56e6f0 (RVA 0x16e6f0, VA 0x56e6f0) ai_loc::AddSegment (mafia-re
/// 113b5b6 game/actors/C_human.cpp:1141-1157): refreshes the matching special
/// (time update plus count increment) or pushes a new count-1 record. The
/// mission game-time owner stays DEFERRED; the caller stages `game_time`.
pub fn ai_loc_add_segment(segs: &mut Vec<AiSegStat>, seg_type: u32, special: u32, game_time: u32) {
    for seg in segs.iter_mut() {
        if seg.special == special {
            seg.time = game_time;
            seg.count = seg.count.wrapping_add(1);
            return;
        }
    }
    segs.push(AiSegStat {
        seg_type,
        time: game_time,
        count: 1,
        special,
    });
}

/// GAME 0x56e950 (RVA 0x16e950, VA 0x56e950) ai_loc::SegListUpdate
/// (mafia-re 113b5b6 game/actors/C_human.cpp:1159-1167): drops specials not
/// seen for 4 seconds by back-scan erase. The mission game-time owner stays
/// DEFERRED; the caller stages `game_time`. 32-bit wrapping matches the
/// native `uint` addition.
pub fn ai_loc_seg_list_update(segs: &mut Vec<AiSegStat>, game_time: u32) {
    for index in (0..segs.len()).rev() {
        if segs[index].time.wrapping_add(4000) < game_time {
            segs.remove(index);
        }
    }
}

/// Staged AI blob flags (mafia-re 113b5b6 game/actors/C_human.h:271-275).
pub const AIBLOB_RUNNING: u32 = 0x1;
/// Staged crouching flag of ai_blob::flags (mafia-re 113b5b6 C_human.h:272).
pub const AIBLOB_CROUCHING: u32 = 0x2;
/// Staged firing flag of ai_blob::flags (mafia-re 113b5b6 C_human.h:273).
pub const AIBLOB_FIRING: u32 = 0x4;
/// Staged jumping flag of ai_blob::flags (mafia-re 113b5b6 C_human.h:274).
pub const AIBLOB_JUMPING: u32 = 0x8;
/// Unnamed jump animation id read by the blob switch (mafia-re 113b5b6
/// game/actors/C_actor.h: ANIM_UNKNOWN_5E 0x5e).
pub const ANIM_UNKNOWN_5E: i32 = 0x5e;
/// Running-jump animation id read by the blob switch (mafia-re 113b5b6
/// game/actors/C_actor.h: ANIM_JUMPRX1 0x60).
pub const ANIM_JUMPRX1: i32 = 0x60;

/// One staged ai_blob record (mafia-re 113b5b6 game/actors/C_human.h:258-269
/// 0x24 bytes): metre-raised position, frame direction delta, game time,
/// state flags and opaque owner identity. Frame/model owners stay DEFERRED.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiBlob {
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub time: u32,
    pub flags: u32,
    pub actor: u32,
}

impl Default for AiBlob {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            dir: [0.0; 3],
            time: 0,
            flags: 0,
            actor: 0,
        }
    }
}

/// Staged ai_blob_log owner (mafia-re 113b5b6 game/actors/C_human.h:277-292
/// 0x244 bytes): sixteen slots plus the last index, -1 for none.
#[derive(Clone, Debug, PartialEq)]
pub struct AiBlobLog {
    pub blobs: [AiBlob; 16],
    pub last: i32,
}

impl Default for AiBlobLog {
    fn default() -> Self {
        Self {
            blobs: [AiBlob::default(); 16],
            last: -1,
        }
    }
}

/// GAME 0x56eeb0 (RVA 0x16eeb0, VA 0x56eeb0) ai_blob_log::Clear (mafia-re
/// 113b5b6 game/actors/C_human.cpp:1218-1223): zeroes the sixteen slots and
/// resets the last index to -1.
pub fn blob_log_clear(log: &mut AiBlobLog) {
    log.blobs = [AiBlob::default(); 16];
    log.last = -1;
}

/// GAME 0x56ee60 (RVA 0x16ee60, VA 0x56ee60) ai_blob_log::GetBlob (mafia-re
/// 113b5b6 game/actors/C_human.cpp:1205-1216): copies the slot `back` before
/// the last (`(last - back) & 0xf`), or None for an empty log and for
/// `back > last`. The native heap copy becomes a value copy here; no owner
/// is allocated.
pub fn blob_log_get(log: &AiBlobLog, back: u32) -> Option<AiBlob> {
    if log.last < 0 {
        return None;
    }
    if back > log.last as u32 {
        return None;
    }
    let index = (log.last as u32).wrapping_sub(back) & 0xf;
    Some(log.blobs[index as usize])
}

/// GAME 0x56ea00 (RVA 0x16ea00, VA 0x56ea00) ai_blob_log::Blob (mafia-re
/// 113b5b6 game/actors/C_human.cpp:1169-1203): logs the staged frame position
/// (raised by one metre) and direction unless the last record is less than
/// 500 ms old. Direction is the normalized delta from the previous slot when
/// it has an owner, else the staged frame direction. Flags stage crouching,
/// firing and the masked walk/jump animation switch. Frame, mission
/// game-time and animation-table owners stay DEFERRED; every input arrives
/// staged. Returns whether a slot was written.
pub fn blob_log_push(
    log: &mut AiBlobLog,
    owner: u32,
    frame_pos: [f32; 3],
    frame_dir: [f32; 3],
    game_time: u32,
    crouching: bool,
    fire_held: bool,
    anim_id: i32,
) -> bool {
    if log.last != -1 {
        let cur = log.blobs[(log.last as u32 & 0xf) as usize];
        if game_time < cur.time.wrapping_add(500) {
            return false;
        }
    }
    let prev_index = (log.last as u32 & 0xf) as usize;
    let prev_actor = log.blobs[prev_index].actor;
    let prev_pos = log.blobs[prev_index].pos;
    log.last = log.last.wrapping_add(1);
    let index = (log.last as u32 & 0xf) as usize;
    let slot = &mut log.blobs[index];
    slot.actor = owner;
    slot.time = game_time;
    slot.pos = [frame_pos[0], frame_pos[1] + 1.0, frame_pos[2]];
    if prev_actor != 0 {
        slot.dir = normalize_strafe_vector([
            slot.pos[0] - prev_pos[0],
            slot.pos[1] - prev_pos[1],
            slot.pos[2] - prev_pos[2],
        ]);
    } else {
        slot.dir = frame_dir;
    }
    slot.flags = 0;
    if crouching {
        slot.flags |= AIBLOB_CROUCHING;
    }
    if fire_held {
        slot.flags |= AIBLOB_FIRING;
    }
    match anim_id & ANIM_BASE {
        id if id == ANIM_RUN1 => slot.flags |= AIBLOB_RUNNING,
        id if id == ANIM_UNKNOWN_5E || id == ANIM_JUMP1 => slot.flags |= AIBLOB_JUMPING,
        id if id == ANIM_JUMPRX1 => slot.flags |= AIBLOB_JUMPING | AIBLOB_RUNNING,
        _ => {}
    }
    true
}

/// Ground-height probe boundary shared by the delta helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundDeltaError {
    Unsupported { entry: u32 },
}

/// GAME 0x56eed0 (RVA 0x16eed0, VA 0x56eed0) `_get_delta_y_`
/// (`C_human.cpp:1249-1257`): probes vertically from `(x, y + 1.0, z)` along
/// `(0, -6.0, 0)` with dynamic-collision mask `0`, returning `hit.y - pos.y`
/// on a finite hit or `0.0` on miss.
pub const GET_DELTA_Y_ENTRY: u32 = 0x56eed0;

/// GAME 0x56eed0 (RVA 0x16eed0, VA 0x56eed0) `_get_delta_y_`.
pub fn ground_delta_y(pos: [f32; 3], collision: &mut dyn HumanCollisionProbe) -> f32 {
    if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return 0.0;
    }
    let from = [pos[0], pos[1] + 1.0, pos[2]];
    let dir = [0.0, -6.0, 0.0];
    if let Some(hit) = collision.test_line_v(from, dir, 0, 0) {
        let delta = hit.pos[1] - pos[1];
        if delta.is_finite() {
            return delta;
        }
    }
    0.0
}

/// GAME 0x56ef50 (RVA 0x16ef50, VA 0x56ef50) `_get_delta_nodyn_y_`
/// (`C_human.cpp:1260-1268`): probes vertically from `(x, y + 1.0, z)` along
/// `(0, -6.0, 0)` excluding dynamic objects (`COLF_ALL`), returning
/// `hit.y - pos.y` on a finite hit or `0.0` on miss.
pub const GET_DELTA_NODYN_Y_ENTRY: u32 = 0x56ef50;

/// GAME 0x56ef50 (RVA 0x16ef50, VA 0x56ef50) `_get_delta_nodyn_y_`.
pub fn ground_delta_nodyn_y(pos: [f32; 3], collision: &mut dyn HumanCollisionProbe) -> f32 {
    if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return 0.0;
    }
    let from = [pos[0], pos[1] + 1.0, pos[2]];
    let dir = [0.0, -6.0, 0.0];
    if let Some(hit) = collision.test_line_v(from, dir, COLF_ALL, 0) {
        let delta = hit.pos[1] - pos[1];
        if delta.is_finite() {
            return delta;
        }
    }
    0.0
}

/// GAME 0x56f760 (RVA 0x16f760, VA 0x56f760) _ReadOldCharStruct (mafia-re
/// 113b5b6 game/actors/C_human.cpp:1323-1349): maps the first save versions'
/// sixteen floats onto the sixteen max-property slots, scaling the four limb
/// energies by `1 / (1 - old[1])` while `old[1]` sits in `(0, 1]`. The chunk
/// owner stays DEFERRED; the sixteen words arrive staged.
pub fn read_old_char_struct(old: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    let mut factor = 1.0f32;
    if old[1] > 0.0 && old[1] <= 1.0 {
        factor = 1.0 / (1.0 - old[1]);
    }
    out[0] = old[0];
    out[1] = old[2] * factor;
    out[2] = old[3] * factor;
    out[3] = old[4] * factor;
    out[4] = old[5] * factor;
    out[5] = old[6] * factor;
    out[6] = old[7];
    out[7] = old[8];
    out[8] = old[9];
    out[9] = old[10];
    out[10] = old[11];
    out[11] = old[12];
    out[12] = old[13];
    out[13] = old[14];
    out[14] = old[15];
    out[15] = 0.5;
    out
}

/// GAME 0x56f8c0 (RVA 0x16f8c0, VA 0x56f8c0) _ReadOldCharStructVer4
/// (mafia-re 113b5b6 game/actors/C_human.cpp:1351-1373): maps version 4's
/// fifteen floats onto the first fifteen max-property slots and fixes the
/// sixteenth to 0.5. The chunk owner stays DEFERRED; words arrive staged.
pub fn read_old_char_struct_ver4(old: &[f32; 15]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for (index, word) in old.iter().enumerate() {
        out[index] = *word;
    }
    out[15] = 0.5;
    out
}

/// GAME 0x56f210 (RVA 0x16f210, VA 0x56f210) C_human::~C_human gate
/// (mafia-re 113b5b6 game/actors/C_human.cpp:1274-1280): the destructor stops
/// the model's first animation only while a frame is present and its type is
/// a model. The frame/model owner stays DEFERRED; the caller stages the two
/// verdicts. Returns whether `StopAnimation(0)` runs.
pub fn human_dtor_stop_anim(frame_present: bool, is_model: bool) -> bool {
    frame_present && is_model
}

/// Interpolated death step of C_human::ProcessDeathPos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeathStep {
    pub new_time: i32,
    pub pos: [f32; 3],
}

/// GAME 0x58cec0 (RVA 0x18cec0, VA 0x58cec0) C_human::ProcessDeathPos
/// (mafia-re 113b5b6 game/actors/C_human.cpp:9578-9590): advances the death
/// clock by the staged step, clamps it at the staged length and interpolates
/// `death_pos + death_move * (new_time / length)`. Returns None while the
/// length is negative or the clock already reached it. The frame
/// `SetPos/Update` owner stays DEFERRED; the position is returned staged.
pub fn process_death_pos(
    death_time: i32,
    death_length: i32,
    step_ms: u32,
    death_pos: [f32; 3],
    death_move: [f32; 3],
) -> Option<DeathStep> {
    if death_length < 0 || death_time >= death_length {
        return None;
    }
    let mut new_time = death_time.wrapping_add(step_ms as i32);
    if new_time > death_length {
        new_time = death_length;
    }
    let factor = new_time as f32 / death_length as f32;
    Some(DeathStep {
        new_time,
        pos: [
            death_pos[0] + death_move[0] * factor,
            death_pos[1] + death_move[1] * factor,
            death_pos[2] + death_move[2] * factor,
        ],
    })
}

/// Wall-egress probe boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallPushError {
    Unsupported { entry: u32 },
}

/// GAME 0x58c4f0 (RVA 0x18c4f0, VA 0x58c4f0) `PushOutOfWalls`
/// (`C_human.cpp:9525-9562`): scans bone points in reverse order for walls
/// steeper than 45 degrees (`angle > PI * 0.25`) between the frame origin
/// (raised by 0.1) and each point, then shifts the frame out from the deepest
/// penetration by its distance plus 0.3.
pub const PUSH_OUT_OF_WALLS_ENTRY: u32 = 0x58c4f0;

/// GAME 0x58c4f0 (RVA 0x18c4f0, VA 0x58c4f0) `PushOutOfWalls`.
pub fn push_out_of_walls(
    frame: &mut DeathFrameState,
    pts: &[[f32; 3]],
    collision: &mut dyn HumanCollisionProbe,
) -> bool {
    let mut best: Option<usize> = None;
    let mut best_dist = -1.0f32;
    let mut best_hit = [0.0f32; 3];
    let steep_limit = std::f32::consts::PI * 0.25;
    for i in (0..pts.len()).rev() {
        let p = mat4_mul_point(pts[i], &frame.world_matrix);
        let mut from = frame.world_pos;
        let dir = vec3_sub(p, from);
        from[1] += 0.1;
        if let Some(hit) = collision.test_line_h(from, dir, COLF_ALL, 0) {
            let angle = vec3_angle_to(hit.normal, [0.0, 1.0, 0.0]);
            if angle.is_finite() && angle > steep_limit {
                let pen = vec3_sub(hit.pos, p);
                let sq = vec3_square(pen);
                if sq.is_finite() && sq > best_dist {
                    best = Some(i);
                    best_dist = sq;
                    best_hit = hit.pos;
                }
            }
        }
    }
    if let Some(best_idx) = best {
        let p = mat4_mul_point(pts[best_idx], &frame.world_matrix);
        let dir = vec3_sub(best_hit, p);
        let len = vec3_magnitude(dir);
        let push = vec3_scale(vec3_normalize(dir), len + 0.3);
        frame.pos = vec3_add(frame.pos, push);
        frame.updated = true;
        return true;
    }
    false
}

/// GAME 0x58bf30 (RVA 0x18bf30, VA 0x58bf30) `SettleOnGround`
/// (`C_human.cpp:9482-9519`): lifts/lowers the frame by the mean ground
/// offset under the transformed bone points (1 m above to 2 m below) and
/// aligns `local_matrix` to the mean normal of ground less than 63 degrees
/// (`PI * 0.35`) steep.
pub const SETTLE_ON_GROUND_ENTRY: u32 = 0x58bf30;

/// GAME 0x58bf30 (RVA 0x18bf30, VA 0x58bf30) `SettleOnGround`.
pub fn settle_on_ground(
    frame: &mut DeathFrameState,
    pts: &[[f32; 3]],
    collision: &mut dyn HumanCollisionProbe,
) {
    let mut normal = [0.0f32; 3];
    let mut height = 0.0f32;
    let mut count = 0.0f32;
    let slope_limit = std::f32::consts::PI * 0.35;
    for i in (0..pts.len()).rev() {
        let mut p = mat4_mul_point(pts[i], &frame.world_matrix);
        let y = p[1];
        p[1] += 1.0;
        if let Some(hit) = collision.test_line_v(p, [0.0, -3.0, 0.0], COLF_ALL, 0) {
            height += hit.pos[1] - y + pts[i][1];
            count += 1.0;
            let angle = vec3_angle_to(hit.normal, [0.0, 1.0, 0.0]);
            if angle.is_finite() && angle < slope_limit {
                normal = vec3_add(normal, hit.normal);
            }
        }
    }
    if vec3_square(normal) >= 1e-16 {
        let norm_world = vec3_normalize(normal);
        let inv_parent = mat4_inverse(&frame.parent_matrix).unwrap_or_else(mat4_identity);
        let norm_local = mat4_mul_dir(norm_world, &inv_parent);
        let side = vec3_cross(frame.dir, norm_local);
        let new_dir = vec3_cross(norm_local, side);
        mat4_set_dir3(&mut frame.local_matrix, new_dir, norm_local);
        frame.frm_flags = (frame.frm_flags
            & !(FRMFLAGS_HR_BOUND_W_VALID
                | FRMFLAGS_WMAT_VALID
                | FRMFLAGS_QUAT_VALID
                | FRMFLAGS_ROT_VALID))
            | FRMFLAGS_UPDATE
            | FRMFLAGS_MAT_VALID;
    }
    if count > 0.0 {
        height /= count;
    }
    frame.pos[1] += height;
    frame.updated = true;
}

/// GAME 0x58c980 (RVA 0x18c980, VA 0x58c980) `SlideOffEdge`
/// (`C_human.cpp:9569-9630`): shifts a body hanging over an edge from the
/// supported side toward the unsupported side (clamped to any wall), or lowers
/// a floating body to the nearest ground within 50 m (when `0.1 < sq < 9999`).
pub const SLIDE_OFF_EDGE_ENTRY: u32 = 0x58c980;

/// GAME 0x58c980 (RVA 0x18c980, VA 0x58c980) `SlideOffEdge`.
pub fn slide_off_edge(
    frame: &mut DeathFrameState,
    neck: [f32; 3],
    base: [f32; 3],
    feet: [f32; 3],
    collision: &mut dyn HumanCollisionProbe,
) -> bool {
    let neck = mat4_mul_point(neck, &frame.world_matrix);
    let base = mat4_mul_point(base, &frame.world_matrix);
    let feet = mat4_mul_point(feet, &frame.world_matrix);
    let on_neck = collision
        .test_line_v(neck, [0.0, -0.5, 0.0], COLF_ALL, 0)
        .is_some();
    let on_base = collision
        .test_line_v(base, [0.0, -0.5, 0.0], COLF_ALL, 0)
        .is_some();
    let on_feet = collision
        .test_line_v(feet, [0.0, -0.5, 0.0], COLF_ALL, 0)
        .is_some();
    if (on_neck && on_base && on_feet) || (on_neck && on_feet) {
        return false;
    }
    if !on_neck && !on_base && !on_feet {
        let mut best = 10000.0f32;
        for pt in [neck, base, feet] {
            if let Some(hit) = collision.test_line_v(pt, [0.0, -50.0, 0.0], COLF_ALL, 0) {
                let d = vec3_square(vec3_sub(pt, hit.pos));
                if d.is_finite() && d < best {
                    best = d;
                }
            }
        }
        if best < 9999.0 && best > 0.1 {
            frame.pos[1] -= best.sqrt();
            frame.updated = true;
            return true;
        }
        return false;
    }
    let (from, mut dir) = if on_neck {
        if on_base {
            (neck, vec3_sub(base, feet))
        } else {
            (neck, vec3_sub(neck, feet))
        }
    } else if on_base {
        (feet, vec3_sub(base, neck))
    } else {
        (feet, vec3_sub(feet, neck))
    };
    if let Some(hit) = collision.test_line_h(from, dir, COLF_ALL, 0) {
        dir = vec3_sub(hit.pos, from);
    }
    frame.pos = vec3_add(frame.pos, dir);
    frame.updated = true;
    true
}

/// Animation-note callback boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HumanNotifyError {
    Unsupported { entry: u32 },
}

/// Entry VA of `human_notify_callback` (`Game.exe` RVA `0x16d130`, VA `0x56d130`),
/// ported in [`human_notify_callback`].
pub const HUMAN_NOTIFY_CALLBACK_ENTRY: u32 = 0x56d130;

/// GAME 0x56d130 (RVA 0x16d130, VA 0x56d130) `human_notify_callback`
/// (`C_human.cpp:801-1086`): dispatches all model animation-note events on a
/// human's `"notify"` frame — footstep audio/arena/tracks, fall sounds and
/// landing particles, car doors, note-fire holds, weapon hand/target swaps,
/// weapon change/sound, grenade throws, stage-blend finish, reload/pump weapon
/// effects, car-sit audio, and police/generic screams. Always returns `0`.
pub fn human_notify_callback(
    human: Option<&mut HumanState>,
    _message: u32,
    param1: u32,
    _param2: u32,
    backend: &mut dyn HumanNotifyBackend,
) -> u32 {
    if !backend.has_frame() {
        return 0;
    }
    let Some(human) = human else {
        return 0;
    };
    let actor_type = backend.actor_type();
    if actor_type != ACTOR_ENTITY && actor_type != ACTOR_PLAYER {
        return 0;
    }
    match param1 {
        NOTE_STEP_R | NOTE_STEP_L => {
            let game_time = backend.game_time();
            if game_time.wrapping_sub(human.runtime.step_time) <= 300 {
                return 0;
            }
            human.runtime.step_time = game_time;
            let speed_prop = human.current_properties.speed_factor();
            let raw_vol = if speed_prop > 0.0 && speed_prop.is_finite() {
                vec3_magnitude(human.velocity) / speed_prop / 2.4
            } else {
                0.5
            };
            let volume = if raw_vol.is_finite() {
                raw_vol.clamp(0.5, 1.0)
            } else {
                0.5
            };
            let sound_min = if actor_type == ACTOR_PLAYER {
                OPTION_MEDIUM
            } else {
                OPTION_HIGH as u32
            };
            let mat_sound = backend.material_step_sound(human.runtime.ground_material);
            let cam_d = vec3_sub(backend.camera_world_pos(), backend.frame_world_pos());
            if backend.game_sounds_option() >= sound_min
                && mat_sound != 0
                && vec3_square(cam_d) < 625.0
            {
                if let Some(step_snd) = human.runtime.step_sound {
                    if !backend.sound_is_playing(step_snd) {
                        backend.sound_set_on(step_snd, false, false);
                    }
                    if backend.sound_construct(step_snd, mat_sound) {
                        backend.sound_set_on(step_snd, true, false);
                        backend.sound_set_volume(step_snd, volume);
                    }
                }
            }
            let notify_pos = backend.notify_frame_world_pos();
            backend.sound_arena_emit(notify_pos, volume * 10.0, 0.5, 1);
            if human.track_steps <= 0 {
                return 0;
            }
            human.track_steps = human.track_steps.wrapping_sub(1);
            let foot_name = if param1 == NOTE_STEP_R {
                "r_foot"
            } else {
                "l_foot"
            };
            if let Some(foot_pos) = backend.child_world_pos(foot_name) {
                let track_pos = [foot_pos[0], foot_pos[1] + 0.3, foot_pos[2]];
                let alpha = if human.track_steps_max > 0 {
                    (f32::from(human.track_steps) + 2.0) / f32::from(human.track_steps_max)
                } else {
                    1.0
                }
                .clamp(0.0, 1.0);
                backend.create_track_effect(
                    track_pos,
                    [0.0, -1.0, 0.0],
                    backend.frame_world_dir(),
                    [0.08, 0.16, 0.5],
                    human.track_texture,
                    alpha,
                );
            }
        }
        NOTE_FALL_LOWER => {
            if backend.game_sounds_option() >= OPTION_HIGH as u32 {
                let vol = if (ANIM_JUMPL1..=ANIM_JUMPR3).contains(&human.anim_id) {
                    0.5
                } else {
                    1.0
                };
                let wp = backend.frame_world_pos();
                backend.play_3d_sound(SOUND_FALL_LOWER, [wp[0], wp[1] + 1.0, wp[2]], vol);
            }
        }
        NOTE_DOOR_OPEN | NOTE_DOOR_CLOSE => {
            if backend.do_snd_car_door() {
                let ratio = if param1 == NOTE_DOOR_OPEN { 1.0 } else { 0.0 };
                if let Some(c) = human.using_car {
                    if backend.actor_is_car(c) {
                        backend.open_car_door(c, human.seat, ratio, false);
                        return 0;
                    }
                }
                if let Some(c) = human.car {
                    if backend.actor_is_car(c) {
                        backend.open_car_door(c, human.seat, ratio, false);
                        return 0;
                    }
                }
                if let Some(c) = human.runtime.last_car {
                    if backend.actor_is_car(c) {
                        backend.open_car_door(c, human.seat, ratio, false);
                    }
                }
            }
        }
        NOTE_FIRE_HOLD => {
            human.fire_held = true;
            human.note_fire = true;
        }
        NOTE_FIRE_RELEASE => {
            human.fire_held = false;
            human.note_fire = false;
        }
        NOTE_WEAPON_TO_TARGET => {
            if (human.weapon_kind == WEAPON_KIND_RIFLE || human.weapon_kind == WEAPON_KIND_SMG)
                && !human.loading_shells
            {
                if let Some(lht) = human.runtime.left_hand_target {
                    backend.target_add_weapon(lht, human.runtime.weapon_model);
                }
            }
        }
        NOTE_WEAPON_FROM_TARGET => {
            if human.weapon_kind == WEAPON_KIND_RIFLE || human.weapon_kind == WEAPON_KIND_SMG {
                if let Some(lht) = human.runtime.left_hand_target {
                    backend.target_delete_weapon(lht, human.runtime.weapon_model);
                    human.weapon_displaced = true;
                }
            }
        }
        NOTE_WEAPON_TO_LEFT_HAND => {
            if human.weapon_kind == WEAPON_KIND_RIFLE || human.weapon_kind == WEAPON_KIND_SMG {
                if let Some(lht) = human.runtime.left_hand_target {
                    if let Some(wm) = human.runtime.weapon_model {
                        backend.target_delete_weapon(lht, Some(wm));
                        backend.link_weapon_to_left_hand(
                            wm,
                            human.runtime.left_hand,
                            I3DLINK_UPDMATRIX,
                        );
                        human.weapon_displaced = true;
                    }
                }
            }
        }
        NOTE_WEAPON_TO_RIGHT_HAND => {
            if !human.loading_shells && human.weapon_kind != 0 {
                if let Some(lht) = human.runtime.left_hand_target {
                    if let Some(wm) = human.runtime.weapon_model {
                        backend.reset_and_link_weapon_to_right_hand(wm, human.runtime.right_hand);
                        if human.weapon_kind == WEAPON_KIND_RIFLE
                            || human.weapon_kind == WEAPON_KIND_SMG
                        {
                            backend.target_add_weapon(lht, Some(wm));
                        }
                    }
                }
            }
        }
        NOTE_CHANGE_WEAPON => {
            if human.changing_weapon {
                backend.change_weapon_model();
            }
        }
        NOTE_WEAPON_SOUND => {
            let count = human.runtime.num_strike_frames.min(4);
            if count > 0 {
                human.runtime.striking = true;
                for i in 0..count {
                    human.runtime.strike_pos[i] = backend.strike_frame_world_pos(i);
                }
            }
            if let Some(ws) = human.runtime.weapon_sound {
                if backend.sound_is_playing(ws) {
                    backend.sound_set_on(ws, false, false);
                }
                let pos = if human.crouching {
                    [0.0, 0.6, 1.0]
                } else {
                    [0.0, 1.3, 1.0]
                };
                backend.sound_set_pos_and_update(ws, pos);
                let sid = backend.right_hand_weapon_sound_id();
                let _ = backend.sound_construct(ws, sid);
                backend.sound_set_on(ws, true, true);
            }
        }
        NOTE_THROW => {
            if let Some(wm) = human.runtime.weapon_model {
                let dir_norm = vec3_normalize(human.runtime.throw_dir);
                let pos = vec3_add(backend.weapon_model_world_pos(wm), dir_norm);
                let kind = if i32::from(human.inventory.right_hand().item_id()) == GAMEITEM_GRENADE
                {
                    NEWGRENADE_GRENADE
                } else {
                    NEWGRENADE_MOLOTOV
                };
                backend.spawn_thrown_grenade(kind, pos, human.runtime.throw_dir);
                backend.remove_right_hand_item();
                backend.change_weapon_model();
            }
        }
        NOTE_STAGE_BLEND_END => {
            let (stage_blending, blend_speed) = backend.anim_machine_stage_blending();
            if stage_blending {
                backend.anim_machine_set_blend(if blend_speed > 0.0 { 1.0 } else { 0.0 });
            }
        }
        x if x == WEAPON_EFFECT_OPEN as u32
            || x == WEAPON_EFFECT_CLOSE as u32
            || x == WEAPON_EFFECT_PUMP as u32
            || x == WEAPON_EFFECT_SHELLS as u32
            || x == WEAPON_EFFECT_NEW_CLIP as u32 =>
        {
            if human.reload_effects || x == WEAPON_EFFECT_PUMP as u32 {
                backend.start_weapon_effect(x as i32);
            }
        }
        NOTE_CAR_SIT => {
            let sound_min = if actor_type == ACTOR_PLAYER {
                OPTION_MEDIUM
            } else {
                OPTION_HIGH as u32
            };
            if backend.game_sounds_option() >= sound_min {
                let mut sid = SOUND_CAR_SIT;
                if let Some(c) = human.car {
                    if backend.actor_is_car(c) && backend.car_is_formula(c) {
                        sid = SOUND_SPORTCAR_SIT;
                    }
                }
                if let Some(c) = human.using_car {
                    if backend.actor_is_car(c) && backend.car_is_formula(c) {
                        sid = SOUND_SPORTCAR_SIT;
                    }
                }
                let wp = backend.frame_world_pos();
                backend.play_3d_sound(sid, [wp[0], wp[1] + 1.0, wp[2]], 1.0);
            }
        }
        NOTE_FALL_UPPER => {
            if backend.game_sounds_option() >= OPTION_HIGH as u32 {
                let vol = if (ANIM_JUMPL1..=ANIM_JUMPR3).contains(&human.anim_id) {
                    0.3
                } else {
                    1.0
                };
                let wp = backend.frame_world_pos();
                backend.play_3d_sound(SOUND_FALL_UPPER, [wp[0], wp[1] + 1.0, wp[2]], vol);
                if human.runtime.rendered && backend.particles_option() >= OPTION_HIGH as u32 {
                    if let Some(back_pos) = backend.child_world_pos("back2") {
                        backend.create_particle(PARTICLE_LANDING, back_pos, [0.0, 1.0, 0.0]);
                    }
                }
            }
        }
        NOTE_POLICE_SCREAM_1 => match backend.police_offence_count() {
            1 => backend.new_scream(VOICE_POLICE_SCREAM1_OFFENCES1),
            2 => backend.new_scream(VOICE_POLICE_SCREAM1_OFFENCES2),
            3 => backend.new_scream(VOICE_POLICE_SCREAM1_OFFENCES3),
            _ => {}
        },
        NOTE_POLICE_SCREAM_2 => match backend.police_offence_count() {
            1 => backend.new_scream(VOICE_POLICE_SCREAM2_OFFENCES1),
            2 | 3 => backend.new_scream(VOICE_POLICE_SCREAM2_OFFENCES2),
            _ => {}
        },
        NOTE_POLICE_SCREAM_3 => match backend.police_offence_count() {
            1 => backend.new_scream(VOICE_POLICE_SCREAM3_OFFENCES1),
            2 => backend.new_scream(VOICE_POLICE_SCREAM3_OFFENCES2),
            3 => backend.new_scream(VOICE_POLICE_SCREAM3_OFFENCES3),
            _ => {}
        },
        NOTE_SCREAM_88 => {
            backend.new_scream(VOICE_UNKNOWN_88);
        }
        _ => {}
    }
    0
}

#[cfg(test)]
mod ai_loc_blob_rva_tests {
    use super::*;

    #[test]
    fn ai_loc_init_rva_16e370_stages_actor_and_zeroes() {
        // GAME 0x56e370 (RVA 0x16e370).
        let loc = ai_loc_init(7, [1.0, 2.0, 3.0]);
        assert_eq!(loc.actor, 7);
        assert_eq!(loc.pos, [1.0, 2.0, 3.0]);
        assert_eq!(loc.flags, 0);
        assert_eq!(loc.time, 0);
    }

    #[test]
    fn ai_loc_add_segment_rva_16e6f0_refreshes_or_pushes() {
        // GAME 0x56e6f0 (RVA 0x16e6f0).
        let mut segs = Vec::new();
        ai_loc_add_segment(&mut segs, 3, 11, 1000);
        assert_eq!(
            segs,
            vec![AiSegStat {
                seg_type: 3,
                time: 1000,
                count: 1,
                special: 11
            }]
        );
        ai_loc_add_segment(&mut segs, 9, 11, 2000);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].time, 2000);
        assert_eq!(segs[0].count, 2);
        assert_eq!(segs[0].seg_type, 3);
        ai_loc_add_segment(&mut segs, 4, 12, 2500);
        assert_eq!(segs.len(), 2);
    }

    #[test]
    fn ai_loc_seg_list_update_rva_16e950_expires_after_four_seconds() {
        // GAME 0x56e950 (RVA 0x16e950).
        let mut segs = vec![
            AiSegStat {
                seg_type: 1,
                time: 1000,
                count: 2,
                special: 1,
            },
            AiSegStat {
                seg_type: 2,
                time: 5000,
                count: 1,
                special: 2,
            },
        ];
        ai_loc_seg_list_update(&mut segs, 4999);
        assert_eq!(segs.len(), 2);
        ai_loc_seg_list_update(&mut segs, 5001);
        assert_eq!(
            segs,
            vec![AiSegStat {
                seg_type: 2,
                time: 5000,
                count: 1,
                special: 2
            }]
        );
    }

    #[test]
    fn blob_log_clear_rva_16eeb0_zeroes_and_empties() {
        // GAME 0x56eeb0 (RVA 0x16eeb0).
        let mut log = AiBlobLog::default();
        assert!(blob_log_push(
            &mut log,
            5,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            1000,
            false,
            false,
            ANIM_RUN1
        ));
        assert_ne!(log.last, -1);
        blob_log_clear(&mut log);
        assert_eq!(log.last, -1);
        assert!(log.blobs.iter().all(|slot| *slot == AiBlob::default()));
        assert_eq!(blob_log_get(&log, 0), None);
    }

    #[test]
    fn blob_log_get_rva_16ee60_copies_indexed_slot() {
        // GAME 0x56ee60 (RVA 0x16ee60).
        let mut log = AiBlobLog::default();
        assert_eq!(blob_log_get(&log, 0), None);
        assert!(blob_log_push(
            &mut log,
            1,
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            0,
            false,
            false,
            0
        ));
        assert!(blob_log_push(
            &mut log,
            2,
            [10.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            600,
            false,
            false,
            0
        ));
        let fresh = blob_log_get(&log, 0).unwrap();
        assert_eq!(fresh.actor, 2);
        let older = blob_log_get(&log, 1).unwrap();
        assert_eq!(older.actor, 1);
        assert_eq!(blob_log_get(&log, 2), None);
    }

    #[test]
    fn blob_log_push_rva_16ea00_gates_time_and_stages_flags() {
        // GAME 0x56ea00 (RVA 0x16ea00).
        let mut log = AiBlobLog::default();
        assert!(blob_log_push(
            &mut log,
            9,
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            1000,
            true,
            true,
            ANIM_RUN1
        ));
        let slot = blob_log_get(&log, 0).unwrap();
        assert_eq!(slot.pos, [1.0, 3.0, 3.0]);
        assert_eq!(slot.dir, [0.0, 0.0, 1.0]);
        assert_eq!(slot.flags & AIBLOB_CROUCHING, AIBLOB_CROUCHING);
        assert_eq!(slot.flags & AIBLOB_FIRING, AIBLOB_FIRING);
        assert_eq!(slot.flags & AIBLOB_RUNNING, AIBLOB_RUNNING);
        assert!(!blob_log_push(
            &mut log,
            9,
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            1200,
            false,
            false,
            0
        ));
        assert!(blob_log_push(
            &mut log,
            9,
            [4.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            1600,
            false,
            false,
            ANIM_JUMPRX1
        ));
        let second = blob_log_get(&log, 0).unwrap();
        assert_eq!(
            second.flags & (AIBLOB_JUMPING | AIBLOB_RUNNING),
            AIBLOB_JUMPING | AIBLOB_RUNNING
        );
    }

    #[test]
    fn ground_delta_rva_16eed0_probes_vertical_line_and_returns_delta() {
        // GAME 0x56eed0 (RVA 0x16eed0).
        struct Probe {
            hit: Option<CollisionLineHit>,
            last_flags: Option<u32>,
            last_from: Option<[f32; 3]>,
        }
        impl HumanCollisionProbe for Probe {
            fn test_line_v(
                &mut self,
                from: [f32; 3],
                dir: [f32; 3],
                dyn_flags: u32,
                flags2: u32,
            ) -> Option<CollisionLineHit> {
                assert_eq!(dir, [0.0, -6.0, 0.0]);
                assert_eq!(flags2, 0);
                self.last_from = Some(from);
                self.last_flags = Some(dyn_flags);
                self.hit
            }
        }
        assert_eq!(GET_DELTA_Y_ENTRY, 0x56eed0);
        let mut p = Probe {
            hit: Some(CollisionLineHit {
                pos: [1.0, 1.25, 3.0],
                normal: [0.0, 1.0, 0.0],
                material: 0,
            }),
            last_flags: None,
            last_from: None,
        };
        assert_eq!(ground_delta_y([1.0, 2.0, 3.0], &mut p), -0.75);
        assert_eq!(p.last_from, Some([1.0, 3.0, 3.0]));
        assert_eq!(p.last_flags, Some(0));

        p.hit = None;
        assert_eq!(ground_delta_y([1.0, 2.0, 3.0], &mut p), 0.0);
        assert_eq!(ground_delta_y([f32::NAN, 2.0, 3.0], &mut p), 0.0);
    }

    #[test]
    fn ground_delta_nodyn_rva_16ef50_uses_colf_all_and_returns_delta() {
        // GAME 0x56ef50 (RVA 0x16ef50).
        struct Probe {
            hit: Option<CollisionLineHit>,
            last_flags: Option<u32>,
        }
        impl HumanCollisionProbe for Probe {
            fn test_line_v(
                &mut self,
                _from: [f32; 3],
                dir: [f32; 3],
                dyn_flags: u32,
                _flags2: u32,
            ) -> Option<CollisionLineHit> {
                assert_eq!(dir, [0.0, -6.0, 0.0]);
                self.last_flags = Some(dyn_flags);
                self.hit
            }
        }
        assert_eq!(GET_DELTA_NODYN_Y_ENTRY, 0x56ef50);
        let mut p = Probe {
            hit: Some(CollisionLineHit {
                pos: [1.0, 2.5, 3.0],
                normal: [0.0, 1.0, 0.0],
                material: 0,
            }),
            last_flags: None,
        };
        assert_eq!(ground_delta_nodyn_y([1.0, 2.0, 3.0], &mut p), 0.5);
        assert_eq!(p.last_flags, Some(COLF_ALL));
        p.hit = None;
        assert_eq!(ground_delta_nodyn_y([1.0, 2.0, 3.0], &mut p), 0.0);
    }

    #[test]
    fn read_old_char_struct_rva_16f760_scales_limb_energies() {
        // GAME 0x56f760 (RVA 0x16f760).
        let old = [
            0.7, 0.5, 100.0, 20.0, 20.0, 20.0, 20.0, 0.7, 1.0, 0.6, 0.8, 0.7, 1.0, 1.0, 0.8, 80.0,
        ];
        let mapped = read_old_char_struct(&old);
        assert_eq!(mapped[0], 0.7);
        assert_eq!(mapped[1], 200.0);
        assert_eq!(mapped[15], 0.5);
        let flat = [1.0f32; 16];
        let unscaled = read_old_char_struct(&flat);
        // old[1] == 1.0 satisfies the native (0, 1] guard, so k = 1/0 = +inf
        // and the limb words scale to infinity — exactly like the original.
        assert_eq!(unscaled[1], f32::INFINITY);
    }

    #[test]
    fn read_old_char_struct_ver4_rva_16f8c0_copies_fifteen() {
        // GAME 0x56f8c0 (RVA 0x16f8c0).
        let old = [2.0f32; 15];
        let mapped = read_old_char_struct_ver4(&old);
        assert!(mapped[..15].iter().all(|word| *word == 2.0));
        assert_eq!(mapped[15], 0.5);
    }

    #[test]
    fn human_dtor_rva_16f210_gates_model_stop() {
        // GAME 0x56f210 (RVA 0x16f210).
        assert!(human_dtor_stop_anim(true, true));
        assert!(!human_dtor_stop_anim(true, false));
        assert!(!human_dtor_stop_anim(false, true));
        assert!(!human_dtor_stop_anim(false, false));
    }

    #[test]
    fn process_death_pos_rva_18cec0_advances_and_clamps() {
        // GAME 0x58cec0 (RVA 0x18cec0).
        assert_eq!(process_death_pos(5, -1, 10, [0.0; 3], [1.0; 3]), None);
        assert_eq!(process_death_pos(10, 10, 5, [0.0; 3], [1.0; 3]), None);
        let step = process_death_pos(0, 100, 25, [1.0, 2.0, 3.0], [4.0, 0.0, -2.0]).unwrap();
        assert_eq!(step.new_time, 25);
        assert_eq!(step.pos, [2.0, 2.0, 2.5]);
        let clamped = process_death_pos(90, 100, 50, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]).unwrap();
        assert_eq!(clamped.new_time, 100);
        assert_eq!(clamped.pos, [10.0, 0.0, 0.0]);
    }

    #[test]
    fn push_out_of_walls_rva_18c4f0_pushes_frame_by_deepest_steep_wall_plus_margin() {
        // GAME 0x58c4f0 (RVA 0x18c4f0).
        struct WallProbe;
        impl HumanCollisionProbe for WallProbe {
            fn test_line_v(
                &mut self,
                _from: [f32; 3],
                _dir: [f32; 3],
                _dyn_flags: u32,
                _flags2: u32,
            ) -> Option<CollisionLineHit> {
                None
            }
            fn test_line_h(
                &mut self,
                _from: [f32; 3],
                dir: [f32; 3],
                dyn_flags: u32,
                _flags2: u32,
            ) -> Option<CollisionLineHit> {
                assert_eq!(dyn_flags, COLF_ALL);
                if dir[0] > 0.5 {
                    // Vertical wall at x = 0.5 (normal = [-1, 0, 0], angle 90 deg > 45 deg)
                    Some(CollisionLineHit {
                        pos: [0.5, 0.1, 0.0],
                        normal: [-1.0, 0.0, 0.0],
                        material: 0,
                    })
                } else {
                    // Gentle slope (angle 0 deg <= 45 deg) ignored
                    Some(CollisionLineHit {
                        pos: [0.0, 0.1, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        material: 0,
                    })
                }
            }
        }
        assert_eq!(PUSH_OUT_OF_WALLS_ENTRY, 0x58c4f0);
        let mut frame = DeathFrameState::default();
        // Gentle-slope-only point returns false
        assert!(!push_out_of_walls(
            &mut frame,
            &[[0.2, 0.0, 0.0]],
            &mut WallProbe
        ));
        // Point penetrating x = 1.5 past wall at x = 0.5: hit - p = [-1.0, 0.1, 0.0]
        assert!(push_out_of_walls(
            &mut frame,
            &[[0.8, 0.1, 0.0], [1.5, 0.1, 0.0]],
            &mut WallProbe,
        ));
        assert!(frame.updated);
        // Deepest point is [1.5, 0.1, 0.0], depth = 1.0 along -x -> push = -(1.0 + 0.3) = -1.3
        assert!((frame.pos[0] - (-1.3)).abs() < 1e-5);
    }

    #[test]
    // GAME 0x5d6f80 C_ShotSkeleton::Init, 0x637f98 jointName, 0x637fd8 vzoroveKosti.
    fn shot_skeleton_init_rva_1d6f80_resolves_16_joints_and_copies_10_bones() {
        assert_eq!(
            SHOT_JOINT_NAMES,
            [
                "r_hand", "r_elbow", "r_arm", "r_foot", "r_shin", "r_thigh", "l_hand", "l_elbow",
                "l_arm", "l_foot", "l_shin", "l_thigh", "base", "back1", "back3", "neck",
            ]
        );
        // Verify exact IEEE-754 float bits from Game.exe 0x637fd8.
        let expected_bits: [(usize, usize, u32, u32, u32, u32); SHOT_BONE_COUNT] = [
            (0, 1, 0xbf00_0000, 0x3f99_999a, 0x3d75_c28f, HIT_PART_HAND_R),
            (6, 7, 0xbf00_0000, 0x3f99_999a, 0x3d75_c28f, HIT_PART_HAND_L),
            (1, 2, 0x0000_0000, 0x3fa6_6666, 0x3da3_d70a, HIT_PART_HAND_R),
            (7, 8, 0x0000_0000, 0x3fa6_6666, 0x3da3_d70a, HIT_PART_HAND_L),
            (3, 4, 0xbe99_999a, 0x3f8c_cccd, 0x3dcc_cccd, HIT_PART_LEG_R),
            (9, 10, 0xbe99_999a, 0x3f8c_cccd, 0x3dcc_cccd, HIT_PART_LEG_L),
            (4, 5, 0x3dcc_cccd, 0x3f99_999a, 0x3df5_c28f, HIT_PART_LEG_R),
            (
                10,
                11,
                0x3dcc_cccd,
                0x3f99_999a,
                0x3df5_c28f,
                HIT_PART_LEG_L,
            ),
            (13, 14, 0xbf00_0000, 0x3f99_999a, 0x3e2e_147b, HIT_PART_BODY),
            (14, 15, 0x3f00_0000, 0x4040_0000, 0x3df5_c28f, HIT_PART_HEAD),
        ];
        for (bone, &(j0, j1, sb, eb, rb, part)) in SHOT_MODEL_BONES.iter().zip(expected_bits.iter())
        {
            assert_eq!(bone.joint0, j0);
            assert_eq!(bone.joint1, j1);
            assert_eq!(bone.start.to_bits(), sb);
            assert_eq!(bone.end.to_bits(), eb);
            assert_eq!(bone.radius.to_bits(), rb);
            assert_eq!(bone.part, part);
        }

        let mut skel = ShotSkeleton::default();
        assert_eq!(skel.resolved_joint_count(), 0);
        let mut queried = Vec::new();
        let found = skel.init(|name| {
            let idx = queried.len() as u32;
            queried.push(name.to_string());
            if name == "back3" {
                None
            } else {
                Some(FrameKey(100 + idx))
            }
        });
        assert_eq!(queried.len(), SHOT_JOINT_COUNT);
        assert_eq!(found, 15);
        assert_eq!(skel.resolved_joint_count(), 15);
        assert_eq!(skel.joints[SHOT_JOINT_R_HAND], Some(FrameKey(100)));
        assert_eq!(skel.joints[SHOT_JOINT_BACK3], None);
        assert_eq!(skel.joints[SHOT_JOINT_NECK], Some(FrameKey(115)));
        assert_eq!(skel.bones, SHOT_MODEL_BONES);

        skel.clear();
        assert_eq!(skel.resolved_joint_count(), 0);
    }

    #[test]
    // GAME 0x47b020 Clear, 0x609920 SetCanHaveBigWeapon, 0x607b80/0x607bb0
    // GetWeaponInRight/LeftHand, 0x609d20 GetAmmo, SetMessages.
    fn human_inventory_game_init_methods_match_native_addresses() {
        let mut inv = HumanInventory::construct(HumanInventorySeed {
            allocator_tag: 0x3a,
        });
        assert!(inv.can_have_big_weapon());
        assert!(!inv.messages());
        assert_eq!(inv.get_ammo(), (0, 0));
        assert_eq!(inv.get_weapon_in_right_hand(35), 0);
        assert_eq!(inv.get_weapon_in_left_hand(), 0);

        let mut colt = HumanInventoryItem::from_weapon_parts(9, 7, 28);
        colt.set_clip_out(1);
        assert_eq!(colt.item_id(), 9);
        assert_eq!(colt.clip_out(), 1);
        inv.set_right_hand(colt);
        inv.set_messages(true);
        assert!(inv.messages());
        assert_eq!(inv.get_ammo(), (7, 28));
        assert_eq!(inv.get_weapon_in_right_hand(35), 9);
        assert_eq!(inv.get_weapon_in_right_hand(5), 0);
        assert_eq!(inv.get_weapon_in_left_hand(), 0);

        inv.cycle_state = 0;
        assert!(!inv.can_have_big_weapon());
        inv.set_can_have_big_weapon_true();
        assert!(inv.can_have_big_weapon());
        assert_eq!(inv.cycle_state(), 1);

        inv.push_weapon(colt);
        inv.reset_for_game_init();
        assert!(inv.items().is_empty());
        assert_eq!(inv.right_hand().item_id(), 0);
        assert_eq!(inv.get_ammo(), (0, 0));
        assert!(!inv.messages());
        assert_eq!(inv.cycle_state(), 1);
        assert_eq!(inv.cycle_mask(), 0x00ff_ffff);
    }

    #[test]
    // GAME 0x57a560 C_human::PoseNullRotate & holds_game_init_state.
    fn pose_null_rotate_and_holds_game_init_state_match_native() {
        let seed = HumanSeed {
            allocator_tag: 0x11,
            animation_machine: HumanAnimationMachineSeed { untouched_word: 0 },
            previous_animation_code: 0,
            requested_animation_code: 0,
            human_type_mask: 0,
            current_properties: HumanProperties::from_record([0; 64]),
            target_e: None,
            target_n: None,
            base_frame: None,
            auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
                untouched_word: 0,
                padding: [0; 3],
                untouched_tail: [0; 16],
            }),
        };
        let mut human = HumanState::construct(seed);
        assert!(!human.holds_game_init_state());

        human.set_look_frame(Some(FrameReferenceId::from_existing(7)));
        human.runtime.pose_back1_dir = [1.0, 0.0, 0.0];
        human.runtime.pose_back2_dir = [0.0, 1.0, 0.0];
        human.runtime.pose_neck_dir = [-1.0, 0.0, 0.0];
        human.runtime.pose_flags = HUMAN_POSEF_AIMED | HUMAN_POSEF_FORCE_RECORD;

        human.pose_null_rotate();
        assert_eq!(human.runtime.pose_back1_dir, [0.0, 0.0, 1.0]);
        assert_eq!(human.runtime.pose_back2_dir, [0.0, 0.0, 1.0]);
        assert_eq!(human.runtime.pose_neck_dir, [0.0, 0.0, 1.0]);
        assert_eq!(human.look_frame(), None);
        assert_eq!(human.game_init_fields().pose_moving, Some(true));
        assert_eq!(
            human.runtime.pose_flags,
            HUMAN_POSEF_FORCE_RECORD | HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW
        );

        human.runtime.game_init_entered = true;
        assert!(human.holds_game_init_state());
        human.runtime.game_init_entered = false;
        human.runtime.poses[0] = Some(PoseId(3));
        assert!(human.holds_game_init_state());
        human.runtime.poses[0] = None;
        assert!(!human.holds_game_init_state());
    }
}
