//! Host hotkeys and combat timers for a player with a live G_Inventory.
//! The VM, shop, scene transfer and ordinary input share the actor's slots.
//! The six shortcuts are a presentation of those items, not a second store.
#![forbid(unsafe_code)]

use super::{
    ActorReferenceId, GameplayInputState, GameplaySessionState, LiveWeaponInventory,
    MissionLoadSession, WeaponSlotState,
};
use crate::combat_gameplay::{self as combat, CombatTickOutput};
use crate::grenade_explosions::ThrowableKind;
use crate::human_actor as human;
use crate::inventory_system::{GameItem, InventorySystem, INVENTORY_HAND};
use crate::weapon_catalog::{WeaponCatalog, WeaponDefinition, WeaponKind};

#[cfg(test)]
#[path = "player_inventory/tests.rs"]
pub(super) mod tests;

const EMPTY: WeaponSlotState = WeaponSlotState {
    label: "",
    loaded: 0,
    reserve: 0,
    mag_size: 0,
    cooldown_ms: 0,
    is_throwable: false,
};

pub(super) struct WeaponInput {
    pub(super) fire_requested: bool,
    pub(super) reload_requested: bool,
    pub(super) can_fire_weapon: bool,
    pub(super) can_reload_weapon: bool,
}

struct DrawnWeapon<'a> {
    inventory: &'a mut InventorySystem,
    definition: &'a WeaponDefinition,
    catalog: &'a WeaponCatalog,
}

// Host key families, not a claim about the native inventory UI. The
// close-range flag also covers the short and silent shotgun variants.
fn shortcut(weapon: &WeaponDefinition) -> Option<usize> {
    match weapon.kind {
        WeaponKind::Fists => None,
        WeaponKind::Knuckleduster | WeaponKind::Knife | WeaponKind::Bat => {
            Some(combat::SLOT_BASEBALL_BAT)
        }
        WeaponKind::Thrown => match weapon.throwable_kind()? {
            ThrowableKind::Molotov => Some(combat::SLOT_MOLOTOV),
            ThrowableKind::FragGrenade => Some(combat::SLOT_GRENADE),
        },
        _ if weapon.is_close_range() => Some(combat::SLOT_PUMP_SHOTGUN),
        WeaponKind::Pistol => Some(combat::SLOT_COLT_1911),
        WeaponKind::Rifle | WeaponKind::Smg => Some(combat::SLOT_THOMPSON_1928),
    }
}

/// Visit the live places reachable through SelectByID in its search order.
/// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1355-1371.
fn selectable_weapons<'a>(
    inventory: &'a InventorySystem,
    catalog: &'a WeaponCatalog,
) -> impl Iterator<Item = (usize, &'a GameItem, &'a WeaponDefinition)> {
    std::iter::once(inventory.right_hand())
        .chain(inventory.pockets())
        .chain(std::iter::once(inventory.big_weapon()))
        .chain(
            inventory
                .items()
                .iter()
                .take(inventory.num_items() as usize),
        )
        .chain(inventory.in_car().then_some(inventory.car_item()))
        .filter(|item| item.id != 0)
        .filter_map(move |item| {
            let weapon = catalog.get(item.id)?;
            Some((shortcut(weapon)?, item, weapon))
        })
}

/// Repeating a drawn host shortcut cycles the family's distinct table IDs.
/// Pocket order changes on each swap and cannot be the cycle cursor.
/// Holster and a switch back from a different family recall the last draw.
fn numeric_choice(
    inventory: &InventorySystem,
    catalog: &WeaponCatalog,
    index: usize,
    remembered: u16,
) -> Option<u16> {
    if inventory.right_hand().id != remembered {
        return Some(remembered);
    }
    selectable_weapons(inventory, catalog)
        .filter(|&(family, item, _)| family == index && item.id != remembered)
        .map(|(_, item, _)| item.id)
        .min_by_key(|&id| (id < remembered, id))
}

fn slot(weapon: &WeaponDefinition, item: &GameItem) -> WeaponSlotState {
    // Only the six-slot display is u16. Never write these narrowed values
    // back to the signed ammunition words in the actor.
    let count = |n: i32| u16::try_from(n.max(0)).unwrap_or(u16::MAX);
    let mut slot = EMPTY;
    if weapon.is_firearm() {
        slot.loaded = count(item.ammo_loaded);
        slot.reserve = count(item.ammo_spare);
        slot.mag_size = u16::try_from(weapon.ammo_max).unwrap_or(u16::MAX);
        slot.cooldown_ms = weapon.cycle_ms;
        // Static fallback for callers of WeaponSlotState. The HUD uses
        // the localized name of the exact item, including other variants.
        slot.label = match weapon.kind {
            _ if weapon.is_close_range() => "SHOTGUN",
            WeaponKind::Pistol => "PISTOL",
            WeaponKind::Rifle => "RIFLE",
            _ => "SMG",
        };
    } else if let Some(kind) = weapon.throwable_kind() {
        slot.loaded = 1;
        slot.is_throwable = true;
        (slot.label, slot.cooldown_ms) = match kind {
            ThrowableKind::Molotov => (combat::MOLOTOV_LABEL, combat::MOLOTOV_COOLDOWN_MS),
            ThrowableKind::FragGrenade => (combat::GRENADE_LABEL, combat::GRENADE_COOLDOWN_MS),
        };
    } else {
        slot.label = "MELEE";
        slot.cooldown_ms = combat::BAT_SWING_COOLDOWN_MS;
    }
    slot
}

impl LiveWeaponInventory {
    fn empty() -> Self {
        Self {
            slots: [EMPTY; 6],
            inventory_items: [None; 6],
            unlocked_weapons_mask: 0,
            slot_item_ids: [0; 6],
            item_ammo: [None; 15],
            active_slot: 0,
            holstered: true,
        }
    }

    fn carried_item(&self, index: usize) -> Option<u16> {
        self.inventory_items.get(index).copied().flatten()
    }

    fn drawn_item(&self) -> Option<u16> {
        self.carried_item(self.active_slot)
            .filter(|_| !self.holstered)
    }

    /// A holstered variant keeps its key until another one is actually drawn.
    fn project(&self, inventory: &InventorySystem, catalog: Option<&WeaponCatalog>) -> Self {
        let mut next = Self {
            active_slot: self.active_slot,
            ..Self::empty()
        };
        // Partial item tables can still support script inventory operations.
        // They do not establish that a prop is a usable weapon.
        let Some(catalog) = catalog else { return next };
        let hand = inventory.right_hand();
        for (index, item, weapon) in selectable_weapons(inventory, catalog) {
            if let Some(current) = next.inventory_items[index] {
                if current == item.id && next.slots[index].is_throwable {
                    // Each grenade occupies its own place, with zero ammunition.
                    next.slots[index].loaded += 1;
                }
                if current == hand.id
                    || current == item.id
                    || self.carried_item(index) != Some(item.id)
                {
                    continue;
                }
            }
            next.inventory_items[index] = Some(item.id);
            next.slot_item_ids[index] = item.id;
            next.unlocked_weapons_mask |= crate::combat_gameplay::weapon_unlock_bit(item.id);
            next.slots[index] = slot(weapon, item);
            if item.id == hand.id {
                next.active_slot = index;
                next.holstered = false;
            }
        }
        if next.carried_item(next.active_slot).is_none() {
            next.active_slot = next
                .inventory_items
                .iter()
                .position(Option::is_some)
                .unwrap_or(0);
        }
        next
    }
}

impl GameplaySessionState {
    fn cancel_inventory_reload(&mut self) {
        if self.combat.is_reloading() && self.combat.active_toast() == Some("PŘEBÍJENÍ...") {
            self.combat.status_toast = None;
        }
        self.combat.reload_remaining_ms = 0;
    }

    /// ChangeWeaponModel cancels a pending reload and resets the fire sequence.
    /// A replacement of the same ID must not inherit the old magazine's timer.
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:5816-5827,5975-5977.
    pub(in crate::mission_load_session) fn bind_player_inventory(
        &mut self,
        player: ActorReferenceId,
    ) {
        if self.weapon_visual.inventory_owner != Some(player) {
            self.weapons = LiveWeaponInventory::empty();
        }
        self.weapon_visual.inventory_owner = Some(player);
        self.cancel_inventory_reload();
        self.combat.fire_cooldown_ms = 0;
    }

    fn select_host_weapon(&mut self, input: &GameplayInputState) {
        if let Some(slot) = input.select_weapon_slot {
            let previous = self.weapons.active_slot;
            let holstered = self.weapons.holstered;
            self.weapons.select_and_draw(slot);
            let drew = holstered && !self.weapons.holstered;
            if self.weapons.active_slot != previous || drew {
                self.combat.reload_remaining_ms = 0;
                if drew {
                    self.combat.fire_cooldown_ms = 0;
                    self.combat.melee_swing_ms = 0;
                }
            }
        }
        if input.toggle_holster {
            self.weapons.toggle_holster();
            if self.weapons.holstered {
                self.combat.reload_remaining_ms = 0;
            }
        }
    }
}

impl MissionLoadSession {
    /// Direct races and championships can load the same scene as the story
    /// prelude. Only the story owns an inventory by virtue of the scene.
    fn chapter_owns_inventory(&self) -> bool {
        let gt = &self.gameplay_tick;
        if gt.championship.active {
            return false;
        }
        if gt.story_race() {
            return true;
        }
        if gt.autodrom_race.active || gt.mise14_parnik.active || gt.campaign_chapter.active {
            return false;
        }
        if !gt.active_mission_name.is_empty() {
            return crate::campaign_missions::script_owns_chapter(&gt.active_mission_name);
        }
        // A session can run straight from GameInit or bootstrap the global
        // programs on the first tick. Open alone also backs standalone host
        // controllers, which have neither a selected chapter nor programs.
        let bootstraps_programs = self
            .loader
            .as_ref()
            .is_some_and(|loader| !loader.content.programs().is_empty());
        (self.game_initialized || self.player_select().is_some() || bootstraps_programs)
            && self
                .open_mission_name()
                .and_then(|name| std::str::from_utf8(name).ok())
                .is_some_and(crate::campaign_missions::script_owns_chapter)
    }

    pub(crate) fn uses_host_weapons(&self) -> bool {
        self.gameplay_tick.weapon_visual.inventory_owner.is_none() && !self.chapter_owns_inventory()
    }

    /// Claim the selected actor before interaction or selection can read
    /// host defaults. Repeated ticks must preserve this hand's running timers.
    pub(super) fn bind_chapter_inventory(&mut self) {
        let player = self.game_inline.get_player();
        let owner = self.gameplay_tick.weapon_visual.inventory_owner;
        if (owner.is_some() && owner == player) || !self.chapter_owns_inventory() {
            return;
        }
        if let Some(player) = player {
            self.gameplay_tick.bind_player_inventory(player);
        } else if owner.is_none() {
            // A camera-only prelude may select a player later.
            self.gameplay_tick.weapons = LiveWeaponInventory::empty();
        }
    }

    fn player_weapon_inventory(&self) -> Option<&InventorySystem> {
        let player = self.inventory_player().ok()??;
        let world = &self.loader.as_ref()?.content.actors.world;
        Some(world.human(player).ok()?.inventory().system())
    }

    /// Read the actual player hand, including the empty-hands record at zero.
    /// A synthetic host loadout does not identify a script inventory item.
    pub(crate) fn player_hand_weapon(&self) -> Option<&WeaponDefinition> {
        let hand = self.player_weapon_inventory()?.right_hand();
        self.definition_tables.weapon_catalog().ok()?.get(hand.id)
    }

    pub(crate) fn player_quick_weapon(&self) -> Option<&WeaponDefinition> {
        let weapons = &self.gameplay_tick.weapons;
        let id = weapons.carried_item(weapons.active_slot)?;
        let inventory = self.player_weapon_inventory()?;
        let in_car = weapons.holstered && inventory.in_car() && inventory.car_item().id == id;
        if !in_car && !inventory.is_in(u32::from(id), !weapons.holstered) {
            return None;
        }
        self.definition_tables.weapon_catalog().ok()?.get(id)
    }

    fn inventory_player(&self) -> Result<Option<ActorReferenceId>, String> {
        let owner = self.gameplay_tick.weapon_visual.inventory_owner;
        if owner.is_some() && self.game_inline.get_player() != owner {
            return Err("equipped inventory no longer belongs to the current player".into());
        }
        Ok(owner)
    }

    /// Also used after a script pass, a shop return or an incoming transfer.
    /// A missing host owner is distinct from an owned, empty inventory.
    pub(super) fn project_player_inventory(&mut self) -> Result<(), String> {
        let Some(player) = self.inventory_player()? else {
            return Ok(());
        };
        let catalog = self.definition_tables.weapon_catalog().ok();
        let human = self
            .loader
            .as_mut()
            .ok_or("missing player inventory world")?
            .content
            .actors
            .world
            .human_mut(player)
            .map_err(|error| format!("player inventory: {error:?}"))?;
        let inventory = human.inventory();
        let hand = inventory.right_hand();
        let weapon = catalog.and_then(|catalog| catalog.get(hand.id));
        let gt = &mut self.gameplay_tick;
        let next = gt.weapons.project(inventory.system(), catalog);
        let changed = next.drawn_item() != gt.weapons.drawn_item();
        if changed && next.drawn_item().is_some() {
            // A new draw starts ready. Emptying the hand on a throw must
            // still leave the throw's cooldown in force.
            gt.combat.fire_cooldown_ms = 0;
        }
        if changed
            || !next.can_reload_now()
            || human.holster_requires_carry_drop()
            || gt.in_car.is_some()
            || gt.in_tram.is_some()
        {
            gt.cancel_inventory_reload();
        }
        gt.weapons = next;
        let (loaded, spare) = inventory.get_ammo();
        if let Some(hud) = &mut self.indicators {
            if hud.ammo() != (loaded, spare as u32) {
                hud.player_set_ammo(loaded, spare as u32);
            }
        }
        human.set_weapon_kind(weapon.map_or(human::WEAPON_KIND_FISTS, |w| w.kind as u32));
        human.set_right_hand_fire_anim(weapon.map_or(0, |w| w.fire_anim as u32));
        human.set_reloading(gt.combat.is_reloading());
        human.set_loading_shells(
            gt.combat.is_reloading() && weapon.is_some_and(WeaponDefinition::shell_by_shell),
        );
        Ok(())
    }

    // The carrier belongs to the live actor. A player need not have an
    // equipped inventory (or even an item table) to hold a box.
    pub(super) fn player_carry_action(&self) -> Option<(ActorReferenceId, human::WeaponDropCarry)> {
        let player = self.game_inline.get_player()?;
        let world = &self.loader.as_ref()?.content.actors.world;
        let action = world.human(player).ok()?.weapon_drop_carry_action();
        (action != human::WeaponDropCarry::Inventory).then_some((player, action))
    }

    pub(super) fn select_player_weapon(
        &mut self,
        input: &GameplayInputState,
    ) -> Result<(), String> {
        // mafia-re 2a0d9f5 game/actors/C_player.cpp:406-442. Q releases
        // the box without also changing the weapon in the right hand.
        if let Some((player, action)) = self.player_carry_action() {
            if input.toggle_holster && action == human::WeaponDropCarry::CarryBoxDrop {
                self.drop_carried_box(player)?;
            }
            return self.project_player_inventory();
        }
        let Some(player) = self.inventory_player()? else {
            if self.uses_host_weapons() {
                self.gameplay_tick.select_host_weapon(input);
            }
            return Ok(());
        };
        self.project_player_inventory()?;
        let keys = &mut self.gameplay_tick.weapons;
        let requested = input
            .select_weapon_slot
            .and_then(|key| usize::from(key).checked_sub(1))
            .and_then(|index| keys.carried_item(index).map(|id| (index, id)));
        if requested.is_none() && !input.toggle_holster {
            return Ok(());
        }
        let recall = keys.carried_item(keys.active_slot);
        let human = self
            .loader
            .as_mut()
            .ok_or("missing player inventory world")?
            .content
            .actors
            .world
            .human_mut(player)
            .map_err(|error| format!("player weapon selection: {error:?}"))?;
        let (inventory, drops) = human.inventory_mut().script_slots_and_drops();
        if requested.is_none() && recall.is_none() && inventory.right_hand().id == 0 {
            return Ok(());
        }
        let catalog = self
            .definition_tables
            .weapon_catalog()
            .map_err(|error| error.to_string())?;
        let first = drops.len();
        let defs = catalog.inventory_defs();
        let draw = requested.and_then(|(index, id)| numeric_choice(inventory, catalog, index, id));
        if let Some(id) = draw {
            drops
                .try_reserve(1)
                .map_err(|_| "weapon selection drop storage unavailable")?;
            // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1287-1371. All four
            // source places use Select's own stow, swap and drop decisions.
            // Game.exe RVAs 0x207bc0-0x2081cf, REA/Ghidra
            // ev_0912f8bab2cab60ac9b94a804d46e4448909010ecf886b6fefbeb04a4be7b95f.
            inventory.select_by_id(u32::from(id), Some(drops), defs);
        }
        if input.toggle_holster {
            if inventory.right_hand().id != 0 {
                // Both edges can arrive in one tick. Remember the actual draw
                // only if Q stows it. With a full coat it stays in hand and
                // the final projection must still see the weapon change.
                let drawn = draw.map(|_| keys.project(inventory, Some(catalog)));
                inventory.holster(None, false, true, defs);
                if let Some(drawn) = drawn.filter(|_| inventory.right_hand().id == 0) {
                    *keys = drawn;
                }
            } else if let Some(id) = recall {
                inventory.select_by_id(u32::from(id), None, defs);
            }
        }
        if drops.len() != first {
            self.drop_player_inventory_items(player, first)?;
        }
        self.project_player_inventory()
    }

    pub(super) fn player_weapon_input(
        &mut self,
        input: &GameplayInputState,
        in_vehicle: bool,
        dt_ms: u32,
    ) -> Result<WeaponInput, String> {
        // A seat transition can have moved a weapon since input selection.
        // Attach the new model before the shot planner reads the muzzle.
        self.refresh_player_inventory()?;
        let gt = &self.gameplay_tick;
        let active_spec = combat::weapon_spec_for_item_id(gt.weapons.active_item_id());
        let full_auto_hold = input.fire_held
            && !gt.weapons.holstered
            && active_spec.kind == combat::MafiaWeaponKind::Smg;
        let mut fire_requested = (input.fire_weapon || full_auto_hold) && !in_vehicle;
        let mut can_fire_weapon = !in_vehicle && gt.weapons.can_fire_now();
        let mut can_reload_weapon = !in_vehicle && gt.weapons.can_reload_now();
        if let Some(player) = gt.weapon_visual.inventory_owner {
            let human = self
                .loader
                .as_ref()
                .ok_or("missing player inventory world")?
                .content
                .actors
                .world
                .human(player)
                .map_err(|error| format!("player weapon input: {error:?}"))?;
            let inventory = human.inventory().system();
            let hand = inventory.right_hand();
            // A carried prop is neither a firearm nor an empty fist. Do
            // not consume a second action on the tick a reload finishes.
            let ready = human::shoot_entry_gate(human.carrying_box(), human.carrying_dead_body())
                && !human.changing_weapon()
                && !gt.combat.is_reloading();
            fire_requested &= ready && (hand.id == 0 || gt.weapons.drawn_item() == Some(hand.id));
            can_fire_weapon &= ready && hand.clip_out == 0;
            can_reload_weapon = can_reload_weapon
                && ready
                && hand.ammo_loaded >= 0
                && self
                    .definition_tables
                    .weapon_catalog()
                    .ok()
                    .is_some_and(|catalog| {
                        catalog
                            .reload_plan(
                                inventory,
                                human.carrying_box(),
                                human.carrying_dead_body(),
                                gt.combat.fire_cooldown_ms <= dt_ms,
                            )
                            .is_some()
                    });
        } else if self.player_carry_action().is_some() {
            // Host loadouts still belong to a live carrier, even without
            // an item table. mafia-re 2a0d9f5 game/actors/C_human.cpp:7007-7010,7565-7568.
            fire_requested = false;
            can_fire_weapon = false;
            can_reload_weapon = false;
        } else if !self.uses_host_weapons() {
            fire_requested = false;
        }
        // The last shot reaches the reload step even if the trigger is up.
        // A newly selected empty gun has no fire sequence in progress.
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:1802-1811, Game.exe RVAs
        // 0x170947-0x170971 (same REA/Ghidra evidence as the reload below).
        let finishing_shot = gt.weapon_visual.inventory_owner.is_some()
            && gt.combat.fire_cooldown_ms > 0
            && gt.combat.fire_cooldown_ms <= dt_ms;
        let auto_reload = (fire_requested || finishing_shot)
            && can_reload_weapon
            && gt.weapons.active().loaded == 0;
        Ok(WeaponInput {
            fire_requested,
            reload_requested: input.reload_weapon || auto_reload,
            can_fire_weapon,
            can_reload_weapon,
        })
    }

    /// Validate the owner and the hand afresh at the mutation boundary.
    fn drawn_player_weapon(&mut self) -> Result<Option<DrawnWeapon<'_>>, String> {
        let Some(player) = self.inventory_player()? else {
            return Ok(None);
        };
        let catalog = self
            .definition_tables
            .weapon_catalog()
            .map_err(|error| error.to_string())?;
        let inventory = self
            .loader
            .as_mut()
            .ok_or("missing player inventory world")?
            .content
            .actors
            .world
            .human_mut(player)
            .map_err(|error| format!("player weapon action: {error:?}"))?
            .inventory_mut()
            .system_mut();
        let id = inventory.right_hand().id;
        if self.gameplay_tick.weapons.drawn_item() != Some(id) {
            return Err("player weapon changed before the action was committed".into());
        }
        let definition = catalog.get(id).ok_or("missing drawn weapon definition")?;
        Ok(Some(DrawnWeapon {
            inventory,
            definition,
            catalog,
        }))
    }

    pub(super) fn apply_player_reload(
        &mut self,
        out: &CombatTickOutput,
        fire_held: bool,
    ) -> Result<(), String> {
        if !out.reload_started && !out.reload_completed {
            return Ok(());
        }
        let Some(weapon) = self.drawn_player_weapon()? else {
            if out.reload_completed {
                self.gameplay_tick.weapons.finish_reload();
            }
            return Ok(());
        };
        let duration = weapon
            .definition
            .reload_ms
            .ok_or("selected weapon cannot reload")?;
        let mut repeat = false;
        if out.reload_completed {
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:1810-1814,1865-1896.
            // Game.exe RVAs 0x170b31-0x170c54, REA/Ghidra
            // ev_b50ddb2c87f8763a874ea28663684a80bce325019dea30078ed54686911ac74c.
            // Only the pump transfers one shell per reload, then checks again.
            let defs = weapon.catalog.inventory_defs();
            let inventory = weapon.inventory;
            inventory.right_hand_mut().set_clip_out(0);
            if weapon.definition.shell_by_shell() {
                if !inventory.nabij_jeden(defs) {
                    return Err("could not load a shell into the held shotgun".into());
                }
                repeat = !fire_held && inventory.muze_nabit_jeden(defs);
            } else if !inventory.nabij(defs) {
                return Err("could not reload the held firearm".into());
            }
        }
        if out.reload_started || repeat {
            // step_combat owns the host countdown. Its standalone duration
            // must never determine the timing of an inventory firearm.
            let combat = &mut self.gameplay_tick.combat;
            combat.reload_remaining_ms = duration;
            combat.set_toast("PŘEBÍJENÍ...", duration);
        }
        self.project_player_inventory()
    }

    pub(super) fn spend_player_round(&mut self) -> Result<(), String> {
        let Some(weapon) = self.drawn_player_weapon()? else {
            self.gameplay_tick.weapons.consume_one_round();
            return Ok(());
        };
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:7495. The on-foot
        // shooting path calls Vystrel on the inventory before querying ammo.
        // Game.exe RVAs 0x18582a-0x185840, REA/Ghidra
        // ev_3637aa66a06a90a89a144a571db47c1cdf3a92e094be59eea36235c61f49758c.
        if !weapon.definition.is_firearm() || !weapon.inventory.vystrel() {
            return Err("no loaded round in the player's held firearm".into());
        }
        self.gameplay_tick.combat.fire_cooldown_ms = weapon.definition.cycle_ms;
        self.project_player_inventory()
    }

    pub(super) fn spend_player_throwable(&mut self, kind: ThrowableKind) -> Result<(), String> {
        let Some(weapon) = self.drawn_player_weapon()? else {
            self.gameplay_tick.weapons.consume_one_round();
            return Ok(());
        };
        if weapon.definition.throwable_kind() != Some(kind) {
            return Err("projectile differs from the player's held item".into());
        }
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:960-976. After NewGrenade
        // the notify callback removes (0, HAND), then changes the model.
        // Game.exe RVAs 0x16de53-0x16de65, REA/Ghidra
        // ev_1316030c576cfb7799b1076b5ed094c691d2704746c49c9e92b550beb944584d.
        weapon.inventory.remove_by_idx(0, INVENTORY_HAND);
        self.project_player_inventory()
    }
}
