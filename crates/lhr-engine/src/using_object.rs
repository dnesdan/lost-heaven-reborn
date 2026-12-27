//! `C_using_object` (Game.exe SHA-256
//! 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27), the
//! objects the player can use: `C_game::using_object` (+0x29ec), mafia-re
//! c894500 game/tools.h:68-128 and game/tools.cpp.
//!
//! [`UsingObjects`] is the session's owner of that member: the `objects`
//! list (+0x0, `S_using_object*`) and `invalid_items` (+0x10). Entries hold
//! owner-scoped identities of the objects and their frames, not pointers.
//! The standalone `CarRuntime` compatibility context has its own copy of the
//! same native member in CPU memory (game at 0x680000, `[[0x63788c]+0x24] +
//! 0x29ec`), which `C_car::GameInit`'s `AddObject` (GAME 0x55dd60, ported in
//! `car_game_init_dependencies::using_object_add_object`) fills there. The
//! two stay separate. The session's producer is `C_door::GameInit`
//! ([`UsingObjects::add_object`] with the door's embedded object).
//!
//! `C_using_object`, `ClearObjects` and `ClearInvalidItems` are evidenced
//! names; `USINGF_DELETE`, `USINGF_FRAME`, `invalid_items` and the
//! `S_using_object` member names are mafia-re's working names, not original
//! symbols.
#![forbid(unsafe_code)]

use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// `S_using_object::flags` bit: the object was allocated by
/// `C_using_object`, which deletes it (tools.h:44).
pub const USINGF_DELETE: u32 = 0x1;
/// `S_using_object::flags` bit: its frame is forgotten, unlinked and
/// released with the object (tools.h:45).
pub const USINGF_FRAME: u32 = 0x2;

/// Owner-scoped identity of one `S_using_object` (natively its address).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum UsingObjectId {
    /// An object `C_using_object` allocated (`USINGF_DELETE`), by its
    /// owner's serial.
    Allocated(u32),
    /// Independently owned item model. Its creation reference transfers
    /// to this object until collection or mission teardown.
    ItemFrame(FrameReferenceId),
    /// While a dropped weapon is moving its physical actor owns the frame.
    DroppedWeapon(ActorReferenceId),
    /// The pickup belongs to a placement, the drop action to the game.
    BoxPlacement(crate::game_housekeeping::BoxPlacementRef),
    BoxDestination(FrameReferenceId),
    /// The object a door embeds (`C_door::using_object`, +0x180).
    Door(ActorReferenceId),
    /// The special action a detector registers while waiting for use.
    Detector(ActorReferenceId),
    /// The object a traffic generator's pedestrian embeds
    /// (`C_traffic_element::using_object`, +0x1bc), by the generator and the
    /// element's index in its `elements` array.
    TrafficElement {
        generator: ActorReferenceId,
        element: u32,
    },
    /// The object an entity embeds (`C_entity`).
    Entity(ActorReferenceId),
    /// The human's search action is distinct from its script button.
    /// The model identifies the incarnation that supplied the position.
    /// The action itself has no owned frame (mafia-re 2a0d9f5
    /// game/actors/C_human.cpp:3146-3160).
    DeadBodySearch {
        actor: ActorReferenceId,
        model: FrameReferenceId,
    },
    /// One seat entry of a car (`C_car`).
    CarSeat {
        actor: ActorReferenceId,
        seat: u32,
        as_driver: bool,
    },
    /// One inner (exit) entry of a rail vehicle (`C_railway::inner_entries[index]`, +0x270).
    RailwayInner {
        actor: ActorReferenceId,
        index: usize,
    },
    /// One outer (boarding) entry of a rail vehicle (`C_railway::outer_entries[index]`, +0x274).
    RailwayOuter {
        actor: ActorReferenceId,
        index: usize,
    },
}

/// What `S_using_object::matrix` (+0x10) points at: a matrix its owner keeps
/// live, read through that owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UsingObjectMatrix {
    /// The world matrix of a frame.
    FrameWorld(FrameReferenceId),
}

/// `S_GameItem` (0x10 bytes, mafia-re c894500 game/actors/g_inventory.h:12-22;
/// the member names are mafia-re's). The constructor clears it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GameItem {
    /// +0x0, the `gameItemTable` index.
    pub id: u16,
    /// +0x2.
    pub clip_out: u16,
    /// +0x4 and +0x8.
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
    /// +0xc, the using object whose item it is.
    pub using_object: Option<UsingObjectId>,
}

/// `GAMEITEM_SPECIAL_ACTION` (mafia-re c894500 game/g_material.h:174), the
/// item id of a using object that offers an action.
pub const GAMEITEM_SPECIAL_ACTION: u16 = 1;
/// The special actions a door offers (`S_GameItem::ammo_loaded`; mafia-re
/// c894500 game/tools.h:51-52, names mafia-re's).
pub const USING_ACTION_OPEN_DOOR: i32 = 2000;
pub const USING_ACTION_CLOSE_DOOR: i32 = 2001;
/// The special actions a rail vehicle offers (`S_GameItem::ammo_loaded`;
/// mafia-re c894500 game/tools.h:56-57, 65-66; verified in `C_railway::GenEntries`
/// `Game.exe` `0x494eee`, `0x494f60`, `0x495045`, `0x4950ba`).
pub const USING_ACTION_BOARD_TRAIN: i32 = 2007;
pub const USING_ACTION_EXIT_TRAIN: i32 = 2008;
/// Body actions are separate from an entity's scripted use event.
/// mafia-re 2a0d9f5 game/tools.h:61-62.
pub const USING_ACTION_SEARCH_DEAD_BODY: i32 = 2012;
pub const USING_ACTION_MOVE_DEAD_BODY: i32 = 2013;
/// The special action a pedestrian offers (mafia-re c894500 game/tools.h:63,
/// name mafia-re's; GAME 0x456e8e stores 0x7de).
pub const USING_ACTION_TALK: i32 = 2014;
pub const USING_ACTION_BOARD_TROLLEY: i32 = 2016;
pub const USING_ACTION_EXIT_TROLLEY: i32 = 2017;

/// `S_using_object` (mafia-re c894500 game/tools.h:77-95; member names
/// mafia-re's) as its owner embeds it. Floats compare bit for bit.
#[derive(Clone, Copy, Debug)]
pub struct UsingObjectRecord {
    /// +0x0 and +0xc.
    pub pos: [f32; 3],
    pub radius_sq: f32,
    /// +0x10, +0x14 (`USINGF_*`), +0x18, +0x1c, +0x20, +0x24.
    pub matrix: Option<UsingObjectMatrix>,
    pub flags: u32,
    pub frame: Option<FrameReferenceId>,
    pub actor: Option<ActorReferenceId>,
    pub sector: Option<FrameReferenceId>,
    pub scripted: bool,
    /// +0x28.
    pub item: GameItem,
}

impl PartialEq for UsingObjectRecord {
    fn eq(&self, other: &Self) -> bool {
        self.pos.map(f32::to_bits) == other.pos.map(f32::to_bits)
            && self.radius_sq.to_bits() == other.radius_sq.to_bits()
            && self.matrix == other.matrix
            && self.flags == other.flags
            && self.frame == other.frame
            && self.actor == other.actor
            && self.sector == other.sector
            && self.scripted == other.scripted
            && self.item == other.item
    }
}

/// One `objects` entry: the object, its `flags` (+0x14) and its `frame`
/// (+0x18, `None` is NULL), the members `ClearObjects` reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UsingObjectEntry {
    pub object: UsingObjectId,
    pub flags: u32,
    pub frame: Option<FrameReferenceId>,
}

/// The effects `ClearObjects` has on an entry's owners. A backend refuses,
/// with an explicit error, an owner it does not hold.
pub trait UsingObjectClearBackend {
    type Error;
    /// `act_mission->GetGame()->InvalidateFrame(frame)`.
    fn invalidate_frame(&mut self, frame: FrameReferenceId) -> Result<(), Self::Error>;
    /// `frame->LinkTo(NULL, 0)`.
    fn unlink_frame(&mut self, frame: FrameReferenceId) -> Result<(), Self::Error>;
    /// `frame->Release()`.
    fn release_frame(&mut self, frame: FrameReferenceId) -> Result<(), Self::Error>;
    /// `delete objects[i]` for a `USINGF_DELETE` object.
    fn delete_object(&mut self, object: UsingObjectId) -> Result<(), Self::Error>;
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UsingObjects {
    objects: Vec<UsingObjectEntry>,
    invalid_items: Vec<u32>,
}

impl UsingObjects {
    pub fn objects(&self) -> &[UsingObjectEntry] {
        &self.objects
    }

    /// FUNCTION: GAME RVA 0x15dd60, VA 0x55dd60 (mafia-re c894500
    /// game/tools.cpp:269-277, `C_using_object::AddObject`): searched from
    /// the last entry, an object already listed returns; otherwise it is
    /// appended. `flags` and `frame` are the object's members as listed
    /// (the native list holds the pointer; the entry's copy is what
    /// `ClearObjects` and `DelObject` read).
    pub fn add_object(&mut self, entry: UsingObjectEntry) {
        if self
            .objects
            .iter()
            .rev()
            .any(|listed| listed.object == entry.object)
        {
            return;
        }
        self.objects.push(entry);
    }

    /// Partial port of `C_using_object::DelObject` (GAME RVA 0x15df10, VA
    /// 0x55df10; mafia-re c894500 game/tools.cpp:281-302), not credited as
    /// that function: only the arm for an object with neither
    /// `USINGF_FRAME` nor `USINGF_DELETE`: searched from the last entry, the found one is replaced by the last and the last
    /// popped. Returns whether it was listed. An entry with either flag
    /// refuses with no effect: its frame and delete effects have no owner on
    /// this path.
    pub fn del_object(&mut self, object: UsingObjectId) -> Result<bool, String> {
        let Some(index) = self
            .objects
            .iter()
            .rposition(|listed| listed.object == object)
        else {
            return Ok(false);
        };
        if self.objects[index].flags & (USINGF_FRAME | USINGF_DELETE) != 0 {
            return Err(format!(
                "DelObject({object:?}): flags {:#x} need the frame/delete owners",
                self.objects[index].flags
            ));
        }
        self.objects.swap_remove(index);
        Ok(true)
    }

    /// mafia-re 2a0d9f5 game/tools.cpp:281-302. The owner-backed form
    /// handles the frame and deletion flags in the same order as ClearObjects.
    /// A failed destructive callback leaves the entry listed. Its owner
    /// must keep the interrupted state and must not retry the operation.
    pub(crate) fn del_object_with<B: UsingObjectClearBackend>(
        &mut self,
        object: UsingObjectId,
        backend: &mut B,
    ) -> Result<bool, B::Error> {
        let Some(index) = self
            .objects
            .iter()
            .rposition(|entry| entry.object == object)
        else {
            return Ok(false);
        };
        clear_object(self.objects[index], backend)?;
        self.objects.swap_remove(index);
        Ok(true)
    }

    /// The special actions the player can't use (`AddInvalidItem`'s ids).
    pub fn invalid_items(&self) -> &[u32] {
        &self.invalid_items
    }

    // mafia-re 2a0d9f5 game/tools.cpp:396-419. AddInvalidItem adds once.
    // DelInvalidItem removes every match from the back by swapping the tail.
    pub(crate) fn set_action_invalid(&mut self, id: u32, invalid: bool) {
        if invalid {
            if !self.invalid_items.contains(&id) {
                self.invalid_items.push(id);
            }
        } else {
            for index in (0..self.invalid_items.len()).rev() {
                if self.invalid_items[index] == id {
                    self.invalid_items.swap_remove(index);
                }
            }
        }
    }

    /// FUNCTION: GAME RVA 0x15dfe0, VA 0x55dfe0 (mafia-re c894500
    /// game/tools.cpp:303-321, `C_using_object::ClearObjects`). From the last
    /// object: a `USINGF_FRAME` object's present frame is invalidated,
    /// unlinked and released, then a `USINGF_DELETE` object is deleted; the
    /// list is emptied last. A refused effect stops the walk: the completed
    /// entries above it are dropped, the refused one and those below stay
    /// listed. The refused entry keeps no mark of the effects already applied
    /// to it (a frame released before its object's refused delete), so a
    /// second walk would repeat them; the owner's caller must not replay it
    /// (the session refuses a second `HydrantsAndWheels`).
    pub fn clear_objects<B: UsingObjectClearBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), B::Error> {
        for index in (0..self.objects.len()).rev() {
            let entry = self.objects[index];
            if let Err(error) = clear_object(entry, backend) {
                self.objects.truncate(index + 1);
                return Err(error);
            }
        }
        self.objects.clear();
        Ok(())
    }

    /// FUNCTION: GAME RVA 0x15e3e0, VA 0x55e3e0 (mafia-re c894500
    /// game/tools.cpp:391-395, `C_using_object::ClearInvalidItems`):
    /// `invalid_items.clear()`, ids only.
    pub fn clear_invalid_items(&mut self) {
        self.invalid_items.clear();
    }

    #[cfg(test)]
    pub(crate) fn with_entries(objects: Vec<UsingObjectEntry>, invalid_items: Vec<u32>) -> Self {
        Self {
            objects,
            invalid_items,
        }
    }
}

fn clear_object<B: UsingObjectClearBackend>(
    entry: UsingObjectEntry,
    backend: &mut B,
) -> Result<(), B::Error> {
    if entry.flags & USINGF_FRAME != 0 {
        if let Some(frame) = entry.frame {
            backend.invalidate_frame(frame)?;
            backend.unlink_frame(frame)?;
            backend.release_frame(frame)?;
        }
    }
    if entry.flags & USINGF_DELETE != 0 {
        backend.delete_object(entry.object)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log {
        effects: Vec<(&'static str, u32)>,
        refuse: Option<&'static str>,
    }

    impl Log {
        fn effect(&mut self, what: &'static str, id: u32) -> Result<(), &'static str> {
            if self.refuse == Some(what) {
                return Err(what);
            }
            self.effects.push((what, id));
            Ok(())
        }
    }

    impl UsingObjectClearBackend for Log {
        type Error = &'static str;
        fn invalidate_frame(&mut self, frame: FrameReferenceId) -> Result<(), &'static str> {
            self.effect("invalidate", frame.identity())
        }
        fn unlink_frame(&mut self, frame: FrameReferenceId) -> Result<(), &'static str> {
            self.effect("unlink", frame.identity())
        }
        fn release_frame(&mut self, frame: FrameReferenceId) -> Result<(), &'static str> {
            self.effect("release", frame.identity())
        }
        fn delete_object(&mut self, object: UsingObjectId) -> Result<(), &'static str> {
            self.effect(
                "delete",
                match object {
                    UsingObjectId::Allocated(id) => id,
                    UsingObjectId::ItemFrame(frame) => frame.identity(),
                    UsingObjectId::BoxPlacement(key) => key.frame().identity(),
                    UsingObjectId::BoxDestination(frame) => frame.identity(),
                    UsingObjectId::DroppedWeapon(actor) => actor.identity(),
                    UsingObjectId::Door(actor)
                    | UsingObjectId::Detector(actor)
                    | UsingObjectId::DeadBodySearch { actor, .. }
                    | UsingObjectId::Entity(actor) => actor.identity(),
                    UsingObjectId::TrafficElement { element, .. } => element,
                    UsingObjectId::CarSeat { seat, .. } => seat,
                    UsingObjectId::RailwayInner { index, .. }
                    | UsingObjectId::RailwayOuter { index, .. } => index as u32,
                },
            )
        }
    }

    fn frame(slot: u32) -> FrameReferenceId {
        FrameReferenceId::from_existing(slot)
    }

    fn entries() -> Vec<UsingObjectEntry> {
        vec![
            UsingObjectEntry {
                object: UsingObjectId::Allocated(10),
                flags: USINGF_DELETE,
                frame: Some(frame(1)),
            },
            UsingObjectEntry {
                object: UsingObjectId::Allocated(20),
                flags: USINGF_FRAME,
                frame: None,
            },
            UsingObjectEntry {
                object: UsingObjectId::Allocated(30),
                flags: USINGF_FRAME | USINGF_DELETE,
                frame: Some(frame(3)),
            },
        ]
    }

    #[test]
    fn rva_15dfe0_clear_objects_runs_back_to_front_then_empties() {
        let mut objects = UsingObjects::with_entries(entries(), vec![2000]);
        let mut log = Log::default();
        objects.clear_objects(&mut log).unwrap();
        assert_eq!(
            log.effects,
            vec![
                ("invalidate", 3),
                ("unlink", 3),
                ("release", 3),
                ("delete", 30),
                // A frame without USINGF_FRAME stays with its owner.
                ("delete", 10),
            ]
        );
        assert!(objects.objects().is_empty());
        // ClearObjects leaves the invalid items alone.
        assert_eq!(objects.invalid_items(), &[2000]);
        objects.clear_invalid_items();
        assert!(objects.invalid_items().is_empty());
    }

    #[test]
    fn refused_effect_keeps_the_entry_and_those_below() {
        let mut objects = UsingObjects::with_entries(entries(), Vec::new());
        let mut log = Log {
            refuse: Some("invalidate"),
            ..Log::default()
        };
        assert_eq!(objects.clear_objects(&mut log), Err("invalidate"));
        assert_eq!(objects.objects(), &entries()[..]);
        assert!(log.effects.is_empty());
        let mut log = Log {
            refuse: Some("delete"),
            ..Log::default()
        };
        assert_eq!(objects.clear_objects(&mut log), Err("delete"));
        assert_eq!(objects.objects(), &entries()[..]);
        // The refused entry stays listed with its frame already released: a
        // replay would release it again, so callers never replay.
        assert_eq!(
            log.effects,
            vec![("invalidate", 3), ("unlink", 3), ("release", 3)]
        );
        // An empty list needs no owner at all.
        let mut empty = UsingObjects::default();
        let mut refusing = Log {
            refuse: Some("invalidate"),
            ..Log::default()
        };
        assert_eq!(empty.clear_objects(&mut refusing), Ok(()));
    }

    #[test]
    fn rva_15dd60_add_object_appends_once() {
        let mut objects = UsingObjects::default();
        let door = |identity| UsingObjectEntry {
            object: UsingObjectId::Door(ActorReferenceId::from_existing(identity)),
            flags: 0,
            frame: None,
        };
        objects.add_object(door(1));
        objects.add_object(door(2));
        objects.add_object(door(1));
        assert_eq!(objects.objects(), &[door(1), door(2)]);
    }

    #[test]
    fn rva_15df10_del_object_moves_the_last_into_the_hole() {
        let door = |identity| UsingObjectEntry {
            object: UsingObjectId::Door(ActorReferenceId::from_existing(identity)),
            flags: 0,
            frame: None,
        };
        let mut objects = UsingObjects::with_entries(vec![door(1), door(2), door(3)], Vec::new());
        assert_eq!(objects.del_object(door(1).object), Ok(true));
        assert_eq!(objects.objects(), &[door(3), door(2)]);
        assert_eq!(objects.del_object(door(1).object), Ok(false));
        // Frame and delete effects have no owner on this path.
        let mut flagged = UsingObjects::with_entries(entries(), Vec::new());
        assert!(flagged.del_object(UsingObjectId::Allocated(10)).is_err());
        assert_eq!(flagged.objects(), &entries()[..]);
    }
}
