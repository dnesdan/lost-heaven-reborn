//! The human, script and gameplay views borrow one G_Inventory. Diagnostics
//! derive the legacy words from those same typed slots.
#![forbid(unsafe_code)]

use super::{
    dropped_item_hit_sound, truncate_item_ammo, DroppedWeaponSpawn, HumanInventory,
    HumanInventoryItem, HumanState,
};
use crate::inventory_system::{
    InventorySystem, INVENTORY_BIG_WEAPON, INVENTORY_ITEM, INVENTORY_ITEMS, INVENTORY_POCKET,
    INVENTORY_POCKETS,
};

impl HumanInventoryItem {
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:3923-3927. Only the id
    /// narrows. The signed ammunition words are stored verbatim.
    pub(crate) fn from_weapon_parts(id: u16, loaded: i32, spare: i32) -> Self {
        Self {
            id,
            ammo_loaded: loaded,
            ammo_spare: spare,
            ..Self::construct()
        }
    }
    pub fn item_id(&self) -> u16 {
        self.id
    }
    pub fn clip_out(&self) -> u16 {
        self.clip_out
    }
    pub fn set_clip_out(&mut self, value: u16) {
        self.clip_out = value;
    }
    pub fn ammo_loaded(&self) -> i32 {
        self.ammo_loaded
    }
    pub fn ammo_spare(&self) -> i32 {
        self.ammo_spare
    }
    pub fn set_ammo(&mut self, loaded: i32, spare: i32) {
        self.ammo_loaded = loaded;
        self.ammo_spare = spare;
    }
    pub fn representation_bits(&self) -> [u32; 4] {
        [
            u32::from(self.id) | (u32::from(self.clip_out) << 16),
            self.ammo_loaded as u32,
            self.ammo_spare as u32,
            self.using_object,
        ]
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HumanInventorySeed {
    /// An untouched native temporary is copied into the allocator tag.
    pub allocator_tag: u8,
}

impl HumanInventory {
    pub(crate) fn construct(seed: HumanInventorySeed) -> Self {
        Self {
            allocator_tag: seed.allocator_tag,
            system: InventorySystem::new(),
            pending_script_drops: Vec::new(),
        }
    }

    pub fn system(&self) -> &InventorySystem {
        &self.system
    }
    pub fn system_mut(&mut self) -> &mut InventorySystem {
        &mut self.system
    }
    /// Items displaced by a command, in native vector order. A successful
    /// handoff consumes the tail. Interrupted commands keep the unprocessed
    /// prefix outside the slots and later commands never replay it.
    pub fn pending_script_drops(&self) -> &[HumanInventoryItem] {
        &self.pending_script_drops
    }
    pub fn take_pending_script_drops(&mut self) -> Vec<HumanInventoryItem> {
        std::mem::take(&mut self.pending_script_drops)
    }
    pub(crate) fn finish_script_drop(&mut self) {
        self.pending_script_drops
            .pop()
            .expect("pending script drop");
    }
    pub(crate) fn discard_script_drops_from(&mut self, first: usize) {
        self.pending_script_drops.truncate(first);
    }
    pub(crate) fn script_slots_and_drops(
        &mut self,
    ) -> (&mut InventorySystem, &mut Vec<HumanInventoryItem>) {
        (&mut self.system, &mut self.pending_script_drops)
    }
    pub fn reset_for_game_init(&mut self) {
        self.reset();
    }
    pub fn set_can_have_big_weapon_true(&mut self) {
        // Enabling has no item-table reads or displacement.
        self.system.set_can_have_big_weapon(true, None, &[]);
    }
    pub fn can_have_big_weapon(&self) -> bool {
        self.system.can_have_big_weapon()
    }
    /// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1271-1282. The hand
    /// definition falls back to the first record for an out-of-range id.
    pub fn get_weapon_in_right_hand(&self, num_game_items: usize) -> usize {
        let id = usize::from(self.right_hand().id);
        if id < num_game_items {
            id
        } else {
            0
        }
    }
    pub fn get_weapon_in_left_hand(&self) -> usize {
        0
    }
    pub fn get_ammo(&self) -> (u32, i32) {
        let mut spare = 0;
        let loaded = self.system.get_ammo(Some(&mut spare));
        (loaded, spare)
    }
    pub fn set_messages(&mut self, enabled: bool) {
        self.system.set_messages(enabled);
    }
    pub fn messages(&self) -> bool {
        self.system.messages_enabled()
    }
    pub fn allocator_tag(&self) -> u8 {
        self.allocator_tag
    }
    /// Only the occupied nonweapon entries. The hand, big weapon and
    /// pockets are separate places and must never be mirrored here.
    pub fn items(&self) -> &[HumanInventoryItem] {
        &self.system.items()[..self.system.num_items() as usize]
    }
    /// Restore a mission transition's packed items without any scene handles.
    #[cfg(test)]
    pub(crate) fn replace_carried_items(&mut self, items: Vec<HumanInventoryItem>) {
        self.system.replace_carried_items(&items);
    }
    pub fn cycle_state(&self) -> u32 {
        u32::from(self.can_have_big_weapon())
    }
    pub fn cycle_words(&self) -> [u32; 2] {
        [u32::from(self.system.in_car()), self.system.num_items()]
    }
    pub fn cycle_mask(&self) -> u32 {
        self.system.cycle_id()
    }
    pub fn cycle_flag(&self) -> u8 {
        u8::from(self.messages())
    }
    pub fn slots(
        &self,
    ) -> (
        &[HumanInventoryItem; INVENTORY_POCKETS],
        &[HumanInventoryItem; INVENTORY_ITEMS],
    ) {
        (self.pockets(), self.system.items())
    }
    pub fn parameter_records(&self) -> [[u32; 4]; 3] {
        [
            self.right_hand().representation_bits(),
            self.big_weapon().representation_bits(),
            self.system.car_item().representation_bits(),
        ]
    }
    pub fn right_hand(&self) -> &HumanInventoryItem {
        self.system.right_hand()
    }
    pub fn big_weapon(&self) -> &HumanInventoryItem {
        self.system.big_weapon()
    }
    pub fn pockets(&self) -> &[HumanInventoryItem; INVENTORY_POCKETS] {
        self.system.pockets()
    }
    pub fn set_right_hand(&mut self, item: HumanInventoryItem) {
        *self.system.right_hand_mut() = item;
    }
    pub fn right_hand_mut(&mut self) -> &mut HumanInventoryItem {
        self.system.right_hand_mut()
    }
    pub fn set_big_weapon(&mut self, item: HumanInventoryItem) {
        *self.system.big_weapon_mut() = item;
    }
    pub fn pocket_mut(&mut self, index: usize) -> Option<&mut HumanInventoryItem> {
        self.system.pocket_mut(index)
    }

    /// The existing host FIRE controller draws only into an empty hand.
    /// Compact the vacated slot so subsequent script capacity checks see it.
    pub(crate) fn draw_script_firearm(&mut self, accepts: impl Fn(&HumanInventoryItem) -> bool) {
        if self.right_hand().id != 0 {
            return;
        }
        // Vacated slots can still contain the old ammunition words.
        let occupied = |item: &HumanInventoryItem| item.id != 0 && accepts(item);
        let (place, index, item) = if let Some(i) = self.pockets().iter().position(&occupied) {
            (INVENTORY_POCKET, i, self.pockets()[i])
        } else if occupied(self.big_weapon()) {
            (INVENTORY_BIG_WEAPON, 0, *self.big_weapon())
        } else if let Some(i) = self.items().iter().position(occupied) {
            (INVENTORY_ITEM, i, self.items()[i])
        } else {
            return;
        };
        self.system.remove_by_idx(index as u32, place);
        self.set_right_hand(item);
    }

    /// C_human::InventoryTruncate, Game.exe RVA 0x17f9a0. Only the hand,
    /// big weapon and pockets participate (mafia-re 2a0d9f5
    /// game/actors/C_human.cpp:6133-6140).
    pub fn apply_inventory_truncate(
        &mut self,
        num_game_items: u32,
        ammo_limits: &dyn Fn(u16) -> Option<(u32, u32)>,
    ) {
        let truncate = |item: &mut HumanInventoryItem| {
            if item.id > 1 && u32::from(item.id) < num_game_items {
                if let Some((loaded, spare)) = ammo_limits(item.id) {
                    truncate_item_ammo(item, loaded, spare);
                }
            }
        };
        truncate(self.system.right_hand_mut());
        truncate(self.system.big_weapon_mut());
        for i in 0..INVENTORY_POCKETS {
            truncate(self.system.pocket_mut(i).expect("fixed pocket count"));
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.right_hand().id == 0
            && self.big_weapon().id == 0
            && self.pockets().iter().all(|item| item.id == 0)
            && self.items().is_empty()
            && self.system.car_item().id == 0
            && self.pending_script_drops.is_empty()
            && self.system.cycle().is_empty()
            && self.system.console_messages().is_empty()
    }
}

// Shared phases of the existing DropOutItems contract and the live actor
// binding. mafia-re 2a0d9f5 game/actors/C_human.cpp:6191-6205,6217-6285
// (84.87%). Game.exe 08398317, REA/Ghidra
// ev_2fba687cad88d7b94651e0c61d7f951cefbdf7625b661a2d8610c2434933380b
// confirms the hand guards, timer/flag stores, reverse item walk, box,
// effects on the original ammo and unsigned limits on the spawned copy.
impl HumanState {
    pub(crate) fn begin_item_drop(&mut self, idle_draw: u32) {
        self.runtime.idle_time = (idle_draw as i32).wrapping_add(5000);
        self.runtime.breath_time = -1;
        self.aimed = false;
        self.fire_held = false;
        self.runtime.throw_swung = false;
    }

    pub(crate) fn dropped_weapon<Name>(
        &self,
        mut item: HumanInventoryItem,
        model_name: Name,
        pos: [f32; 3],
        limits: Option<(u32, u32)>,
    ) -> DroppedWeaponSpawn<Name> {
        let fake_weapon_effect = item.ammo_loaded == 0;
        if let Some((loaded, spare)) = limits {
            truncate_item_ammo(&mut item, loaded, spare);
        }
        DroppedWeaponSpawn {
            model_name,
            pos,
            dir: self.dir,
            scale: [1.0; 3],
            hit_sound: dropped_item_hit_sound(item.id),
            weight: 10.0,
            velocity: [self.dir[2], 0.2, -self.dir[0]],
            friction: 0.45,
            item,
            fake_weapon_effect,
            bez_zasobniku_effect: item.clip_out != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_inventory_restore_replaces_packed_items_without_scene_handles() {
        let mut inventory = HumanInventory::construct(HumanInventorySeed { allocator_tag: 7 });
        let mut item = HumanInventoryItem::new(5, -2, 4);
        item.clip_out = 1;
        item.using_object = 99;
        inventory.replace_carried_items(vec![item; INVENTORY_ITEMS]);
        inventory.set_right_hand(HumanInventoryItem::new(9, 7, 14));
        item.id = 6;
        inventory.replace_carried_items(vec![item]);
        item.using_object = 0;
        assert_eq!(inventory.items(), &[item]);
        assert!(inventory.system().items()[1..]
            .iter()
            .all(|slot| *slot == HumanInventoryItem::default()));
        assert_eq!(inventory.right_hand(), &HumanInventoryItem::new(9, 7, 14));
        assert_eq!(inventory.allocator_tag(), 7);
    }

    #[test]
    fn human_inventory_draw_moves_one_occupied_slot_and_compacts_pockets() {
        let mut inventory = HumanInventory::construct(HumanInventorySeed { allocator_tag: 0 });
        let first = HumanInventoryItem::new(8, 3, 10);
        let second = HumanInventoryItem::new(9, 7, 14);
        *inventory.pocket_mut(0).unwrap() = first;
        *inventory.pocket_mut(1).unwrap() = second;
        inventory.draw_script_firearm(|_| true);
        assert_eq!(inventory.right_hand(), &first);
        assert_eq!(inventory.pockets()[0], second);
        assert_eq!(inventory.pockets()[1].id, 0);
        inventory.draw_script_firearm(|_| true);
        assert_eq!(inventory.right_hand(), &first);
        inventory.system_mut().remove(&first, None);
        inventory.system_mut().remove(&second, None);
        inventory.set_big_weapon(second);
        inventory.draw_script_firearm(|_| true);
        assert_eq!(inventory.right_hand(), &second);
        assert_eq!(inventory.big_weapon().id, 0);
        assert!(inventory.pockets().iter().all(|slot| slot.id == 0));
    }
}
