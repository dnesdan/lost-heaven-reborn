//! The embedded detector action and its link to C_game's using objects.
#![forbid(unsafe_code)]

use super::{
    use_detector, ActorReferenceId, ActorWorld, BaseActorState, CProgram, DetectorUseBackend,
    FrameReferenceId,
};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::model_loading::ModelArena;
use crate::original_program::RuntimeStage;
use crate::using_object::{
    GameItem, UsingObjectEntry, UsingObjectId, UsingObjectRecord, UsingObjects,
    GAMEITEM_SPECIAL_ACTION,
};

fn sector_for(arena: &ModelArena, mut frame: FrameKey) -> Result<Option<FrameReferenceId>, String> {
    for _ in 0..MAX_LOOKUP_VISITS {
        if arena
            .state(frame)
            .map_err(|e| format!("detector frame: {e:?}"))?
            .kind
            == FrameKind::Sector
        {
            return Ok(Some(arena.lookup_reference(frame)));
        }
        let Some(parent) = arena
            .links(frame)
            .map_err(|e| format!("detector parent: {e:?}"))?
            .parent
        else {
            return Ok(None);
        };
        frame = parent;
    }
    Err("detector sector hierarchy exceeds the frame traversal limit".into())
}

impl ActorWorld {
    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:355-377,453-459.
    // The VM parks the actor after this operation, using the game's dirty flag.
    pub(crate) fn arm_detector_use(
        &mut self,
        arena: &mut ModelArena,
        objects: &mut UsingObjects,
        actor: ActorReferenceId,
        action: i32,
        in_sector: bool,
    ) -> Result<(), String> {
        let index = self.ready(actor).map_err(|e| format!("detector: {e:?}"))?;
        let entry = &mut self.actors[index];
        let detector = entry.detector.as_mut().ok_or("missing detector owner")?;
        let object = UsingObjectId::Detector(actor);
        objects.del_object(object)?;
        let reference = entry.state.frame.ok_or("detector has no frame")?;
        let frame = FrameKey(reference.identity());
        if arena.lookup_reference(frame) != reference {
            return Err("stale detector frame".into());
        }
        let pos = arena
            .frame_world_position(frame)
            .map_err(|e| format!("detector position: {e:?}"))?;
        let sector = if in_sector {
            sector_for(arena, frame)?
        } else {
            None
        };
        detector.using_object = Some(UsingObjectRecord {
            pos,
            radius_sq: 1.5,
            matrix: None,
            flags: 0,
            frame: None,
            actor: Some(actor),
            sector,
            scripted: false,
            item: GameItem {
                id: GAMEITEM_SPECIAL_ACTION,
                ammo_loaded: action,
                using_object: Some(object),
                ..GameItem::default()
            },
        });
        objects.add_object(UsingObjectEntry {
            object,
            flags: 0,
            frame: None,
        });
        detector.wait_for_use = true;
        Ok(())
    }

    pub(crate) fn use_waiting_detector(
        &mut self,
        actor: ActorReferenceId,
        objects: &mut UsingObjects,
        changed: &mut bool,
    ) -> Result<bool, String> {
        let index = self.ready(actor).map_err(|e| format!("detector: {e:?}"))?;
        self.guard_program_dispatch(actor)
            .map_err(|e| format!("detector: {e:?}"))?;
        let entry = &mut self.actors[index];
        let detector = entry.detector.as_mut().ok_or("missing detector owner")?;
        if !detector.wait_for_use {
            return Ok(false);
        }
        let program = detector
            .program
            .as_mut()
            .ok_or("missing detector program")?;
        if !program
            .runtime()
            .is_some_and(|runtime| runtime.stage == RuntimeStage::Ready)
        {
            return Err("detector program is unavailable for use".into());
        }
        let mut backend = Use {
            actor,
            base: &mut entry.state,
            changed,
            program,
            objects,
            result: Ok(()),
        };
        let used = use_detector(&mut detector.wait_for_use, &mut backend);
        backend.result?;
        Ok(used)
    }
}

struct Use<'a> {
    actor: ActorReferenceId,
    base: &'a mut BaseActorState,
    changed: &'a mut bool,
    program: &'a mut CProgram,
    objects: &'a mut UsingObjects,
    result: Result<(), String>,
}

impl DetectorUseBackend for Use<'_> {
    fn set_act_state(&mut self, state: u32) {
        self.result = self
            .base
            .set_act_state(state, Some(self.changed))
            .map(|_| ())
            .map_err(|e| format!("detector SetActState: {e:?}"));
    }

    fn del_using_object(&mut self) {
        if self.result.is_ok() {
            self.result = self
                .objects
                .del_object(UsingObjectId::Detector(self.actor))
                .map(|_| ());
        }
    }

    fn current_command_opcode(&self) -> Option<u32> {
        self.result.as_ref().ok()?;
        let runtime = self.program.runtime()?;
        runtime
            .instructions
            .active()
            .get(runtime.fields.program_counter() as usize)
            .map(|i| i.opcode)
    }

    fn next_command(&mut self) {
        self.program.next_detector_command();
    }
}
