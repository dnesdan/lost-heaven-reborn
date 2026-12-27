//! The host offers one surviving weapon per press of E. The action belongs
//! to the dead human, and each press resolves its inventory anew.
#![forbid(unsafe_code)]

use super::{
    find_child_frame, ActorReferenceId, ActorVtable, MissionLoadSession, ENUMF_ALL,
    MAX_LOOKUP_VISITS,
};
use crate::actor_world::{ACTSTATE_ACTIVE, ACTSTATE_NONE};
use crate::human_actor::{HumanDeadBodyUsingObject, HumanState, ACTOR_ENTITY};
use crate::inventory_system::{InventorySlotRef, ITEMF_BIG, ITEMF_NO_MERGE};
use crate::session_hud_overlay::HudTextLookup;
use crate::using_object::{
    GameItem, UsingObjectEntry, UsingObjectId, UsingObjectRecord, GAMEITEM_SPECIAL_ACTION,
    USING_ACTION_SEARCH_DEAD_BODY,
};

#[cfg(test)]
#[path = "dead_body/tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct BodySearch {
    player: ActorReferenceId,
    actor: ActorReferenceId,
    slot: InventorySlotRef,
    item_id: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PickupPrompt {
    Body(BodySearch),
    World(ActorReferenceId, UsingObjectId),
}

fn on_foot(human: &HumanState) -> bool {
    // Intern_FromCar retains the last seat index after clearing both car
    // links (mafia-re 2a0d9f5 game/actors/C_human.cpp:5694-5737).
    human.car().is_none()
        && human.using_car().is_none()
        && !human.inventory().system().in_car()
        && !human.holster_requires_carry_drop()
}

impl MissionLoadSession {
    // The host settles the actor on the lethal pass. Sample the live rig
    // after its Death callback. No second damage pass, actor or hand drop.
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:3122-3177.
    pub(super) fn register_dead_body_search(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("missing death world")?
            .content
            .actors
            .world;
        let base = world
            .state(actor)
            .map_err(|e| format!("body actor: {e:?}"))?;
        if base.vtable != ActorVtable::Entity || base.actor_type() != ACTOR_ENTITY {
            return Ok(());
        }
        if base.act_state() == ACTSTATE_NONE && !base.alive() && base.get_dead() {
            if let Some(model) = base.frame {
                self.register_body_on_foot(actor, model)?;
            }
        }
        // DelObject swaps the newest action into this slot. Registering
        // before removal preserves the priority of equidistant items.
        self.using_object.del_object(UsingObjectId::Entity(actor))?;
        self.gameplay_tick.retire_detector_prompt(actor);
        Ok(())
    }

    fn register_body_on_foot(
        &mut self,
        actor: ActorReferenceId,
        model: super::FrameReferenceId,
    ) -> Result<(), String> {
        let human = self
            .loader
            .as_mut()
            .ok_or("missing death world")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|e| format!("body human: {e:?}"))?;
        // CHARACTER_POP can still hold a box until after ChangeState.
        // Check the carry state again at the actual on-foot probe.
        if human.alive() || !human.runtime.dead || human.car().is_some() {
            return Ok(());
        }
        let root = crate::actor_world::live_frame_key(&self.arena, model)?;
        let Some(back) = find_child_frame(
            &self.arena,
            root,
            Some(b"back1"),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|e| format!("body back1: {e:?}"))?
        else {
            return Ok(());
        };
        let pos = self
            .arena
            .frame_world_position(back)
            .map_err(|e| format!("body position: {e:?}"))?;
        let search = HumanDeadBodyUsingObject::search_at(pos);
        human.runtime.using_objects[0] = Some(search);
        self.using_object.add_object(UsingObjectEntry {
            object: UsingObjectId::DeadBodySearch { actor, model },
            flags: search.flags,
            frame: None,
        });
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:3450-3461. The action owns
    // neither the actor nor its model. A redirected model cannot hide the
    // old registration from GameDone.
    pub(in crate::mission_load_session) fn release_dead_body_search(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let human = self
            .loader
            .as_mut()
            .ok_or("missing body world")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|e| format!("body cleanup: {e:?}"))?;
        if human.runtime.using_objects[0].is_some() {
            let registered = self.using_object.objects().iter().find(|entry| {
                matches!(entry.object, UsingObjectId::DeadBodySearch { actor: owner, .. } if owner == actor)
            }).copied();
            if let Some(entry) = registered {
                self.using_object.del_object(entry.object)?;
            }
        }
        human.runtime.using_objects = [None; 2];
        if matches!(self.gameplay_tick.pickup_prompt, Some(PickupPrompt::Body(p)) if p.actor == actor)
        {
            self.gameplay_tick.pickup_prompt = None;
            self.gameplay_tick.interaction_prompt_text = None;
        }
        Ok(())
    }

    /// Keep action 2012 distinct from an entity program button even when
    /// the program uses the same text ID. The common on-foot probe still
    /// owns invalid actions, floor separation, distance and tie ordering.
    pub(super) fn registered_body_search(
        &self,
        player: ActorReferenceId,
        entry: &UsingObjectEntry,
    ) -> Option<(UsingObjectRecord, BodySearch)> {
        let UsingObjectId::DeadBodySearch { actor, model } = entry.object else {
            return None;
        };
        let world = &self.loader.as_ref()?.content.actors.world;
        let owner = world.state(player).ok()?;
        let user = world.human(player).ok()?;
        if self.game_inline.get_player() != Some(player)
            || owner.act_state() != ACTSTATE_ACTIVE
            || !owner.alive()
            || !user.alive()
            || user.runtime.dead
            || !on_foot(user)
        {
            return None;
        }
        let base = world.state(actor).ok()?;
        if base.vtable != ActorVtable::Entity
            || base.actor_type() != ACTOR_ENTITY
            || base.frame != Some(model)
            || base.act_state() != ACTSTATE_NONE
            || base.alive()
            || !base.get_dead()
            || entry.frame.is_some()
            || entry.flags != 0
            || !self
                .arena
                .graph
                .frame_is_on(self.resolve_live_actor_frame(actor)?)
                .ok()?
        {
            return None;
        }
        let human = world.human(actor).ok()?;
        let search = human.runtime.using_objects[0]?;
        if human.alive()
            || !human.runtime.dead
            || !on_foot(human)
            || search.flags != entry.flags
            || search.item_id != GAMEITEM_SPECIAL_ACTION
            || search.ammo_loaded != USING_ACTION_SEARCH_DEAD_BODY as u32
        {
            return None;
        }
        // Host selection in EnemyToList order, limited to actual weapons.
        // Leave props and the car item alone. An exhausted body no longer
        // masks another action. mafia-re 2a0d9f5 game/ui/g_m_func.cpp:1846-1860.
        let catalog = self.definition_tables.weapon_catalog().ok()?;
        let inventory = human.inventory().system();
        let (slot, item_id) = inventory.enemy_slots().find_map(|slot| {
            let id = inventory.slot_item(slot)?.id;
            (id > GAMEITEM_SPECIAL_ACTION && catalog.get(id).is_some()).then_some((slot, id))
        })?;
        let record = UsingObjectRecord {
            pos: search.pos,
            radius_sq: search.radius_sq,
            matrix: None,
            flags: search.flags,
            frame: None,
            actor: Some(actor),
            sector: None,
            scripted: false,
            item: GameItem {
                id: search.item_id,
                ammo_loaded: search.ammo_loaded as i32,
                using_object: Some(entry.object),
                ..Default::default()
            },
        };
        Some((
            record,
            BodySearch {
                player,
                actor,
                slot,
                item_id,
            },
        ))
    }

    // The HUD can look up the item in the installation's localized text
    // database. The tick's fallback label also identifies the exact weapon.
    // mafia-re 2a0d9f5 game/ui/g_m_func.cpp:1882-1914.
    pub(crate) fn weapon_pickup_prompt(&self, texts: Option<&dyn HudTextLookup>) -> Option<String> {
        let world = &self.loader.as_ref()?.content.actors.world;
        // A ground item can change from a moving actor to a stationary
        // frame. Resolve the current registration for each HUD read.
        // Only a ground item re-drops a refused transfer (mafia-re
        // 2a0d9f5 game/ui/g_m_func.cpp:2021-2035).
        let (player, item_id, loaded, spare, full_action) = match self.gameplay_tick.pickup_prompt?
        {
            PickupPrompt::Body(offer) => {
                let source = world
                    .human(offer.actor)
                    .ok()?
                    .inventory()
                    .system()
                    .slot_item(offer.slot)?;
                if source.id != offer.item_id {
                    return None;
                }
                (
                    offer.player,
                    source.id,
                    source.ammo_loaded,
                    source.ammo_spare,
                    "Odebrat",
                )
            }
            PickupPrompt::World(player, id) => {
                let record = self.world_item(id)?;
                if record.scripted {
                    return None;
                }
                let source = &record.item;
                (
                    player,
                    source.id,
                    source.ammo_loaded,
                    source.ammo_spare,
                    "Odhodit",
                )
            }
        };
        let catalog = self.definition_tables.weapon_catalog().ok()?;
        let weapon = catalog.get(item_id)?;
        let name = texts
            .and_then(|db| {
                db.lookup_hud_text(weapon.inventory_text_id())
                    .or_else(|| db.lookup_hud_text(weapon.weapon_text_id()))
            })
            .unwrap_or_else(|| weapon.name.trim().to_owned());
        if name.is_empty() {
            return None;
        }
        let inventory = world.human(player).ok()?.inventory().system();
        if weapon.flags & ITEMF_NO_MERGE == 0 {
            let existing = [inventory.right_hand(), inventory.big_weapon()]
                .into_iter()
                .chain(inventory.pockets())
                .find(|item| item.id == item_id);
            if let Some(existing) = existing {
                let room = weapon.spare_max.saturating_sub(existing.ammo_spare as u32);
                let rounds = (loaded as u32).wrapping_add(spare as u32);
                return Some(if rounds == 0 {
                    format!("[E] Odebrat {name} (prázdná)")
                } else if room == 0 {
                    format!("[E] {full_action} {name} (plno)")
                } else {
                    format!("[E] Náboje pro {name} (+{})", rounds.min(room))
                });
            }
            if weapon.flags & ITEMF_BIG == 0
                && !inventory.have_space_for(u32::from(item_id), true, catalog.inventory_defs())
            {
                return Some(format!("[E] {full_action} {name} (plno)"));
            }
        }
        Some(if weapon.shows_inventory_ammo() {
            format!("[E] Sebrat {name} ({loaded} + {spare})")
        } else {
            format!("[E] Sebrat {name}")
        })
    }

    // mafia-re 2a0d9f5 game/actors/C_player.cpp:1330-1348,
    // game/ui/g_m_func.cpp:1861-1877,1994-2012,2021-2035.
    pub(super) fn take_body_weapon(&mut self, choice: BodySearch) -> Result<(), String> {
        let catalog = self
            .definition_tables
            .weapon_catalog()
            .map_err(|e| e.to_string())?;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing body world")?
            .content
            .actors
            .world;
        let (player, body) = world
            .human_pair_mut(choice.player, choice.actor)
            .map_err(|e| format!("body inventory owners: {e:?}"))?;
        let source = body.inventory_mut().system_mut();
        let item = source
            .slot_item_mut(choice.slot)
            .filter(|item| item.id == choice.item_id)
            .ok_or("body item changed during pickup")?;
        let (inventory, displaced) = player.inventory_mut().script_slots_and_drops();
        displaced
            .try_reserve(1)
            .map_err(|_| "body pickup drop storage unavailable")?;
        let first = displaced.len();
        // InsertNew can mutate both slots even on false. PickUp always
        // removes this body slot. Only ground items re-drop a remainder.
        // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1570-1689,1876-1889.
        // Game.exe RVAs 0x208ce0, 0x208e20, REA ev_845bffdcc4659141.
        inventory.insert_new(item, Some(displaced), catalog.inventory_defs());
        let text = self.menu_draw_resources.text_database();
        let notice = if let Some(hud) = self.indicators.as_mut().filter(|_| text.is_loaded()) {
            text.get_text(0xd48 + u32::from(choice.item_id))
                .map(|message| hud.console_add_text(Some(&message), 0xffffff))
        } else {
            Ok(())
        };
        // A failed host notification must never make this transfer replayable.
        source.remove_by_ptr(choice.slot);
        notice?;
        if displaced.len() != first {
            self.drop_player_inventory_items(choice.player, first)?;
        }
        self.gameplay_tick.bind_player_inventory(choice.player);
        self.refresh_player_inventory()
    }
}
