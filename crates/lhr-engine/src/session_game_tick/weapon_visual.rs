//! The player view borrows the live human's model. Only standalone host
//! loadouts without a GameInit rig own a separate creator reference.
#![forbid(unsafe_code)]
use super::*;
use crate::frame_transform::frame_is_shadow_frame;
use crate::mission_load_session::{mission_script_tick::presentation, script_objects};
use crate::model_loading::ModelError;
use crate::original_program::ScriptPresentationWorld;
use crate::weapon_models::{EquippedModel, EquippedWeaponVisualState, WeaponBinding};

#[cfg(test)]
#[path = "weapon_visual/tests.rs"]
mod tests;

// mafia-re 2a0d9f5 ls3df/I3D/frames/I3d_frame.cpp:73-83,104-109 and
// I3d_model.cpp:30-46. The arena requires external registrations to be
// retired before final Release. SetFrameForShadow can have enrolled a
// weapon mesh during the same tick as a box pickup. Only the model's own
// members go through Close, never other props linked to the same hand.
impl ModelArena {
    pub(in crate::mission_load_session) fn retire_weapon_members(
        &mut self,
        model: ModelKey,
    ) -> Result<(), ModelError> {
        let loaded = self.model(model)?;
        // A stopped Close owns its cursor. Its completed prefix may be dead.
        let count = if loaded.closing {
            0
        } else {
            loaded.frames.len()
        };
        for index in 0..count {
            let member = self.model(model)?.frames[index];
            if self.frame(member)?.references == 1
                && frame_is_shadow_frame(self.state(member)?.flags)
            {
                self.delete_frame_from_any_shadow(member)?;
            }
        }
        Ok(())
    }

    pub(in crate::mission_load_session) fn release_weapon_model(
        &mut self,
        model: ModelKey,
    ) -> Result<(), ModelError> {
        let root = model.root();
        self.model(model)?;
        self.link_frame(root, None, 0)?;
        if self.frame(root)?.references == 1 {
            self.retire_weapon_members(model)?;
            if frame_is_shadow_frame(self.state(root)?.flags) {
                self.delete_frame_from_any_shadow(root)?;
            }
        }
        self.destroy_model(model)
    }
}

impl EquippedWeaponVisualState {
    fn clear_attachment(&mut self) {
        self.attachment = None;
        self.weapon_model_frame = None;
        self.attached_item = None;
        self.muzzle_frame = None;
        self.slide_frame = None;
        self.attached_slot = None;
        self.slide_kick_ms = 0;
    }

    pub(in crate::mission_load_session) fn forget_human_weapon(&mut self, actor: ActorReferenceId) {
        if matches!(self.attachment, Some(EquippedModel::Human(binding)) if binding.actor == Some(actor))
        {
            self.clear_attachment();
        }
    }
}

impl MissionLoadSession {
    /// Keep the creator reference reachable if the arena refuses release.
    pub(super) fn detach_equipped_weapon_mesh(&mut self) -> Result<(), String> {
        let visual = &mut self.gameplay_tick.weapon_visual;
        if let Some(EquippedModel::Host(binding)) = visual.attachment {
            let root = FrameKey(binding.primary.root.identity());
            if self.arena.lookup_reference(root) != binding.primary.root {
                return Err("detach equipped weapon: foreign model".into());
            }
            self.arena
                .release_weapon_model(ModelKey(root))
                .map_err(|error| format!("detach equipped weapon: {error:?}"))?;
        }
        visual.clear_attachment();
        Ok(())
    }

    pub(super) fn refresh_human_weapon_model(
        &mut self,
        actor: ActorReferenceId,
        force: bool,
    ) -> Result<(), String> {
        let actors = &mut self
            .loader
            .as_mut()
            .ok_or("missing weapon owner world")?
            .content
            .actors
            .world;
        if actors
            .human(actor)
            .map_err(|why| format!("weapon owner: {why:?}"))?
            .runtime
            .weapon_model
            .is_none()
        {
            return Ok(());
        }
        let view = ScriptPresentationWorld {
            actors,
            arena: &mut self.arena,
            scene: self.scene.ok_or("missing weapon scene")?,
        };
        script_objects::borrow_objects!(self).sync_human_weapon_model(
            view,
            &mut presentation::borrow_presentation!(self),
            &self.game_inline,
            actor,
            force,
        )
    }

    pub(in crate::mission_load_session) fn refresh_gun_shop_weapon_model(
        &mut self,
        player: ActorReferenceId,
    ) -> Result<(), String> {
        if self.game_inline.get_player() != Some(player) {
            return Err("gun shop player changed before model refresh".into());
        }
        self.gameplay_tick.bind_player_inventory(player);
        self.refresh_inventory_visual(true)
    }

    /// The script pass runs after combat. Publish its final hand before
    /// returning the frame, including a change made while controls are locked.
    pub(super) fn refresh_player_inventory(&mut self) -> Result<(), String> {
        self.refresh_inventory_visual(false)
    }

    fn refresh_inventory_visual(&mut self, force: bool) -> Result<(), String> {
        let Some(player) = self.gameplay_tick.weapon_visual.inventory_owner else {
            return Ok(());
        };
        self.project_player_inventory()?;
        let frame = self.resolve_live_actor_frame(player);
        let refresh = |session: &mut Self| session.show_hand_item(frame, force);
        if crate::native_precision::current_precision().is_some() {
            refresh(self)
        } else {
            Pc24PrecisionState::run_owner(self, |s| &mut s.precision, refresh)
        }
    }

    fn ensure_weapon_models(&mut self) {
        let visual = &mut self.gameplay_tick.weapon_visual;
        if visual.items_loaded {
            return;
        }
        visual.items_loaded = true;
        if let Ok(Some(bytes)) = self.installation.read_optional("tables/predmety.def") {
            visual.items = weapon_models::parse_predmety_def(&bytes);
        }
    }

    fn weapon_child(&self, model: FrameKey, name: &[u8]) -> Option<FrameKey> {
        find_child_frame(&self.arena, model, Some(name), ENUMF_ALL, MAX_LOOKUP_VISITS)
            .ok()
            .flatten()
    }

    /// Keep a failed candidate unlinked. Failed partial decodes can still
    /// contain shared resources owned by the model arena.
    fn open_hand_model(
        &mut self,
        candidates: &[String],
        hand: FrameKey,
    ) -> Result<Option<FrameKey>, String> {
        for candidate in candidates {
            if self
                .installation
                .read_optional(candidate)
                .map_err(|e| e.to_string())?
                .is_none()
            {
                continue;
            }
            let model = self
                .arena
                .create_model()
                .map_err(|e| format!("weapon model: {e:?}"))?;
            let frame = model.root();
            let input = weapon_open_input_name(candidate);
            if let Err(mut failure) =
                self.arena
                    .open_original_static_model(model, &self.installation, &input)
            {
                let _ = self
                    .arena
                    .transfer_shared_model_content(&mut failure.partial);
                let _ = self.arena.close(model);
                let _ = self.arena.release(frame);
                continue;
            }
            let link = (|| -> Result<(), String> {
                self.arena
                    .link_frame(frame, Some(hand), 0)
                    .map_err(|e| format!("attach weapon: {e:?}"))?;
                self.arena
                    .set_frame_position(frame, [0.0; 3])
                    .map_err(|e| format!("weapon pose: {e:?}"))?;
                self.arena
                    .set_frame_direction(frame, [0.0, 0.0, 1.0], 0.0)
                    .map_err(|e| format!("weapon direction: {e:?}"))?;
                self.arena
                    .set_frame_on(frame, 1)
                    .map_err(|e| format!("show weapon: {e:?}"))?;
                self.arena
                    .update_frame(frame)
                    .map_err(|e| format!("weapon update: {e:?}"))?;
                Ok(())
            })();
            if let Err(error) = link {
                let _ = self.arena.link_frame(frame, None, 0);
                let _ = self.arena.close(model);
                let _ = self.arena.release(frame);
                return Err(error);
            }
            return Ok(Some(frame));
        }
        Ok(None)
    }

    fn publish_hand_model(&mut self, attachment: EquippedModel, muzzle: Option<FrameKey>) {
        let binding = match attachment {
            EquippedModel::Human(binding) | EquippedModel::Host(binding) => binding,
        };
        let model = FrameKey(binding.primary.root.identity());
        let id = binding.item;
        let weapons = &self.gameplay_tick.weapons;
        let slot = if self.gameplay_tick.weapon_visual.inventory_owner.is_some() {
            weapons
                .inventory_items
                .iter()
                .position(|&item| item == Some(id))
        } else {
            weapons
                .slot_item_ids
                .iter()
                .position(|&slot_id| slot_id == id)
                .or_else(|| {
                    (0..weapons.slots.len()).find(|&slot| {
                        weapon_models::weapon_slot_to_gameitem_id(slot) == usize::from(id)
                    })
                })
        };
        let slide = if usize::from(id) == weapon_models::GAMEITEM_COLT_1911 {
            self.weapon_child(model, weapon_models::COLT_1911_SLIDE_FRAME_NAME.as_bytes())
        } else {
            None
        };
        let visual = &mut self.gameplay_tick.weapon_visual;
        if visual.attachment != Some(attachment) {
            visual.slide_kick_ms = 0;
        }
        visual.attachment = Some(attachment);
        visual.attached_item = Some(id);
        visual.attached_slot = slot;
        visual.weapon_model_frame = Some(model);
        visual.muzzle_frame = muzzle;
        visual.slide_frame = slide;
    }

    fn show_human_weapon(
        &mut self,
        actor: ActorReferenceId,
        hidden: bool,
        force: bool,
    ) -> Result<(), String> {
        if matches!(
            self.gameplay_tick.weapon_visual.attachment,
            Some(EquippedModel::Host(_))
        ) {
            self.detach_equipped_weapon_mesh()?;
        }
        self.refresh_human_weapon_model(actor, force)?;
        let human = self
            .loader
            .as_ref()
            .ok_or("missing player weapon world")?
            .content
            .actors
            .world
            .human(actor)
            .map_err(|e| format!("player weapon: {e:?}"))?;
        let rig = &human.runtime;
        let Some(model) = rig.weapon_model else {
            return self.detach_equipped_weapon_mesh();
        };
        self.arena
            .set_frame_on(model.root(), u32::from(!hidden))
            .map_err(|e| format!("show player weapon: {e:?}"))?;
        let Some(binding) = rig
            .weapon_binding
            .filter(|binding| !hidden && binding.item != 0 && binding.primary.parent.is_some())
        else {
            return self.detach_equipped_weapon_mesh();
        };
        self.arena
            .update_frame(model.root())
            .map_err(|e| format!("equipped model: {e:?}"))?;
        self.publish_hand_model(EquippedModel::Human(binding), rig.shot_frame);
        Ok(())
    }

    fn show_hand_item(
        &mut self,
        player_frame: Option<FrameKey>,
        force: bool,
    ) -> Result<(), String> {
        let gt = &self.gameplay_tick;
        let owner = gt.weapon_visual.inventory_owner;
        if owner.is_some() && self.game_inline.get_player() != owner {
            return Err("equipped inventory no longer belongs to the current player".into());
        }
        let actor = owner.or_else(|| self.resolve_gameplay_player_actor());
        let mut hidden = gt.in_car.is_some() || gt.in_tram.is_some();
        let use_human_inventory = owner.is_some() || !self.uses_host_weapons();
        if let (Some(actor), Some(loader)) = (actor, &self.loader) {
            if let Ok(human) = loader.content.actors.world.human(actor) {
                hidden |= human.holster_requires_carry_drop();
                if use_human_inventory
                    && (human.runtime.weapon_model.is_some() || human.runtime.game_init_entered)
                {
                    return self.show_human_weapon(actor, hidden, force);
                }
            }
        }

        // Standalone hosts can have a player frame but no human GameInit.
        // Never substitute a camera or a quick-slot model for an owned hand.
        let (carrier, item) = if let Some(owner) = owner {
            (
                self.resolve_live_actor_frame(owner),
                self.player_hand_weapon()
                    .filter(|weapon| weapon.model_path.is_some() && weapon.item_id != 0)
                    .map(|weapon| weapon.item_id),
            )
        } else {
            let weapons = &gt.weapons;
            let drawn = !weapons.holstered
                && !(weapons.active().is_throwable && weapons.active().loaded == 0);
            let id = weapons.active_item_id();
            (player_frame, drawn.then_some(id))
        };
        if owner.is_none() {
            self.ensure_weapon_models();
        }
        let (Some(carrier), Some(item)) = (carrier, item.filter(|_| !hidden)) else {
            return self.detach_equipped_weapon_mesh();
        };
        let hand = self
            .arena
            .weapon_hand(carrier, false)?
            .or_else(|| self.weapon_child(carrier, b"Rhand"))
            .unwrap_or(carrier);
        if let Some(EquippedModel::Host(previous)) = self.gameplay_tick.weapon_visual.attachment {
            let root = FrameKey(previous.primary.root.identity());
            if !force
                && previous.primary.parent == Some(self.arena.lookup_reference(hand))
                && previous
                    == WeaponBinding::observe(
                        &self.arena,
                        actor,
                        carrier,
                        ModelKey(root),
                        None,
                        item,
                    )?
            {
                return self
                    .arena
                    .update_frame(root)
                    .map_err(|e| format!("equipped model: {e:?}"));
            }
        }
        self.detach_equipped_weapon_mesh()?;
        let candidates = if owner.is_some() {
            self.player_hand_weapon()
                .and_then(|weapon| weapon.model_path.clone())
                .into_iter()
                .collect()
        } else {
            let mut list: Vec<String> = Vec::new();
            let item_usize = usize::from(item);
            let items = &self.gameplay_tick.weapon_visual.items;
            let entry = items
                .get(item_usize)
                .filter(|e| e.id == item_usize)
                .or_else(|| items.iter().find(|e| e.id == item_usize))
                .or_else(|| items.get(item_usize));
            if let Some(entry) = entry {
                if let Some(path) = weapon_models::normalize_model_asset_path(&entry.model_name) {
                    if !list.iter().any(|c| c.eq_ignore_ascii_case(&path)) {
                        list.push(path);
                    }
                }
            }
            if let Some(spec) = crate::combat_gameplay::mafia_weapon_spec(item) {
                if let Some(path) = weapon_models::normalize_model_asset_path(spec.model_4ds) {
                    if !list.iter().any(|c| c.eq_ignore_ascii_case(&path)) {
                        list.push(path);
                    }
                }
            }
            if item_usize
                == weapon_models::weapon_slot_to_gameitem_id(self.gameplay_tick.weapons.active_slot)
            {
                for fallback in weapon_models::resolve_weapon_model_candidates(
                    items,
                    self.gameplay_tick.weapons.active_slot,
                ) {
                    if !list.iter().any(|c| c.eq_ignore_ascii_case(&fallback)) {
                        list.push(fallback);
                    }
                }
            }
            list
        };
        let Some(root) = self.open_hand_model(&candidates, hand)? else {
            return Ok(());
        };
        let binding =
            WeaponBinding::observe(&self.arena, actor, carrier, ModelKey(root), None, item)?;
        self.publish_hand_model(
            EquippedModel::Host(binding),
            self.weapon_child(root, b"muzzle"),
        );
        Ok(())
    }

    pub(super) fn sync_equipped_weapon_mesh(
        &mut self,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        colt_shot_fired: bool,
    ) -> Result<(), String> {
        self.show_hand_item(player_frame, false)?;
        if colt_shot_fired
            && self.gameplay_tick.weapon_visual.attached_item
                == Some(weapon_models::GAMEITEM_COLT_1911 as u16)
        {
            self.gameplay_tick.weapon_visual.slide_kick_ms = 120;
        } else {
            self.gameplay_tick.weapon_visual.slide_kick_ms = self
                .gameplay_tick
                .weapon_visual
                .slide_kick_ms
                .saturating_sub(dt_ms);
        }

        if let Some(slide) = self.gameplay_tick.weapon_visual.slide_frame {
            if self.arena.frame(slide).is_ok() {
                let offset_z = self.gameplay_tick.weapon_visual.slide_offset_z();
                let _ = self.arena.set_frame_position(slide, [0.0, 0.0, offset_z]);
                let _ = self.arena.update_frame(slide);
            }
        }
        Ok(())
    }
}
