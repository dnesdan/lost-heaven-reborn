//! The host's E action chooses one registered pickup. Its ammunition,
//! displacement and lifetime transitions use the live gameplay owners.
#![forbid(unsafe_code)]

use super::*;
use crate::human_actor::{GAMEITEM_COLT_DETECTIVE, GAMEITEM_MOSIN_NAGANT};
use crate::mission_load_session::game_tick::script_vehicle::borrow_vehicles;
use crate::player_pumper_using::{SOUND_PICK_UP_ITEM, SOUND_PICK_UP_WEAPON};

impl MissionLoadSession {
    // The host chooses the first eligible item; it does not implement the
    // multi-choice GM_ItemPickUp UI. Both the single-item and clicked-item
    // paths have the same Take effects. mafia-re 2a0d9f5
    // game/ui/g_m_func.cpp:242,1861-1877,1994-2012,2021-2031.
    pub(in crate::mission_load_session) fn pick_up_world_item(
        &mut self,
        player: ActorReferenceId,
        id: UsingObjectId,
    ) -> Result<(), String> {
        if self.world_items.interrupted.is_some() {
            return Err("interrupted world item pickup".into());
        }
        let source = self.world_item(id).ok_or("stale pickup item")?.item;
        if source.id == crate::using_object::GAMEITEM_SPECIAL_ACTION {
            return Err("pickup text action requires its action owner".into());
        }
        let items = self
            .definition_tables
            .script_inventory_items()
            .ok_or("pickup item definitions unavailable")?;
        if usize::from(source.id) >= items.len() {
            return Err(format!("pickup item {} outside the item table", source.id));
        }
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("pickup world unavailable")?
            .content
            .actors
            .world;
        world
            .player(player)
            .map_err(|e| format!("pickup player: {e:?}"))?;
        let owner = world
            .human_mut(player)
            .map_err(|e| format!("pickup human: {e:?}"))?;
        let (slots, displaced) = owner.inventory_mut().script_slots_and_drops();
        let first = displaced.len();
        displaced
            .try_reserve(2)
            .map_err(|_| "pickup drop storage unavailable")?;
        // Never retain an opaque world pointer in an inventory slot. The
        // live registration stays authoritative until the Take effect.
        let mut item =
            GameItem::from_weapon_parts(source.id, source.ammo_loaded, source.ammo_spare);
        item.clip_out = source.clip_out;
        // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1624-1689 (92.99%),
        // GAME 0x608e20, REA/Ghidra
        // ev_39957ce0b719bb8fa61934d3d4eae65584e6578bbdb1756d65ff991485375736.
        // InsertFree at :1593-1619 (93.85%), GAME 0x608ce0, verified by
        // ev_3735c66af88683ee4ace5b235c1d405c048e8a476325c48a484fbe4fdda32023.
        // On a partial transfer InsertNew mutates the argument. Drop its
        // remaining rounds, never a second copy of the full world item.
        if !slots.insert_new(&mut item, Some(displaced), &items) {
            displaced.push(item);
        }
        let drop_items = displaced.len() != first;
        self.world_items.interrupted = Some(ItemOperation::Transferred(id));
        if let Some(hud) = &mut self.indicators {
            let text = self.menu_draw_resources.text_database();
            if text.is_loaded() {
                let message = text.get_text(0xd48 + u32::from(source.id))?;
                hud.console_add_text(Some(&message), 0xffffff);
            }
        }
        // mafia-re 2a0d9f5 game/actors/C_player.cpp:1288-1321.
        // PickObject itself is folded empty (game/actors/C_human.cpp:9331-9334).
        self.world_items.interrupted = None;
        match id {
            UsingObjectId::ItemFrame(_) => self.release_item_frame(id)?,
            UsingObjectId::DroppedWeapon(actor) => self.retire_dropped_weapon(actor, false)?,
            _ => return Err("foreign pickup owner".into()),
        }
        let table_id = match source.id {
            GAMEITEM_COLT_DETECTIVE..=GAMEITEM_MOSIN_NAGANT => SOUND_PICK_UP_WEAPON,
            _ => SOUND_PICK_UP_ITEM,
        };
        let scene = self.scene_reference().ok_or("pickup scene unavailable")?;
        let live_scene = scene_key(&self.arena, scene)?;
        let content = &mut self
            .loader
            .as_mut()
            .ok_or("pickup owner unavailable")?
            .content;
        let frame = content
            .actors
            .world
            .state(player)
            .map_err(|e| format!("pickup player: {e:?}"))?
            .frame
            .ok_or("pickup player frame missing")?;
        let mut presentation = presentation::borrow_presentation!(self);
        presentation.play_pickup_sound(
            &mut self.arena,
            live_scene,
            &mut self.game_inline,
            frame,
            table_id,
        )?;
        if drop_items {
            let (actors, factory) = content.script_actor_owners();
            let object = ScriptObjectWorld {
                view: ScriptPresentationWorld {
                    actors,
                    arena: &mut self.arena,
                    scene,
                },
                lists: Some(&mut self.actor_lists),
                factory,
            };
            let mut owners = crate::mission_load_session::script_objects::borrow_objects!(self);
            owners.drop_inventory_items(
                object,
                &mut borrow_vehicles!(self),
                &mut presentation,
                &mut self.game_inline,
                self.indicators.as_mut(),
                player,
                first,
            )?;
        }
        // The current host refreshes the hand model during the same
        // gameplay pass. It must read this inventory, not a quick-slot copy.
        self.gameplay_tick.weapon_visual.inventory_owner = Some(player);
        Ok(())
    }
}
