//! Parking at C_game::Init. The PC calls GarageGameInit after the camera
//! mode change and before the 0.9 progress update (GAME 0x5a36bc..0x5a36cb).
//! mafia-re 2a0d9f5 game/mission/game.cpp:955-959 and
//! game/ui/g_loadsave.cpp:2987-3078. Both branches and the marker scan
//! checked against REA, Game.exe 0x60baf0..0x60c63e.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, MissionLoadSession, ACTOR_CAR, MAX_GARAGE_CARS};
use crate::actor_world::get_frame_actor;
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::FrameKey;
use crate::mission_content_loading::SetupActorKind;
use crate::mission_load_session::{
    car_game_init::PlacedCarShadows, game_tick::script_vehicle::borrow_vehicles,
};
use crate::model_loading::ModelKey;
use crate::native_precision::{add, mul};
use crate::original_program::ScriptPresentationWorld;
use crate::scene_ownership::SceneKey;

fn detail(error: impl std::fmt::Debug) -> String {
    format!("GarageGameInit: {error:?}")
}

impl MissionLoadSession {
    pub(in crate::mission_load_session) fn garage_game_init(&mut self) -> Result<(), String> {
        if self.garage_session.init_interrupted {
            return Err("interrupted GarageGameInit".into());
        }
        // The arriving driver's CarIsStolen binding survives both stores.
        self.garage_session.flags = Default::default();
        if self
            .load_save_progress
            .garage
            .slots
            .iter()
            .all(|slot| slot.car == 0)
        {
            return Ok(());
        }
        self.garage_session.init_interrupted = true;
        self.with_garage_precision(Self::park_garage_cars)?;
        self.garage_session.init_interrupted = false;
        Ok(())
    }

    fn park_garage_cars(&mut self) -> Result<(), String> {
        let scene = self
            .scene()
            .map_err(detail)?
            .ok_or("garage needs a scene")?;
        if super::manager::garage_marker_a(&self.arena, scene)
            .map_err(detail)?
            .is_none()
        {
            return Ok(());
        }
        let mut parks = 0..MAX_GARAGE_CARS;
        for index in 0..MAX_GARAGE_CARS {
            let slot = self.load_save_progress.garage.slots[index];
            if slot.car == 0 {
                continue;
            }
            // GAME 0x60bb53..0x60bbc6. Even a car already attached at
            // the mission entrance consumes the next *existing* marker.
            let marker = loop {
                let Some(number) = parks.next() else {
                    return Ok(());
                };
                let name = format!("park{number:02}");
                if let Some(frame) = self
                    .arena
                    .scene_find_frame(scene, Some(name.as_bytes()), 0xffff, MAX_LOOKUP_VISITS)
                    .map_err(detail)?
                {
                    break frame;
                }
            };
            if slot.actor.is_some() {
                continue;
            }
            let mut file = [0; 128];
            if !self
                .car_database
                .get_car_model(slot.car, &mut file, false)
                .map_err(detail)?
            {
                return Err(format!(
                    "unknown garage car {:#x} in slot {index}",
                    slot.car
                ));
            }
            let file = file.split(|&byte| byte == 0).next().unwrap_or_default();
            if file.len() <= 6
                || file.iter().any(|&b| matches!(b, b'/' | b'\\' | b':'))
                || file.windows(2).any(|s| s == b"..")
            {
                return Err(format!("invalid garage car model in slot {index}"));
            }
            let actor = if let Some((actor, model)) = self.take_buffered_garage_car(file)? {
                self.repark_garage_car(scene, actor, model, marker, index)?;
                actor
            } else {
                let Some(actor) = self.create_garage_car(scene, file, marker, index)? else {
                    continue;
                };
                actor
            };
            self.calm_vehicle_in_session(actor, 40)?;
            self.actor_lists.inactive_actors.push(actor);
            self.load_save_progress.garage.slots[index].actor =
                Some(self.garage_session.bind(actor)?);
            if let Some(hud) = &mut self.indicators {
                hud.radar_add_car(Some(actor), 0xffc0_c0c0);
            }
        }
        Ok(())
    }

    // GAME 0x60bc43..0x60bff1 and 0x60c0b1..0x60c472. The offset is
    // the model hierarchy's local maximum Z along the marker's world
    // direction. The PC stores each product before the position addition.
    fn place_garage_model(
        &mut self,
        scene: SceneKey,
        model: ModelKey,
        marker: FrameKey,
        index: usize,
    ) -> Result<Option<[f32; 3]>, String> {
        let frame = model.root();
        let primary = self.arena.scene_primary_sector(scene).map_err(detail)?;
        self.arena
            .link_frame(frame, Some(primary.frame()), 0)
            .map_err(detail)?;
        let [min, max] = self.arena.hr_bound_volume(frame).map_err(detail)?.bbox;
        // An empty hierarchy retains the constructor's inverted bounds.
        // Never feed that sentinel into a world transform or collision grid.
        if !(0..3)
            .all(|axis| min[axis].is_finite() && max[axis].is_finite() && min[axis] <= max[axis])
        {
            return Ok(None);
        }
        let z = max[2];
        let dir = self.arena.frame_world_direction(marker).map_err(detail)?;
        let origin = self.arena.frame_world_position(marker).map_err(detail)?;
        let pos = std::array::from_fn(|axis| add(origin[axis], mul(dir[axis], z)));
        self.arena.set_frame_position(frame, pos).map_err(detail)?;
        self.arena
            .set_frame_direction(frame, dir, 0.0)
            .map_err(detail)?;
        let name = format!("g_car_{index}");
        self.arena
            .rename_original_model(model, Some(name.as_bytes()))
            .map_err(detail)?;
        self.arena.update_frame(frame).map_err(detail)?;
        let world_pos = self.arena.frame_world_position(frame).map_err(detail)?;
        self.arena
            .set_frame_sector_pos(scene, frame, world_pos)
            .map_err(detail)?;
        Ok(Some(world_pos))
    }

    // CreateActor registers the global identity. Base GameInit owns the
    // frame's actor slot. GarageGameInit adds only to the inactive list,
    // outside the already completed mission ActorsGameInit pass.
    // mafia-re 2a0d9f5 game/mission/Mission.cpp:219-232,305-306 and
    // game/ui/g_loadsave.cpp:3020-3053.
    fn create_garage_car(
        &mut self,
        scene: SceneKey,
        file: &[u8],
        marker: FrameKey,
        index: usize,
    ) -> Result<Option<ActorReferenceId>, String> {
        let model = self
            .driver
            .create_model_frame(&mut self.arena, &self.resources, scene)
            .map_err(detail)?;
        let frame = model.root();
        let mut attached = false;
        let result = (|| {
            let status = self
                .caches
                .open_static_model(
                    &mut self.arena,
                    &self.installation,
                    model,
                    file,
                    &mut self.cache_memory,
                )
                .map_err(detail)?;
            if status != 0 {
                return Ok(None);
            }
            if self
                .place_garage_model(scene, model, marker, index)?
                .is_none()
            {
                return Ok(None);
            }
            self.sanitize_missing_traffic_light_projector_properties(model)?;
            let reference = self.arena.lookup_reference(frame);
            let owner = &mut self
                .loader
                .as_mut()
                .ok_or("garage needs an actor factory")?
                .content;
            let actor = owner
                .create_setup_actor(SetupActorKind::Car)
                .map_err(detail)?
                .ok_or("garage car allocation failed")?;
            let init =
                owner.init_setup_actor(actor, reference, &mut self.arena, &self.installation);
            let state = owner.actors.world.state_mut_inner(actor).map_err(detail)?;
            if state.frame == Some(reference) {
                // Transfer the creator's frame reference even if Init stopped
                // after attachment. The actor destructor is now its only owner.
                state.set_own_frame(true);
                attached = true;
            }
            if !init.map_err(detail)? {
                owner.release_diff_actor(actor, &mut self.arena)?;
                return Ok(None);
            }
            if !attached {
                return Err("garage car initialized without its model".into());
            }
            // GetCarParams clears the level bits. The early SetActualLevel
            // cannot select a table before GameInit loads it and selects 0.
            // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:2273-2299,3039-3040
            // and game/vehicles/C_car.cpp:928-932,994-996,1037-1042.
            self.car_game_init_in_session(scene, actor)?;
            Ok(Some(actor))
        })();
        if !attached {
            self.arena.link_frame(frame, None, 0).map_err(detail)?;
            self.arena.release(frame).map_err(detail)?;
        }
        result
    }

    // mafia-re 2a0d9f5 game/mission/Mission.cpp:1932-1957. The buffer
    // stores legacy keys. Resolve the generation through the frame's live
    // actor record, never through an unscoped integer or a model-name scan
    // of the current mission's other cars.
    fn take_buffered_garage_car(
        &mut self,
        file: &[u8],
    ) -> Result<Option<(ActorReferenceId, ModelKey)>, String> {
        for (index, entry) in self.frame_actor_buffer.iter().enumerate().rev() {
            let Some(token) = entry.actor else { continue };
            if !entry.name.eq_ignore_ascii_case(file) {
                continue;
            }
            let record = get_frame_actor(&self.arena, entry.frame)?
                .ok_or("buffered garage actor has no record")?;
            let actor = self
                .arena
                .actor_data_record(record)
                .map_err(detail)?
                .ok_or("empty buffered garage actor record")?;
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("garage needs an actor world")?
                .content
                .actors
                .world;
            let state = world.state_mut_inner(actor).map_err(detail)?;
            if token.0 != actor.identity()
                || state.frame != Some(self.arena.lookup_reference(entry.frame))
            {
                return Err("stale buffered garage actor".into());
            }
            if state.actor_type() != ACTOR_CAR {
                continue;
            }
            if self.actor_lists.active_actors.contains(&actor)
                || self.actor_lists.inactive_actors.contains(&actor)
                || self.load_save_progress.garage.slots.iter().any(|slot| {
                    slot.actor
                        .and_then(|id| self.garage_session.actors.get(id as usize))
                        == Some(&actor)
                })
            {
                return Err("buffered garage car is already in use".into());
            }
            if state.rebirth() {
                self.game_inline.set_act_state_changed(true);
            }
            let model = ModelKey(self.frame_actor_buffer.swap_remove(index).frame);
            // FrmActBuff_GetActor resets and fills the tank before the
            // garage takes the car out of play for its new placement.
            self.reset_buffered_garage_car(actor, true)?;
            return Ok(Some((actor, model)));
        }
        Ok(None)
    }

    // The host creates a new world at scene changes. Only retained actors
    // in this world's frame-actor buffer can take the reuse path. Reuse
    // the session's vehicle repair, seat, shadow and collision owners.
    // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3054-3076 and
    // game/vehicles/C_car.cpp:2055-2131.
    fn repark_garage_car(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        model: ModelKey,
        marker: FrameKey,
        index: usize,
    ) -> Result<(), String> {
        self.car_deactivate_in_session(actor, 0)?;
        self.arena.set_frame_on(model.root(), 1).map_err(detail)?;
        let pos = self
            .place_garage_model(scene, model, marker, index)?
            .ok_or("buffered garage car has no valid hierarchy bounds")?;
        self.loader
            .as_mut()
            .ok_or("garage needs an actor world")?
            .content
            .actors
            .world
            .state_mut_inner(actor)
            .map_err(detail)?
            .set_pos(pos);
        self.reset_buffered_garage_car(actor, false)
    }

    fn reset_buffered_garage_car(
        &mut self,
        actor: ActorReferenceId,
        fill_tank: bool,
    ) -> Result<(), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("garage needs an actor world")?
            .content
            .actors
            .world;
        world.set_actor_dead(actor, false).map_err(detail)?;
        let mut view = ScriptPresentationWorld {
            actors: world,
            arena: &mut self.arena,
            scene: self.scene.ok_or("garage needs the live scene")?,
        };
        let shadows = PlacedCarShadows {
            driver: &mut self.driver,
            resources: &self.resources,
            lists: &mut self.game_lists,
            database: &self.car_database,
        };
        borrow_vehicles!(self).reset_placed_car(
            &mut view,
            &mut self.game_inline,
            shadows,
            actor,
        )?;
        let (car, services) = world.car_and_services_mut(actor).map_err(detail)?;
        car.reset_arrival_motion(0.0)?;
        car.repair_incoming_car(services)?;
        if fill_tank {
            car.publish_host_fuel(1.0)?;
        }
        Ok(())
    }
}
