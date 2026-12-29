//! Live player weapon inventory, ammo slots, vehicle deformation backups, and glass shards.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use super::MeshLevelKey;

/// Pristine original vertex position backup per deformed vehicle `MeshLevelKey`,
/// keyed by `(level.arena(), level.slot())`, restored verbatim on retry and
/// `release_gameplay_tick_host`.
type VehicleDeformEntry = (MeshLevelKey, Vec<[f32; 3]>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleDeformBackup {
    entries: BTreeMap<(u64, u32), VehicleDeformEntry>,
}

impl VehicleDeformBackup {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, level: MeshLevelKey) -> Option<&[[f32; 3]]> {
        self.entries
            .get(&(level.arena(), level.slot()))
            .map(|(_, verts)| verts.as_slice())
    }

    pub fn get_or_insert_with<F>(&mut self, level: MeshLevelKey, build: F) -> &[[f32; 3]]
    where
        F: FnOnce() -> Vec<[f32; 3]>,
    {
        &self
            .entries
            .entry((level.arena(), level.slot()))
            .or_insert_with(|| (level, build()))
            .1
    }

    pub fn drain_all(&mut self) -> impl Iterator<Item = (MeshLevelKey, Vec<[f32; 3]>)> + '_ {
        std::mem::take(&mut self.entries).into_values()
    }
}

/// One 3D tumbling glass shard particle spawned when a vehicle windshield/window
/// or scene glass frame shatters from a heavy crash or gunfire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassShardParticle {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub rot_angle: f32,
    pub rot_vel: f32,
    pub half_size: f32,
    pub age_ms: u32,
    pub lifetime_ms: u32,
}

/// Lightweight ammo state for one carried weapon slot (firearm, melee, or throwable).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponSlotState {
    pub label: &'static str,
    pub loaded: u16,
    pub reserve: u16,
    pub mag_size: u16,
    pub cooldown_ms: u32,
    pub is_throwable: bool,
}

/// Lightweight player weapon inventory and holster state for live gameplay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveWeaponInventory {
    pub slots: [WeaponSlotState; 6],
    /// Exact carried items backing the six shortcuts when the VM owns them.
    /// The standalone host inventory has no actor items.
    pub inventory_items: [Option<u16>; 6],
    /// Bitmask of unlocked `GAMEITEM_*` weapons across the 15-weapon Mafia 1 arsenal.
    pub unlocked_weapons_mask: u32,
    /// Active retail `GAMEITEM_*` ID assigned to each of the 6 quick slots.
    pub slot_item_ids: [u16; 6],
    /// Per-item `(loaded, reserve)` ammo indexed by `MAFIA_WEAPON_SPECS` position,
    /// preserving remaining ammunition across same-slot weapon cycling.
    pub item_ammo: [Option<(u16, u16)>; 15],
    /// Selected family (pistol, long gun, shotgun, melee, Molotov, grenade).
    pub active_slot: usize,
    /// `true` when holstered (`POUZDRO`), `false` when drawn.
    pub holstered: bool,
}

impl Default for LiveWeaponInventory {
    fn default() -> Self {
        Self {
            inventory_items: [None; 6],
            unlocked_weapons_mask: crate::combat_gameplay::DEFAULT_UNLOCKED_WEAPONS_MASK,
            slot_item_ids: [
                crate::combat_gameplay::GAMEITEM_COLT_1911,
                crate::combat_gameplay::GAMEITEM_THOMPSON_1928,
                crate::combat_gameplay::GAMEITEM_PUMP_SHOTGUN,
                crate::combat_gameplay::GAMEITEM_BASEBALL_BAT,
                crate::combat_gameplay::GAMEITEM_MOLOTOV,
                crate::combat_gameplay::GAMEITEM_FRAG_GRENADE,
            ],
            item_ammo: [None; 15],
            slots: [
                WeaponSlotState {
                    label: "COLT 1911",
                    loaded: 7,
                    reserve: 42,
                    mag_size: 7,
                    cooldown_ms: crate::combat_gameplay::COLT_FIRE_COOLDOWN_MS,
                    is_throwable: false,
                },
                WeaponSlotState {
                    label: "THOMPSON 1928",
                    loaded: 50,
                    reserve: 150,
                    mag_size: 50,
                    cooldown_ms: crate::combat_gameplay::THOMPSON_FIRE_COOLDOWN_MS,
                    is_throwable: false,
                },
                WeaponSlotState {
                    label: "PUMP SHOTGUN",
                    loaded: 8,
                    reserve: 32,
                    mag_size: 8,
                    cooldown_ms: crate::combat_gameplay::SHOTGUN_FIRE_COOLDOWN_MS,
                    is_throwable: false,
                },
                WeaponSlotState {
                    label: "BASEBALLKA",
                    loaded: 0,
                    reserve: 0,
                    mag_size: 0,
                    cooldown_ms: crate::combat_gameplay::BAT_SWING_COOLDOWN_MS,
                    is_throwable: false,
                },
                WeaponSlotState {
                    label: crate::combat_gameplay::MOLOTOV_LABEL,
                    loaded: crate::combat_gameplay::MOLOTOV_INITIAL_AMMO as u16,
                    reserve: 0,
                    mag_size: crate::combat_gameplay::MOLOTOV_INITIAL_AMMO as u16,
                    cooldown_ms: crate::combat_gameplay::MOLOTOV_COOLDOWN_MS,
                    is_throwable: true,
                },
                WeaponSlotState {
                    label: crate::combat_gameplay::GRENADE_LABEL,
                    loaded: crate::combat_gameplay::GRENADE_INITIAL_AMMO as u16,
                    reserve: 0,
                    mag_size: crate::combat_gameplay::GRENADE_INITIAL_AMMO as u16,
                    cooldown_ms: crate::combat_gameplay::GRENADE_COOLDOWN_MS,
                    is_throwable: true,
                },
            ],
            active_slot: 0,
            holstered: true,
        }
    }
}

impl LiveWeaponInventory {
    /// Return the currently selected weapon slot.
    pub fn active(&self) -> &WeaponSlotState {
        let idx = self.active_slot.min(self.slots.len() - 1);
        &self.slots[idx]
    }

    /// Returns the active retail `GAMEITEM_*` ID for the selected slot.
    pub fn active_item_id(&self) -> u16 {
        let idx = self.active_slot.min(self.slots.len() - 1);
        self.inventory_items[idx].unwrap_or(self.slot_item_ids[idx])
    }

    /// Returns the [`crate::combat_gameplay::MafiaWeaponSpec`] for the currently active weapon.
    pub fn active_spec(&self) -> Option<&'static crate::combat_gameplay::MafiaWeaponSpec> {
        crate::combat_gameplay::mafia_weapon_spec(self.active_item_id())
    }

    /// Returns `true` when the active weapon has an optical scope (`ITEMF_SCOPE`, Mosin-Nagant).
    pub fn active_has_scope(&self) -> bool {
        self.active_spec().is_some_and(|spec| spec.has_scope)
    }

    /// Returns `true` when the active weapon is a rifle (Springfield or Mosin-Nagant).
    pub fn active_is_rifle(&self) -> bool {
        self.active_spec()
            .is_some_and(|spec| spec.kind == crate::combat_gameplay::MafiaWeaponKind::Rifle)
    }

    /// Returns `true` when `item_id` is unlocked in `unlocked_weapons_mask`.
    pub const fn is_weapon_unlocked(&self, item_id: u16) -> bool {
        (self.unlocked_weapons_mask & crate::combat_gameplay::weapon_unlock_bit(item_id)) != 0
    }

    /// Unlocks `item_id`, assigns it to its quick slot, draws it, and updates
    /// label/ammo/fire-rate metadata.
    pub fn equip_item_id(&mut self, item_id: u16, refill_ammo: bool) -> bool {
        let Some(spec_idx) = crate::combat_gameplay::mafia_weapon_spec_index(item_id) else {
            return false;
        };
        let spec = &crate::combat_gameplay::MAFIA_WEAPON_SPECS[spec_idx];
        let slot_idx = spec.slot_index.min(self.slots.len() - 1);
        let prev_item_id = self.slot_item_ids[slot_idx];
        let changed_item = prev_item_id != item_id;
        if changed_item {
            if let Some(prev_idx) = crate::combat_gameplay::mafia_weapon_spec_index(prev_item_id) {
                let prev_entry = &self.slots[slot_idx];
                self.item_ammo[prev_idx] = Some((prev_entry.loaded, prev_entry.reserve));
            }
        }
        let was_unlocked = self.is_weapon_unlocked(item_id);
        self.unlocked_weapons_mask |= crate::combat_gameplay::weapon_unlock_bit(item_id);
        self.slot_item_ids[slot_idx] = item_id;
        self.active_slot = slot_idx;
        self.holstered = false;

        let saved_ammo = self.item_ammo[spec_idx];
        let entry = &mut self.slots[slot_idx];
        entry.label = spec.hud_label;
        entry.cooldown_ms = spec.cooldown_ms;
        entry.is_throwable = spec.kind == crate::combat_gameplay::MafiaWeaponKind::Thrown;

        match spec.kind {
            crate::combat_gameplay::MafiaWeaponKind::Melee => {
                entry.loaded = 0;
                entry.reserve = 0;
                entry.mag_size = 0;
            }
            crate::combat_gameplay::MafiaWeaponKind::Thrown => {
                let cap = if item_id == crate::combat_gameplay::GAMEITEM_MOLOTOV {
                    crate::combat_gameplay::MOLOTOV_MAX_AMMO
                } else {
                    crate::combat_gameplay::GRENADE_MAX_AMMO
                }
                .min(u32::from(u16::MAX)) as u16;
                entry.mag_size = cap;
                entry.reserve = 0;
                if refill_ammo {
                    entry.loaded = cap;
                } else if changed_item {
                    if let Some((saved_loaded, _)) = saved_ammo {
                        entry.loaded = saved_loaded.min(cap);
                    } else if !was_unlocked || saved_ammo.is_none() {
                        entry.loaded = (spec.mag_size.min(u32::from(u16::MAX)) as u16).min(cap);
                    }
                }
            }
            crate::combat_gameplay::MafiaWeaponKind::Pistol
            | crate::combat_gameplay::MafiaWeaponKind::Smg
            | crate::combat_gameplay::MafiaWeaponKind::Shotgun
            | crate::combat_gameplay::MafiaWeaponKind::Rifle => {
                let mag = spec.mag_size.min(u32::from(u16::MAX)) as u16;
                let res = spec.max_reserve.min(u32::from(u16::MAX)) as u16;
                entry.mag_size = mag;
                if refill_ammo {
                    entry.loaded = mag;
                    entry.reserve = res;
                } else if changed_item {
                    if let Some((saved_loaded, saved_reserve)) = saved_ammo {
                        entry.loaded = saved_loaded.min(mag);
                        entry.reserve = saved_reserve.min(res);
                    } else {
                        entry.loaded = mag;
                        entry.reserve = res;
                    }
                } else if !was_unlocked && saved_ammo.is_none() {
                    entry.loaded = mag;
                    entry.reserve = res;
                }
            }
        }
        self.item_ammo[spec_idx] = Some((entry.loaded, entry.reserve));
        true
    }

    /// Cycles across all unlocked `GAMEITEM_*` weapons in deterministic arsenal order
    /// (`[` / `]` / mouse wheel), equipping and returning the newly active `item_id`.
    pub fn cycle_owned_weapon(&mut self, delta: i8) -> Option<u16> {
        let mut owned = [0u16; 15];
        let mut count = 0usize;
        for spec in &crate::combat_gameplay::MAFIA_WEAPON_SPECS {
            if self.is_weapon_unlocked(spec.item_id) {
                owned[count] = spec.item_id;
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        let step = if delta == 0 {
            1isize
        } else {
            isize::from(delta)
        };
        let current_id = self.active_item_id();
        let next_idx = if self.holstered {
            if step >= 0 {
                0
            } else {
                count - 1
            }
        } else if let Some(pos) = owned[..count].iter().position(|&id| id == current_id) {
            (pos as isize + step).rem_euclid(count as isize) as usize
        } else {
            0
        };
        let next_id = owned[next_idx];
        self.equip_item_id(next_id, false);
        Some(next_id)
    }

    /// Projects this live inventory into a [`crate::combat_gameplay::WeaponLoadout`]
    /// for city services such as Yellow Pete's Gunshop.
    pub fn to_weapon_loadout(self) -> crate::combat_gameplay::WeaponLoadout {
        let mut loadout = crate::combat_gameplay::WeaponLoadout::default();
        loadout.active_slot = self.active_slot.min(loadout.slots.len() - 1);
        loadout.holstered = self.holstered;
        loadout.unlocked_weapons_mask = self.unlocked_weapons_mask;
        loadout.slot_item_ids = self.slot_item_ids;
        loadout.item_ammo = self.item_ammo;
        for (dst, src) in loadout.slots.iter_mut().zip(self.slots.iter()) {
            dst.label = src.label;
            dst.loaded = u32::from(src.loaded);
            dst.reserve = u32::from(src.reserve);
            dst.cooldown_ms = src.cooldown_ms;
        }
        loadout
    }

    /// Synchronizes unlocked arsenal, slot assignments, and ammo back from a
    /// [`crate::combat_gameplay::WeaponLoadout`] after a gunshop purchase.
    pub fn sync_from_weapon_loadout(&mut self, loadout: &crate::combat_gameplay::WeaponLoadout) {
        self.active_slot = loadout.active_slot.min(self.slots.len() - 1);
        self.holstered = loadout.holstered;
        self.unlocked_weapons_mask = loadout.unlocked_weapons_mask;
        self.slot_item_ids = loadout.slot_item_ids;
        self.item_ammo = loadout.item_ammo;
        for (idx, (dst, src)) in self.slots.iter_mut().zip(loadout.slots.iter()).enumerate() {
            dst.label = src.label;
            dst.loaded = src.loaded.min(u32::from(u16::MAX)) as u16;
            dst.reserve = src.reserve.min(u32::from(u16::MAX)) as u16;
            dst.cooldown_ms = src.cooldown_ms;
            if let Some(spec) = crate::combat_gameplay::mafia_weapon_spec(self.slot_item_ids[idx]) {
                dst.is_throwable = spec.kind == crate::combat_gameplay::MafiaWeaponKind::Thrown;
                dst.mag_size = match spec.kind {
                    crate::combat_gameplay::MafiaWeaponKind::Melee => 0,
                    crate::combat_gameplay::MafiaWeaponKind::Thrown => {
                        if spec.item_id == crate::combat_gameplay::GAMEITEM_MOLOTOV {
                            crate::combat_gameplay::MOLOTOV_MAX_AMMO as u16
                        } else {
                            crate::combat_gameplay::GRENADE_MAX_AMMO as u16
                        }
                    }
                    _ => spec.mag_size.min(u32::from(u16::MAX)) as u16,
                };
            }
        }
    }

    /// Select a 1-based weapon slot (`1` = Colt 1911, `2` = Thompson 1928,
    /// `3` = Pump Shotgun, `4` = Baseball Bat, `5` = Molotov, `6` = Frag Grenade)
    /// and draw it.
    pub fn select_and_draw(&mut self, slot_1_based: u8) {
        if let Some(idx) = usize::from(slot_1_based).checked_sub(1) {
            if idx < self.slots.len() {
                self.active_slot = idx;
                self.holstered = false;
            }
        }
    }

    /// Toggle between holstered (`POUZDRO`) and drawn.
    pub fn toggle_holster(&mut self) {
        self.holstered = !self.holstered;
    }

    /// Returns `true` when the active weapon is drawn and ready to fire, swing, or throw.
    pub fn can_fire_now(&self) -> bool {
        !self.holstered
            && (crate::combat_gameplay::is_melee_slot(self.active_slot) || self.active().loaded > 0)
    }

    /// Returns `true` when the active firearm is drawn, below magazine capacity,
    /// and has reserve ammunition available.
    pub fn can_reload_now(&self) -> bool {
        !self.holstered
            && !crate::combat_gameplay::is_melee_slot(self.active_slot)
            && !crate::combat_gameplay::is_throwable_slot(self.active_slot)
            && {
                let s = self.active();
                s.loaded < s.mag_size && s.reserve > 0
            }
    }

    /// Decrement `loaded` by 1 if the weapon is drawn and has loaded rounds.
    /// Does not auto-reload instantaneously so reload timers can run.
    pub fn consume_one_round(&mut self) -> bool {
        if self.holstered {
            return false;
        }
        let idx = self.active_slot.min(self.slots.len() - 1);
        let slot = &mut self.slots[idx];
        if slot.loaded == 0 {
            return false;
        }
        slot.loaded -= 1;
        true
    }

    /// Fill `loaded` up to `mag_size` from `reserve`. Returns `true` if any rounds were loaded.
    pub fn finish_reload(&mut self) -> bool {
        let idx = self.active_slot.min(self.slots.len() - 1);
        let slot = &mut self.slots[idx];
        if slot.loaded >= slot.mag_size || slot.reserve == 0 {
            return false;
        }
        let needed = slot.mag_size - slot.loaded;
        let loaded_now = needed.min(slot.reserve);
        slot.loaded += loaded_now;
        slot.reserve -= loaded_now;
        loaded_now > 0
    }

    /// Attempt to fire one round from the active drawn weapon, auto-reloading
    /// from reserve when the magazine empties. Returns `true` if a round fired.
    pub fn fire(&mut self) -> bool {
        if self.holstered {
            return false;
        }
        let idx = self.active_slot.min(self.slots.len() - 1);
        let slot = &mut self.slots[idx];
        if slot.loaded == 0 {
            if slot.reserve == 0 {
                return false;
            }
            let reload = slot.reserve.min(slot.mag_size);
            slot.loaded = reload;
            slot.reserve -= reload;
        }
        slot.loaded -= 1;
        if slot.loaded == 0 && slot.reserve > 0 {
            let reload = slot.reserve.min(slot.mag_size);
            slot.loaded = reload;
            slot.reserve -= reload;
        }
        true
    }
}
