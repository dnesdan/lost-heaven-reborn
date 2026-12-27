//! Synchronous handoff from G_Inventory or a hand model to C_drop_in_weapon.
//! A weapon transfers to a stationary pickup. A box returns to the game.
#![forbid(unsafe_code)]

use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::actor_world::{
    debustize_frame, no_shadow_frame, ActorWorldError, TemporaryBoxKind, ACTSTATE_INACTIVE,
    ACTSTATE_NONE,
};
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::game_housekeeping::{rnd_mod, LightnessFrameQuery};
use crate::human_actor::{
    clip_hidden_without_mag, colt_slide_recoil_shift, drop_out_items_gate, DroppedWeaponSpawn,
};
use crate::indicators::{IndicatorsState, INDF_THIEF};
use crate::ph_thing_state::ThingBox;

pub(super) struct PhysicalDrop {
    pub root: FrameKey,
    pub item: GameItem,
    pub body: ThingBox,
    pub hit_sound: Option<i32>,
}

fn actor_error(error: ActorWorldError) -> String {
    format!("DropOutItems actor: {error:?}")
}

// mafia-re 2a0d9f5 game/actors/C_human.cpp:6215-6231,9711-9720,10112-10124.
// Use the original magazine/loaded state even if the record is subsequently
// clamped to the item definition's ammunition limits.
fn place_weapon(
    arena: &mut ModelArena,
    scene: SceneKey,
    root: FrameKey,
    spawn: &DroppedWeaponSpawn<&[u8]>,
) -> Result<(), String> {
    arena
        .set_frame_position(root, spawn.pos)
        .map_err(frame_error)?;
    arena
        .set_frame_direction(root, spawn.dir, 0.0)
        .map_err(frame_error)?;
    arena
        .graph
        .assign_scale(root, spawn.scale)
        .map_err(frame_error)?;
    arena.update_frame(root).map_err(frame_error)?;
    let position = arena.frame_world_position(root).map_err(frame_error)?;
    arena
        .set_frame_sector_pos(scene, root, position)
        .map_err(frame_error)?;
    let id = i32::from(spawn.item.id);
    if spawn.fake_weapon_effect {
        if let Some(pos) = colt_slide_recoil_shift(id, true) {
            if let Some(slide) =
                find_child_frame(arena, root, Some(b"zaver1"), 0xffff, MAX_LOOKUP_VISITS)
                    .map_err(frame_error)?
            {
                arena.set_frame_position(slide, pos).map_err(frame_error)?;
                arena.update_frame(slide).map_err(frame_error)?;
            }
        }
    }
    if spawn.bez_zasobniku_effect && (9..=10).contains(&id) {
        if let Some(clip) = find_child_frame(arena, root, Some(b"clip"), 0xffff, MAX_LOOKUP_VISITS)
            .map_err(frame_error)?
        {
            if clip_hidden_without_mag(id, true, arena.visual_type(clip).is_some()) {
                arena.set_frame_on(clip, 0).map_err(frame_error)?;
            }
        }
    }
    Ok(())
}

impl ObjectOwners<'_> {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:6191-6300 (84.87%).
    // GAME 0x57faa0, REA/Ghidra
    // ev_2fba687cad88d7b94651e0c61d7f951cefbdf7625b661a2d8610c2434933380b.
    // The vector belongs to this call only. The VM retains the still-pending
    // prefix on a host error, but never submits it to a later command.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session::script_objects) fn drop_inventory_items(
        &mut self,
        mut object: ScriptObjectWorld<'_>,
        vehicles: &mut ScriptVehicleOwners<'_>,
        presentation: &mut PresentationOwners<'_>,
        game: &mut GameInlineState,
        indicators: Option<&mut IndicatorsState>,
        human: ActorReferenceId,
        first: usize,
    ) -> Result<(), String> {
        let owner = object.view.actors.human_mut(human).map_err(actor_error)?;
        let count = owner
            .inventory()
            .pending_script_drops()
            .len()
            .checked_sub(first)
            .ok_or("DropOutItems stale inventory range")?;
        if !drop_out_items_gate(
            owner.runtime.right_hand.is_some(),
            owner.runtime.left_hand.is_some(),
            count,
        ) {
            // Callers discard the local vector even when DropOutItems
            // returns false for a missing hand, before changing idle time.
            owner.inventory_mut().discard_script_drops_from(first);
            return Ok(());
        }
        if self.world_items.interrupted.is_some() {
            return Err("DropOutItems interrupted world item owner".into());
        }
        let raw = game
            .random_source()
            .next_raw()
            .ok_or("DropOutItems random source expired")?;
        owner.begin_item_drop(rnd_mod(raw, 5000) as u32);
        if game.get_player() == Some(human) {
            if let Some(hud) = indicators {
                hud.remove_flags(INDF_THIEF);
            }
        }
        for _ in 0..count {
            let item = *object
                .view
                .actors
                .human(human)
                .map_err(actor_error)?
                .inventory()
                .pending_script_drops()
                .last()
                .ok_or("DropOutItems missing tail")?;
            self.drop_one(&mut object, vehicles, presentation, game, human, item)?;
            object
                .view
                .actors
                .human_mut(human)
                .map_err(actor_error)?
                .inventory_mut()
                .finish_script_drop();
        }
        Ok(())
    }

    fn drop_one(
        &mut self,
        object: &mut ScriptObjectWorld<'_>,
        vehicles: &mut ScriptVehicleOwners<'_>,
        presentation: &mut PresentationOwners<'_>,
        game: &mut GameInlineState,
        human: ActorReferenceId,
        item: GameItem,
    ) -> Result<(), String> {
        if self.definitions.interrupted() {
            return Err("DropOutItems interrupted item table".into());
        }
        // Do_WeaponDrop submits even an empty hand (mafia-re 2a0d9f5
        // game/actors/C_human.cpp:7639-7649). In sessions without an item
        // table it has no model. Keep the idle draw above, and leave the
        // separate carried-box path, which already owns a frame, alone.
        if item.id == 0 && self.definitions.item_count() == 0 {
            return Ok(());
        }
        let def = self
            .definitions
            .item_def(usize::from(item.id))
            .ok_or_else(|| format!("DropOutItems missing item definition {}", item.id))?;
        if def.model.is_empty() {
            return Ok(());
        }
        if item.id == 0 {
            return Err("DropOutItems box placement owner unavailable".into());
        }
        let arena = &mut *object.view.arena;
        let world = &mut *object.view.actors;
        let scene = scene_key(arena, object.view.scene)?;
        let model = presentation
            .driver
            .create_model_frame(arena, presentation.resources, scene)
            .map_err(frame_error)?;
        let root = model.root();
        let prepared = (|| -> Result<Option<PhysicalDrop>, String> {
            // Pass the definition bytes to the model cache's normal path
            // admission. A failed HRESULT skips just this item.
            let hr = presentation
                .caches
                .open_static_model(
                    arena,
                    presentation.installation,
                    model,
                    &def.model,
                    presentation.cache_memory,
                )
                .map_err(|e| format!("DropOutItems model cache: {e:?}"))?;
            if hr != 0 {
                return Ok(None);
            }
            debustize_frame(arena, Some(root))?;
            no_shadow_frame(arena, Some(root))?;
            let owner = world.human(human).map_err(actor_error)?;
            let pos = if owner.crouching() {
                let frame = world
                    .state(human)
                    .map_err(actor_error)?
                    .frame
                    .ok_or("DropOutItems missing human frame")?;
                let key = live_frame_key(arena, frame)?;
                let [x, y, z] = arena.frame_world_position(key).map_err(frame_error)?;
                [x, add(y, 0.6), z]
            } else {
                let hand = owner
                    .runtime
                    .right_hand
                    .ok_or("DropOutItems lost right hand")?;
                arena.frame_world_position(hand).map_err(frame_error)?
            };
            let limits = (item.id > 1).then_some((def.ammo_max, def.spare_max));
            let spawn = owner.dropped_weapon(item, def.model.as_slice(), pos, limits);
            place_weapon(arena, scene, root, &spawn)?;
            Ok(Some(PhysicalDrop {
                root,
                item: spawn.item,
                body: ThingBox {
                    weight: spawn.weight,
                    velocity: spawn.velocity,
                    friction: spawn.friction,
                },
                hit_sound: Some(spawn.hit_sound),
            }))
        })();
        let publication = match prepared {
            Ok(Some(drop)) => self.publish_drop(object, vehicles, presentation, game, scene, drop),
            Ok(None) => Ok(false),
            Err(error) => Err(error),
        };
        if matches!(publication, Ok(true)) {
            return Ok(());
        }
        match (publication, release_model(object.view.arena, root)) {
            (Err(error), Err(cleanup)) => Err(format!("{error}, cleanup: {cleanup}")),
            (Err(error), _) => Err(error),
            (Ok(_), result) => result,
        }
    }

    // The caller owns the prepared frame until publication. Init can decline
    // an occupied frame, in which case only the new actor is ours to release.
    pub(super) fn publish_drop(
        &mut self,
        object: &mut ScriptObjectWorld<'_>,
        vehicles: &mut ScriptVehicleOwners<'_>,
        presentation: &mut PresentationOwners<'_>,
        game: &mut GameInlineState,
        scene: SceneKey,
        drop: PhysicalDrop,
    ) -> Result<bool, String> {
        let arena = &mut *object.view.arena;
        let world = &mut *object.view.actors;
        let factory = object
            .factory
            .as_deref_mut()
            .ok_or("DropOutItems factory unavailable")?;
        let actor = factory.new_temporary_box(world, TemporaryBoxKind::DroppedWeapon)?;
        let publication = (|| -> Result<bool, String> {
            let frame = arena.lookup_reference(drop.root);
            if !world
                .init(
                    actor,
                    Some(frame),
                    &mut ModelActorFrames::borrow(arena, true),
                )
                .map_err(actor_error)?
            {
                return Ok(false);
            }
            // mafia-re 2a0d9f5 game/mission/game.cpp:2452-2465 and
            // game/actors/C_drop_in_weapon.cpp:109-126.
            world.init_temporary_box(
                arena,
                scene,
                actor,
                drop.body,
                drop.hit_sound,
                vehicles.collision,
                &mut |arena| physics::create_box_sound(presentation, arena, scene),
                game.act_state_changed_mut(),
            )?;
            let record = item_record(arena, drop.root, Some(actor), false, drop.item)?;
            let lists = object
                .lists
                .as_deref_mut()
                .ok_or("DropOutItems actor lists unavailable")?;
            // A carried box inherits the actor's direction. InitBox may
            // already have put a stationary drop to sleep.
            let state = world.actor_act_state_word(actor).map_err(actor_error)?;
            self.world_items.register(vehicles.using_objects, record);
            match state {
                ACTSTATE_ACTIVE => lists.active_actors.push(actor),
                ACTSTATE_INACTIVE => lists.inactive_actors.push(actor),
                _ => {}
            }
            self.physics.temporary.push(actor);
            Ok(true)
        })();
        if matches!(publication, Ok(true)) {
            return publication;
        }
        // Unpublished allocations belong to this call. On a host failure
        // unwind only the acquired resources, including a partial DynInsert.
        let cleanup = (|| -> Result<(), String> {
            world.release_public_physics(actor, arena, vehicles.collision)?;
            world
                .delete_public_physics(actor, &mut ModelActorFrames::borrow(arena, true), factory)
                .map_err(actor_error)
        })();
        match (publication, cleanup) {
            (Err(error), Err(cleanup)) => Err(format!("{error}, cleanup: {cleanup}")),
            (_, Err(error)) => Err(error),
            (result, Ok(())) => result,
        }
    }
}

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.cpp:33-38. The base
    // Update returns immediately for a zero time step. The derived position
    // read still runs, including after a motion-induced act-state change.
    pub(in crate::mission_load_session::script_objects) fn update_weapon_item(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let id = UsingObjectId::DroppedWeapon(actor);
        let reference = self
            .live_item_owner(id)
            .and_then(|record| record.frame)
            .ok_or("missing C_drop_in_weapon registration")?;
        let key = live_frame_key(&self.arena, reference)?;
        let mut pos = self.arena.frame_world_position(key).map_err(frame_error)?;
        pos[1] = add(pos[1], 0.4);
        self.world_items
            .records
            .iter_mut()
            .find(|r| record_owner(r) == Some(id))
            .ok_or("lost C_drop_in_weapon registration")?
            .pos = pos;
        let state = self
            .loader
            .as_ref()
            .ok_or("missing weapon actor owner")?
            .content
            .actors
            .world
            .actor_act_state_word(actor)
            .map_err(actor_error)?;
        match state {
            ACTSTATE_ACTIVE => Ok(()),
            ACTSTATE_INACTIVE => self.retire_dropped_weapon(actor, true),
            ACTSTATE_NONE => self.retire_dropped_weapon(actor, false),
            _ => Err(format!("unsupported C_drop_in_weapon state {state}")),
        }
    }

    // mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.cpp:52-90,131-145.
    // The host removes this temporary actor synchronously. A resting weapon
    // keeps the very same model and item. Pickup or disposal frees both.
    pub(super) fn retire_dropped_weapon(
        &mut self,
        actor: ActorReferenceId,
        at_rest: bool,
    ) -> Result<(), String> {
        let id = UsingObjectId::DroppedWeapon(actor);
        if self.world_items.interrupted.is_some() {
            return Err("interrupted C_drop_in_weapon".into());
        }
        let index = self
            .script_physics
            .temporary
            .iter()
            .rposition(|&a| a == actor)
            .ok_or("unlisted C_drop_in_weapon")?;
        let reference = self
            .live_item_owner(id)
            .and_then(|r| r.frame)
            .ok_or("stale C_drop_in_weapon")?;
        let frame = live_frame_key(&self.arena, reference)?;
        let content = &mut self
            .loader
            .as_mut()
            .ok_or("missing weapon actor owner")?
            .content;
        self.world_items.interrupted = Some(ItemOperation::Releasing(id));
        let world = &mut content.actors.world;
        world.invalidate_weapon_links(actor)?;
        self.actor_lists.remove_actor(actor);
        // mafia-re 2a0d9f5 game/mission/game.cpp:2536-2554.
        self.script_physics.temporary.swap_remove(index);
        // A preceding ClearObjects may already have unlisted this actor.
        self.using_object.del_object(id)?;
        let mut record = self.world_items.take_record(id)?;
        world
            .set_actor_act_state(
                actor,
                ACTSTATE_NONE,
                Some(self.game_inline.act_state_changed_mut()),
            )
            .map_err(actor_error)?;
        world.release_public_physics(actor, &mut self.arena, &mut self.collision)?;
        content.delete_temporary_box(&mut self.arena, actor)?;
        if record.item.id == 0 {
            // No pickup owns this frame. Once the drop actor has cleared
            // its frame slot, a resting box goes to the placement owner.
            self.world_items.interrupted = None;
            if at_rest {
                self.place_dropped_box(reference, record.item.ammo_loaded)?;
            }
            return Ok(());
        }
        if at_rest {
            record.pos = self
                .arena
                .frame_world_position(frame)
                .map_err(frame_error)?;
            record.pos[1] = add(record.pos[1], 0.4);
            record.item.using_object = Some(UsingObjectId::ItemFrame(reference));
            record.actor = None;
            record.flags = USINGF_DELETE | USINGF_FRAME;
            self.world_items.register(&mut self.using_object, record);
        } else {
            release_model(&mut self.arena, frame)?;
        }
        self.world_items.interrupted = None;
        Ok(())
    }
}
