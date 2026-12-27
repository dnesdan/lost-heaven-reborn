//! Ported `G_Inventory` weapon and item inventory system (`Game.exe`) from `mafia-re`.
//!
//! `Game.exe` SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`,
//! base `0x400000`. Reference sources in `mafia-re`:
//! - `game/actors/g_inventory.h` (`S_GameItem`, `S_inventory_save`, `G_Inventory`,
//!   `Clear` VA `0x47b020`, `GetItemInRightHand` VA `0x47b0b0`)
//! - `game/ui/g_loadsave.cpp:1170-2076` (all 32 out-of-line `G_Inventory::*`
//!   methods from VA `0x607b80` through `0x60a130`)
//! - `game/g_material.h:113-178` (`ITEMF_*` flags and `GAMEITEM_*` ids)
//!
//! All 33 `G_Inventory` functions have dedicated public methods on
//! [`InventorySystem`], safe bounds-checked indexing, checked integer
//! arithmetic, anti-OOM `try_reserve` growth, and validated binary save/load.
#![forbid(unsafe_code)]

use crate::game_definition_tables::GameItemDef;

// ---------------------------------------------------------------------------
// Inventory place kinds and capacities (`game/actors/g_inventory.h:33-43`)
// ---------------------------------------------------------------------------

/// `Select` / `RemoveByIdx` kind: right hand (`INVENTORY_HAND`).
pub const INVENTORY_HAND: u32 = 0;
/// `Select` / `RemoveByIdx` kind: small-weapon pockets (`INVENTORY_POCKET`).
pub const INVENTORY_POCKET: u32 = 1;
/// `Select` / `RemoveByIdx` kind: big-weapon slot (`INVENTORY_BIG_WEAPON`).
pub const INVENTORY_BIG_WEAPON: u32 = 2;
/// `Select` / `RemoveByIdx` kind: non-weapon items (`INVENTORY_ITEM`).
pub const INVENTORY_ITEM: u32 = 3;
/// `Select` kind: temporary car slot (`INVENTORY_CAR`).
pub const INVENTORY_CAR: u32 = 4;

/// Number of small-weapon pocket slots (`INVENTORY_POCKETS`).
pub const INVENTORY_POCKETS: usize = 5;
/// Number of non-weapon item slots (`INVENTORY_ITEMS`).
pub const INVENTORY_ITEMS: usize = 4;
/// Maximum number of distinct slots considered by [`InventorySystem::cycle_prepare`]
/// (`1 right_hand + 5 pockets + 1 big_weapon + 1 car_item = 8`).
pub const MAX_CYCLE_SLOTS: usize = 1 + INVENTORY_POCKETS + 1 + 1;

/// Initial `cycle_id` written by `G_Inventory::Clear` (`0x00ff_ffff`).
pub const DEFAULT_CYCLE_ID: u32 = 0x00ff_ffff;

/// `SaveGameSave` / `SaveGameLoad` flags bit for `in_car` (`SAVE_INVENTORY_IN_CAR`).
pub const SAVE_INVENTORY_IN_CAR: u32 = 0x80;
/// `SaveGameSave` / `SaveGameLoad` flags mask for `can_have_big_weapon` (`0x7f`).
pub const SAVE_INVENTORY_BIG_WEAPON_MASK: u32 = SAVE_INVENTORY_IN_CAR - 1;
/// Native `SaveGameSave` version field stored in bits `8..=31` of the flags dword (`0`).
pub const SAVE_INVENTORY_VERSION: u32 = 0;
/// Valid low-byte flags bits produced by native `SaveGameSave`: bit 0
/// (`can_have_big_weapon`) and bit 7 (`SAVE_INVENTORY_IN_CAR`).
pub const SAVE_INVENTORY_VALID_LOW_FLAGS_MASK: u32 = 0x01 | SAVE_INVENTORY_IN_CAR;

/// Serialized size of one `S_GameItem` record in a PC save payload (`0x10` bytes).
pub const GAME_ITEM_SERIALIZED_SIZE: usize = 16;
/// Number of `S_GameItem` records inside `S_inventory_save`
/// (`right_hand + car_item + 5 pockets + big_weapon + 4 items = 12`).
pub const INVENTORY_SAVE_ITEM_COUNT: usize = 1 + 1 + INVENTORY_POCKETS + 1 + INVENTORY_ITEMS;
/// Total PC binary save size returned by `G_Inventory::SaveGameGetSize`
/// (`4 + 12 * 16 = 196` bytes, `0xc4`).
pub const INVENTORY_SAVE_GAME_SIZE: usize =
    std::mem::size_of::<u32>() + INVENTORY_SAVE_ITEM_COUNT * GAME_ITEM_SERIALIZED_SIZE;

// ---------------------------------------------------------------------------
// Item definition flags and special IDs (`game/g_material.h:115-178`)
// ---------------------------------------------------------------------------

/// Weapon kills/knocks down at close range (`ITEMF_CLOSE_RANGE`).
pub const ITEMF_CLOSE_RANGE: u32 = 0x0000_0002;
/// Melee weapon stored in pockets (`ITEMF_MELEE`).
pub const ITEMF_MELEE: u32 = 0x0000_0004;
/// Firearm / thrown weapon stored in pockets or big-weapon slot (`ITEMF_WEAPON`).
pub const ITEMF_WEAPON: u32 = 0x0000_0020;
/// Item never placed directly in hand (keys, documents; `ITEMF_NOT_IN_HAND`).
pub const ITEMF_NOT_IN_HAND: u32 = 0x0000_0100;
/// Each pickup stays distinct instead of merging ammo (`ITEMF_NO_MERGE`).
pub const ITEMF_NO_MERGE: u32 = 0x0000_2000;
/// Weapon has a sniper scope (`ITEMF_SCOPE`).
pub const ITEMF_SCOPE: u32 = 0x0000_4000;
/// Short big weapon allowed in `big_weapon` even without `can_have_big_weapon` (`ITEMF_SHORT`).
pub const ITEMF_SHORT: u32 = 0x0004_0000;
/// Large weapon or item that fits only in hand or `big_weapon` (`ITEMF_BIG`).
pub const ITEMF_BIG: u32 = 0x0020_0000;
/// Item not sold by the gun shop (`ITEMF_NOT_SOLD`).
pub const ITEMF_NOT_SOLD: u32 = 0x0080_0000;
/// Magazine-fed weapon whose `Nabij` discards rounds left in the clip (`ITEMF_MAGAZINE`).
pub const ITEMF_MAGAZINE: u32 = 0x0200_0000;

/// Empty hands / no item (`GAMEITEM_NONE`).
pub const GAMEITEM_NONE: u16 = 0;
/// Special action sentinel in `gameItemTable` (`GAMEITEM_SPECIAL_ACTION`).
pub const GAMEITEM_SPECIAL_ACTION: u16 = 1;
/// First regular gameplay item id (`GAMEITEM_FIRST`).
pub const GAMEITEM_FIRST: u16 = 2;

// ---------------------------------------------------------------------------
// Console text IDs emitted by `G_Inventory` (`game/ui/g_loadsave.cpp:64-67`)
// ---------------------------------------------------------------------------

/// `"Nothing found"` (`TEXT_NOTHING_FOUND`, `EnemyToList`).
pub const TEXT_NOTHING_FOUND: u32 = 0x0d48;
/// `"You already have this weapon"` (`TEXT_WEAPON_HAVE`, `DobijNaboje`).
pub const TEXT_WEAPON_HAVE: u32 = 0x0d6e;
/// `"The weapon is fully loaded"` (`TEXT_WEAPON_FULL`, `DobijNaboje`).
pub const TEXT_WEAPON_FULL: u32 = 0x0d6f;
/// `"You don't have space to hide this weapon!"` (`TEXT_WEAPON_NO_SPACE`, `Holster`).
pub const TEXT_WEAPON_NO_SPACE: u32 = 0x0d70;
/// Default white HUD console color used by `G_Inventory` (`0x00ff_ffff`).
pub const CONSOLE_MESSAGE_COLOR: u32 = 0x00ff_ffff;

/// Anti-OOM upper bound on buffered HUD console notifications kept by one
/// [`InventorySystem`].
pub const MAX_PENDING_CONSOLE_MESSAGES: usize = 64;

// ---------------------------------------------------------------------------
// Supporting types
// ---------------------------------------------------------------------------

/// Lightweight copy of the `S_item_def` fields consulted by `G_Inventory`
/// (`game/g_material.h:217-249`, `tables/predmety.def`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ItemDef {
    /// `+0x20`: `ITEMF_*` flags bitmask.
    pub flags: u32,
    /// `+0x54`: weapon shot sound table id.
    pub sound: u32,
    /// `+0x58`: weapon reload sound table id.
    pub reload_sound: u32,
    /// `+0x5c`: `WEAPON_KIND_*` discriminator.
    pub kind: i32,
    /// `+0x60`: maximum loaded rounds in the weapon.
    pub ammo_max: u32,
    /// `+0x64`: maximum spare rounds in reserve.
    pub spare_max: u32,
}

impl From<&GameItemDef> for ItemDef {
    fn from(def: &GameItemDef) -> Self {
        Self {
            flags: def.flags,
            sound: def.sound,
            reload_sound: def.reload_sound,
            kind: def.kind,
            ammo_max: def.ammo_max,
            spare_max: def.spare_max,
        }
    }
}

/// Carried weapon or item record (`S_GameItem`, `game/actors/g_inventory.h:12-30`,
/// `0x10` bytes in native memory and save files).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GameItem {
    /// `+0x0`: index into `gameItemTable`, `0` when the slot is empty.
    pub id: u16,
    /// `+0x2`: magazine-out / revolver-shells-out latch.
    pub clip_out: u16,
    /// `+0x4`: ammunition loaded in the weapon.
    pub ammo_loaded: i32,
    /// `+0x8`: ammunition held in reserve.
    pub ammo_spare: i32,
    /// `+0xc`: opaque 32-bit `using_object` handle (`0` in hand).
    pub using_object: u32,
}

impl GameItem {
    /// Construct a new item with explicit weapon id and ammunition counts.
    pub const fn new(id: u16, ammo_loaded: i32, ammo_spare: i32) -> Self {
        Self {
            id,
            clip_out: 0,
            ammo_loaded,
            ammo_spare,
            using_object: 0,
        }
    }

    /// Encode this item into the exact 16-byte little-endian `S_GameItem` layout.
    pub fn to_le_bytes(self) -> [u8; GAME_ITEM_SERIALIZED_SIZE] {
        let mut out = [0u8; GAME_ITEM_SERIALIZED_SIZE];
        out[0..2].copy_from_slice(&self.id.to_le_bytes());
        out[2..4].copy_from_slice(&self.clip_out.to_le_bytes());
        out[4..8].copy_from_slice(&self.ammo_loaded.to_le_bytes());
        out[8..12].copy_from_slice(&self.ammo_spare.to_le_bytes());
        out[12..16].copy_from_slice(&self.using_object.to_le_bytes());
        out
    }

    /// Decode one 16-byte little-endian `S_GameItem` record.
    pub fn from_le_bytes(bytes: &[u8; GAME_ITEM_SERIALIZED_SIZE]) -> Self {
        Self {
            id: u16::from_le_bytes([bytes[0], bytes[1]]),
            clip_out: u16::from_le_bytes([bytes[2], bytes[3]]),
            ammo_loaded: i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            ammo_spare: i32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
            using_object: u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
        }
    }
}

/// Safe typed slot reference replacing raw `S_GameItem *` pointers between
/// [`InventorySystem::enemy_to_list`] and [`InventorySystem::remove_by_ptr`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum InventorySlotRef {
    RightHand,
    Pocket(usize),
    BigWeapon,
    Item(usize),
    CarItem,
}

/// HUD console notification queued by `Holster`, `DobijNaboje`, or `EnemyToList`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConsoleMessage {
    pub text_id: u32,
    pub color: u32,
}

/// Errors returned by [`InventorySystem::save_game_save`] and
/// [`InventorySystem::save_game_load`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventorySaveError {
    /// Destination buffer passed to `save_game_save` is smaller than [`INVENTORY_SAVE_GAME_SIZE`].
    BufferTooSmall { required: usize, available: usize },
    /// Input payload passed to `save_game_load` is shorter than [`INVENTORY_SAVE_GAME_SIZE`].
    TruncatedPayload { required: usize, available: usize },
    /// Upper 24 bits of the header dword carry an unsupported version tag.
    UnsupportedVersion { found: u32, expected: u32 },
    /// Reserved bits `1..=6` of the header flags dword are non-zero.
    CorruptFlags { flags: u32 },
    /// A deserialized `S_GameItem` slot contains negative ammunition counts.
    CorruptItemAmmo {
        slot_index: usize,
        ammo_loaded: i32,
        ammo_spare: i32,
    },
    /// The saved `items[0..4]` array contains a non-empty slot after an empty slot.
    CorruptItemPacking { index: usize },
}

// ---------------------------------------------------------------------------
// Inline table-lookup helpers (`game/ui/g_loadsave.cpp:1170-1268`)
// ---------------------------------------------------------------------------

fn get_item_flags(item_table: &[ItemDef], id: u16, mask: u32) -> u32 {
    item_table
        .get(usize::from(id))
        .map_or(0, |def| def.flags & mask)
}

fn can_be_in_hand(item_table: &[ItemDef], id: u16) -> bool {
    item_table
        .get(usize::from(id))
        .is_some_and(|def| (def.flags & ITEMF_NOT_IN_HAND) == 0)
}

fn is_item_id(item_table: &[ItemDef], id: u32) -> bool {
    usize::try_from(id)
        .ok()
        .and_then(|idx| item_table.get(idx))
        .is_some_and(|def| (def.flags & (ITEMF_WEAPON | ITEMF_MELEE)) == 0)
}

fn is_weapon_id(item_table: &[ItemDef], id: u16) -> bool {
    item_table
        .get(usize::from(id))
        .is_some_and(|def| (def.flags & (ITEMF_WEAPON | ITEMF_MELEE)) != 0)
}

fn is_big_id(item_table: &[ItemDef], id: u32) -> bool {
    usize::try_from(id)
        .ok()
        .and_then(|idx| item_table.get(idx))
        .is_some_and(|def| (def.flags & ITEMF_BIG) != 0)
}

fn is_short_id(item_table: &[ItemDef], id: u32) -> bool {
    usize::try_from(id)
        .ok()
        .and_then(|idx| item_table.get(idx))
        .is_some_and(|def| (def.flags & ITEMF_SHORT) != 0)
}

fn is_small_item(item_table: &[ItemDef], id: u16) -> bool {
    item_table
        .get(usize::from(id))
        .is_some_and(|def| (def.flags & ITEMF_BIG) == 0)
}

fn can_merge_id(item_table: &[ItemDef], id: u32) -> bool {
    usize::try_from(id)
        .ok()
        .and_then(|idx| item_table.get(idx))
        .is_some_and(|def| (def.flags & ITEMF_NO_MERGE) == 0)
}

fn push_game_item(list: &mut Vec<GameItem>, item: GameItem) {
    if list.try_reserve(1).is_ok() {
        list.push(item);
    }
}

fn push_dropped(dropped: &mut Option<&mut Vec<GameItem>>, item: GameItem) {
    if let Some(list) = dropped.as_deref_mut() {
        push_game_item(list, item);
    }
}

// ---------------------------------------------------------------------------
// `G_Inventory` (`InventorySystem`)
// ---------------------------------------------------------------------------

/// Actor weapon and item inventory (`G_Inventory`, `game/actors/g_inventory.h:58-229`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InventorySystem {
    /// `+0x0`: whether `big_weapon` accepts non-short `ITEMF_BIG` weapons (`true` after `Clear`).
    can_have_big_weapon: bool,
    /// `+0x4`: whether the actor is inside a car (`car_item` active).
    in_car: bool,
    /// `+0x8`: active count of packed entries in `items[0..num_items]`.
    num_items: u32,
    /// `+0xc`: weapon-cycle order updated by [`Self::cycle_prepare`].
    cycle: Vec<u32>,
    /// `+0x1c`: current weapon id cursor in `cycle` (`0x00ff_ffff` after `Clear`).
    cycle_id: u32,
    /// `+0x20`: item currently held in the right hand.
    right_hand: GameItem,
    /// `+0x30`: up to 5 non-big weapons (`ITEMF_WEAPON | ITEMF_MELEE`).
    pockets: [GameItem; INVENTORY_POCKETS],
    /// `+0x80`: single concealed/holstered big weapon (`ITEMF_BIG`).
    big_weapon: GameItem,
    /// `+0x90`: up to 4 non-weapon items, packed in `items[0..num_items]`.
    items: [GameItem; INVENTORY_ITEMS],
    /// `+0xd0`: temporary car seat slot for an item that has no other place.
    car_item: GameItem,
    /// `+0xe0`: whether `Holster` and `DobijNaboje` emit HUD console messages.
    messages: bool,
    /// Buffered HUD console messages emitted by `Holster`, `DobijNaboje`, and `EnemyToList`.
    pending_messages: Vec<ConsoleMessage>,
}

impl Default for InventorySystem {
    fn default() -> Self {
        Self::new()
    }
}

impl InventorySystem {
    /// Construct an empty inventory initialized as `G_Inventory::Clear` (`0x47b020`).
    pub fn new() -> Self {
        let mut inv = Self {
            can_have_big_weapon: true,
            in_car: false,
            num_items: 0,
            cycle: Vec::new(),
            cycle_id: DEFAULT_CYCLE_ID,
            right_hand: GameItem::default(),
            pockets: [GameItem::default(); INVENTORY_POCKETS],
            big_weapon: GameItem::default(),
            items: [GameItem::default(); INVENTORY_ITEMS],
            car_item: GameItem::default(),
            messages: false,
            pending_messages: Vec::new(),
        };
        inv.clear();
        inv
    }

    /// `G_Inventory::Clear` (`Game.exe` VA `0x47b020`, RVA `0x7b020`,
    /// `g_inventory.h:172-185`): reset all slots, flags, and cycle state.
    pub fn clear(&mut self) {
        self.can_have_big_weapon = true;
        self.in_car = false;
        self.num_items = 0;
        self.cycle_id = DEFAULT_CYCLE_ID;
        self.right_hand = GameItem::default();
        self.pockets = [GameItem::default(); INVENTORY_POCKETS];
        self.big_weapon = GameItem::default();
        self.items = [GameItem::default(); INVENTORY_ITEMS];
        self.car_item = GameItem::default();
        self.cycle.clear();
        self.messages = false;
        self.pending_messages.clear();
    }

    /// Copy-constructor semantics (`G_Inventory(const G_Inventory &)`,
    /// `g_inventory.h:68-83`): copies items, flags, and `messages`, while
    /// resetting `cycle` and `cycle_id` to `Clear` defaults.
    pub fn clone_items(&self) -> Self {
        Self {
            can_have_big_weapon: self.can_have_big_weapon,
            in_car: self.in_car,
            num_items: self.num_items,
            cycle: Vec::new(),
            cycle_id: DEFAULT_CYCLE_ID,
            right_hand: self.right_hand,
            pockets: self.pockets,
            big_weapon: self.big_weapon,
            items: self.items,
            car_item: self.car_item,
            messages: self.messages,
            pending_messages: Vec::new(),
        }
    }

    /// A target scene builds its own using objects. Preserve all physical
    /// slots, including the temporary seat, but never export those handles.
    pub(crate) fn clone_for_scene(&self) -> Self {
        let mut saved = self.clone_items();
        for item in saved.items.iter_mut().chain(&mut saved.pockets).chain([
            &mut saved.right_hand,
            &mut saved.big_weapon,
            &mut saved.car_item,
        ]) {
            item.using_object = 0;
        }
        saved
    }

    fn clamped_num_items(&self) -> usize {
        usize::try_from(self.num_items)
            .unwrap_or(INVENTORY_ITEMS)
            .min(INVENTORY_ITEMS)
    }

    fn push_console_message(&mut self, text_id: u32, color: u32) {
        if self.pending_messages.len() >= MAX_PENDING_CONSOLE_MESSAGES {
            return;
        }
        if self.pending_messages.try_reserve(1).is_ok() {
            self.pending_messages
                .push(ConsoleMessage { text_id, color });
        }
    }

    // -----------------------------------------------------------------------
    // Accessors (`game/actors/g_inventory.h:197-228`)
    // -----------------------------------------------------------------------

    pub fn can_have_big_weapon(&self) -> bool {
        self.can_have_big_weapon
    }

    pub fn in_car(&self) -> bool {
        self.in_car
    }

    pub fn num_items(&self) -> u32 {
        self.num_items
    }

    pub fn right_hand(&self) -> &GameItem {
        &self.right_hand
    }

    pub fn right_hand_mut(&mut self) -> &mut GameItem {
        &mut self.right_hand
    }

    pub fn pockets(&self) -> &[GameItem; INVENTORY_POCKETS] {
        &self.pockets
    }

    pub fn pocket(&self, index: usize) -> Option<&GameItem> {
        self.pockets.get(index)
    }

    pub fn pocket_mut(&mut self, index: usize) -> Option<&mut GameItem> {
        self.pockets.get_mut(index)
    }

    pub fn big_weapon(&self) -> &GameItem {
        &self.big_weapon
    }

    pub fn big_weapon_mut(&mut self) -> &mut GameItem {
        &mut self.big_weapon
    }

    pub fn items(&self) -> &[GameItem; INVENTORY_ITEMS] {
        &self.items
    }

    /// Restore the packed nonweapon slots from a mission-owned capture.
    /// Never reuse a previous scene's using object or stale tail entries.
    #[cfg(test)]
    pub(crate) fn replace_carried_items(&mut self, items: &[GameItem]) {
        assert!(items.len() <= INVENTORY_ITEMS, "invalid carried item count");
        self.items.fill(GameItem::default());
        self.num_items = items.len() as u32;
        for (slot, &item) in self.items.iter_mut().zip(items) {
            *slot = GameItem {
                using_object: 0,
                ..item
            };
        }
    }

    pub fn item(&self, index: usize) -> Option<&GameItem> {
        self.items.get(index)
    }

    pub fn item_mut(&mut self, index: usize) -> Option<&mut GameItem> {
        self.items.get_mut(index)
    }

    pub fn car_item(&self) -> &GameItem {
        &self.car_item
    }

    pub fn car_item_mut(&mut self) -> &mut GameItem {
        &mut self.car_item
    }

    pub fn cycle(&self) -> &[u32] {
        &self.cycle
    }

    pub fn cycle_id(&self) -> u32 {
        self.cycle_id
    }

    pub fn messages_enabled(&self) -> bool {
        self.messages
    }

    pub fn set_messages(&mut self, enabled: bool) {
        self.messages = enabled;
    }

    pub fn console_messages(&self) -> &[ConsoleMessage] {
        &self.pending_messages
    }

    pub fn take_console_messages(&mut self) -> Vec<ConsoleMessage> {
        std::mem::take(&mut self.pending_messages)
    }

    /// Resolve an [`InventorySlotRef`] to its item record.
    pub fn slot_item(&self, slot: InventorySlotRef) -> Option<&GameItem> {
        match slot {
            InventorySlotRef::RightHand => Some(&self.right_hand),
            InventorySlotRef::Pocket(idx) => self.pockets.get(idx),
            InventorySlotRef::BigWeapon => Some(&self.big_weapon),
            InventorySlotRef::Item(idx) => self.items.get(idx),
            InventorySlotRef::CarItem => Some(&self.car_item),
        }
    }

    /// Resolve an [`InventorySlotRef`] mutably to its item record.
    pub fn slot_item_mut(&mut self, slot: InventorySlotRef) -> Option<&mut GameItem> {
        match slot {
            InventorySlotRef::RightHand => Some(&mut self.right_hand),
            InventorySlotRef::Pocket(idx) => self.pockets.get_mut(idx),
            InventorySlotRef::BigWeapon => Some(&mut self.big_weapon),
            InventorySlotRef::Item(idx) => self.items.get_mut(idx),
            InventorySlotRef::CarItem => Some(&mut self.car_item),
        }
    }

    // -----------------------------------------------------------------------
    // 1. `0x7b0b0` (VA `0x47b0b0`) `G_Inventory::GetItemInRightHand`
    // -----------------------------------------------------------------------

    /// `G_Inventory::GetItemInRightHand` (`Game.exe` RVA `0x7b0b0`, VA `0x47b0b0`,
    /// `game/actors/g_inventory.h:189-194`).
    ///
    /// Returns the right-hand item's id widened to `u32` alongside a reference
    /// to the right-hand [`GameItem`] slot.
    pub fn get_item_in_right_hand(&self) -> (u32, &GameItem) {
        (u32::from(self.right_hand.id), &self.right_hand)
    }

    // -----------------------------------------------------------------------
    // 2. `0x207b80` (VA `0x607b80`) `G_Inventory::GetWeaponInRightHand`
    // -----------------------------------------------------------------------

    /// `G_Inventory::GetWeaponInRightHand` (`Game.exe` RVA `0x207b80`, VA `0x607b80`,
    /// `game/ui/g_loadsave.cpp:1271-1276`).
    ///
    /// Returns `&item_table[right_hand.id]` when in bounds, otherwise falls back
    /// to `&item_table[0]` (`GAMEITEM_NONE`).
    pub fn get_weapon_in_right_hand<'a>(&self, item_table: &'a [ItemDef]) -> Option<&'a ItemDef> {
        let idx = usize::from(self.right_hand.id);
        if idx < item_table.len() {
            item_table.get(idx)
        } else {
            item_table.first()
        }
    }

    // -----------------------------------------------------------------------
    // 3. `0x207bb0` (VA `0x607bb0`) `G_Inventory::GetWeaponInLeftHand`
    // -----------------------------------------------------------------------

    /// `G_Inventory::GetWeaponInLeftHand` (`Game.exe` RVA `0x207bb0`, VA `0x607bb0`,
    /// `game/ui/g_loadsave.cpp:1279-1282`).
    ///
    /// Always returns entry `0` (`GAMEITEM_NONE`, empty hands) of `item_table`.
    pub fn get_weapon_in_left_hand<'a>(&self, item_table: &'a [ItemDef]) -> Option<&'a ItemDef> {
        item_table.first()
    }

    // -----------------------------------------------------------------------
    // 4. `0x207bc0` (VA `0x607bc0`) `G_Inventory::Select`
    // -----------------------------------------------------------------------

    /// `G_Inventory::Select` (`Game.exe` RVA `0x207bc0`, VA `0x607bc0`,
    /// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1287-1352).
    /// Static cross-check in the supplied PC binary (llvm-objdump):
    /// RVAs 0x207bdd/0x207d3a/0x207e15/0x207ed7 select pocket, big,
    /// car or item. Failed stows swap like places, with the car and
    /// dropped list as overflow destinations for unlike places.
    ///
    /// Brings the item from `(kind, index)` into the right hand, stowing or
    /// swapping the previous right-hand item and placing overflow into
    /// `car_item` (when `in_car` and empty) or `dropped`. Returns `false` for an
    /// out-of-range `kind` or `index`.
    pub fn select(
        &mut self,
        index: u32,
        kind: u32,
        mut dropped: Option<&mut Vec<GameItem>>,
        item_table: &[ItemDef],
    ) -> bool {
        match kind {
            INVENTORY_HAND => true,
            INVENTORY_POCKET => {
                let idx = match usize::try_from(index) {
                    Ok(i) if i < INVENTORY_POCKETS => i,
                    _ => return false,
                };
                if self.right_hand.id != 0 {
                    let mut hand = self.right_hand;
                    if !self.insert(&mut hand, true, item_table) {
                        let hand_id = u32::from(self.right_hand.id);
                        if is_item_id(item_table, hand_id) || is_big_id(item_table, hand_id) {
                            if self.in_car && self.car_item.id == 0 {
                                self.car_item = self.right_hand;
                            } else {
                                push_dropped(&mut dropped, self.right_hand);
                            }
                        } else {
                            std::mem::swap(&mut self.right_hand, &mut self.pockets[idx]);
                            return true;
                        }
                    }
                }
                self.right_hand = self.pockets[idx];
                self.pockets[idx].id = 0;
                self.sesyp();
                true
            }
            INVENTORY_BIG_WEAPON => {
                if self.right_hand.id != 0 {
                    let hand_id = u32::from(self.right_hand.id);
                    if is_big_id(item_table, hand_id)
                        && (self.can_have_big_weapon || is_short_id(item_table, hand_id))
                    {
                        std::mem::swap(&mut self.right_hand, &mut self.big_weapon);
                        return true;
                    }
                    let mut hand = self.right_hand;
                    if !self.insert(&mut hand, true, item_table) {
                        if self.in_car && self.car_item.id == 0 {
                            self.car_item = self.right_hand;
                        } else {
                            push_dropped(&mut dropped, self.right_hand);
                        }
                    }
                }
                self.right_hand = self.big_weapon;
                self.big_weapon.id = 0;
                true
            }
            INVENTORY_CAR => {
                if self.right_hand.id != 0 {
                    let mut hand = self.right_hand;
                    if !self.insert(&mut hand, true, item_table) {
                        std::mem::swap(&mut self.right_hand, &mut self.car_item);
                        return true;
                    }
                }
                self.right_hand = self.car_item;
                self.car_item.id = 0;
                true
            }
            INVENTORY_ITEM => {
                let idx = match usize::try_from(index) {
                    Ok(i) if i < INVENTORY_ITEMS => i,
                    _ => return false,
                };
                if self.right_hand.id != 0 {
                    let mut hand = self.right_hand;
                    if !self.insert(&mut hand, true, item_table) {
                        if is_weapon_id(item_table, self.right_hand.id) {
                            if self.in_car && self.car_item.id == 0 {
                                self.car_item = self.right_hand;
                            } else {
                                push_dropped(&mut dropped, self.right_hand);
                            }
                        } else {
                            std::mem::swap(&mut self.right_hand, &mut self.items[idx]);
                            return true;
                        }
                    }
                }
                self.right_hand = self.items[idx];
                self.items[idx].id = 0;
                self.sesyp();
                true
            }
            _ => false,
        }
    }

    // -----------------------------------------------------------------------
    // 5. `0x2081d0` (VA `0x6081d0`) `G_Inventory::SelectByID`
    // -----------------------------------------------------------------------

    /// `G_Inventory::SelectByID` (`Game.exe` RVA `0x2081d0`, VA `0x6081d0`,
    /// `game/ui/g_loadsave.cpp:1355-1371`).
    ///
    /// Searches `right_hand`, `pockets`, `big_weapon`, `items[0..num_items]`,
    /// and (when `in_car`) `car_item` in native order and selects the first
    /// slot matching `id`.
    pub fn select_by_id(
        &mut self,
        id: u32,
        dropped: Option<&mut Vec<GameItem>>,
        item_table: &[ItemDef],
    ) -> bool {
        if u32::from(self.right_hand.id) == id {
            return true;
        }
        for i in 0..INVENTORY_POCKETS {
            if u32::from(self.pockets[i].id) == id {
                return self.select(i as u32, INVENTORY_POCKET, dropped, item_table);
            }
        }
        if u32::from(self.big_weapon.id) == id {
            return self.select(0, INVENTORY_BIG_WEAPON, dropped, item_table);
        }
        let item_count = self.clamped_num_items();
        for j in 0..item_count {
            if u32::from(self.items[j].id) == id {
                return self.select(j as u32, INVENTORY_ITEM, dropped, item_table);
            }
        }
        if self.in_car && u32::from(self.car_item.id) == id {
            return self.select(0, INVENTORY_CAR, dropped, item_table);
        }
        false
    }

    // -----------------------------------------------------------------------
    // 6. `0x2082a0` (VA `0x6082a0`) `G_Inventory::Holster`
    // -----------------------------------------------------------------------

    /// `G_Inventory::Holster` (`Game.exe` RVA `0x2082a0`, VA `0x6082a0`,
    /// `game/ui/g_loadsave.cpp:1375-1395`).
    ///
    /// Attempts to stow the right-hand item (via `insert(..., true)` or into an
    /// empty `car_item` when `in_car`). If it does not fit: the player keeps it
    /// in hand (logging `TEXT_WEAPON_NO_SPACE` when `messages` is enabled); an
    /// NPC drops it into `dropped` unless `keep` is true.
    pub fn holster(
        &mut self,
        mut dropped: Option<&mut Vec<GameItem>>,
        keep: bool,
        player: bool,
        item_table: &[ItemDef],
    ) {
        let mut hand = self.right_hand;
        if self.insert(&mut hand, true, item_table) {
            self.right_hand.id = 0;
            return;
        }
        if self.in_car && self.car_item.id == 0 {
            self.car_item = self.right_hand;
            self.right_hand.id = 0;
            return;
        }
        if player {
            if self.messages {
                self.push_console_message(TEXT_WEAPON_NO_SPACE, CONSOLE_MESSAGE_COLOR);
            }
            return;
        }
        if !keep {
            push_dropped(&mut dropped, self.right_hand);
            self.right_hand.id = 0;
        }
    }

    // -----------------------------------------------------------------------
    // 7. `0x208520` (VA `0x608520`) `G_Inventory::HaveSomeWeapon`
    // -----------------------------------------------------------------------

    /// `G_Inventory::HaveSomeWeapon` (`Game.exe` RVA `0x208520`, VA `0x608520`,
    /// `game/ui/g_loadsave.cpp:1399-1415`).
    ///
    /// Tests whether the right-hand item (or, when `!in_hand`, any pocket,
    /// `big_weapon`, or active `items` entry; `car_item` is excluded) has any
    /// bit in `flags` set in `item_table`.
    pub fn have_some_weapon(&self, in_hand: bool, flags: u32, item_table: &[ItemDef]) -> bool {
        if get_item_flags(item_table, self.right_hand.id, flags) != 0 {
            return true;
        }
        if !in_hand {
            for pocket in &self.pockets {
                if get_item_flags(item_table, pocket.id, flags) != 0 {
                    return true;
                }
            }
            if get_item_flags(item_table, self.big_weapon.id, flags) != 0 {
                return true;
            }
            let item_count = self.clamped_num_items();
            for item in &self.items[..item_count] {
                if get_item_flags(item_table, item.id, flags) != 0 {
                    return true;
                }
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 8. `0x2085f0` (VA `0x6085f0`) `G_Inventory::HaveItems`
    // -----------------------------------------------------------------------

    /// `G_Inventory::HaveItems` (`Game.exe` RVA `0x2085f0`, VA `0x6085f0`,
    /// `game/ui/g_loadsave.cpp:1419-1434`).
    ///
    /// Clears `list` and fills it with every non-empty item (excluding
    /// `car_item`) whose `item_table` flags intersect `flags`, returning the
    /// number of collected items.
    pub fn have_items(&self, list: &mut Vec<GameItem>, flags: u32, item_table: &[ItemDef]) -> u32 {
        list.clear();
        if self.right_hand.id != 0 && get_item_flags(item_table, self.right_hand.id, flags) != 0 {
            push_game_item(list, self.right_hand);
        }
        for pocket in &self.pockets {
            if pocket.id != 0 && get_item_flags(item_table, pocket.id, flags) != 0 {
                push_game_item(list, *pocket);
            }
        }
        if self.big_weapon.id != 0 && get_item_flags(item_table, self.big_weapon.id, flags) != 0 {
            push_game_item(list, self.big_weapon);
        }
        let item_count = self.clamped_num_items();
        for item in &self.items[..item_count] {
            if item.id != 0 && get_item_flags(item_table, item.id, flags) != 0 {
                push_game_item(list, *item);
            }
        }
        list.len() as u32
    }

    // -----------------------------------------------------------------------
    // 9. `0x208770` (VA `0x608770`) `G_Inventory::CyclePrepare`
    // -----------------------------------------------------------------------

    /// `G_Inventory::CyclePrepare` (`Game.exe` RVA `0x208770`, VA `0x608770`,
    /// `game/ui/g_loadsave.cpp:1440-1473`).
    ///
    /// Synchronizes `cycle` against the current right-hand weapon, pockets,
    /// `big_weapon`, and (when `in_car`) `car_item`: removes vanished ids in
    /// place and appends newly present ids at the end in slot order.
    pub fn cycle_prepare(&mut self, item_table: &[ItemDef]) {
        let mut ids = [0u32; MAX_CYCLE_SLOTS];
        let mut num = 0usize;
        if self.right_hand.id != 0 && is_weapon_id(item_table, self.right_hand.id) {
            ids[num] = u32::from(self.right_hand.id);
            num += 1;
        }
        for pocket in &self.pockets {
            if pocket.id != 0 {
                ids[num] = u32::from(pocket.id);
                num += 1;
            }
        }
        if self.big_weapon.id != 0 {
            ids[num] = u32::from(self.big_weapon.id);
            num += 1;
        }
        if self.in_car && self.car_item.id != 0 {
            ids[num] = u32::from(self.car_item.id);
            num += 1;
        }
        let active = &ids[..num];
        self.cycle.retain(|existing| active.contains(existing));
        for &id in active {
            if !self.cycle.contains(&id) && self.cycle.try_reserve(1).is_ok() {
                self.cycle.push(id);
            }
        }
    }

    // -----------------------------------------------------------------------
    // 10. `0x2088f0` (VA `0x6088f0`) `G_Inventory::CycleUp`
    // -----------------------------------------------------------------------

    /// `G_Inventory::CycleUp` (`Game.exe` RVA `0x2088f0`, VA `0x6088f0`,
    /// `game/ui/g_loadsave.cpp:1476-1491`).
    ///
    /// Moves `cycle_id` to the previous weapon in `cycle` (wrapping to the last
    /// entry) and selects it via [`Self::select_by_id`].
    pub fn cycle_up(
        &mut self,
        dropped: Option<&mut Vec<GameItem>>,
        item_table: &[ItemDef],
    ) -> bool {
        if self.right_hand.id != 0 {
            self.cycle_id = u32::from(self.right_hand.id);
        }
        self.cycle_prepare(item_table);
        if self.cycle.is_empty() {
            return false;
        }
        let pos = self
            .cycle
            .iter()
            .position(|&id| id == self.cycle_id)
            .unwrap_or(self.cycle.len());
        let next_idx = if pos == 0 {
            self.cycle.len() - 1
        } else {
            pos - 1
        };
        self.cycle_id = self.cycle[next_idx];
        self.select_by_id(self.cycle_id, dropped, item_table)
    }

    // -----------------------------------------------------------------------
    // 11. `0x208990` (VA `0x608990`) `G_Inventory::CycleDown`
    // -----------------------------------------------------------------------

    /// `G_Inventory::CycleDown` (`Game.exe` RVA `0x208990`, VA `0x608990`,
    /// `game/ui/g_loadsave.cpp:1494-1509`).
    ///
    /// Moves `cycle_id` to the next weapon in `cycle` (wrapping to index `0`)
    /// and selects it via [`Self::select_by_id`].
    pub fn cycle_down(
        &mut self,
        dropped: Option<&mut Vec<GameItem>>,
        item_table: &[ItemDef],
    ) -> bool {
        if self.right_hand.id != 0 {
            self.cycle_id = u32::from(self.right_hand.id);
        }
        self.cycle_prepare(item_table);
        if self.cycle.is_empty() {
            return false;
        }
        let pos = self
            .cycle
            .iter()
            .position(|&id| id == self.cycle_id)
            .unwrap_or(self.cycle.len());
        let next_idx = match pos.checked_add(1) {
            Some(idx) if idx < self.cycle.len() => idx,
            _ => 0,
        };
        self.cycle_id = self.cycle[next_idx];
        self.select_by_id(self.cycle_id, dropped, item_table)
    }

    // -----------------------------------------------------------------------
    // 12. `0x208a20` (VA `0x608a20`) `G_Inventory::IsIn`
    // -----------------------------------------------------------------------

    /// `G_Inventory::IsIn` (`Game.exe` RVA `0x208a20`, VA `0x608a20`,
    /// `game/ui/g_loadsave.cpp:1512-1528`).
    ///
    /// Checks whether `id` is held in `right_hand` (or, when `!in_hand`, in
    /// `pockets`, `big_weapon`, or `items[0..num_items]`; `car_item` is not
    /// searched).
    pub fn is_in(&self, id: u32, in_hand: bool) -> bool {
        if u32::from(self.right_hand.id) == id {
            return true;
        }
        if !in_hand {
            for pocket in &self.pockets {
                if u32::from(pocket.id) == id {
                    return true;
                }
            }
            if u32::from(self.big_weapon.id) == id {
                return true;
            }
            let item_count = self.clamped_num_items();
            for item in &self.items[..item_count] {
                if u32::from(item.id) == id {
                    return true;
                }
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 13. `0x208aa0` (VA `0x608aa0`) `G_Inventory::HaveSpaceFor`
    // -----------------------------------------------------------------------

    /// `G_Inventory::HaveSpaceFor` (`Game.exe` RVA `0x208aa0`, VA `0x608aa0`,
    /// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1527-1567).
    /// Static PC cross-check (llvm-objdump): unsigned id range at
    /// RVAs 0x208aa7-0x208ab9, big/short and merge flags at
    /// 0x208b18-0x208b79, fifth pocket then hand at 0x208c11-0x208c2a.
    ///
    /// Reports whether an item of `id` can fit into the inventory (or merge
    /// ammunition into an existing matching weapon), counting the right hand
    /// when `with_hand` is true.
    pub fn have_space_for(&self, id: u32, with_hand: bool, item_table: &[ItemDef]) -> bool {
        let idx = match usize::try_from(id) {
            Ok(i) if i > usize::from(GAMEITEM_SPECIAL_ACTION) && i < item_table.len() => i,
            _ => return false,
        };
        let id_u32 = idx as u32;
        if is_item_id(item_table, id_u32) {
            if with_hand && self.right_hand.id == 0 {
                return true;
            }
            if is_big_id(item_table, id_u32) {
                return false;
            }
            return self.clamped_num_items() < INVENTORY_ITEMS;
        }
        if is_big_id(item_table, id_u32) {
            if can_merge_id(item_table, id_u32) {
                if u32::from(self.big_weapon.id) == id_u32 {
                    return true;
                }
                if with_hand && u32::from(self.right_hand.id) == id_u32 {
                    return true;
                }
            }
            if (self.can_have_big_weapon || is_short_id(item_table, id_u32))
                && self.big_weapon.id == 0
            {
                return true;
            }
            if !with_hand {
                return false;
            }
            if self.right_hand.id == 0 {
                return true;
            }
            if is_small_item(item_table, self.right_hand.id) {
                return true;
            }
            return false;
        }
        if can_merge_id(item_table, id_u32) {
            for pocket in &self.pockets {
                if u32::from(pocket.id) == id_u32 {
                    return true;
                }
            }
            if with_hand && u32::from(self.right_hand.id) == id_u32 {
                return true;
            }
        }
        if self.pockets[INVENTORY_POCKETS - 1].id == 0 {
            return true;
        }
        if with_hand && self.right_hand.id == 0 {
            return true;
        }
        false
    }

    // -----------------------------------------------------------------------
    // 14. `0x208c40` (VA `0x608c40`) `G_Inventory::DobijNaboje`
    // -----------------------------------------------------------------------

    /// `G_Inventory::DobijNaboje` (`Game.exe` RVA `0x208c40`, VA `0x608c40`,
    /// `game/ui/g_loadsave.cpp:1574-1594`).
    ///
    /// Tops up `item.ammo_spare` from `from.ammo_loaded + from.ammo_spare` up
    /// to `item_table[item.id].spare_max`, clearing `from.ammo_loaded` and
    /// leaving any overflow in `from.ammo_spare`. Returns `true` when `from`
    /// has no spare ammunition left.
    pub fn dobij_naboje(
        &mut self,
        item: &mut GameItem,
        from: &mut GameItem,
        item_table: &[ItemDef],
    ) -> bool {
        // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1570-1590. Game.exe
        // RVAs 0x208c55/5d add two 32-bit words. 0x208ca6 compares
        // that wrapped total to spare_max as unsigned, including for
        // negative script operands.
        let item_spare = item.ammo_spare as u32;
        let total = item_spare
            .wrapping_add(from.ammo_loaded as u32)
            .wrapping_add(from.ammo_spare as u32);
        let max = item_table
            .get(usize::from(item.id))
            .map_or(0, |def| def.spare_max);
        if self.messages {
            let text_id = if item_spare >= max {
                TEXT_WEAPON_HAVE
            } else {
                TEXT_WEAPON_FULL
            };
            self.push_console_message(text_id, CONSOLE_MESSAGE_COLOR);
        }
        item.ammo_spare = total.min(max) as i32;
        from.ammo_loaded = 0;
        from.ammo_spare = total.saturating_sub(max) as i32;
        from.ammo_spare == 0
    }

    // -----------------------------------------------------------------------
    // 15. `0x208ce0` (VA `0x608ce0`) `G_Inventory::InsertFree`
    // -----------------------------------------------------------------------

    /// `G_Inventory::InsertFree` (`Game.exe` RVA `0x208ce0`, VA `0x608ce0`,
    /// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1593-1620).
    /// Static PC cross-check (llvm-objdump): RVAs 0x208d0f-0x208d46
    /// classify the big slot, 0x208d67-0x208d89 check and scan five
    /// pockets, 0x208ddd-0x208e14 append one of four packed items.
    ///
    /// Places `item` into the first free non-hand slot compatible with its
    /// flags (`big_weapon`, `pockets`, or `items`). Returns `false` if no
    /// compatible free slot exists.
    pub fn insert_free(&mut self, item: &GameItem, item_table: &[ItemDef]) -> bool {
        let id_u32 = u32::from(item.id);
        if is_weapon_id(item_table, item.id) {
            if is_big_id(item_table, id_u32) {
                if (is_short_id(item_table, id_u32) || self.can_have_big_weapon)
                    && self.big_weapon.id == 0
                {
                    self.big_weapon = *item;
                    return true;
                }
                return false;
            }
            if self.pockets[INVENTORY_POCKETS - 1].id != 0 {
                return false;
            }
            for pocket in &mut self.pockets {
                if pocket.id == 0 {
                    *pocket = *item;
                    return true;
                }
            }
            return false;
        }
        if is_big_id(item_table, id_u32) {
            return false;
        }
        let count = self.clamped_num_items();
        if count >= INVENTORY_ITEMS {
            return false;
        }
        self.items[count] = *item;
        self.num_items = (count + 1) as u32;
        true
    }

    // -----------------------------------------------------------------------
    // 16. `0x208e20` (VA `0x608e20`) `G_Inventory::InsertNew`
    // -----------------------------------------------------------------------

    /// `G_Inventory::InsertNew` (`Game.exe` RVA `0x208e20`, VA `0x608e20`,
    /// `game/ui/g_loadsave.cpp:1628-1693`).
    ///
    /// Inserts a newly picked-up item: merges ammunition into an existing
    /// matching weapon (pulling `big_weapon` to `right_hand` first), or equips
    /// it into the hand / free slots, pushing displaced items into `dropped`.
    pub fn insert_new(
        &mut self,
        item: &mut GameItem,
        mut dropped: Option<&mut Vec<GameItem>>,
        item_table: &[ItemDef],
    ) -> bool {
        if item.id == 0 {
            return true;
        }
        if usize::from(item.id) >= item_table.len() {
            return false;
        }
        if get_item_flags(item_table, item.id, ITEMF_MELEE | ITEMF_WEAPON) != 0 {
            if get_item_flags(item_table, item.id, ITEMF_NO_MERGE) != 0 {
                if self.right_hand.id == 0 {
                    self.right_hand = *item;
                    return true;
                }
                let hand = self.right_hand;
                if !self.insert_free(&hand, item_table) {
                    push_dropped(&mut dropped, hand);
                }
                self.right_hand = *item;
                return true;
            }
            // -2 nowhere, -1 right_hand, 0..=4 pockets, 5 big_weapon
            let mut slot: i32 = -2;
            for (i, pocket) in self.pockets.iter().enumerate() {
                if pocket.id == item.id {
                    slot = i as i32;
                    break;
                }
            }
            if self.big_weapon.id == item.id {
                slot = 5;
            }
            if self.right_hand.id == item.id {
                slot = -1;
            }
            if slot > -2 {
                if slot > -1 {
                    if slot == 5 {
                        let big = self.big_weapon;
                        self.big_weapon.id = 0;
                        let hand = self.right_hand;
                        if !self.insert_free(&hand, item_table) {
                            push_dropped(&mut dropped, hand);
                        }
                        self.right_hand = big;
                    } else {
                        let pocket_idx = slot as usize;
                        let mut pocket_item = self.pockets[pocket_idx];
                        let emptied = self.dobij_naboje(&mut pocket_item, item, item_table);
                        self.pockets[pocket_idx] = pocket_item;
                        return emptied;
                    }
                }
                let mut hand_item = self.right_hand;
                let emptied = self.dobij_naboje(&mut hand_item, item, item_table);
                self.right_hand = hand_item;
                return emptied;
            }
            if self.right_hand.id == 0 {
                self.right_hand = *item;
                return true;
            }
            if get_item_flags(item_table, item.id, ITEMF_BIG) != 0 {
                let hand = self.right_hand;
                if !self.insert_free(&hand, item_table) {
                    push_dropped(&mut dropped, hand);
                }
                self.right_hand = *item;
                return true;
            }
            if !self.insert_free(item, item_table) {
                return false;
            }
        } else {
            if self.right_hand.id != 0 || !can_be_in_hand(item_table, item.id) {
                if self.insert_free(item, item_table) {
                    return true;
                }
                if get_item_flags(item_table, item.id, ITEMF_NOT_IN_HAND) == 0 {
                    push_dropped(&mut dropped, *item);
                    return true;
                }
                let hand = self.right_hand;
                if !self.insert_free(&hand, item_table) {
                    push_dropped(&mut dropped, hand);
                }
            }
            self.right_hand = *item;
        }
        true
    }

    // -----------------------------------------------------------------------
    // 17. `0x2092b0` (VA `0x6092b0`) `G_Inventory::Insert`
    // -----------------------------------------------------------------------

    /// `G_Inventory::Insert` (`Game.exe` RVA `0x2092b0`, VA `0x6092b0`,
    /// `game/ui/g_loadsave.cpp:1696-1777`).
    ///
    /// Inserts `item` into the inventory without dropping anything; merges
    /// ammunition into an existing weapon unless `no_merge` or `ITEMF_NO_MERGE`
    /// is set.
    pub fn insert(&mut self, item: &mut GameItem, no_merge: bool, item_table: &[ItemDef]) -> bool {
        if item.id == 0 {
            return true;
        }
        if usize::from(item.id) >= item_table.len() {
            return false;
        }
        if get_item_flags(item_table, item.id, ITEMF_MELEE | ITEMF_WEAPON) != 0 {
            let allow_merge = !no_merge && get_item_flags(item_table, item.id, ITEMF_NO_MERGE) == 0;
            if allow_merge {
                if self.right_hand.id == item.id {
                    let mut hand_item = self.right_hand;
                    let emptied = self.dobij_naboje(&mut hand_item, item, item_table);
                    self.right_hand = hand_item;
                    return emptied;
                }
                if get_item_flags(item_table, item.id, ITEMF_BIG) != 0 {
                    if self.big_weapon.id == item.id {
                        let mut big = self.big_weapon;
                        let emptied = self.dobij_naboje(&mut big, item, item_table);
                        self.big_weapon = big;
                        return emptied;
                    }
                } else {
                    for i in 0..INVENTORY_POCKETS {
                        if self.pockets[i].id == item.id {
                            let mut pocket_item = self.pockets[i];
                            let emptied = self.dobij_naboje(&mut pocket_item, item, item_table);
                            self.pockets[i] = pocket_item;
                            return emptied;
                        }
                    }
                }
            }
            if self.right_hand.id == 0 {
                self.right_hand = *item;
                return true;
            }
            if get_item_flags(item_table, item.id, ITEMF_BIG) != 0 {
                if (get_item_flags(item_table, item.id, ITEMF_SHORT) != 0
                    || self.can_have_big_weapon)
                    && self.big_weapon.id == 0
                {
                    self.big_weapon = *item;
                    return true;
                }
                let hand = self.right_hand;
                if !self.insert_free(&hand, item_table) {
                    return false;
                }
                self.right_hand = *item;
                return true;
            }
            if self.pockets[INVENTORY_POCKETS - 1].id != 0 {
                return false;
            }
            for pocket in &mut self.pockets {
                if pocket.id == 0 {
                    *pocket = *item;
                    return true;
                }
            }
            return false;
        }
        if self.right_hand.id == 0 && can_be_in_hand(item_table, item.id) {
            self.right_hand = *item;
            return true;
        }
        if get_item_flags(item_table, item.id, ITEMF_BIG) != 0 {
            let hand = self.right_hand;
            if !self.insert_free(&hand, item_table) {
                return false;
            }
            self.right_hand = *item;
            return true;
        }
        let count = self.clamped_num_items();
        if count >= INVENTORY_ITEMS {
            return false;
        }
        self.items[count] = *item;
        self.num_items = (count + 1) as u32;
        true
    }

    // -----------------------------------------------------------------------
    // 18. `0x209560` (VA `0x609560`) `G_Inventory::RemoveByIdx`
    // -----------------------------------------------------------------------

    /// `G_Inventory::RemoveByIdx` (`Game.exe` RVA `0x209560`, VA `0x609560`,
    /// `game/ui/g_loadsave.cpp:1782-1801`).
    ///
    /// Clears the item id at `(place, idx)` and compacts gaps with [`Self::sesyp`].
    pub fn remove_by_idx(&mut self, idx: u32, place: u32) {
        match place {
            INVENTORY_HAND => {
                self.right_hand.id = 0;
            }
            INVENTORY_POCKET => {
                if let Ok(i) = usize::try_from(idx) {
                    if i < INVENTORY_POCKETS {
                        self.pockets[i].id = 0;
                    }
                }
            }
            INVENTORY_BIG_WEAPON => {
                self.big_weapon.id = 0;
            }
            INVENTORY_ITEM => {
                if let Ok(i) = usize::try_from(idx) {
                    if i < self.clamped_num_items() {
                        self.items[i].id = 0;
                    }
                }
            }
            _ => {}
        }
        self.sesyp();
    }

    // -----------------------------------------------------------------------
    // 19. `0x2095e0` (VA `0x6095e0`) `G_Inventory::Remove`
    // -----------------------------------------------------------------------

    /// `G_Inventory::Remove` (`Game.exe` RVA `0x2095e0`, VA `0x6095e0`,
    /// `game/ui/g_loadsave.cpp:1804-1839`).
    ///
    /// Removes the first slot matching `item.id` across `right_hand`, `pockets`,
    /// `big_weapon`, and `items[0..num_items]`, optionally pushing the removed
    /// item into `dropped` and shifting trailing pocket/item entries left.
    pub fn remove(&mut self, item: &GameItem, mut dropped: Option<&mut Vec<GameItem>>) -> bool {
        if self.right_hand.id == item.id {
            push_dropped(&mut dropped, self.right_hand);
            self.right_hand.id = 0;
            return true;
        }
        for i in 0..INVENTORY_POCKETS {
            if self.pockets[i].id == item.id {
                push_dropped(&mut dropped, self.pockets[i]);
                if i + 1 < INVENTORY_POCKETS {
                    self.pockets.copy_within((i + 1)..INVENTORY_POCKETS, i);
                }
                self.pockets[INVENTORY_POCKETS - 1].id = 0;
                return true;
            }
        }
        if self.big_weapon.id == item.id {
            push_dropped(&mut dropped, self.big_weapon);
            self.big_weapon.id = 0;
            return true;
        }
        let count = self.clamped_num_items();
        for j in 0..count {
            if self.items[j].id == item.id {
                push_dropped(&mut dropped, self.items[j]);
                if j + 1 < count {
                    self.items.copy_within((j + 1)..count, j);
                }
                self.num_items = (count - 1) as u32;
                return true;
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 20. `0x209920` (VA `0x609920`) `G_Inventory::SetCanHaveBigWeapon`
    // -----------------------------------------------------------------------

    /// `G_Inventory::SetCanHaveBigWeapon` (`Game.exe` RVA `0x209920`, VA `0x609920`,
    /// `game/ui/g_loadsave.cpp:1842-1851`).
    ///
    /// Updates `can_have_big_weapon`; when disabled while carrying a
    /// `big_weapon`, attempts to relocate it via `have_space_for` + `insert`
    /// and drops it into `dropped` if it cannot be kept.
    pub fn set_can_have_big_weapon(
        &mut self,
        can: bool,
        dropped: Option<&mut Vec<GameItem>>,
        item_table: &[ItemDef],
    ) {
        let result: Result<(), std::convert::Infallible> =
            self.try_set_can_have_big_weapon(can, dropped, || Ok(item_table));
        result.unwrap();
    }

    /// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1836-1846. The permission
    /// write precedes HaveSpaceFor, even when the item table is unavailable.
    pub(crate) fn try_set_can_have_big_weapon<'a, E>(
        &mut self,
        can: bool,
        mut dropped: Option<&mut Vec<GameItem>>,
        definitions: impl FnOnce() -> Result<&'a [ItemDef], E>,
    ) -> Result<(), E> {
        self.can_have_big_weapon = can;
        if !can && self.big_weapon.id != 0 {
            let item_table = if self.big_weapon.id > GAMEITEM_SPECIAL_ACTION {
                definitions()?
            } else {
                &[]
            };
            let mut big_copy = self.big_weapon;
            let kept = self.have_space_for(u32::from(big_copy.id), true, item_table)
                && self.insert(&mut big_copy, false, item_table);
            // The input to Insert aliases the big slot (Game.exe RVA
            // 0x20996a). On a merge the source's remaining ammo is the
            // final write, including when both operands are the same item.
            self.big_weapon = big_copy;
            if !kept {
                push_dropped(&mut dropped, self.big_weapon);
                self.big_weapon.id = 0;
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // 21. `0x209b60` (VA `0x609b60`) `G_Inventory::SetInCar`
    // -----------------------------------------------------------------------

    /// `G_Inventory::SetInCar` (`Game.exe` RVA `0x209b60`, VA `0x609b60`,
    /// `game/ui/g_loadsave.cpp:1854-1861`).
    ///
    /// Leaving a car reinserts `car_item` via [`Self::insert_new`]; entering a
    /// car clears `car_item.id`.
    pub fn set_in_car(
        &mut self,
        in_car: bool,
        dropped: Option<&mut Vec<GameItem>>,
        item_table: &[ItemDef],
    ) {
        if self.in_car && !in_car {
            let mut item = self.car_item;
            self.insert_new(&mut item, dropped, item_table);
            self.car_item = item;
        }
        if !self.in_car && in_car {
            self.car_item.id = 0;
        }
        self.in_car = in_car;
    }

    // -----------------------------------------------------------------------
    // 22. `0x209bb0` (VA `0x609bb0`) `G_Inventory::EnemyToList`
    // -----------------------------------------------------------------------

    /// `G_Inventory::EnemyToList` (`Game.exe` RVA `0x209bb0`, VA `0x609bb0`,
    /// `game/ui/g_loadsave.cpp:1865-1879`).
    ///
    /// Clears `list` and collects safe [`InventorySlotRef`] handles for every
    /// lootable slot on a body (`right_hand`, non-empty `pockets`, `big_weapon`,
    /// `items[0..num_items]`). Queues `TEXT_NOTHING_FOUND` when nothing is found.
    pub fn enemy_to_list(&mut self, list: &mut Vec<InventorySlotRef>) {
        list.clear();
        for slot in self.enemy_slots() {
            if list.try_reserve(1).is_ok() {
                list.push(slot);
            }
        }
        if list.is_empty() {
            self.push_console_message(TEXT_NOTHING_FOUND, CONSOLE_MESSAGE_COLOR);
        }
    }

    /// Read the same places for the host's on-foot prompt without opening
    /// a menu or sending an empty-body message every frame. The car item
    /// is absent (mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1859-1873).
    pub(crate) fn enemy_slots(&self) -> impl Iterator<Item = InventorySlotRef> + '_ {
        use InventorySlotRef::*;
        (self.right_hand.id != 0)
            .then_some(RightHand)
            .into_iter()
            .chain(
                self.pockets
                    .iter()
                    .enumerate()
                    .filter_map(|(i, item)| (item.id != 0).then_some(Pocket(i))),
            )
            .chain((self.big_weapon.id != 0).then_some(BigWeapon))
            .chain((0..self.clamped_num_items()).map(Item))
    }

    // -----------------------------------------------------------------------
    // 23. `0x209cb0` (VA `0x609cb0`) `G_Inventory::RemoveByPtr`
    // -----------------------------------------------------------------------

    /// `G_Inventory::RemoveByPtr` (`Game.exe` RVA `0x209cb0`, VA `0x609cb0`,
    /// `game/ui/g_loadsave.cpp:1882-1895`).
    ///
    /// Clears the slot identified by `slot` (matching pointer identity on
    /// `right_hand`, `pockets`, `big_weapon`, and `items[0..num_items]`) and
    /// compacts gaps with [`Self::sesyp`].
    pub fn remove_by_ptr(&mut self, slot: InventorySlotRef) {
        match slot {
            InventorySlotRef::RightHand => {
                self.right_hand.id = 0;
            }
            InventorySlotRef::Pocket(i) => {
                if i < INVENTORY_POCKETS {
                    self.pockets[i].id = 0;
                }
            }
            InventorySlotRef::BigWeapon => {
                self.big_weapon.id = 0;
            }
            InventorySlotRef::Item(j) => {
                if j < self.clamped_num_items() {
                    self.items[j].id = 0;
                }
            }
            InventorySlotRef::CarItem => {}
        }
        self.sesyp();
    }

    // -----------------------------------------------------------------------
    // 24. `0x209d20` (VA `0x609d20`) `G_Inventory::GetAmmo`
    // -----------------------------------------------------------------------

    /// `G_Inventory::GetAmmo` (`Game.exe` RVA `0x209d20`, VA `0x609d20`,
    /// `game/ui/g_loadsave.cpp:1898-1911`).
    ///
    /// Returns loaded rounds in `right_hand` (or `0` if empty) and writes spare
    /// rounds into `spare` when supplied.
    pub fn get_ammo(&self, spare: Option<&mut i32>) -> u32 {
        if let Some(out_spare) = spare {
            if self.right_hand.id == 0 {
                *out_spare = 0;
                return 0;
            }
            *out_spare = self.right_hand.ammo_spare;
            return self.right_hand.ammo_loaded as u32;
        }
        if self.right_hand.id == 0 {
            return 0;
        }
        self.right_hand.ammo_loaded as u32
    }

    // -----------------------------------------------------------------------
    // 25. `0x209d60` (VA `0x609d60`) `G_Inventory::GetAmmoByID`
    // -----------------------------------------------------------------------

    /// `G_Inventory::GetAmmoByID` (`Game.exe` RVA `0x209d60`, VA `0x609d60`,
    /// `game/ui/g_loadsave.cpp:1914-1943`).
    ///
    /// Finds the first slot matching non-zero `id` across `right_hand`,
    /// `pockets`, `big_weapon`, and `items[0..num_items]`, returning its loaded
    /// ammunition and writing its spare ammunition into `spare`.
    pub fn get_ammo_by_id(&self, id: u32, spare: Option<&mut i32>) -> u32 {
        if id != 0 {
            if u32::from(self.right_hand.id) == id {
                if let Some(out_spare) = spare {
                    *out_spare = self.right_hand.ammo_spare;
                }
                return self.right_hand.ammo_loaded as u32;
            }
            for pocket in &self.pockets {
                if u32::from(pocket.id) == id {
                    if let Some(out_spare) = spare {
                        *out_spare = pocket.ammo_spare;
                    }
                    return pocket.ammo_loaded as u32;
                }
            }
            if u32::from(self.big_weapon.id) == id {
                if let Some(out_spare) = spare {
                    *out_spare = self.big_weapon.ammo_spare;
                }
                return self.big_weapon.ammo_loaded as u32;
            }
            let item_count = self.clamped_num_items();
            for item in &self.items[..item_count] {
                if u32::from(item.id) == id {
                    if let Some(out_spare) = spare {
                        *out_spare = item.ammo_spare;
                    }
                    return item.ammo_loaded as u32;
                }
            }
        }
        if let Some(out_spare) = spare {
            *out_spare = 0;
        }
        0
    }

    // -----------------------------------------------------------------------
    // 26. `0x209e50` (VA `0x609e50`) `G_Inventory::Vystrel`
    // -----------------------------------------------------------------------

    /// `G_Inventory::Vystrel` (`Game.exe` RVA `0x209e50`, VA `0x609e50`,
    /// `game/ui/g_loadsave.cpp:1946-1954`).
    ///
    /// Consumes one loaded round from the right-hand weapon; returns `false` if
    /// the hand is empty or has no loaded rounds.
    pub fn vystrel(&mut self) -> bool {
        if self.right_hand.id == 0 || self.right_hand.ammo_loaded <= 0 {
            return false;
        }
        match self.right_hand.ammo_loaded.checked_sub(1) {
            Some(next) => {
                self.right_hand.ammo_loaded = next;
                true
            }
            None => false,
        }
    }

    // -----------------------------------------------------------------------
    // 27. `0x209e70` (VA `0x609e70`) `G_Inventory::Nabij`
    // -----------------------------------------------------------------------

    /// `G_Inventory::Nabij` (`Game.exe` RVA `0x209e70`, VA `0x609e70`,
    /// `game/ui/g_loadsave.cpp:1958-1985`).
    ///
    /// Reloads the right-hand weapon from `ammo_spare` up to `def.ammo_max`.
    /// Magazine weapons (`ITEMF_MAGAZINE`) discard any rounds remaining in the
    /// old clip whenever `ammo_spare > 0`; non-magazine weapons preserve them.
    pub fn nabij(&mut self, item_table: &[ItemDef]) -> bool {
        if self.right_hand.id == 0 {
            return false;
        }
        let def = match item_table.get(usize::from(self.right_hand.id)) {
            Some(d) => d,
            None => return false,
        };
        let max = u64::from(def.ammo_max);
        let loaded = u64::try_from(self.right_hand.ammo_loaded).unwrap_or(0);
        let spare = u64::try_from(self.right_hand.ammo_spare).unwrap_or(0);
        if (def.flags & ITEMF_MAGAZINE) != 0 {
            if spare > 0 {
                if spare > max {
                    self.right_hand.ammo_loaded = i32::try_from(max).unwrap_or(i32::MAX);
                    let rem = spare.saturating_sub(max);
                    self.right_hand.ammo_spare = i32::try_from(rem).unwrap_or(i32::MAX);
                } else {
                    self.right_hand.ammo_loaded = i32::try_from(spare).unwrap_or(i32::MAX);
                    self.right_hand.ammo_spare = 0;
                }
            }
        } else {
            let total = loaded.saturating_add(spare);
            if total > max {
                self.right_hand.ammo_loaded = i32::try_from(max).unwrap_or(i32::MAX);
                let rem = total.saturating_sub(max);
                self.right_hand.ammo_spare = i32::try_from(rem).unwrap_or(i32::MAX);
            } else {
                self.right_hand.ammo_loaded = i32::try_from(total).unwrap_or(i32::MAX);
                self.right_hand.ammo_spare = 0;
            }
        }
        true
    }

    // -----------------------------------------------------------------------
    // 28. `0x209f00` (VA `0x609f00`) `G_Inventory::NabijJeden`
    // -----------------------------------------------------------------------

    /// `G_Inventory::NabijJeden` (`Game.exe` RVA `0x209f00`, VA `0x609f00`,
    /// `game/ui/g_loadsave.cpp:1988-1998`).
    ///
    /// Loads a single shell/round from `ammo_spare` into `ammo_loaded` when
    /// `ammo_loaded < ammo_max` and `ammo_spare > 0` (used by the pump shotgun).
    pub fn nabij_jeden(&mut self, item_table: &[ItemDef]) -> bool {
        if self.right_hand.id == 0 {
            return false;
        }
        let def = match item_table.get(usize::from(self.right_hand.id)) {
            Some(d) => d,
            None => return false,
        };
        let loaded = match u32::try_from(self.right_hand.ammo_loaded) {
            Ok(v) => v,
            Err(_) => return false,
        };
        if loaded < def.ammo_max && self.right_hand.ammo_spare > 0 {
            if let (Some(next_loaded), Some(next_spare)) = (
                self.right_hand.ammo_loaded.checked_add(1),
                self.right_hand.ammo_spare.checked_sub(1),
            ) {
                self.right_hand.ammo_loaded = next_loaded;
                self.right_hand.ammo_spare = next_spare;
                return true;
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 29. `0x209f40` (VA `0x609f40`) `G_Inventory::MuzeNabitJeden`
    // -----------------------------------------------------------------------

    /// `G_Inventory::MuzeNabitJeden` (`Game.exe` RVA `0x209f40`, VA `0x609f40`,
    /// `game/ui/g_loadsave.cpp:2001-2008`).
    ///
    /// Predicate reporting whether [`Self::nabij_jeden`] can load another round.
    pub fn muze_nabit_jeden(&self, item_table: &[ItemDef]) -> bool {
        if self.right_hand.id == 0 {
            return false;
        }
        let def = match item_table.get(usize::from(self.right_hand.id)) {
            Some(d) => d,
            None => return false,
        };
        let loaded = match u32::try_from(self.right_hand.ammo_loaded) {
            Ok(v) => v,
            Err(_) => return false,
        };
        loaded < def.ammo_max && self.right_hand.ammo_spare > 0
    }

    // -----------------------------------------------------------------------
    // 30. `0x209f80` (VA `0x609f80`) `G_Inventory::_Sesyp`
    // -----------------------------------------------------------------------

    /// `G_Inventory::_Sesyp` (`Game.exe` RVA `0x209f80`, VA `0x609f80`,
    /// `game/ui/g_loadsave.cpp:2013-2025`).
    ///
    /// Single-pass compaction over `pockets` and `items`: shifts subsequent
    /// entries down by one when an empty slot is encountered, clearing the last
    /// pocket id after each pocket move and decrementing `num_items` for each
    /// empty item slot (without re-checking the shifted-in entry, matching
    /// native `memmove` loop behavior).
    pub fn sesyp(&mut self) {
        for i in 0..(INVENTORY_POCKETS - 1) {
            if self.pockets[i].id == 0 {
                self.pockets.copy_within((i + 1)..INVENTORY_POCKETS, i);
                self.pockets[INVENTORY_POCKETS - 1].id = 0;
            }
        }
        let mut j = 0usize;
        let mut count = self.clamped_num_items();
        while j < count {
            if self.items[j].id == 0 {
                count -= 1;
                if j < count {
                    self.items.copy_within((j + 1)..(count + 1), j);
                }
            }
            j += 1;
        }
        self.num_items = count as u32;
    }

    // -----------------------------------------------------------------------
    // 31. `0x20a000` (VA `0x60a000`) `G_Inventory::SaveGameGetSize`
    // -----------------------------------------------------------------------

    /// `G_Inventory::SaveGameGetSize` (`Game.exe` RVA `0x20a000`, VA `0x60a000`,
    /// `game/ui/g_loadsave.cpp:2029-2032`).
    ///
    /// Returns the exact PC binary save size (`sizeof(u32) + sizeof(S_inventory_save)`
    /// = `196` bytes).
    pub fn save_game_get_size(&self) -> usize {
        INVENTORY_SAVE_GAME_SIZE
    }

    // -----------------------------------------------------------------------
    // 32. `0x20a010` (VA `0x60a010`) `G_Inventory::SaveGameSave`
    // -----------------------------------------------------------------------

    /// `G_Inventory::SaveGameSave` (`Game.exe` RVA `0x20a010`, VA `0x60a010`,
    /// `game/ui/g_loadsave.cpp:2035-2052`).
    ///
    /// Writes the 4-byte flags dword followed by the zero-initialized 192-byte
    /// `S_inventory_save` image (`right_hand`, `car_item`, `pockets[0..5]`,
    /// `big_weapon`, `items[0..num_items]`) into `buf`, returning bytes written.
    pub fn save_game_save(&self, buf: &mut [u8]) -> Result<usize, InventorySaveError> {
        let required = self.save_game_get_size();
        if buf.len() < required {
            return Err(InventorySaveError::BufferTooSmall {
                required,
                available: buf.len(),
            });
        }
        buf[..required].fill(0);
        let mut flags = u32::from(self.can_have_big_weapon);
        if self.in_car {
            flags |= SAVE_INVENTORY_IN_CAR;
        }
        flags |= SAVE_INVENTORY_VERSION << 8;
        buf[0..4].copy_from_slice(&flags.to_le_bytes());

        let mut offset = 4usize;
        let write_slot = |dst: &mut [u8], pos: &mut usize, item: GameItem| {
            let end = *pos + GAME_ITEM_SERIALIZED_SIZE;
            dst[*pos..end].copy_from_slice(&item.to_le_bytes());
            *pos = end;
        };

        write_slot(buf, &mut offset, self.right_hand);
        write_slot(buf, &mut offset, self.car_item);
        for pocket in &self.pockets {
            write_slot(buf, &mut offset, *pocket);
        }
        write_slot(buf, &mut offset, self.big_weapon);
        let active_items = self.clamped_num_items();
        for item in &self.items[..active_items] {
            write_slot(buf, &mut offset, *item);
        }
        Ok(required)
    }

    // -----------------------------------------------------------------------
    // 33. `0x20a130` (VA `0x60a130`) `G_Inventory::SaveGameLoad`
    // -----------------------------------------------------------------------

    /// `G_Inventory::SaveGameLoad` (`Game.exe` RVA `0x20a130`, VA `0x60a130`,
    /// `game/ui/g_loadsave.cpp:2055-2076`).
    ///
    /// Bounds-checks and validates the 196-byte binary payload before mutating
    /// `self`: rejects truncated payloads, unsupported upper version bits,
    /// corrupt flag bits, negative ammunition values, and non-packed item
    /// slots, returning bytes consumed on success.
    pub fn save_game_load(&mut self, buf: &[u8]) -> Result<usize, InventorySaveError> {
        let required = self.save_game_get_size();
        if buf.len() < required {
            return Err(InventorySaveError::TruncatedPayload {
                required,
                available: buf.len(),
            });
        }
        let flags = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let version = flags >> 8;
        if version != SAVE_INVENTORY_VERSION {
            return Err(InventorySaveError::UnsupportedVersion {
                found: version,
                expected: SAVE_INVENTORY_VERSION,
            });
        }
        if (flags & !SAVE_INVENTORY_VALID_LOW_FLAGS_MASK) != 0 {
            return Err(InventorySaveError::CorruptFlags { flags });
        }

        let mut decoded = [GameItem::default(); INVENTORY_SAVE_ITEM_COUNT];
        for (slot_index, slot) in decoded.iter_mut().enumerate() {
            let start = 4usize
                .checked_add(slot_index.checked_mul(GAME_ITEM_SERIALIZED_SIZE).ok_or(
                    InventorySaveError::TruncatedPayload {
                        required,
                        available: buf.len(),
                    },
                )?)
                .ok_or(InventorySaveError::TruncatedPayload {
                    required,
                    available: buf.len(),
                })?;
            let end = start.checked_add(GAME_ITEM_SERIALIZED_SIZE).ok_or(
                InventorySaveError::TruncatedPayload {
                    required,
                    available: buf.len(),
                },
            )?;
            let raw: [u8; GAME_ITEM_SERIALIZED_SIZE] =
                buf[start..end]
                    .try_into()
                    .map_err(|_| InventorySaveError::TruncatedPayload {
                        required,
                        available: buf.len(),
                    })?;
            let item = GameItem::from_le_bytes(&raw);
            if item.ammo_loaded < 0 || item.ammo_spare < 0 {
                return Err(InventorySaveError::CorruptItemAmmo {
                    slot_index,
                    ammo_loaded: item.ammo_loaded,
                    ammo_spare: item.ammo_spare,
                });
            }
            *slot = item;
        }

        let items_base = 1 + 1 + INVENTORY_POCKETS + 1;
        let mut saw_empty_item = false;
        let mut num_items = 0u32;
        for j in 0..INVENTORY_ITEMS {
            let item = decoded[items_base + j];
            if item.id != 0 {
                if saw_empty_item {
                    return Err(InventorySaveError::CorruptItemPacking { index: j });
                }
                num_items += 1;
            } else {
                saw_empty_item = true;
            }
        }

        self.can_have_big_weapon = (flags & SAVE_INVENTORY_BIG_WEAPON_MASK) != 0;
        self.in_car = (flags & SAVE_INVENTORY_IN_CAR) != 0;
        self.right_hand = decoded[0];
        self.car_item = decoded[1];
        self.pockets
            .copy_from_slice(&decoded[2..(2 + INVENTORY_POCKETS)]);
        self.big_weapon = decoded[2 + INVENTORY_POCKETS];
        self.num_items = num_items;
        self.items
            .copy_from_slice(&decoded[items_base..(items_base + INVENTORY_ITEMS)]);
        Ok(required)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Realistic subset of Mafia's `tables/predmety.def` table.
    const ID_KNUCKLES: u16 = 2;
    const ID_KNIFE: u16 = 3;
    const ID_BAT: u16 = 4;
    const ID_COLT_DETECTIVE: u16 = 6;
    const ID_COLT_1911: u16 = 9;
    const ID_THOMPSON: u16 = 10;
    const ID_SHOTGUN: u16 = 11;
    const ID_SAWED_OFF: u16 = 12;
    const ID_GRENADE: u16 = 15;
    const ID_BUCKET: u16 = 17;
    const ID_FLASHLIGHT: u16 = 18;
    const ID_KEY: u16 = 19;

    fn sample_item_table() -> Vec<ItemDef> {
        let mut table = vec![ItemDef::default(); 24];
        // 0: empty hands
        table[0] = ItemDef::default();
        // 1: special action
        table[1] = ItemDef::default();
        // 2: Knuckleduster (melee, no merge)
        table[usize::from(ID_KNUCKLES)] = ItemDef {
            flags: ITEMF_MELEE | ITEMF_NO_MERGE,
            ..ItemDef::default()
        };
        // 3: Knife (melee, no merge)
        table[usize::from(ID_KNIFE)] = ItemDef {
            flags: ITEMF_MELEE | ITEMF_NO_MERGE,
            ..ItemDef::default()
        };
        // 4: Baseball Bat (melee, big, no merge)
        table[usize::from(ID_BAT)] = ItemDef {
            flags: ITEMF_MELEE | ITEMF_BIG | ITEMF_NO_MERGE,
            ..ItemDef::default()
        };
        // 6: Colt Detective Special (revolver: non-magazine, mergeable)
        table[usize::from(ID_COLT_DETECTIVE)] = ItemDef {
            flags: ITEMF_WEAPON,
            ammo_max: 6,
            spare_max: 36,
            ..ItemDef::default()
        };
        // 9: Colt 1911 (pistol: magazine-fed, mergeable)
        table[usize::from(ID_COLT_1911)] = ItemDef {
            flags: ITEMF_WEAPON | ITEMF_MAGAZINE,
            ammo_max: 7,
            spare_max: 28,
            ..ItemDef::default()
        };
        // 10: Thompson 1928 (big, magazine-fed, mergeable)
        table[usize::from(ID_THOMPSON)] = ItemDef {
            flags: ITEMF_WEAPON | ITEMF_BIG | ITEMF_MAGAZINE,
            ammo_max: 50,
            spare_max: 150,
            ..ItemDef::default()
        };
        // 11: Pump Shotgun (big, shell-by-shell, mergeable)
        table[usize::from(ID_SHOTGUN)] = ItemDef {
            flags: ITEMF_WEAPON | ITEMF_BIG | ITEMF_CLOSE_RANGE,
            ammo_max: 8,
            spare_max: 32,
            ..ItemDef::default()
        };
        // 12: Sawed-off Shotgun (big + short, mergeable)
        table[usize::from(ID_SAWED_OFF)] = ItemDef {
            flags: ITEMF_WEAPON | ITEMF_BIG | ITEMF_SHORT | ITEMF_CLOSE_RANGE,
            ammo_max: 2,
            spare_max: 20,
            ..ItemDef::default()
        };
        // 15: Grenade (small weapon, mergeable)
        table[usize::from(ID_GRENADE)] = ItemDef {
            flags: ITEMF_WEAPON,
            ammo_max: 1,
            spare_max: 5,
            ..ItemDef::default()
        };
        // 17: Bucket (non-weapon big item)
        table[usize::from(ID_BUCKET)] = ItemDef {
            flags: ITEMF_BIG,
            ..ItemDef::default()
        };
        // 18: Flashlight (regular non-weapon item, can be held in hand)
        table[usize::from(ID_FLASHLIGHT)] = ItemDef {
            flags: 0,
            ..ItemDef::default()
        };
        // 19: Key / Document (non-weapon item, ITEMF_NOT_IN_HAND)
        table[usize::from(ID_KEY)] = ItemDef {
            flags: ITEMF_NOT_IN_HAND,
            ..ItemDef::default()
        };
        table
    }

    #[test]
    fn get_item_and_weapon_in_hands() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        assert_eq!(inv.get_item_in_right_hand().0, 0);
        assert_eq!(inv.get_weapon_in_right_hand(&table), Some(&table[0]));
        assert_eq!(inv.get_weapon_in_left_hand(&table), Some(&table[0]));

        let mut pistol = GameItem::new(ID_COLT_1911, 7, 14);
        assert!(inv.insert(&mut pistol, false, &table));
        let (id, item) = inv.get_item_in_right_hand();
        assert_eq!(id, u32::from(ID_COLT_1911));
        assert_eq!(item.ammo_loaded, 7);
        assert_eq!(
            inv.get_weapon_in_right_hand(&table),
            Some(&table[usize::from(ID_COLT_1911)])
        );
        assert_eq!(inv.get_weapon_in_left_hand(&table), Some(&table[0]));

        // Out-of-bounds right_hand id falls back to gameItemTable[0].
        inv.right_hand_mut().id = 9999;
        assert_eq!(inv.get_weapon_in_right_hand(&table), Some(&table[0]));
        assert_eq!(inv.get_weapon_in_right_hand(&[]), None);
        assert_eq!(inv.get_weapon_in_left_hand(&[]), None);
    }

    #[test]
    fn insert_merge_no_merge_and_slots() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        inv.set_messages(true);

        // Empty id returns true immediately; out-of-range id returns false.
        let mut empty = GameItem::default();
        assert!(inv.insert(&mut empty, false, &table));
        let mut invalid = GameItem::new(999, 1, 1);
        assert!(!inv.insert(&mut invalid, false, &table));

        // First pistol goes into right_hand.
        let mut p1 = GameItem::new(ID_COLT_1911, 7, 10);
        assert!(inv.insert(&mut p1, false, &table));
        assert_eq!(inv.right_hand().id, ID_COLT_1911);

        // Second pistol merges ammo into right_hand (10 + 7 + 5 = 22 <= 28).
        let mut p2 = GameItem::new(ID_COLT_1911, 7, 5);
        assert!(inv.insert(&mut p2, false, &table));
        assert_eq!(inv.right_hand().ammo_spare, 22);
        assert_eq!(p2.ammo_loaded, 0);
        assert_eq!(p2.ammo_spare, 0);
        assert_eq!(
            inv.take_console_messages(),
            vec![ConsoleMessage {
                text_id: TEXT_WEAPON_FULL,
                color: CONSOLE_MESSAGE_COLOR
            }]
        );

        // Third pistol overflows spare_max (22 + 7 + 10 = 39 > 28), returns false with remainder 11.
        let mut p3 = GameItem::new(ID_COLT_1911, 7, 10);
        assert!(!inv.insert(&mut p3, false, &table));
        assert_eq!(inv.right_hand().ammo_spare, 28);
        assert_eq!(p3.ammo_loaded, 0);
        assert_eq!(p3.ammo_spare, 11);

        // Fourth pistol when already at spare_max logs TEXT_WEAPON_HAVE.
        let mut p4 = GameItem::new(ID_COLT_1911, 1, 0);
        let _ = inv.take_console_messages();
        assert!(!inv.insert(&mut p4, false, &table));
        assert_eq!(
            inv.take_console_messages(),
            vec![ConsoleMessage {
                text_id: TEXT_WEAPON_HAVE,
                color: CONSOLE_MESSAGE_COLOR
            }]
        );

        // no_merge=true places another Colt 1911 into pocket[0] instead of merging.
        let mut p5 = GameItem::new(ID_COLT_1911, 7, 7);
        assert!(inv.insert(&mut p5, true, &table));
        assert_eq!(inv.pocket(0).unwrap().id, ID_COLT_1911);

        // ITEMF_NO_MERGE melee weapon goes to pocket[1] without merging.
        let mut k1 = GameItem::new(ID_KNIFE, 0, 0);
        let mut k2 = GameItem::new(ID_KNIFE, 0, 0);
        assert!(inv.insert(&mut k1, false, &table));
        assert!(inv.insert(&mut k2, false, &table));
        assert_eq!(inv.pocket(1).unwrap().id, ID_KNIFE);
        assert_eq!(inv.pocket(2).unwrap().id, ID_KNIFE);

        // Key (ITEMF_NOT_IN_HAND) goes into items[0] even if hand were empty.
        let mut key = GameItem::new(ID_KEY, 0, 0);
        assert!(inv.insert(&mut key, false, &table));
        assert_eq!(inv.num_items(), 1);
        assert_eq!(inv.item(0).unwrap().id, ID_KEY);
    }

    #[test]
    fn insert_free_and_insert_new_behaviors() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();

        // Big weapon into big_weapon slot via insert_free.
        let thompson = GameItem::new(ID_THOMPSON, 50, 50);
        assert!(inv.insert_free(&thompson, &table));
        assert_eq!(inv.big_weapon().id, ID_THOMPSON);
        assert!(!inv.insert_free(&thompson, &table));

        // Big non-weapon item cannot enter insert_free.
        let bucket = GameItem::new(ID_BUCKET, 0, 0);
        assert!(!inv.insert_free(&bucket, &table));

        // Put revolver in hand, then InsertNew another Thompson:
        // big_weapon moves to right_hand, old right_hand goes into pockets, ammo merges!
        let mut rev = GameItem::new(ID_COLT_DETECTIVE, 6, 12);
        assert!(inv.insert(&mut rev, false, &table));
        let mut thompson2 = GameItem::new(ID_THOMPSON, 20, 10);
        let mut dropped = Vec::new();
        assert!(inv.insert_new(&mut thompson2, Some(&mut dropped), &table));
        assert!(dropped.is_empty());
        assert_eq!(inv.right_hand().id, ID_THOMPSON);
        assert_eq!(inv.right_hand().ammo_spare, 80);
        assert_eq!(inv.big_weapon().id, 0);
        assert_eq!(inv.pocket(0).unwrap().id, ID_COLT_DETECTIVE);

        // InsertNew of another big weapon (shotgun) swaps hand -> big_weapon.
        let mut shotgun = GameItem::new(ID_SHOTGUN, 8, 8);
        assert!(inv.insert_new(&mut shotgun, Some(&mut dropped), &table));
        assert!(dropped.is_empty());
        assert_eq!(inv.right_hand().id, ID_SHOTGUN);
        assert_eq!(inv.big_weapon().id, ID_THOMPSON);

        // InsertNew of a 3rd big weapon (bat, ITEMF_NO_MERGE) cannot stow hand -> drops shotgun.
        let mut bat = GameItem::new(ID_BAT, 0, 0);
        assert!(inv.insert_new(&mut bat, Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_BAT);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].id, ID_SHOTGUN);
    }

    #[test]
    fn select_and_select_by_id_all_places() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        let mut dropped = Vec::new();

        // Populate right_hand, pocket[0], big_weapon, items[0], and car_item.
        let mut pistol = GameItem::new(ID_COLT_1911, 7, 14);
        let mut rev = GameItem::new(ID_COLT_DETECTIVE, 6, 6);
        let mut thompson = GameItem::new(ID_THOMPSON, 50, 50);
        let mut flash = GameItem::new(ID_FLASHLIGHT, 0, 0);
        assert!(inv.insert(&mut pistol, false, &table));
        assert!(inv.insert(&mut rev, false, &table));
        assert!(inv.insert(&mut thompson, false, &table));
        assert!(inv.insert(&mut flash, false, &table));
        inv.set_in_car(true, None, &table);
        *inv.car_item_mut() = GameItem::new(ID_BUCKET, 0, 0);

        // Select hand is a no-op returning true; invalid kind/index returns false.
        assert!(inv.select(0, INVENTORY_HAND, Some(&mut dropped), &table));
        assert!(!inv.select(99, INVENTORY_POCKET, Some(&mut dropped), &table));
        assert!(!inv.select(99, INVENTORY_ITEM, Some(&mut dropped), &table));
        assert!(!inv.select(0, 99, Some(&mut dropped), &table));

        // SelectByID finds pocket, big_weapon, item, and car_item.
        assert!(inv.select_by_id(u32::from(ID_COLT_DETECTIVE), Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_COLT_DETECTIVE);
        assert!(inv.select_by_id(u32::from(ID_THOMPSON), Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_THOMPSON);
        assert!(inv.select_by_id(u32::from(ID_FLASHLIGHT), Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_FLASHLIGHT);
        assert!(inv.select_by_id(u32::from(ID_BUCKET), Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_BUCKET);
        assert!(!inv.select_by_id(u32::from(ID_GRENADE), Some(&mut dropped), &table));
        assert!(dropped.is_empty());

        // Selecting a big weapon while holding another big weapon swaps them cleanly.
        let mut shotgun = GameItem::new(ID_SHOTGUN, 8, 16);
        *inv.right_hand_mut() = shotgun;
        *inv.big_weapon_mut() = GameItem::new(ID_THOMPSON, 50, 50);
        assert!(inv.select(0, INVENTORY_BIG_WEAPON, Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_THOMPSON);
        assert_eq!(inv.big_weapon().id, ID_SHOTGUN);
        shotgun.id = ID_SHOTGUN;
        assert_eq!(inv.big_weapon().id, shotgun.id);
    }

    #[test]
    fn holster_player_car_and_npc_drop() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        inv.set_messages(true);
        let mut dropped = Vec::new();

        // Holster pistol into pocket.
        *inv.right_hand_mut() = GameItem::new(ID_COLT_1911, 7, 14);
        inv.holster(Some(&mut dropped), false, true, &table);
        assert_eq!(inv.right_hand().id, 0);
        assert_eq!(inv.pocket(0).unwrap().id, ID_COLT_1911);

        // Holster big weapon when big_weapon is full: player keeps it & logs message.
        *inv.big_weapon_mut() = GameItem::new(ID_THOMPSON, 50, 0);
        *inv.right_hand_mut() = GameItem::new(ID_SHOTGUN, 8, 0);
        inv.holster(Some(&mut dropped), false, true, &table);
        assert_eq!(inv.right_hand().id, ID_SHOTGUN);
        assert!(dropped.is_empty());
        assert_eq!(
            inv.take_console_messages(),
            vec![ConsoleMessage {
                text_id: TEXT_WEAPON_NO_SPACE,
                color: CONSOLE_MESSAGE_COLOR
            }]
        );

        // In car with empty car_item: holsters into car_item.
        inv.set_in_car(true, None, &table);
        inv.holster(Some(&mut dropped), false, true, &table);
        assert_eq!(inv.right_hand().id, 0);
        assert_eq!(inv.car_item().id, ID_SHOTGUN);

        // NPC with keep=true keeps weapon; keep=false drops it.
        inv.set_in_car(false, Some(&mut dropped), &table);
        *inv.right_hand_mut() = GameItem::new(ID_BAT, 0, 0);
        dropped.clear();
        inv.holster(Some(&mut dropped), true, false, &table);
        assert_eq!(inv.right_hand().id, ID_BAT);
        assert!(dropped.is_empty());
        inv.holster(Some(&mut dropped), false, false, &table);
        assert_eq!(inv.right_hand().id, 0);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].id, ID_BAT);
    }

    #[test]
    fn have_some_weapon_have_items_is_in_and_have_space_for() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();

        // Special action and invalid ids never have space.
        assert!(!inv.have_space_for(0, true, &table));
        assert!(!inv.have_space_for(u32::from(GAMEITEM_SPECIAL_ACTION), true, &table));
        assert!(!inv.have_space_for(999, true, &table));
        assert!(inv.have_space_for(u32::from(ID_THOMPSON), false, &table));
        assert!(inv.have_space_for(u32::from(ID_BUCKET), true, &table));
        assert!(!inv.have_space_for(u32::from(ID_BUCKET), false, &table));

        // Put knife in hand, pistol in pocket, thompson in big_weapon, key in items, grenade in car.
        *inv.right_hand_mut() = GameItem::new(ID_KNIFE, 0, 0);
        *inv.pocket_mut(0).unwrap() = GameItem::new(ID_COLT_1911, 7, 7);
        *inv.big_weapon_mut() = GameItem::new(ID_THOMPSON, 50, 50);
        let mut key = GameItem::new(ID_KEY, 0, 0);
        assert!(inv.insert(&mut key, false, &table));
        inv.set_in_car(true, None, &table);
        *inv.car_item_mut() = GameItem::new(ID_GRENADE, 1, 0);

        // HaveSomeWeapon: in_hand checks only right_hand; !in_hand ignores car_item.
        assert!(inv.have_some_weapon(true, ITEMF_MELEE, &table));
        assert!(!inv.have_some_weapon(true, ITEMF_WEAPON, &table));
        assert!(inv.have_some_weapon(false, ITEMF_WEAPON, &table));

        // IsIn: ignores car_item.
        assert!(inv.is_in(u32::from(ID_KNIFE), true));
        assert!(!inv.is_in(u32::from(ID_COLT_1911), true));
        assert!(inv.is_in(u32::from(ID_COLT_1911), false));
        assert!(inv.is_in(u32::from(ID_THOMPSON), false));
        assert!(inv.is_in(u32::from(ID_KEY), false));
        assert!(!inv.is_in(u32::from(ID_GRENADE), false));

        // HaveItems collects matching items across hand, pockets, big_weapon, items (not car).
        let mut found = Vec::new();
        let count = inv.have_items(&mut found, ITEMF_WEAPON | ITEMF_MELEE, &table);
        assert_eq!(count, 3);
        let ids: Vec<u16> = found.iter().map(|it| it.id).collect();
        assert_eq!(ids, vec![ID_KNIFE, ID_COLT_1911, ID_THOMPSON]);

        // Big weapon space rules with can_have_big_weapon=false vs ITEMF_SHORT.
        *inv.big_weapon_mut() = GameItem::default();
        inv.set_can_have_big_weapon(false, None, &table);
        assert!(!inv.have_space_for(u32::from(ID_THOMPSON), false, &table));
        assert!(inv.have_space_for(u32::from(ID_THOMPSON), true, &table)); // hand holds small knife
        assert!(inv.have_space_for(u32::from(ID_SAWED_OFF), false, &table)); // ITEMF_SHORT allowed
    }

    #[test]
    fn cycle_prepare_up_and_down() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        let mut dropped = Vec::new();

        // Empty cycle returns false.
        assert!(!inv.cycle_up(Some(&mut dropped), &table));
        assert!(!inv.cycle_down(Some(&mut dropped), &table));

        // Add pistol (hand), revolver (pocket 0), thompson (big_weapon), plus non-weapon key.
        let mut pistol = GameItem::new(ID_COLT_1911, 7, 7);
        let mut rev = GameItem::new(ID_COLT_DETECTIVE, 6, 6);
        let mut thompson = GameItem::new(ID_THOMPSON, 50, 50);
        let mut key = GameItem::new(ID_KEY, 0, 0);
        assert!(inv.insert(&mut pistol, false, &table));
        assert!(inv.insert(&mut rev, false, &table));
        assert!(inv.insert(&mut thompson, false, &table));
        assert!(inv.insert(&mut key, false, &table));

        inv.cycle_prepare(&table);
        assert_eq!(
            inv.cycle(),
            &[
                u32::from(ID_COLT_1911),
                u32::from(ID_COLT_DETECTIVE),
                u32::from(ID_THOMPSON)
            ]
        );

        // CycleDown moves forward with wrap-around.
        assert!(inv.cycle_down(Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_COLT_DETECTIVE);
        assert!(inv.cycle_down(Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_THOMPSON);
        assert!(inv.cycle_down(Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_COLT_1911);

        // CycleUp moves backward with wrap-around.
        assert!(inv.cycle_up(Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_THOMPSON);
        assert!(inv.cycle_up(Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_COLT_DETECTIVE);
        assert!(dropped.is_empty());
    }

    #[test]
    fn remove_remove_by_idx_remove_by_ptr_enemy_to_list_and_sesyp() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();

        // Empty body -> EnemyToList emits TEXT_NOTHING_FOUND.
        let mut loot = Vec::new();
        inv.enemy_to_list(&mut loot);
        assert!(loot.is_empty());
        assert_eq!(
            inv.take_console_messages(),
            vec![ConsoleMessage {
                text_id: TEXT_NOTHING_FOUND,
                color: CONSOLE_MESSAGE_COLOR
            }]
        );

        // Populate all slot groups.
        *inv.right_hand_mut() = GameItem::new(ID_COLT_1911, 7, 7);
        *inv.pocket_mut(0).unwrap() = GameItem::new(ID_KNIFE, 0, 0);
        *inv.pocket_mut(1).unwrap() = GameItem::new(ID_KNUCKLES, 0, 0);
        *inv.pocket_mut(2).unwrap() = GameItem::new(ID_COLT_DETECTIVE, 6, 6);
        *inv.big_weapon_mut() = GameItem::new(ID_THOMPSON, 50, 50);
        let mut flash = GameItem::new(ID_FLASHLIGHT, 0, 0);
        let mut key = GameItem::new(ID_KEY, 0, 0);
        assert!(inv.insert(&mut flash, false, &table));
        assert!(inv.insert(&mut key, false, &table));

        inv.enemy_to_list(&mut loot);
        assert_eq!(
            loot,
            vec![
                InventorySlotRef::RightHand,
                InventorySlotRef::Pocket(0),
                InventorySlotRef::Pocket(1),
                InventorySlotRef::Pocket(2),
                InventorySlotRef::BigWeapon,
                InventorySlotRef::Item(0),
                InventorySlotRef::Item(1),
            ]
        );
        assert!(inv.take_console_messages().is_empty());

        // RemoveByPtr on Pocket(1) compacts pocket[2] down into pocket[1].
        inv.remove_by_ptr(InventorySlotRef::Pocket(1));
        assert_eq!(inv.pocket(0).unwrap().id, ID_KNIFE);
        assert_eq!(inv.pocket(1).unwrap().id, ID_COLT_DETECTIVE);
        assert_eq!(inv.pocket(2).unwrap().id, 0);

        // RemoveByIdx on Item(0) compacts Item(1) down into Item(0) and decrements num_items.
        inv.remove_by_idx(0, INVENTORY_ITEM);
        assert_eq!(inv.num_items(), 1);
        assert_eq!(inv.item(0).unwrap().id, ID_KEY);

        // Remove by id pushes into dropped and compacts.
        let mut dropped = Vec::new();
        assert!(inv.remove(&GameItem::new(ID_KNIFE, 0, 0), Some(&mut dropped)));
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].id, ID_KNIFE);
        assert_eq!(inv.pocket(0).unwrap().id, ID_COLT_DETECTIVE);
        assert!(!inv.remove(&GameItem::new(ID_GRENADE, 0, 0), Some(&mut dropped)));

        // Direct _Sesyp check with a gap in pockets and items.
        *inv.pocket_mut(0).unwrap() = GameItem::default();
        *inv.pocket_mut(1).unwrap() = GameItem::new(ID_GRENADE, 1, 2);
        inv.sesyp();
        assert_eq!(inv.pocket(0).unwrap().id, ID_GRENADE);
        assert_eq!(inv.pocket(1).unwrap().id, 0);
    }

    #[test]
    fn ammo_queries_vystrel_nabij_and_shell_reload() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        let mut spare = -1;

        // Empty hand returns 0 and sets spare = 0.
        assert_eq!(inv.get_ammo(Some(&mut spare)), 0);
        assert_eq!(spare, 0);
        assert!(!inv.vystrel());
        assert!(!inv.nabij(&table));
        assert!(!inv.nabij_jeden(&table));
        assert!(!inv.muze_nabit_jeden(&table));

        // Magazine weapon (Colt 1911: ammo_max=7): firing + reload discards partial clip.
        *inv.right_hand_mut() = GameItem::new(ID_COLT_1911, 7, 10);
        assert!(inv.vystrel());
        assert!(inv.vystrel());
        assert_eq!(inv.get_ammo(Some(&mut spare)), 5);
        assert_eq!(spare, 10);
        assert!(inv.nabij(&table));
        assert_eq!(inv.get_ammo(Some(&mut spare)), 7);
        assert_eq!(spare, 3); // 5 remaining in old clip were discarded
                              // Reload again with spare < max (3 < 7): loads 3, spare becomes 0.
        assert!(inv.nabij(&table));
        assert_eq!(inv.get_ammo(Some(&mut spare)), 3);
        assert_eq!(spare, 0);
        // Reload with spare == 0 leaves loaded untouched.
        assert!(inv.nabij(&table));
        assert_eq!(inv.get_ammo(Some(&mut spare)), 3);

        // Non-magazine revolver (Colt Detective: ammo_max=6): preserves remaining rounds.
        *inv.right_hand_mut() = GameItem::new(ID_COLT_DETECTIVE, 4, 5);
        assert!(inv.nabij(&table));
        assert_eq!(inv.get_ammo(Some(&mut spare)), 6);
        assert_eq!(spare, 3);

        // Pump shotgun shell-by-shell reload (NabijJeden / MuzeNabitJeden).
        *inv.right_hand_mut() = GameItem::new(ID_SHOTGUN, 6, 2);
        assert!(inv.muze_nabit_jeden(&table));
        assert!(inv.nabij_jeden(&table));
        assert_eq!(inv.get_ammo(Some(&mut spare)), 7);
        assert_eq!(spare, 1);
        assert!(inv.nabij_jeden(&table));
        assert_eq!(inv.get_ammo(Some(&mut spare)), 8);
        assert_eq!(spare, 0);
        assert!(!inv.muze_nabit_jeden(&table));
        assert!(!inv.nabij_jeden(&table));

        // GetAmmoByID finds weapons across pockets and big_weapon.
        *inv.pocket_mut(0).unwrap() = GameItem::new(ID_COLT_1911, 4, 21);
        *inv.big_weapon_mut() = GameItem::new(ID_THOMPSON, 33, 99);
        assert_eq!(
            inv.get_ammo_by_id(u32::from(ID_COLT_1911), Some(&mut spare)),
            4
        );
        assert_eq!(spare, 21);
        assert_eq!(
            inv.get_ammo_by_id(u32::from(ID_THOMPSON), Some(&mut spare)),
            33
        );
        assert_eq!(spare, 99);
        assert_eq!(
            inv.get_ammo_by_id(u32::from(ID_GRENADE), Some(&mut spare)),
            0
        );
        assert_eq!(spare, 0);
    }

    #[test]
    fn disabling_big_slot_keeps_the_aliased_source_ammo_writes() {
        let table = sample_item_table();
        let mut inventory = InventorySystem::new();
        let mut dropped = Vec::new();
        *inventory.right_hand_mut() = GameItem::new(ID_KNIFE, 0, 0);
        *inventory.big_weapon_mut() = GameItem::new(ID_THOMPSON, 20, 40);
        inventory.set_can_have_big_weapon(false, Some(&mut dropped), &table);
        assert_eq!(*inventory.big_weapon(), GameItem::new(ID_THOMPSON, 0, 0));
        assert!(dropped.is_empty());

        // The source is also the destination. 50 + 80 + 80 - 150 = 60
        // stays on the displaced item after the reserve cap.
        *inventory.big_weapon_mut() = GameItem::new(ID_THOMPSON, 50, 80);
        inventory.set_can_have_big_weapon(false, Some(&mut dropped), &table);
        assert_eq!(inventory.big_weapon().id, 0);
        assert_eq!(dropped, [GameItem::new(ID_THOMPSON, 0, 60)]);
    }

    #[test]
    fn set_can_have_big_weapon_and_set_in_car() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        let mut dropped = Vec::new();

        // Hold a Thompson in right_hand and a Bat (ITEMF_NO_MERGE | ITEMF_BIG) in big_weapon.
        *inv.right_hand_mut() = GameItem::new(ID_THOMPSON, 50, 50);
        *inv.big_weapon_mut() = GameItem::new(ID_BAT, 0, 0);
        inv.set_can_have_big_weapon(false, Some(&mut dropped), &table);
        assert!(!inv.can_have_big_weapon());
        assert_eq!(inv.big_weapon().id, 0);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].id, ID_BAT);

        // Enter car -> clears car_item; stash a weapon in car_item -> exit car reinserts it.
        *inv.car_item_mut() = GameItem::new(ID_GRENADE, 1, 1);
        inv.set_in_car(true, Some(&mut dropped), &table);
        assert!(inv.in_car());
        assert_eq!(inv.car_item().id, 0);
        *inv.car_item_mut() = GameItem::new(ID_COLT_1911, 7, 14);
        inv.set_in_car(false, Some(&mut dropped), &table);
        assert!(!inv.in_car());
        assert!(inv.is_in(u32::from(ID_COLT_1911), false));
    }

    #[test]
    fn save_game_roundtrip_and_reject_corrupt_payloads() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        assert_eq!(inv.save_game_get_size(), INVENTORY_SAVE_GAME_SIZE);
        assert_eq!(inv.save_game_get_size(), 196);

        *inv.right_hand_mut() = GameItem {
            id: ID_COLT_1911,
            clip_out: 1,
            ammo_loaded: 5,
            ammo_spare: 21,
            using_object: 0,
        };
        *inv.pocket_mut(0).unwrap() = GameItem::new(ID_COLT_DETECTIVE, 6, 18);
        *inv.pocket_mut(1).unwrap() = GameItem::new(ID_KNIFE, 0, 0);
        *inv.big_weapon_mut() = GameItem::new(ID_THOMPSON, 50, 100);
        let mut key = GameItem::new(ID_KEY, 0, 0);
        let mut flash = GameItem::new(ID_FLASHLIGHT, 0, 0);
        assert!(inv.insert(&mut key, false, &table));
        assert!(inv.insert(&mut flash, false, &table));
        inv.set_in_car(true, None, &table);
        *inv.car_item_mut() = GameItem::new(ID_BUCKET, 0, 0);

        // BufferTooSmall rejected.
        let mut small = [0u8; 64];
        assert_eq!(
            inv.save_game_save(&mut small),
            Err(InventorySaveError::BufferTooSmall {
                required: INVENTORY_SAVE_GAME_SIZE,
                available: 64
            })
        );

        // Full save and exact round-trip load.
        let mut buf = [0xAAu8; INVENTORY_SAVE_GAME_SIZE];
        assert_eq!(inv.save_game_save(&mut buf), Ok(INVENTORY_SAVE_GAME_SIZE));
        // Header dword must be 0x81 (can_have_big_weapon=1 | SAVE_INVENTORY_IN_CAR=0x80).
        assert_eq!(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]), 0x81);

        let mut loaded = InventorySystem::new();
        assert_eq!(loaded.save_game_load(&buf), Ok(INVENTORY_SAVE_GAME_SIZE));
        assert_eq!(loaded.can_have_big_weapon(), inv.can_have_big_weapon());
        assert_eq!(loaded.in_car(), inv.in_car());
        assert_eq!(loaded.right_hand(), inv.right_hand());
        assert_eq!(loaded.car_item(), inv.car_item());
        assert_eq!(loaded.pockets(), inv.pockets());
        assert_eq!(loaded.big_weapon(), inv.big_weapon());
        assert_eq!(loaded.num_items(), 2);
        assert_eq!(loaded.items(), inv.items());

        // Snapshot before negative tests to prove atomic load (no partial mutation on error).
        let snapshot = loaded.clone();

        // 1. Truncated payload rejected.
        assert_eq!(
            loaded.save_game_load(&buf[..INVENTORY_SAVE_GAME_SIZE - 1]),
            Err(InventorySaveError::TruncatedPayload {
                required: INVENTORY_SAVE_GAME_SIZE,
                available: INVENTORY_SAVE_GAME_SIZE - 1,
            })
        );
        assert_eq!(loaded, snapshot);

        // 2. Bad version in upper 24 bits of flags dword rejected.
        let mut bad_ver = buf;
        let bad_ver_flags: u32 = 0x0000_0281;
        bad_ver[0..4].copy_from_slice(&bad_ver_flags.to_le_bytes());
        assert_eq!(
            loaded.save_game_load(&bad_ver),
            Err(InventorySaveError::UnsupportedVersion {
                found: 2,
                expected: SAVE_INVENTORY_VERSION,
            })
        );
        assert_eq!(loaded, snapshot);

        // 3. Corrupt reserved flag bits rejected.
        let mut bad_flags = buf;
        let corrupt_flags: u32 = 0x0000_0041;
        bad_flags[0..4].copy_from_slice(&corrupt_flags.to_le_bytes());
        assert_eq!(
            loaded.save_game_load(&bad_flags),
            Err(InventorySaveError::CorruptFlags {
                flags: corrupt_flags
            })
        );
        assert_eq!(loaded, snapshot);

        // 4. Corrupt negative ammo in a saved item rejected.
        let mut bad_ammo = buf;
        bad_ammo[8..12].copy_from_slice(&(-5i32).to_le_bytes());
        assert_eq!(
            loaded.save_game_load(&bad_ammo),
            Err(InventorySaveError::CorruptItemAmmo {
                slot_index: 0,
                ammo_loaded: -5,
                ammo_spare: 21,
            })
        );
        assert_eq!(loaded, snapshot);

        // 5. Corrupt non-packed items[0..4] (empty slot 0 followed by non-empty slot 1) rejected.
        let mut bad_pack = buf;
        let items_offset = 4 + (1 + 1 + INVENTORY_POCKETS + 1) * GAME_ITEM_SERIALIZED_SIZE;
        bad_pack[items_offset..items_offset + GAME_ITEM_SERIALIZED_SIZE].fill(0);
        assert_eq!(
            loaded.save_game_load(&bad_pack),
            Err(InventorySaveError::CorruptItemPacking { index: 1 })
        );
        assert_eq!(loaded, snapshot);
    }

    #[test]
    fn dobij_naboje_uses_the_wrapped_word_before_the_unsigned_cap() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        let mut target = GameItem::new(ID_COLT_1911, 7, i32::MAX - 2);
        let mut source = GameItem::new(ID_COLT_1911, i32::MAX, i32::MAX);
        // The 32-bit total is 0x7ffffffb before the cap of 28.
        assert!(!inv.dobij_naboje(&mut target, &mut source, &table));
        assert_eq!(target.ammo_spare, 28);
        assert_eq!(source.ammo_loaded, 0);
        assert_eq!(source.ammo_spare, i32::MAX - 4 - 28);
        let mut source = GameItem::new(ID_COLT_1911, -30, 3);
        assert!(inv.dobij_naboje(&mut target, &mut source, &table));
        assert_eq!((target.ammo_loaded, target.ammo_spare), (7, 1));
        assert_eq!((source.ammo_loaded, source.ammo_spare), (0, 0));
    }

    #[test]
    fn clone_items_resets_cycle_and_keeps_items() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        let mut pistol = GameItem::new(ID_COLT_1911, 7, 14);
        assert!(inv.insert(&mut pistol, false, &table));
        inv.cycle_prepare(&table);
        assert_eq!(inv.cycle(), &[u32::from(ID_COLT_1911)]);

        let copy = inv.clone_items();
        assert_eq!(copy.right_hand(), inv.right_hand());
        assert!(copy.cycle().is_empty());
        assert_eq!(copy.cycle_id(), DEFAULT_CYCLE_ID);
    }

    #[test]
    fn select_swaps_when_slots_full_and_handles_car_overflow() {
        let table = sample_item_table();
        let mut inv = InventorySystem::new();
        let mut dropped = Vec::new();

        // Fill all 5 pockets and hold a small weapon -> Select(INVENTORY_POCKET) swaps in place.
        *inv.right_hand_mut() = GameItem::new(ID_COLT_1911, 7, 7);
        for i in 0..INVENTORY_POCKETS {
            *inv.pocket_mut(i).unwrap() = GameItem::new(ID_KNIFE, i as i32, 0);
        }
        assert!(inv.select(2, INVENTORY_POCKET, Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_KNIFE);
        assert_eq!(inv.right_hand().ammo_loaded, 2);
        assert_eq!(inv.pocket(2).unwrap().id, ID_COLT_1911);
        assert!(dropped.is_empty());

        // Hold a big weapon with big_weapon occupied, select pocket -> drops right_hand (or stashes in car).
        *inv.big_weapon_mut() = GameItem::new(ID_THOMPSON, 50, 50);
        *inv.right_hand_mut() = GameItem::new(ID_SHOTGUN, 8, 8);
        inv.set_in_car(true, None, &table);
        assert!(inv.select(0, INVENTORY_POCKET, Some(&mut dropped), &table));
        assert_eq!(inv.car_item().id, ID_SHOTGUN);
        assert!(dropped.is_empty());

        // Select from car while holding big weapon and big_weapon full -> swaps with car_item.
        *inv.right_hand_mut() = GameItem::new(ID_BAT, 0, 0);
        assert!(inv.select(0, INVENTORY_CAR, Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_SHOTGUN);
        assert_eq!(inv.car_item().id, ID_BAT);
        assert!(dropped.is_empty());

        // Fill all 4 items and hold a non-weapon item -> Select(INVENTORY_ITEM) swaps in place.
        inv.clear();
        *inv.right_hand_mut() = GameItem::new(ID_FLASHLIGHT, 1, 0);
        for i in 0..INVENTORY_ITEMS {
            let mut key = GameItem::new(ID_KEY, i as i32, 0);
            assert!(inv.insert(&mut key, false, &table));
        }
        assert!(inv.select(1, INVENTORY_ITEM, Some(&mut dropped), &table));
        assert_eq!(inv.right_hand().id, ID_KEY);
        assert_eq!(inv.right_hand().ammo_loaded, 1);
        assert_eq!(inv.item(1).unwrap().id, ID_FLASHLIGHT);
        assert!(dropped.is_empty());
    }

    #[test]
    fn item_def_conversion_and_slot_ref_accessors() {
        let game_def = GameItemDef {
            flags: ITEMF_WEAPON | ITEMF_MAGAZINE,
            model: b"colt.i3d".to_vec(),
            sound: 10,
            reload_sound: 20,
            kind: 1,
            ammo_max: 7,
            spare_max: 28,
        };
        let def = ItemDef::from(&game_def);
        assert_eq!(def.flags, ITEMF_WEAPON | ITEMF_MAGAZINE);
        assert_eq!(def.sound, 10);
        assert_eq!(def.reload_sound, 20);
        assert_eq!(def.kind, 1);
        assert_eq!(def.ammo_max, 7);
        assert_eq!(def.spare_max, 28);

        let mut inv = InventorySystem::new();
        *inv.slot_item_mut(InventorySlotRef::RightHand).unwrap() =
            GameItem::new(ID_COLT_1911, 7, 7);
        *inv.slot_item_mut(InventorySlotRef::Pocket(0)).unwrap() = GameItem::new(ID_KNIFE, 0, 0);
        *inv.slot_item_mut(InventorySlotRef::BigWeapon).unwrap() =
            GameItem::new(ID_THOMPSON, 50, 50);
        *inv.slot_item_mut(InventorySlotRef::Item(0)).unwrap() = GameItem::new(ID_KEY, 0, 0);
        *inv.slot_item_mut(InventorySlotRef::CarItem).unwrap() = GameItem::new(ID_BUCKET, 0, 0);

        assert_eq!(
            inv.slot_item(InventorySlotRef::RightHand).unwrap().id,
            ID_COLT_1911
        );
        assert_eq!(
            inv.slot_item(InventorySlotRef::Pocket(0)).unwrap().id,
            ID_KNIFE
        );
        assert_eq!(
            inv.slot_item(InventorySlotRef::BigWeapon).unwrap().id,
            ID_THOMPSON
        );
        assert_eq!(inv.slot_item(InventorySlotRef::Item(0)).unwrap().id, ID_KEY);
        assert_eq!(
            inv.slot_item(InventorySlotRef::CarItem).unwrap().id,
            ID_BUCKET
        );
        assert_eq!(inv.slot_item(InventorySlotRef::Pocket(99)), None);
        assert_eq!(inv.slot_item(InventorySlotRef::Item(99)), None);
    }
}
