//! C_program::Process 86-88 and the item side of C_drop_in_weapon.
//! The registration list supplies ordering. Each listed item has exactly one
//! live record here, indexed by its arena-scoped frame or actor lifetime.
#![forbid(unsafe_code)]

use super::*;
use crate::actor_world::{get_frame_actor, live_frame_key};
use crate::frame_transform::{frame_is_on_flag, FrameKey, FrameKind, I3DLINK_UPDMATRIX};
use crate::game_housekeeping::SavedFramePlacement;
use crate::inventory_system::GameItem;
use crate::model_loading::ModelKey;
use crate::native_precision::add;
use crate::native_transform::SQuat;
use crate::original_program::ScriptPresentationWorld;
use crate::using_object::{
    GameItem as UseItem, UsingObjectClearBackend, UsingObjectEntry, UsingObjectId,
    UsingObjectRecord, UsingObjects, USINGF_DELETE, USINGF_FRAME,
};

#[path = "world_items/drop.rs"]
mod drop;
#[path = "world_items/free_hand.rs"]
mod free_hand;
#[path = "world_items/hand.rs"]
mod hand;
#[path = "world_items/pickup.rs"]
mod pickup;

#[derive(Default)]
pub(in crate::mission_load_session) struct WorldItems {
    records: Vec<UsingObjectRecord>,
    // A positive script word can narrow to GAMEITEM_NONE. Its copy is
    // borrowed by a box, with no weapon pickup to release the creator.
    box_copies: Vec<FrameReferenceId>,
    interrupted: Option<ItemOperation>,
}

// A presentation failure after InsertNew must not grant the item twice.
// Only an interruption during removal also rules out terminal Release.
#[derive(Clone, Copy)]
enum ItemOperation {
    Transferred(UsingObjectId),
    Releasing(UsingObjectId),
}

fn frame_error(error: impl std::fmt::Debug) -> String {
    format!("world item frame: {error:?}")
}

fn parent_sector(arena: &ModelArena, frame: FrameKey) -> Result<Option<FrameReferenceId>, String> {
    let mut parent = arena.links(frame).map_err(frame_error)?.parent;
    while let Some(p) = parent {
        if arena.state(p).map_err(frame_error)?.kind == FrameKind::Sector {
            return Ok(Some(arena.lookup_reference(p)));
        }
        parent = arena.links(p).map_err(frame_error)?.parent;
    }
    Ok(None)
}

fn release_model(arena: &mut ModelArena, frame: FrameKey) -> Result<(), String> {
    arena.link_frame(frame, None, 0).map_err(frame_error)?;
    arena.release(frame).map_err(frame_error)
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:4359-4369,4420-4428.
// Preserve the complete local pose under the old parent before resolving
// the world transform. Only opcode 87 can move the source itself.
fn place_in_sector(
    arena: &mut ModelArena,
    scene: SceneKey,
    source: FrameKey,
    copy: Option<ModelKey>,
) -> Result<FrameKey, String> {
    let frame = if let Some(model) = copy {
        arena
            .duplicate_model_frame(model, source)
            .map_err(frame_error)?;
        let root = model.root();
        let pos = arena.frame_local_position(source).map_err(frame_error)?;
        arena.set_frame_position(root, pos).map_err(frame_error)?;
        let rot = arena.graph.frame_rotation(source).map_err(frame_error)?;
        arena
            .graph
            .assign_rotation(root, rot)
            .map_err(frame_error)?;
        let scale = arena.graph.frame_scale(source).map_err(frame_error)?;
        arena.graph.assign_scale(root, scale).map_err(frame_error)?;
        let parent = arena.links(source).map_err(frame_error)?.parent;
        arena.link_frame(root, parent, 0).map_err(frame_error)?;
        arena.update_frame(root).map_err(frame_error)?;
        root
    } else {
        source
    };
    let primary = arena
        .scene_primary_sector(scene)
        .map_err(frame_error)?
        .frame();
    arena
        .link_frame(frame, Some(primary), I3DLINK_UPDMATRIX)
        .map_err(frame_error)?;
    arena
        .scene_set_frame_sector(scene, frame)
        .map_err(frame_error)?;
    Ok(frame)
}

fn item_record(
    arena: &mut ModelArena,
    root: FrameKey,
    actor: Option<ActorReferenceId>,
    scripted: bool,
    item: GameItem,
) -> Result<UsingObjectRecord, String> {
    let frame = arena.lookup_reference(root);
    let mut pos = arena.frame_world_position(root).map_err(frame_error)?;
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4429-4447 and
    // game/actors/C_drop_in_weapon.cpp:56-73,109-126. Only script copies
    // are tied to the sector they were created in.
    pos[1] = add(pos[1], if scripted { 1.0 } else { 0.4 });
    let (id, flags) = match actor {
        Some(actor) => (UsingObjectId::DroppedWeapon(actor), 0),
        None => (
            UsingObjectId::ItemFrame(frame),
            USINGF_DELETE | USINGF_FRAME,
        ),
    };
    Ok(UsingObjectRecord {
        pos,
        radius_sq: 0.5,
        matrix: None,
        flags,
        frame: Some(frame),
        actor,
        sector: if scripted {
            parent_sector(arena, root)?
        } else {
            None
        },
        scripted,
        item: UseItem {
            id: item.id,
            clip_out: item.clip_out,
            ammo_loaded: item.ammo_loaded,
            ammo_spare: item.ammo_spare,
            // GAMEITEM_NONE has a physical actor but no pickup registration.
            using_object: (actor.is_none() || item.id != 0).then_some(id),
        },
    })
}

fn record_owner(record: &UsingObjectRecord) -> Option<UsingObjectId> {
    record
        .actor
        .map(UsingObjectId::DroppedWeapon)
        .or(record.item.using_object)
}

impl WorldItems {
    fn record(&self, id: UsingObjectId) -> Option<&UsingObjectRecord> {
        self.records.iter().find(|r| record_owner(r) == Some(id))
    }

    fn register(&mut self, objects: &mut UsingObjects, record: UsingObjectRecord) {
        debug_assert!(self
            .record(record_owner(&record).expect("bound world item"))
            .is_none());
        if let Some(object) = record.item.using_object {
            objects.add_object(UsingObjectEntry {
                object,
                flags: record.flags,
                frame: record.frame,
            });
        }
        self.records.push(record);
    }

    fn take_record(&mut self, id: UsingObjectId) -> Result<UsingObjectRecord, String> {
        let i = self
            .records
            .iter()
            .position(|r| record_owner(r) == Some(id))
            .ok_or("world item missing its registration owner")?;
        Ok(self.records.swap_remove(i))
    }
}

impl ObjectOwners<'_> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4407-4457. The source
    // register is neither redirected nor released. The scene hierarchy
    // borrows the copy, the using object keeps its creation reference.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn create_weapon_from_frame(
        &mut self,
        view: ScriptPresentationWorld<'_>,
        objects: &mut UsingObjects,
        presentation: &mut PresentationOwners<'_>,
        frame: FrameReferenceId,
        item_id: i32,
        loaded: i32,
        spare: i32,
    ) -> Result<(), String> {
        let arena = view.arena;
        let source = live_frame_key(arena, frame)?;
        if arena.state(source).map_err(frame_error)?.kind != FrameKind::Model || item_id <= 0 {
            return Ok(());
        }
        if self.world_items.interrupted.is_some() {
            return Err("interrupted world item owner".into());
        }
        let scene = scene_key(arena, view.scene)?;
        let model = presentation
            .driver
            .create_model_frame(arena, presentation.resources, scene)
            .map_err(frame_error)?;
        let copy = model.root();
        let prepare = (|| {
            let root = place_in_sector(arena, scene, source, Some(model))?;
            let item = GameItem::from_weapon_parts(item_id as u16, loaded, spare);
            item_record(arena, root, None, true, item)
        })();
        let record = match prepare {
            Ok(record) => record,
            Err(error) => {
                // A failed host binding before publication owns the fresh
                // copy exclusively. Leave the live source usable.
                release_model(arena, copy).map_err(|cleanup| format!("{error}, {cleanup}"))?;
                return Err(error);
            }
        };
        self.world_items.register(objects, record);
        save_placement(arena, &mut self.game_lists.frame_placements, source)?;
        arena.set_frame_on(source, 0).map_err(frame_error)?;
        arena.link_frame(source, None, 0).map_err(frame_error)?;
        Ok(())
    }
}

// mafia-re 2a0d9f5 game/mission/game.cpp:4513-4534. Stored quaternions
// in the placement list are XYZS, the typed transform API uses WXYZ.
pub(super) fn save_placement(
    arena: &mut ModelArena,
    placements: &mut Vec<SavedFramePlacement>,
    source: FrameKey,
) -> Result<(), String> {
    if let Some(slot) = get_frame_actor(arena, source)? {
        if arena
            .actor_data_record(slot)
            .map_err(frame_error)?
            .is_some()
        {
            return Ok(());
        }
    }
    let frame = arena.lookup_reference(source);
    if placements.iter().any(|entry| entry.frame() == frame) {
        return Ok(());
    }
    let parent = arena
        .links(source)
        .map_err(frame_error)?
        .parent
        .map(|p| arena.lookup_reference(p));
    let pos = arena.frame_local_position(source).map_err(frame_error)?;
    let [s, x, y, z] = arena
        .graph
        .frame_rotation(source)
        .map_err(frame_error)?
        .wxyz;
    let scale = arena.graph.frame_scale(source).map_err(frame_error)?;
    let on = frame_is_on_flag(arena.state(source).map_err(frame_error)?.flags);
    placements.push(SavedFramePlacement::new(
        frame,
        pos,
        [x, y, z, s],
        scale,
        parent,
        on,
    ));
    Ok(())
}

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:9300-9316. The scene
    // keeps the frame. Only the temporary actor is new. Its item carries
    // the placement ID until ChangeState returns the box to the game.
    pub(super) fn launch_carried_box(
        &mut self,
        carrier: ActorReferenceId,
        frame: FrameKey,
    ) -> Result<(), String> {
        use crate::mission_load_session::game_tick::script_vehicle::borrow_vehicles;
        if self.world_items.interrupted.is_some() {
            return Err("interrupted world item owner during carried box drop".into());
        }
        let scene = self.scene.ok_or("carried box scene unavailable")?;
        let live_scene = scene_key(&self.arena, scene)?;
        let content = &mut self
            .loader
            .as_mut()
            .ok_or("missing carried box world")?
            .content;
        let (actors, factory) = content.script_actor_owners();
        let root = place_in_sector(&mut self.arena, live_scene, frame, None)?;
        let human = actors.human(carrier).map_err(frame_error)?;
        let drop = drop::PhysicalDrop {
            root,
            item: GameItem::new(0, human.runtime.box_index, 0),
            body: crate::ph_thing_state::ThingBox {
                weight: 10.0,
                // GAME 0x58b757 reads C_actor::dir, the same direction
                // updated by the live on-foot movement owner.
                velocity: actors.state(carrier).map_err(frame_error)?.dir(),
                friction: 0.45,
            },
            hit_sound: None,
        };
        let mut object = ScriptObjectWorld {
            view: ScriptPresentationWorld {
                actors,
                arena: &mut self.arena,
                scene,
            },
            lists: Some(&mut self.actor_lists),
            factory,
        };
        // A native Init refusal also ends the carry, after releasing the
        // unbound actor. Host failures still propagate to the hit owner.
        super::borrow_objects!(self)
            .publish_drop(
                &mut object,
                &mut borrow_vehicles!(self),
                &mut presentation::borrow_presentation!(self),
                &mut self.game_inline,
                live_scene,
                drop,
            )
            .map(|_| ())
    }

    pub(in crate::mission_load_session) fn has_world_items(&self) -> bool {
        !self.world_items.records.is_empty()
    }

    /// Resolve a live pickup by the same identity the game presents to the
    /// on-foot interaction. No host weapon slot or ammo mirror participates.
    pub fn world_item(&self, object: UsingObjectId) -> Option<&UsingObjectRecord> {
        let entry = self
            .using_object
            .objects()
            .iter()
            .find(|entry| entry.object == object)?;
        self.registered_world_item(entry)
    }

    // The interaction probe already walks the live registration list.
    pub(in crate::mission_load_session) fn registered_world_item(
        &self,
        entry: &UsingObjectEntry,
    ) -> Option<&UsingObjectRecord> {
        let record = self.live_item_owner(entry.object)?;
        (record.flags == entry.flags && record.frame == entry.frame).then_some(record)
    }

    // ClearObjects removes the player's registration, but a temporary
    // actor still owns its embedded item and physical frame until retirement.
    fn live_item_owner(&self, object: UsingObjectId) -> Option<&UsingObjectRecord> {
        if matches!(self.world_items.interrupted,
            Some(ItemOperation::Transferred(id) | ItemOperation::Releasing(id)) if id == object)
        {
            return None;
        }
        let record = self.world_items.record(object)?;
        live_frame_key(&self.arena, record.frame?).ok()?;
        if let Some(actor) = record.actor {
            let base = self
                .loader
                .as_ref()?
                .content
                .actors
                .world
                .state(actor)
                .ok()?;
            if base.frame != record.frame
                || base.vtable != crate::actor_world::ActorVtable::DropInWeapon
            {
                return None;
            }
        }
        Some(record)
    }

    fn release_item_frame(&mut self, object: UsingObjectId) -> Result<(), String> {
        let UsingObjectId::ItemFrame(reference) = object else {
            return Err("world item requires temporary actor removal".into());
        };
        if self.world_items.interrupted.is_some() || self.world_item(object).is_none() {
            return Err("stale or interrupted world item release".into());
        }
        self.world_items.interrupted = Some(ItemOperation::Releasing(object));
        let mut release = ItemRelease {
            arena: &mut self.arena,
            placements: &mut self.game_lists.frame_placements,
            items: &mut self.world_items,
            reference,
        };
        if !self.using_object.del_object_with(object, &mut release)? {
            return Err("world item registration disappeared".into());
        }
        self.world_items.interrupted = None;
        Ok(())
    }

    // mafia-re 2a0d9f5 game/tools.cpp:303-321. GameInitStart may have
    // already published items. Keep the reverse order and the original
    // refusal for a frame/delete operation with no matching session owner.
    pub(in crate::mission_load_session) fn clear_using_objects_for_init(
        &mut self,
    ) -> Result<(), String> {
        let mut unowned = crate::mission_load_session::UnownedUsingObjectEffects;
        if !self.has_world_items() {
            return self.using_object.clear_objects(&mut unowned);
        }
        while let Some(entry) = self.using_object.objects().last().copied() {
            if matches!(entry.object, UsingObjectId::ItemFrame(_)) {
                self.release_item_frame(entry.object)?;
            } else {
                self.using_object
                    .del_object_with(entry.object, &mut unowned)?;
            }
        }
        Ok(())
    }

    pub(in crate::mission_load_session) fn release_world_items(&mut self) -> Result<(), String> {
        if matches!(
            self.world_items.interrupted,
            Some(ItemOperation::Releasing(_))
        ) {
            return Err("interrupted world item removal cannot be replayed".into());
        }
        // A transfer interrupted before Take still owns the original model.
        // Terminal disposal only releases the world objects and never inserts.
        self.world_items.interrupted = None;
        // Only remove this owner's entries. Other session actors tear down
        // their own registrations later in the host disposal sequence.
        while let Some(record) = self.world_items.records.last() {
            match record_owner(record).ok_or("unbound world item")? {
                id @ UsingObjectId::ItemFrame(_) => self.release_item_frame(id)?,
                UsingObjectId::DroppedWeapon(actor) => self.retire_dropped_weapon(actor, false)?,
                _ => return Err("foreign object in world item owner".into()),
            }
        }
        // mafia-re 2a0d9f5 game/mission/game.cpp:1372-1381.
        while let Some(saved) = self.game_lists.frame_placements.last() {
            let frame = live_frame_key(&self.arena, saved.frame())?;
            self.arena
                .set_frame_on(frame, u32::from(saved.on()))
                .map_err(frame_error)?;
            self.arena
                .set_frame_position(frame, saved.pos())
                .map_err(frame_error)?;
            let [x, y, z, w] = saved.rot();
            self.arena
                .graph
                .assign_rotation(frame, SQuat { wxyz: [w, x, y, z] })
                .map_err(frame_error)?;
            self.arena
                .graph
                .assign_scale(frame, saved.scale())
                .map_err(frame_error)?;
            let parent = saved
                .parent()
                .map(|p| live_frame_key(&self.arena, p))
                .transpose()?;
            self.arena
                .link_frame(frame, parent, 0)
                .map_err(frame_error)?;
            self.arena.update_frame(frame).map_err(frame_error)?;
            self.game_lists.frame_placements.pop();
        }
        while let Some(&reference) = self.world_items.box_copies.last() {
            let frame = live_frame_key(&self.arena, reference)?;
            release_model(&mut self.arena, frame)?;
            self.world_items.box_copies.pop();
        }
        Ok(())
    }
}

struct ItemRelease<'a> {
    arena: &'a mut ModelArena,
    placements: &'a mut Vec<SavedFramePlacement>,
    items: &'a mut WorldItems,
    reference: FrameReferenceId,
}

impl ItemRelease<'_> {
    // mafia-re 2a0d9f5 game/mission/game.cpp:4487-4509. The traversal
    // descends only into children which themselves have children.
    fn forget_placement(&mut self, frame: FrameKey) -> Result<(), String> {
        let reference = self.arena.lookup_reference(frame);
        for i in (0..self.placements.len()).rev() {
            if self.placements[i].frame() == reference {
                self.placements.swap_remove(i);
            }
        }
        let mut child = self.arena.links(frame).map_err(frame_error)?.child;
        while let Some(key) = child {
            let links = self.arena.links(key).map_err(frame_error)?;
            child = links.next;
            if links.child.is_some() {
                self.forget_placement(key)?;
            }
        }
        Ok(())
    }
}

impl UsingObjectClearBackend for ItemRelease<'_> {
    type Error = String;

    fn invalidate_frame(&mut self, frame: FrameReferenceId) -> Result<(), String> {
        if frame != self.reference {
            return Err("using object has the wrong item frame".into());
        }
        self.forget_placement(live_frame_key(self.arena, frame)?)
    }

    fn unlink_frame(&mut self, frame: FrameReferenceId) -> Result<(), String> {
        let key = live_frame_key(self.arena, frame)?;
        self.arena.link_frame(key, None, 0).map_err(frame_error)?;
        Ok(())
    }

    fn release_frame(&mut self, frame: FrameReferenceId) -> Result<(), String> {
        let key = live_frame_key(self.arena, frame)?;
        self.arena.release(key).map_err(frame_error)
    }

    fn delete_object(&mut self, object: UsingObjectId) -> Result<(), String> {
        self.items.take_record(object)?;
        Ok(())
    }
}
