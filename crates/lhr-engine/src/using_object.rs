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
//! two stay separate because the session's composed `C_game::Init` does not
//! reach actor `GameInit`; once it does, `AddObject` must write this owner.
//! No session producer exists yet, so the session's list is empty at `Init`.
//!
//! `C_using_object`, `ClearObjects` and `ClearInvalidItems` are evidenced
//! names; `USINGF_DELETE`, `USINGF_FRAME`, `invalid_items` and the
//! `S_using_object` member names are mafia-re's working names, not original
//! symbols.
#![forbid(unsafe_code)]

use crate::script_scheduler::FrameReferenceId;

/// `S_using_object::flags` bit: the object was allocated by
/// `C_using_object`, which deletes it (tools.h:44).
pub const USINGF_DELETE: u32 = 0x1;
/// `S_using_object::flags` bit: its frame is forgotten, unlinked and
/// released with the object (tools.h:45).
pub const USINGF_FRAME: u32 = 0x2;

/// Owner-scoped identity of one `S_using_object`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct UsingObjectId(pub u32);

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

    /// The special actions the player can't use (`AddInvalidItem`'s ids).
    pub fn invalid_items(&self) -> &[u32] {
        &self.invalid_items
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
            self.effect("delete", object.0)
        }
    }

    fn frame(slot: u32) -> FrameReferenceId {
        FrameReferenceId::from_existing(slot)
    }

    fn entries() -> Vec<UsingObjectEntry> {
        vec![
            UsingObjectEntry {
                object: UsingObjectId(10),
                flags: USINGF_DELETE,
                frame: Some(frame(1)),
            },
            UsingObjectEntry {
                object: UsingObjectId(20),
                flags: USINGF_FRAME,
                frame: None,
            },
            UsingObjectEntry {
                object: UsingObjectId(30),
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
}
