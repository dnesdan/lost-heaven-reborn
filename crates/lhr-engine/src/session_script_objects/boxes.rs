//! C_game's script placements. The ordered game lists borrow world allocations.
//! Collision queries and special actions resolve those same allocations.
#![forbid(unsafe_code)]

use super::*;
use crate::actor_world::{
    debustize_frame, door_sphere_radius, get_frame_actor, live_frame_key, set_frame_actor,
    ActorSource, ActorVtable, ACTSTATE_INACTIVE, ACTSTATE_NONE,
};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::FrameKey;
use crate::game_actor_lists::GameActorLists;
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, GameCollision,
    DYNCOLLF_BOX, DYNCOLL_OBB,
};
use crate::game_housekeeping::{
    BoxDestRef, BoxPlacementRef, BoxPlacementTemp, GameInitLists, LiveBoxPlacement,
};
use crate::game_mission_world::{BOXID_NONE, USING_ACTION_DROP_BOX, USING_ACTION_PICK_UP_BOX};
use crate::human_actor::{HumanCarriedFrame, ACTOR_CAR};
use crate::native_precision::{add, mul, sub};
use crate::original_program::ScriptBoxCommand;
use crate::using_object::{
    GameItem, UsingObjectEntry, UsingObjectId, UsingObjectRecord, UsingObjects,
    GAMEITEM_SPECIAL_ACTION,
};

#[path = "boxes/interaction.rs"]
mod interaction;

struct Placements<'a> {
    world: &'a mut ActorWorld,
    arena: &'a mut ModelArena,
    lists: &'a mut GameInitLists,
    actors: Option<&'a mut GameActorLists>,
    game: &'a mut GameInlineState,
    collision: &'a mut GameCollision,
    using: &'a mut UsingObjects,
}

fn error(e: impl std::fmt::Debug) -> String {
    format!("box placement: {e:?}")
}

fn action(
    object: UsingObjectId,
    frame: FrameReferenceId,
    pos: [f32; 3],
    radius_sq: f32,
    code: i32,
) -> UsingObjectRecord {
    UsingObjectRecord {
        pos,
        radius_sq,
        matrix: None,
        flags: 0,
        frame: Some(frame),
        actor: None,
        sector: None,
        scripted: false,
        item: GameItem {
            id: GAMEITEM_SPECIAL_ACTION,
            ammo_loaded: code,
            using_object: Some(object),
            ..Default::default()
        },
    }
}

impl Placements<'_> {
    fn placement(&self, key: BoxPlacementRef) -> Result<&LiveBoxPlacement, String> {
        live_frame_key(self.arena, key.frame())?;
        self.world
            .placed_boxes
            .get(&key)
            .ok_or_else(|| "expired box placement".into())
    }

    fn actor_above(
        &self,
        mut cursor: Option<FrameKey>,
    ) -> Result<Option<ActorReferenceId>, String> {
        for _ in 0..MAX_LOOKUP_VISITS {
            let Some(frame) = cursor else { return Ok(None) };
            if let Some(slot) = get_frame_actor(self.arena, frame)? {
                if let Some(actor) = self.arena.actor_data_record(slot).map_err(error)? {
                    self.world.actor_type_word(actor).map_err(error)?;
                    return Ok(Some(actor));
                }
            }
            cursor = self.arena.links(frame).map_err(error)?.parent;
        }
        Err("cycle in box frame hierarchy".into())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:2467-2493,5033-5052.
    // The box is independent of the old actor immediately. Its destruction
    // must wait for the VM, which may be borrowing that actor's program.
    fn detach_actor(&mut self, frame: FrameKey) -> Result<(), String> {
        let Some(slot) = get_frame_actor(self.arena, frame)? else {
            return Ok(());
        };
        let Some(actor) = self.arena.actor_data_record(slot).map_err(error)? else {
            return Ok(());
        };
        let base = self.world.state(actor).map_err(error)?;
        if self
            .world
            .source(ActorSource::Primary)
            .contains(&Some(actor))
        {
            if !matches!(base.vtable, ActorVtable::Base | ActorVtable::Detector) {
                return Err(format!("unsupported box frame actor {:?}", base.vtable));
            }
            if self.actors.is_none() {
                return Err("box placement requires game actor lists".into());
            }
        }
        if !self.world.unload_actor(Some(actor)) {
            return Ok(());
        }
        self.arena
            .set_actor_data_record(slot, None)
            .map_err(error)?;
        set_frame_actor(self.arena, frame, Some(slot))?;
        let actors = self
            .actors
            .as_deref_mut()
            .ok_or("missing box actor lists")?;
        if !self.lists.removed_box_actors.contains(&actor) {
            match self.world.actor_act_state_word(actor).map_err(error)? {
                ACTSTATE_ACTIVE => actors.active_actors.push(actor),
                ACTSTATE_INACTIVE => actors.inactive_actors.push(actor),
                _ => {}
            }
            self.world
                .set_actor_act_state(
                    actor,
                    ACTSTATE_NONE,
                    Some(self.game.act_state_changed_mut()),
                )
                .map_err(error)?;
            self.lists.removed_box_actors.push(actor);
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:5032-5085 (80.90%).
    // GAME 0x5b2a00..0x5b2ee0, REA/Ghidra bytes checked against LLVM
    // ev_d905c9fdb49c9c697db75485f5d845dc58a25bbfed115315173edaeb4e86e35e.
    // 0x5b2af9 compares 121212. The OBB retains local bounds and the live
    // forward matrix. The world inverse and sphere are computed at insertion.
    fn add_box(&mut self, frame: FrameReferenceId, id: i32) -> Result<BoxPlacementRef, String> {
        let root = live_frame_key(self.arena, frame)?;
        if let Some(&key) = self.lists.boxes.iter().rev().find(|k| k.frame() == frame) {
            let placed = self
                .world
                .placed_boxes
                .get_mut(&key)
                .ok_or("expired box placement")?;
            if placed.id == BOXID_NONE {
                placed.id = id;
            }
            return Ok(key);
        }
        self.detach_actor(root)?;
        debustize_frame(self.arena, Some(root))?;
        let parent = self.arena.links(root).map_err(error)?.parent;
        let on_actor = self.actor_above(parent)?.is_some();
        let bounds = self.arena.hr_bound_volume(root).map_err(error)?;
        let scale = self.arena.graph.frame_world_scale(root).map_err(error)?;
        let matrix = self.arena.world_matrix(root).map_err(error)?;
        let key = BoxPlacementRef::new(frame);
        let mut coll = DynamicCollisionObject::zeroed(DynamicCollisionKey::BoxPlacement(key));
        coll.kind = DYNCOLL_OBB;
        coll.frame = Some(frame);
        coll.bbox = bounds.bbox;
        coll.sphere_radius = door_sphere_radius(scale, bounds.radius);
        coll.sphere_pos = matrix.try_transform_point(bounds.center).map_err(error)?;
        coll.flags = DYNCOLLF_BOX;
        coll.matrix = Some(DynamicCollisionMatrix::FrameWorld(frame));
        let (inverse, _) = matrix.inverse().map_err(error)?;
        coll.inv_matrix = Some(DynamicCollisionMatrix::BoxInvMatrix(key));
        if !on_actor {
            self.collision.dyn_insert(&mut coll).map_err(error)?;
        }
        self.world.placed_boxes.insert(
            key,
            LiveBoxPlacement {
                id,
                on: true,
                coll,
                inverse,
                action: None,
            },
        );
        self.lists.boxes.push(key);
        Ok(key)
    }

    fn position(&mut self, frame: FrameReferenceId) -> Result<[f32; 3], String> {
        let root = live_frame_key(self.arena, frame)?;
        self.arena.frame_world_position(root).map_err(error)
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:5108-5143. Only the candidate
    // needs an ID. An enabled, already delivered box can still cover it.
    fn covered(&mut self, key: BoxPlacementRef) -> Result<bool, String> {
        for index in (0..self.lists.boxes.len()).rev() {
            let other = self.lists.boxes[index];
            if key == other || !self.placement(other)?.on {
                continue;
            }
            let above = self.position(other.frame())?;
            let below = self.position(key.frame())?;
            let [x, y, z] = [0, 1, 2].map(|i| sub(above[i], below[i]));
            if y > 0.2 && y < 1.0 && add(mul(x, x), mul(z, z)) < 0.4 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn recompile(&mut self) -> Result<(), String> {
        for index in (0..self.lists.boxes.len()).rev() {
            let key = self.lists.boxes[index];
            let placed = self.placement(key)?;
            if placed.id == BOXID_NONE {
                continue;
            }
            let object = UsingObjectId::BoxPlacement(key);
            if placed.on && !self.covered(key)? {
                let frame = key.frame();
                let pos = self.position(frame)?;
                let record = action(object, frame, pos, 0.5, USING_ACTION_PICK_UP_BOX);
                self.world
                    .placed_boxes
                    .get_mut(&key)
                    .ok_or("expired box placement")?
                    .action = Some(record);
                self.using.add_object(UsingObjectEntry {
                    object,
                    flags: 0,
                    frame: Some(frame),
                });
            } else {
                self.using.del_object(object)?;
            }
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:5163-5223. The destination
    // action belongs to the game, shared by every box. Publish it before
    // saving the box (GAME 0x5b33f0, 95.1%, same REA/LLVM check as Add).
    fn set_destination(&mut self, frame: Option<FrameReferenceId>) -> Result<(), String> {
        clear_destination(self.lists, self.using)?;
        if let Some(frame) = frame {
            let object = UsingObjectId::BoxDestination(frame);
            let record = action(
                object,
                frame,
                self.position(frame)?,
                1.0,
                USING_ACTION_DROP_BOX,
            );
            self.lists.box_dest_object = Some(record);
            self.using.add_object(UsingObjectEntry {
                object,
                flags: 0,
                frame: Some(frame),
            });
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:5228-5243. Preserve the first
    // placement for Done, but replace this box's last local starting point.
    fn save_info(&mut self, frame: FrameReferenceId) -> Result<(), String> {
        let root = live_frame_key(self.arena, frame)?;
        world_items::save_placement(self.arena, &mut self.lists.frame_placements, root)?;
        let saved = &mut self.lists.box_placement_temp;
        for index in (0..saved.len()).rev() {
            if saved[index].frame() == frame {
                saved.swap_remove(index);
            }
        }
        let parent = self
            .arena
            .links(root)
            .map_err(error)?
            .parent
            .map(|p| self.arena.lookup_reference(p));
        let pos = self.arena.frame_local_position(root).map_err(error)?;
        let dir = self.arena.frame_local_direction(root).map_err(error)?;
        saved.push(BoxPlacementTemp::new(frame, parent, pos, dir));
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:5293-5346. Copy the local
    // pose, then reparent. Only loose boxes and cargo on cars are placed
    // again, now without a pickup ID.
    fn put_down(&mut self, frame: FrameReferenceId, index: usize) -> Result<(), String> {
        let root = live_frame_key(self.arena, frame)?;
        let dest = live_frame_key(self.arena, self.lists.box_dests[index].frame)?;
        let pos = self.arena.frame_local_position(dest).map_err(error)?;
        self.arena.set_frame_position(root, pos).map_err(error)?;
        let dir = self.arena.frame_local_direction(dest).map_err(error)?;
        self.arena
            .set_frame_direction(root, dir, 0.0)
            .map_err(error)?;
        self.arena.update_frame(root).map_err(error)?;
        let parent = self.arena.links(dest).map_err(error)?.parent;
        self.arena.link_frame(root, parent, 0).map_err(error)?;
        self.lists.box_dests.remove(index);
        match self.actor_above(Some(dest))? {
            None => {
                self.add_box(frame, BOXID_NONE)?;
            }
            Some(actor) if self.world.actor_type_word(actor).map_err(error)? == ACTOR_CAR => {
                let key = self.add_box(frame, BOXID_NONE)?;
                let on = self
                    .world
                    .car(actor)
                    .map_err(error)?
                    .special_dynamic_colls();
                let placed = self
                    .world
                    .placed_boxes
                    .get_mut(&key)
                    .ok_or("expired cargo placement")?;
                if on {
                    self.collision.dyn_insert(&mut placed.coll).map_err(error)?;
                } else {
                    placed.on = false;
                    self.collision.dyn_erase(&mut placed.coll).map_err(error)?;
                }
            }
            Some(_) => {}
        }
        Ok(())
    }

    fn destination(&self, id: i32) -> Option<usize> {
        self.lists.box_dests.iter().rposition(|dest| dest.id == id)
    }

    // Both the player and MOVE use BoxPlacementDestSetOU. Without a
    // matching destination it withdraws the old action and returns -1.
    fn offer_drop(&mut self, key: BoxPlacementRef) -> Result<i32, String> {
        let id = self.placement(key)?.id;
        let dest = self.destination(id).map(|i| self.lists.box_dests[i].frame);
        self.set_destination(dest)?;
        if dest.is_none() {
            return Ok(-1);
        }
        self.save_info(key.frame())?;
        Ok(id)
    }

    fn remove_and_recompile(&mut self, key: BoxPlacementRef) -> Result<(), String> {
        let index = self
            .lists
            .boxes
            .iter()
            .rposition(|&entry| entry == key)
            .ok_or("unlisted box placement")?;
        unregister(self.world, self.collision, self.using, key)?;
        self.lists.boxes.swap_remove(index);
        self.recompile()
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:5408-5427. The first matching
    // box goes to the last matching destination. Removing a box swaps in the
    // tail. Removing a destination preserves the order of the others.
    fn move_box(&mut self, id: i32) -> Result<(), String> {
        let mut selected = None;
        for &key in self.lists.boxes.iter().rev() {
            if self.placement(key)?.id == id {
                selected = Some(key);
            }
        }
        let (Some(key), Some(dest)) = (selected, self.destination(id)) else {
            return Ok(());
        };
        self.offer_drop(key)?;
        self.remove_and_recompile(key)?;
        self.put_down(key.frame(), dest)?;
        self.set_destination(None)?;
        if let Some(player) = self.game.get_player() {
            let human = self.world.human(player).map_err(error)?;
            if human.carrying_box() {
                let HumanCarriedFrame::Frame(carried) = human.carried_box() else {
                    return Err("unresolved carried box".into());
                };
                live_frame_key(self.arena, carried)?;
                let dest = self
                    .destination(human.runtime.box_index)
                    .map(|i| self.lists.box_dests[i].frame);
                self.set_destination(dest)?;
            }
        }
        Ok(())
    }
}

fn clear_destination(lists: &mut GameInitLists, using: &mut UsingObjects) -> Result<(), String> {
    if let Some(record) = lists.box_dest_object.as_ref() {
        using.del_object(
            record
                .item
                .using_object
                .ok_or("missing box destination action")?,
        )?;
        lists.box_dest_object = None;
    }
    Ok(())
}

impl ObjectOwners<'_> {
    pub(in crate::mission_load_session) fn execute_box_command(
        &mut self,
        object: ScriptObjectWorld<'_>,
        game: &mut GameInlineState,
        vehicles: &mut ScriptVehicleOwners<'_>,
        command: ScriptBoxCommand<'_>,
    ) -> Result<(), String> {
        use ScriptBoxCommand::*;
        let mut boxes = Placements {
            world: object.view.actors,
            arena: object.view.arena,
            lists: self.game_lists,
            actors: object.lists,
            game,
            collision: vehicles.collision,
            using: vehicles.using_objects,
        };
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:5498-5539. This
        // FindFrame uses ENUMF_ALL, without FINDFRAME's script fallback.
        match command {
            Add { id, name } | AddDestination { id, name } => {
                let scene = scene_key(boxes.arena, object.view.scene)?;
                let Some(root) = boxes
                    .arena
                    .scene_find_frame(scene, Some(name), 0xffff, MAX_LOOKUP_VISITS)
                    .map_err(error)?
                else {
                    return Ok(());
                };
                let frame = boxes.arena.lookup_reference(root);
                if matches!(command, Add { .. }) {
                    boxes.add_box(frame, id)?;
                } else if !boxes.lists.box_dests.iter().any(|d| d.frame == frame) {
                    // mafia-re 2a0d9f5 game/mission/game.cpp:5147-5156.
                    boxes.lists.box_dests.push(BoxDestRef { frame, id });
                }
            }
            Recompile => boxes.recompile()?,
            // mafia-re 2a0d9f5 game/mission/game.cpp:5386-5403. Count all
            // assigned IDs, even if the corresponding collision is off.
            CountBoxes { id, output } => {
                let mut count = 0i32;
                for &key in boxes.lists.boxes.iter().rev() {
                    count += i32::from(boxes.placement(key)?.id == id);
                }
                *output = count as f32;
            }
            CountDestinations { id, output } => {
                let mut count = 0i32;
                for dest in boxes.lists.box_dests.iter().rev() {
                    live_frame_key(boxes.arena, dest.frame)?;
                    count += i32::from(dest.id == id);
                }
                *output = count as f32;
            }
            Move { id } => boxes.move_box(id)?,
        }
        Ok(())
    }
}

// mafia-re 2a0d9f5 game/mission/game.cpp:5089-5102. Unregister by
// placement lifetime even if the scene no longer owns the underlying frame.
fn unregister(
    world: &mut ActorWorld,
    collision: &mut GameCollision,
    using: &mut UsingObjects,
    key: BoxPlacementRef,
) -> Result<(), String> {
    let placed = world
        .placed_boxes
        .get_mut(&key)
        .ok_or("missing box placement owner")?;
    if placed.coll.in_cell() && collision.dynamic_cell(&placed.coll).is_none() {
        return Err("box placement belongs to another collision grid".into());
    }
    collision.dyn_erase(&mut placed.coll).map_err(error)?;
    using.del_object(UsingObjectId::BoxPlacement(key))?;
    world.placed_boxes.remove(&key);
    Ok(())
}

impl MissionLoadSession {
    fn box_placements(&mut self) -> Result<Placements<'_>, String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing box world")?
            .content
            .actors
            .world;
        Ok(Placements {
            world,
            arena: &mut self.arena,
            lists: &mut self.game_lists,
            actors: Some(&mut self.actor_lists),
            game: &mut self.game_inline,
            collision: &mut self.collision,
            using: &mut self.using_object,
        })
    }

    // mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.cpp:74-78.
    pub(in crate::mission_load_session) fn place_dropped_box(
        &mut self,
        frame: FrameReferenceId,
        id: i32,
    ) -> Result<(), String> {
        let mut boxes = self.box_placements()?;
        boxes.add_box(frame, id)?;
        boxes.recompile()
    }

    /// The live special action. A removed registration cannot resolve a
    /// subsequent placement of the same model.
    pub fn box_action(&self, object: UsingObjectId) -> Option<&UsingObjectRecord> {
        let entry = self
            .using_object
            .objects()
            .iter()
            .find(|e| e.object == object)?;
        self.registered_box_action(entry)
    }

    pub(in crate::mission_load_session) fn registered_box_action(
        &self,
        entry: &UsingObjectEntry,
    ) -> Option<&UsingObjectRecord> {
        let record = match entry.object {
            UsingObjectId::BoxPlacement(key) => self
                .loader
                .as_ref()?
                .content
                .actors
                .world
                .placed_boxes
                .get(&key)?
                .action
                .as_ref()?,
            UsingObjectId::BoxDestination(_) => self.game_lists.box_dest_object.as_ref()?,
            _ => return None,
        };
        live_frame_key(&self.arena, record.frame?).ok()?;
        (record.item.using_object == Some(entry.object)
            && entry.frame == record.frame
            && entry.flags == record.flags)
            .then_some(record)
    }

    // Tick drains removed actors after dispatch, when actor programs are
    // back in their owners. Share the temporary actor link invalidation
    // used by C_drop_in_weapon. Leave failed destruction non-replayable.
    // mafia-re 2a0d9f5 game/mission/game.cpp:2071-2076,2536-2554.
    // Tick (82.37%): GAME 0x5a5735 ChangeActState precedes the reverse
    // removal loop at 0x5a58bf..0x5a58d3. REA/Ghidra checked against LLVM
    // ev_4781bf42f258bc711157bba65859fd7e3717d52dbe5617683ae7f7659b410dd1.
    pub(in crate::mission_load_session) fn retire_box_actors(&mut self) -> Result<(), String> {
        if let Some(actor) = self.game_lists.interrupted_box_actor {
            return Err(format!("interrupted box actor release: {actor:?}"));
        }
        while let Some(actor) = self.game_lists.removed_box_actors.pop() {
            self.game_lists.interrupted_box_actor = Some(actor);
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("missing box actor owner")?
                .content
                .actors
                .world;
            world.invalidate_weapon_links(actor)?;
            self.actor_lists.remove_actor(actor);
            match world.state(actor).map_err(error)?.vtable {
                ActorVtable::Base => world.base_game_done(&mut self.arena, actor)?,
                ActorVtable::Detector => self.detector_game_done_in_session(actor)?,
                _ => return Err("unsupported box frame actor GameDone".into()),
            }
            self.loader
                .as_mut()
                .ok_or("missing box actor owner")?
                .content
                .release_box_actor(&mut self.arena, actor)?;
            self.game_lists.interrupted_box_actor = None;
        }
        Ok(())
    }

    pub(in crate::mission_load_session) fn release_placed_boxes(&mut self) -> Result<(), String> {
        clear_destination(&mut self.game_lists, &mut self.using_object)?;
        // mafia-re 2a0d9f5 game/mission/game.cpp:1251-1252. Ending the
        // session while carrying does not run the in-game drop action.
        self.using_object.clear_invalid_items();
        let Some(loader) = &mut self.loader else {
            return if self.game_lists.boxes.is_empty() {
                Ok(())
            } else {
                Err("missing box world".into())
            };
        };
        let world = &mut loader.content.actors.world;
        while let Some(&key) = self.game_lists.boxes.last() {
            unregister(world, &mut self.collision, &mut self.using_object, key)?;
            self.game_lists.boxes.pop();
        }
        // Terminal host disposal also owns registrations left behind by
        // Init's pointer-only clears before an interrupted mission open.
        while let Some(key) = world.placed_boxes.keys().next().copied() {
            unregister(world, &mut self.collision, &mut self.using_object, key)?;
        }
        self.game_lists.interrupted_box_action = None;
        Ok(())
    }
}
