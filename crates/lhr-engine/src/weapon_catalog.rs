//! Immutable weapon configuration for one loaded set of PC game definitions.
//!
//! Build once when the item table changes. Look up the current hand by its
//! inventory ID, including empty hands at zero. Ammunition, animation cursors,
//! equipment and ownership stay with the live inventory and human.
//!
//! This is a host projection and validation layer, with no function credit.
//! Field names follow the working names in mafia-re 2a0d9f5 game/g_material.h:113-249.

#![forbid(unsafe_code)]

mod decode;

use crate::game_definition_tables::GameDefinitionTables;
use crate::grenade_explosions::ThrowableKind;
use crate::human_actor::{self as human, FireActionStep, ReloadFirePlan};
use crate::inventory_system::{self as inventory, InventorySystem, ItemDef};
use crate::player_actor;
use std::fmt;

const FIRE_STEP_COUNT: usize = 6;

/// The animation and action families of the right hand. `Smg` includes
/// shotguns. `Knife` and `Bat` also cover improvised weapons.
/// mafia-re 2a0d9f5 game/actors/C_human.cpp:7007-7206 (Do_Shoot).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum WeaponKind {
    Fists = human::WEAPON_KIND_FISTS,
    Pistol = human::WEAPON_KIND_PISTOL,
    Rifle = human::WEAPON_KIND_RIFLE,
    Smg = human::WEAPON_KIND_SMG,
    Thrown = human::WEAPON_KIND_THROWN,
    Knuckleduster = human::WEAPON_KIND_KNUCKLEDUSTER,
    Knife = human::WEAPON_KIND_KNIFE,
    Bat = human::WEAPON_KIND_BAT,
}

/// G_Inventory::Nabij and NabijJeden, with the single-shell gate of
/// Do_Reload (mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1952-2002 and
/// game/actors/C_human.cpp:7591).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReloadMode {
    /// With spare ammunition, lose the rounds still in the weapon.
    Replace,
    /// Keep the loaded rounds and fill the remaining space.
    TopUp,
    /// Transfer one round per successful load.
    SingleRound,
}

/// ChangeWeaponModel takes strike origins from the hands for boxing and
/// the available hit1..hit4 dummies for both other families.
/// mafia-re 2a0d9f5 game/actors/C_human.cpp:5986-6013.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeleeStyle {
    Boxing,
    Knife,
    Bat,
}

impl MeleeStyle {
    pub fn starts_backswing(self, backswing: bool, held_ms: u32) -> bool {
        human::shoot_backswing_gate(self == Self::Bat, backswing, held_ms)
    }

    pub fn continues_series(self, held_ms: u32, strike_index: i32, action_state: i32) -> bool {
        match self {
            Self::Boxing => human::fists_release_continues(held_ms, strike_index, action_state),
            Self::Knife => human::knife_release_continues(held_ms, strike_index),
            Self::Bat => human::bat_release_continues(held_ms, strike_index),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeaponDefinition {
    pub item_id: u16,
    /// Table name, which can be a placeholder. Use localized_name for display.
    pub name: String,
    /// Original model-cache input and the corresponding installation path.
    pub model: String,
    pub model_path: Option<String>,
    pub kind: WeaponKind,
    pub flags: u32,
    pub sound: u32,
    pub reload_sound: u32,
    pub gun_anim: i32,
    pub fire_anim: i32,
    /// Independent maxima, never starting ammo. A thrown item occupies one
    /// inventory place with both counts zero.
    pub ammo_max: u32,
    pub spare_max: u32,
    pub min_range: f32,
    pub best_range: f32,
    pub range: f32,
    /// The table's shot power. Actual melee damage belongs to the strike owner.
    pub power: f32,
    pub recoil: f32,
    pub accuracy: f32,
    /// Host script FIRE's sum of non-reload durations. Zero for non-firearms.
    /// The ordered steps below retain the original timing and control actions.
    pub cycle_ms: u32,
    pub reload_ms: Option<u32>,
    /// Active firearm steps through END inclusive. Other families use the
    /// human's own action programs and have no item fire sequence.
    pub fire_steps: Box<[FireActionStep]>,
}

impl WeaponDefinition {
    pub fn is_firearm(&self) -> bool {
        matches!(
            self.kind,
            WeaponKind::Pistol | WeaponKind::Rifle | WeaponKind::Smg
        )
    }

    pub fn melee_style(&self) -> Option<MeleeStyle> {
        match self.kind {
            WeaponKind::Fists | WeaponKind::Knuckleduster => Some(MeleeStyle::Boxing),
            WeaponKind::Knife => Some(MeleeStyle::Knife),
            WeaponKind::Bat => Some(MeleeStyle::Bat),
            _ => None,
        }
    }

    pub fn is_melee(&self) -> bool {
        self.melee_style().is_some()
    }

    /// Do_ThrowGrenade admits these two IDs (mafia-re 2a0d9f5
    /// game/actors/C_human.cpp:7211-7217).
    pub fn throwable_kind(&self) -> Option<ThrowableKind> {
        if self.kind != WeaponKind::Thrown {
            return None;
        }
        match i32::from(self.item_id) {
            human::GAMEITEM_MOLOTOV => Some(ThrowableKind::Molotov),
            human::GAMEITEM_GRENADE => Some(ThrowableKind::FragGrenade),
            _ => None,
        }
    }

    pub fn shell_by_shell(&self) -> bool {
        self.is_firearm() && i32::from(self.item_id) == human::GAMEITEM_SHOTGUN
    }

    pub fn reload_mode(&self) -> Option<ReloadMode> {
        if !self.is_firearm() {
            None
        } else if self.shell_by_shell() {
            Some(ReloadMode::SingleRound)
        } else if self.flags & inventory::ITEMF_MAGAZINE != 0 {
            Some(ReloadMode::Replace)
        } else {
            Some(ReloadMode::TopUp)
        }
    }

    pub fn has_scope(&self) -> bool {
        self.flags & inventory::ITEMF_SCOPE != 0
    }

    /// Hit consults this flag on the shooter's current hand. It applies to
    /// both shotguns and their variants (mafia-re 2a0d9f5 game/actors/C_human.cpp:3884-3899).
    pub fn is_close_range(&self) -> bool {
        self.flags & inventory::ITEMF_CLOSE_RANGE != 0
    }

    /// GM_Inventory::SetItem omits the counts for individually held items,
    /// including thrown weapons (mafia-re 2a0d9f5 game/ui/g_m_func.cpp:1642-1675).
    pub fn shows_inventory_ammo(&self) -> bool {
        self.flags & (inventory::ITEMF_WEAPON | inventory::ITEMF_NO_MERGE)
            == inventory::ITEMF_WEAPON
    }

    /// Entry FOV only. The player still checks the camera and vehicle state.
    /// mafia-re 2a0d9f5 game/actors/C_player.cpp:1595-1626.
    pub fn scope_fov(&self) -> Option<f32> {
        self.has_scope().then_some(player_actor::SNIPER_CAMERA_FOV)
    }

    /// mafia-re 2a0d9f5 game/actors/C_player.cpp:1820-1831 (ShowWeaponName).
    pub fn weapon_text_id(&self) -> u32 {
        player_actor::WEAPON_TEXT_BASE + u32::from(self.item_id)
    }

    /// mafia-re 2a0d9f5 game/ui/g_m_func.cpp:1665-1675 (GM_Inventory::SetItem).
    pub fn inventory_text_id(&self) -> u32 {
        crate::game_mission_particles::TEXT_ITEM_NAMES + u32::from(self.item_id)
    }

    /// Display fallback for installations lacking a localized name for a
    /// variant. Never use a display string as an inventory or model key.
    pub fn localized_name<'a>(&'a self, texts: Option<&'a lhr_assets::TextDb>) -> &'a str {
        texts
            .and_then(|db| db.get(self.weapon_text_id()))
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| self.name.trim())
    }

    pub fn model_spec(&self) -> human::HumanWeaponItemSpec {
        human::HumanWeaponItemSpec {
            flags: self.flags,
            model: self.model.clone(),
            sound: self.sound,
            reload_sound: self.reload_sound,
            kind: self.kind as u32,
        }
    }

    pub fn shooting_def(&self) -> Option<human::ShootingWeaponDef> {
        self.is_firearm().then_some(human::ShootingWeaponDef {
            accuracy: self.accuracy,
            range: self.range,
            power: self.power,
            flags: self.flags,
            fire_anim: self.fire_anim,
            fire_table: human::FireActionTable::Custom,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeaponCatalog {
    // Sorted by source ID, with fists first. One definition per eligible
    // record even if two items share the same model or animation.
    entries: Vec<WeaponDefinition>,
    // G_Inventory indexes the whole table, including non-weapons and ID 1.
    inventory: Vec<ItemDef>,
}

impl WeaponCatalog {
    pub fn from_tables(tables: &GameDefinitionTables) -> Result<Self, WeaponCatalogError> {
        decode::catalog(tables)
    }

    /// Exact table lookup, including zero for empty hands. A special action,
    /// an ordinary item and an out-of-range ID all return None.
    pub fn get(&self, item_id: u16) -> Option<&WeaponDefinition> {
        let index = self
            .entries
            .binary_search_by_key(&item_id, |w| w.item_id)
            .ok()?;
        Some(&self.entries[index])
    }

    /// Equippable items in original table order, excluding empty hands.
    pub fn weapons(
        &self,
    ) -> impl ExactSizeIterator<Item = &WeaponDefinition> + DoubleEndedIterator {
        self.entries[1..].iter()
    }

    pub fn inventory_defs(&self) -> &[ItemDef] {
        &self.inventory
    }

    /// Optional installation diagnostic. Catalog construction itself does no
    /// additional IO and does not change the live model cache's open order.
    /// These checks cover the supplied PC models' geometry and action anchors,
    /// not rendering or the runtime attachment of a hand or muzzle.
    pub fn validate_models(
        &self,
        assets: &lhr_assets::Installation,
    ) -> Result<(), WeaponCatalogError> {
        for weapon in self.weapons() {
            let path = weapon
                .model_path
                .as_deref()
                .ok_or(WeaponCatalogError::Item {
                    item_id: weapon.item_id,
                    reason: "missing weapon model",
                })?;
            let invalid = |reason: String| WeaponCatalogError::Model {
                item_id: weapon.item_id,
                path: path.to_owned(),
                reason,
            };
            let hierarchy = assets
                .read(path)
                .and_then(|bytes| lhr_assets::parse_four_ds_hierarchy(&bytes))
                .map_err(|error| invalid(error.to_string()))?;
            let frames = &hierarchy.model.frames;
            if !frames
                .iter()
                .flat_map(|f| &f.lods)
                .any(|lod| !lod.vertices.is_empty())
            {
                return Err(invalid("missing weapon geometry".into()));
            }
            // ChangeWeaponModel searches all frames for "muzzle" and each of
            // four named dummies independently. The crowbar has no hit1.
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:5931-5947,5997-6013.
            if weapon.is_firearm() && !frames.iter().any(|f| f.name.eq_ignore_ascii_case("muzzle"))
            {
                return Err(invalid("missing muzzle".into()));
            }
            if matches!(
                weapon.melee_style(),
                Some(MeleeStyle::Bat | MeleeStyle::Knife)
            ) && !frames.iter().any(|f| {
                u32::from(f.kind) == crate::driver_strings::FRAME_DUMMY
                    && ["hit1", "hit2", "hit3", "hit4"]
                        .iter()
                        .any(|name| f.name.eq_ignore_ascii_case(name))
            }) {
                return Err(invalid("missing strike dummy".into()));
            }
        }
        Ok(())
    }

    /// Feed the existing Do_Reload gate and cursor scan from the current hand.
    /// This does not start animation, spend rounds or change the inventory.
    pub fn reload_plan(
        &self,
        inventory: &InventorySystem,
        carrying_box: bool,
        carrying_dead_body: bool,
        at_end: bool,
    ) -> Option<ReloadFirePlan> {
        let hand = inventory.right_hand();
        let weapon = self.get(hand.id)?;
        let mut steps = [(0, 0); FIRE_STEP_COUNT];
        for (pair, step) in steps.iter_mut().zip(&weapon.fire_steps) {
            *pair = (step.action, step.time_ms);
        }
        human::reload_fire_plan(
            carrying_box,
            carrying_dead_body,
            at_end,
            weapon.kind as u32,
            hand.ammo_spare,
            &steps[..weapon.fire_steps.len()],
            weapon.shell_by_shell() && inventory.muze_nabit_jeden(self.inventory_defs()),
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WeaponCatalogError {
    Table(&'static str),
    Item {
        item_id: u16,
        reason: &'static str,
    },
    Model {
        item_id: u16,
        path: String,
        reason: String,
    },
}

impl fmt::Display for WeaponCatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Table(reason) => write!(f, "item table: {reason}"),
            Self::Item { item_id, reason } => write!(f, "item {item_id}: {reason}"),
            Self::Model {
                item_id,
                path,
                reason,
            } => write!(f, "item {item_id} model {path}: {reason}"),
        }
    }
}

impl std::error::Error for WeaponCatalogError {}

#[cfg(test)]
mod tests;
