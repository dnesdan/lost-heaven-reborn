//! Live spatial bindings used by the host. A script owns its waypoint and
//! chase. The host samples current world positions for the HUD and audio.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, FrameKey, FrameKind, MissionLoadSession};
use crate::actor_world::ACTSTATE_ACTIVE;
use crate::indicators::INDF_COMPASS;
use crate::script_scheduler::FrameReferenceId;
use crate::sledovacka::SledovackaElement;

impl MissionLoadSession {
    /// Host locomotion bypasses the full human Update. Restore its sector
    /// handoff before use checks, including the first frame after a load.
    /// The base joint supplies the sample just as it does on leaving a car
    /// (mafia-re 2a0d9f5 game/actors/C_human.cpp:5694-5721). SetFrameSectorPos
    /// preserves the world transform and honors locked sector ancestors.
    pub(super) fn refresh_foot_sector(&mut self) -> Result<(), String> {
        if self.gameplay_tick.in_car.is_some() || self.gameplay_tick.in_tram.is_some() {
            return Ok(());
        }
        let Some(actor) = self.resolve_gameplay_player_actor() else {
            return Ok(());
        };
        let Some(root) = self.resolve_live_actor_frame(actor) else {
            return Ok(());
        };
        let Some(human) = self
            .loader
            .as_ref()
            .and_then(|loader| loader.content.actors.world.human(actor).ok())
        else {
            return Ok(());
        };
        if human.car().is_some() {
            return Ok(());
        }
        let Some(base) = human.base_frame() else {
            return Ok(());
        };
        let error = |e| format!("player sector: {e:?}");
        let Some(parent) = self.arena.links(root).map_err(error)?.parent else {
            return Ok(());
        };
        // A recorder, vehicle or scripted parent retains its attachment.
        if self.arena.state(parent).map_err(error)?.kind != FrameKind::Sector {
            return Ok(());
        }
        let Some(scene) = self
            .scene()
            .map_err(|why| format!("player scene: {why:?}"))?
        else {
            return Ok(());
        };
        let joint = FrameKey(base.identity());
        if self.arena.lookup_reference(joint) != base {
            return Err("player sector: stale base joint".into());
        }
        let point = self.arena.frame_world_position(joint).map_err(error)?;
        self.arena
            .set_frame_sector_pos(scene, root, point)
            .map_err(error)?;
        Ok(())
    }

    fn compass_position(&mut self, reference: FrameReferenceId) -> Option<[f32; 2]> {
        let key = FrameKey(reference.identity());
        if self.arena.lookup_reference(key) != reference {
            return None;
        }
        let [x, _, z] = self.arena.frame_world_position(key).ok()?;
        (x.is_finite() && z.is_finite()).then_some([x, z])
    }

    /// The chase manager can also run MOVETO orders for civilians. A radar
    /// entry by itself does not imply a hostile vehicle.
    pub fn is_player_pursuer(&self, car: ActorReferenceId) -> bool {
        self.sledovacka
            .elements()
            .iter()
            .any(|e| e.car == car && self.chases_player(e))
    }

    fn chases_player(&self, order: &SledovackaElement) -> bool {
        let (Some(target), Some(player), Some(loader)) =
            (order.target, self.game_inline.get_player(), &self.loader)
        else {
            return false;
        };
        let world = &loader.content.actors.world;
        // A passenger can be the target. Re-read their current vehicle so
        // getting out immediately removes the threat from the other car.
        let same_car = self.gameplay_tick.in_car.is_some_and(|car| {
            world
                .human(target)
                .is_ok_and(|human| human.car() == Some(car))
        });
        (target == player || same_car)
            && order.script_owner.is_some()
            && order.status == 0
            && world
                .state(order.car)
                .is_ok_and(|base| base.act_state() == ACTSTATE_ACTIVE && !base.get_dead())
    }

    pub(super) fn sample_script_guidance(&mut self) {
        let vm = &self.gameplay_tick.mission_scripts;
        let destination = vm.compass_target.filter(|_| {
            !vm.mission_ended
                && self.pending_mission_change().is_none()
                && self
                    .indicators
                    .as_ref()
                    .is_some_and(|hud| hud.is_shown(INDF_COMPASS))
        });
        self.gameplay_tick.script_waypoint =
            destination.and_then(|frame| self.compass_position(frame));
        if self.gameplay_tick.mise01.active {
            let tracking = self
                .sledovacka
                .elements()
                .iter()
                .any(|e| self.chases_player(e));
            self.gameplay_tick.mise01.observe(
                self.gameplay_tick.in_car.is_some(),
                tracking,
                self.gameplay_tick.script_waypoint.is_some(),
                self.pending_mission_change().is_some(),
            );
        }
    }

    pub(super) fn nearest_script_pursuer_pos(
        &self,
        player_xz: [f32; 2],
    ) -> Option<(f32, [f32; 3])> {
        let world = &self.loader.as_ref()?.content.actors.world;
        self.sledovacka
            .elements()
            .iter()
            .filter(|e| self.chases_player(e))
            .filter_map(|e| {
                let pos = world.car(e.car).ok()?.drive_position().ok()?;
                let d = super::dist_xz_finite(player_xz, [pos[0], pos[2]])?;
                Some((d, pos))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}
