//! A hit and the player's holster key use the same physical handoff.
#![forbid(unsafe_code)]

use super::*;
use crate::human_actor::{box_cancel_destination_pick, BoxCancelDestination, BoxDropNext};

// GAME 0x589754 and 0x589971. PC24 squares Z and Y before adding X.
fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    let [x, y, z] = [0, 1, 2].map(|i| sub(a[i], b[i]));
    add(add(mul(z, z), mul(y, y)), mul(x, x))
}

impl Placements<'_> {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:8649-8676. Test the box
    // origin in each nearby car's local space, including inactive cars.
    fn overlaps_car(&mut self, pos: [f32; 3]) -> Result<bool, String> {
        for &actor in self
            .world
            .source(ActorSource::Static)
            .iter()
            .rev()
            .flatten()
        {
            let base = self.world.state(actor).map_err(error)?;
            if base.actor_type() != ACTOR_CAR || base.act_state() == ACTSTATE_NONE {
                continue;
            }
            let car = live_frame_key(self.arena, base.frame.ok_or("car frame missing")?)?;
            let origin = self.arena.frame_world_position(car).map_err(error)?;
            if distance_squared(origin, pos) >= 100.0 {
                continue;
            }
            let [low, high] = self.arena.hr_bound_volume(car).map_err(error)?.bbox;
            let (inverse, _) = self
                .arena
                .world_matrix(car)
                .map_err(error)?
                .inverse()
                .map_err(error)?;
            let local = inverse.try_transform_point(pos).map_err(error)?;
            if (0..3).all(|i| sub(low[i], 0.4) <= local[i] && local[i] <= add(high[i], 0.4)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:8677-8695 and
    // game/mission/game.cpp:5260-5287,5352-5359. A tie goes back to the
    // last pickup point, relative to its parent's current transform.
    fn cancel_box_drop(&mut self, frame: FrameReferenceId, id: i32) -> Result<bool, String> {
        let pos = self.position(frame)?;
        if !self.overlaps_car(pos)? {
            return Ok(false);
        }
        // BoxPlacementGetEnemyDest (96.83%), GAME 0x5b4010..0x5b4071,
        // REA/Ghidra ev_c851faa811848a85f9c10011f2e4e61686d244ec7fb3d609fd6df3e9aa3b8f1f.
        // LLVM confirms the reverse ID search while the human holds a box.
        let Some(dest) = self.destination(id) else {
            // GAME 0x589930 dereferences a missing destination. When a
            // mission has none, keep the ordinary physical drop available.
            return Ok(false);
        };
        let saved = self
            .lists
            .box_placement_temp
            .iter()
            .rposition(|p| p.frame() == frame);
        let start = if let Some(index) = saved {
            let info = self.lists.box_placement_temp[index];
            let parent = info.parent().ok_or("carried box start parent missing")?;
            let parent = live_frame_key(self.arena, parent)?;
            self.arena
                .world_matrix(parent)
                .map_err(error)?
                .try_transform_point(info.pos())
                .map_err(error)?
        } else {
            [0.0, -10000.0, 0.0]
        };
        let end = self.position(self.lists.box_dests[dest].frame)?;
        let farther = distance_squared(pos, start) > distance_squared(pos, end);
        match box_cancel_destination_pick(farther) {
            BoxCancelDestination::AdvanceNextDest => self.put_down(frame, dest)?,
            BoxCancelDestination::RestoreAndRecompile => {
                let index = saved.ok_or("carried box start unavailable")?;
                let info = self.lists.box_placement_temp[index];
                let root = live_frame_key(self.arena, frame)?;
                let parent = info
                    .parent()
                    .map(|p| live_frame_key(self.arena, p))
                    .transpose()?;
                self.arena
                    .set_frame_position(root, info.pos())
                    .map_err(error)?;
                self.arena
                    .set_frame_direction(root, info.dir(), 0.0)
                    .map_err(error)?;
                self.arena.update_frame(root).map_err(error)?;
                self.arena.link_frame(root, parent, 0).map_err(error)?;
                self.lists.box_placement_temp.swap_remove(index);
                self.add_box(frame, id)?;
                self.recompile()?;
            }
        }
        Ok(true)
    }
}

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:9294-9317. This path
    // does not require a use prompt, an inventory binding or a living player.
    pub(in crate::mission_load_session) fn drop_carried_box(
        &mut self,
        carrier: ActorReferenceId,
    ) -> Result<(), String> {
        let mut boxes = self.box_placements()?;
        let human = boxes.world.human(carrier).map_err(error)?;
        let frame = match human.carried_box() {
            HumanCarriedFrame::Absent => return Ok(()),
            HumanCarriedFrame::UnresolvedPresence => return Err("unresolved carried box".into()),
            HumanCarriedFrame::Frame(frame) => frame,
        };
        if boxes.lists.interrupted_box_action.is_some() {
            return Err("interrupted carried box action cannot be replayed".into());
        }
        let id = human.runtime.box_index;
        let hand = human.runtime.right_hand.ok_or("carried box hand missing")?;
        let owner = boxes
            .world
            .state(carrier)
            .map_err(error)?
            .frame
            .ok_or("carried box owner missing")?;
        let root = live_frame_key(boxes.arena, owner)?;
        check_hand(boxes.arena, hand, root)?;
        let held = live_frame_key(boxes.arena, frame)?;
        if boxes.arena.links(held).map_err(error)?.parent != Some(hand) {
            return Err("carried box outside the carrier hand".into());
        }
        let next = boxes.cancel_box_drop(frame, id).and_then(|cancelled| {
            let human = boxes.world.human(carrier).map_err(error)?;
            Ok(human.box_drop_after_cancel(cancelled))
        });
        let transfer = match next {
            Err(reason) => Err(reason),
            Ok(BoxDropNext::NoBox) => return Err("lost carried box owner".into()),
            Ok(BoxDropNext::Cancelled) => Ok(()),
            Ok(BoxDropNext::StageSceneDrop) => self.launch_carried_box(carrier, held),
        };
        // LinkTo precedes temporary actor initialization. If Init fails
        // after that transfer, the scene already owns the box. Clear the
        // hand once while preserving the original error for the hit or Q.
        if transfer.is_ok()
            || self
                .arena
                .links(held)
                .is_ok_and(|links| links.parent != Some(hand))
        {
            transfer.and(self.end_box_carry(carrier, root))
        } else {
            transfer
        }
    }
}
