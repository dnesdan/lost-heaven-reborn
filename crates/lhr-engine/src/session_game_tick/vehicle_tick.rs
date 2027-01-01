//! Vehicle boarding, driving physics, garage spawning, carcyclopedia, carjacking, and dynamic OBBs.
#![forbid(unsafe_code)]

use super::*;

struct PuncturedWheelSummary {
    flags: [bool; 4],
    any: bool,
    left_flats: u8,
    right_flats: u8,
    front_flats: u8,
    rear_flats: u8,
}

struct DrivingStepContext {
    punctured: PuncturedWheelSummary,
    championship_hold_grid: bool,
    throttle: f32,
    brake_or_rev: f32,
    steer_input: f32,
    handbrake: bool,
    fuel_empty: bool,
    params: VehicleDriveParams,
}

struct DriveGroundSample {
    slope_sin: f32,
    ground_y_opt: Option<f32>,
    surface_grip: f32,
}

struct DriveIntegrationStep {
    drive: VehicleDriveStepOutput,
    speed: f32,
    applied_throttle: f32,
    steer: f32,
}

struct DrivingCollisionOutcome {
    next_pos: [f32; 3],
    speed: f32,
    coll: super::super::VehicleCollisionResolution,
}

impl MissionLoadSession {
    /// Cleanly exit (if seated), tear down any live `ActorVtable::Car` actor & GameInit
    /// state, unlink, close, and release any 3D vehicle spawned from Salieri's Garage (`F6`)
    /// with guaranteed `zero_leaks=true`.
    pub fn release_garage_spawned_car(&mut self) {
        let spawned_actor = self.gameplay_tick.garage_spawned_car_actor.take();
        let spawned_model = self.gameplay_tick.garage_spawned_car.take();
        let spawned_record = self.gameplay_tick.garage_spawned_car_record.take();
        self.gameplay_tick.garage_spawned_car_name = None;

        if spawned_actor.is_none() && spawned_model.is_none() && spawned_record.is_none() {
            return;
        }

        let primary_sector = self
            .scene()
            .ok()
            .flatten()
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sector| sector.frame());
        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);

        // If Tommy is currently driving/seated inside this garage car, exit cleanly first.
        if let Some(actor) = spawned_actor {
            if self.gameplay_tick.in_car == Some(actor) {
                let _ = self.exit_car_for_restore(player_actor, player_frame, primary_sector);
            }
        }
        if let Some(model) = spawned_model {
            let root = model.root();
            if let Some(pframe) = player_frame {
                let parent_is_garage_car = self
                    .arena
                    .graph
                    .frame_parent_key(pframe)
                    .ok()
                    .flatten()
                    .is_some_and(|parent| parent == root);
                if parent_is_garage_car {
                    let restore_parent = self
                        .gameplay_tick
                        .player_pre_car_parent
                        .take()
                        .filter(|&p| self.arena.frame(p).is_ok())
                        .or(primary_sector);
                    let _ = self.arena.link_frame(pframe, restore_parent, 0);
                    let _ = self.arena.set_frame_on(pframe, 1);
                    let _ = self.arena.update_frame(pframe);
                }
            }
        }

        if let Some(actor) = spawned_actor {
            let root = spawned_model
                .map(|m| m.root())
                .or_else(|| self.resolve_live_actor_frame(actor));
            let orig_root_ref = root
                .filter(|&f| self.arena.frame(f).is_ok())
                .map(|f| self.arena.lookup_reference(f));

            let _ = self.retire_script_drive(actor);
            let _ = self.car_deactivate_in_session(actor, 0);
            self.actor_lists.active_actors.retain(|&id| id != actor);
            self.actor_lists.inactive_actors.retain(|&id| id != actor);
            if let Some(hud) = &mut self.indicators {
                hud.radar_remove_car(actor);
            }
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                let _ = world.invalidate_temporary_links(actor, None);
                if let Some(p_id) = player_actor {
                    if let Ok(player) = world.player_mut(p_id) {
                        if player.watched_car() == Some(actor) {
                            player.clear_watched_car();
                        }
                    }
                }
            }
            let _ = self.car_game_done_in_session(actor);
            if let Some(frame) = root {
                if self.arena.frame(frame).is_ok() {
                    let frame_ref = self.arena.lookup_reference(frame);
                    self.fires.remove_for_frame(frame_ref);
                    self.forget_removed_vehicle(actor, frame);
                    if let Ok(Some(record)) =
                        crate::actor_world::get_frame_actor(&self.arena, frame)
                    {
                        if self.arena.actor_data_record(record).ok().flatten() == Some(actor) {
                            let _ =
                                crate::actor_world::set_frame_actor(&mut self.arena, frame, None);
                            let _ = self.arena.set_actor_data_record(record, None);
                            let _ = self.arena.retire_actor_data_record(record);
                        }
                    }
                    let _ = self.arena.link_frame(frame, None, 0);
                }
            }
            if let Some(record) = spawned_record {
                let _ = self.arena.set_actor_data_record(record, None);
                let _ = self.arena.retire_actor_data_record(record);
            }
            self.sledovacka.invalidate_chase_links(actor);
            self.game_lists.diff_actors.retain(|&id| id != actor);
            self.gameplay_tick.unlocked_cars.retain(|&id| id != actor);
            if let Some(loader) = self.loader.as_mut() {
                loader.content.actors.world.unload_actor(Some(actor));
                let _ = loader.content.release_diff_actor(actor, &mut self.arena);
            }
            // Safety net: if the car actor did not own/release its frame, close & release it now.
            if let (Some(model), Some(frame_ref)) = (spawned_model, orig_root_ref) {
                let frame = model.root();
                if self.arena.lookup_reference(frame) == frame_ref
                    && self.arena.frame(frame).is_ok()
                {
                    let _ = self.arena.link_frame(frame, None, 0);
                    if self
                        .arena
                        .state(frame)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(model);
                    }
                    let _ = self.arena.release(frame);
                }
            }
            return;
        }

        if let Some(record) = spawned_record {
            let _ = self.arena.set_actor_data_record(record, None);
            let _ = self.arena.retire_actor_data_record(record);
        }
        if let Some(model) = spawned_model {
            let root = model.root();
            if self.arena.frame(root).is_ok() {
                let _ = self.arena.link_frame(root, None, 0);
                if self
                    .arena
                    .state(root)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(model);
                }
                let _ = self.arena.release(root);
            }
        }
    }

    /// Spawn a real boardable, drivable `ActorVtable::Car` vehicle from Salieri's
    /// Garage (`F6`) `4.5 m` in front of Tommy, snapped to the ground and oriented
    /// along `player_yaw`, registered cleanly in `ActorSource::Primary` & `primary_sector`
    /// with guaranteed zero-leak teardown on re-spawn, save-load, retry, and `dispose()`.
    ///
    /// If actor creation/binding fails for an unusual model, falls back safely without
    /// leaking any frame, model, sound, actor, or actor-data record.
    ///
    /// Returns `Ok(true)` if a `.4ds` candidate opened and was placed, or `Ok(false)`
    /// cleanly with zero leaks if no candidate model exists in the active installation.
    pub fn spawn_garage_vehicle(&mut self, model_id: &str) -> Result<bool, String> {
        use crate::actor_world::{get_frame_actor, set_frame_actor};
        use crate::mission_content_loading::SetupActorKind;

        self.release_garage_spawned_car();
        let candidates = crate::city_services::spawn_model_candidates_for_garage_id(model_id);
        let scene = self.scene().ok().flatten();
        let primary_sector = scene
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sector| sector.frame());
        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);
        let player_pos = player_frame
            .and_then(|f| self.frame_world_or_local_pos(f))
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()));
        let player_yaw = wrap_angle(finite_or_zero(self.gameplay_tick.player_yaw));
        let (sin_y, cos_y) = player_yaw.sin_cos();
        let cx = flush_pc24(player_pos[0] + sin_y * 4.5);
        let cz = flush_pc24(player_pos[2] + cos_y * 4.5);
        let cy = self.query_ground_height([cx, player_pos[1], cz]);
        let car_pos = [cx, cy, cz];
        let car_dir = direction_from_yaw(player_yaw);

        for cand in candidates {
            if self
                .installation
                .read_optional(&cand)
                .ok()
                .flatten()
                .is_none()
            {
                continue;
            }
            let model = if let Some(scene_key) = scene {
                self.driver
                    .create_model_frame(&mut self.arena, &self.resources, scene_key)
                    .map_err(|err| format!("failed to allocate garage vehicle model: {err:?}"))?
            } else {
                self.arena
                    .create_model()
                    .map_err(|err| format!("failed to allocate garage vehicle model: {err:?}"))?
            };
            let input_name = weapon_open_input_name(&cand);
            match self
                .arena
                .open_original_static_model(model, &self.installation, &input_name)
            {
                Ok(_content) => {
                    let root = model.root();
                    let _ = self
                        .arena
                        .load_plain_visual_resources(model, &self.installation);
                    let _ = self
                        .arena
                        .rename_original_model(model, Some(b"salieri_garage_car"));
                    // CRITICAL ZERO-LEAK RULE: NEVER call `scene_add_frame`;
                    // linking under `primary_sector` keeps frame refcount = 1.
                    let _ = self.arena.link_frame(root, primary_sector, 0);
                    let _ = self.arena.set_frame_position(root, car_pos);
                    let _ = self.arena.set_frame_direction(root, car_dir, 0.0);
                    let _ = self.arena.set_frame_on(root, 1);
                    let _ = self.arena.update_frame(root);
                    let _ = self.sanitize_missing_traffic_light_projector_properties(model);

                    // Upgrade to a real boardable, drivable `ActorVtable::Car` actor when
                    // the session actor factory is live.
                    let can_spawn_actor = self
                        .loader
                        .as_ref()
                        .is_some_and(|l| l.content.admits_game_actors());
                    if can_spawn_actor {
                        let reference = self.arena.lookup_reference(root);
                        let created_actor = self
                            .loader
                            .as_mut()
                            .and_then(|l| l.content.create_setup_actor(SetupActorKind::Car).ok())
                            .flatten();
                        if let Some(actor) = created_actor {
                            let mut attached = false;
                            let init_res = self.loader.as_mut().map(|loader| {
                                let res = loader.content.init_setup_actor(
                                    actor,
                                    reference,
                                    &mut self.arena,
                                    &self.installation,
                                );
                                if let Ok(state) =
                                    loader.content.actors.world.state_mut_inner(actor)
                                {
                                    if state.frame == Some(reference) {
                                        state.set_own_frame(true);
                                        attached = true;
                                    }
                                }
                                res
                            });
                            let actor_ready = matches!(init_res, Some(Ok(_))) && attached;
                            if actor_ready {
                                // Run full retail `C_car::GameInit` when `C_car::Init` succeeded
                                // and a live scene is available; safely roll back GameInit if an
                                // unusual model lacks auxiliary tables while keeping the actor drivable.
                                if matches!(init_res, Some(Ok(true))) {
                                    if let Some(scene_key) = scene {
                                        if self.car_game_init_in_session(scene_key, actor).is_err()
                                        {
                                            let _ = self.car_game_done_in_session(actor);
                                        }
                                    }
                                }
                                let mut created_record = None;
                                if get_frame_actor(&self.arena, root).ok().flatten().is_none() {
                                    if let Ok(record) =
                                        self.arena.create_actor_data_record(Some(actor))
                                    {
                                        if set_frame_actor(&mut self.arena, root, Some(record))
                                            .is_ok()
                                        {
                                            created_record = Some(record);
                                        } else {
                                            let _ = self.arena.set_actor_data_record(record, None);
                                            let _ = self.arena.retire_actor_data_record(record);
                                        }
                                    }
                                }
                                let registered = self.loader.as_mut().is_some_and(|loader| {
                                    loader.content.add_setup_actor(actor).is_ok()
                                });
                                if registered {
                                    // Keep pose synchronized after `GameInit` / registration.
                                    let _ = self.arena.link_frame(root, primary_sector, 0);
                                    let _ = self.arena.set_frame_position(root, car_pos);
                                    let _ = self.arena.set_frame_direction(root, car_dir, 0.0);
                                    let _ = self.arena.set_frame_on(root, 1);
                                    let _ = self.arena.update_frame(root);
                                    if let Some(Ok(base)) = self.loader.as_mut().map(|loader| {
                                        loader.content.actors.world.state_mut_inner(actor)
                                    }) {
                                        base.set_pos(car_pos);
                                        base.set_dir(car_dir);
                                    }
                                    if !self.gameplay_tick.unlocked_cars.contains(&actor) {
                                        self.gameplay_tick.unlocked_cars.push(actor);
                                    }
                                    self.gameplay_tick.garage_spawned_car = Some(model);
                                    self.gameplay_tick.garage_spawned_car_actor = Some(actor);
                                    self.gameplay_tick.garage_spawned_car_record = created_record;
                                    self.gameplay_tick.garage_spawned_car_name =
                                        Some(model_id.to_string());
                                    return Ok(true);
                                }
                                // Registration failed: tear down actor + record cleanly.
                                let _ = self.car_game_done_in_session(actor);
                                if let Some(record) = created_record {
                                    let _ = set_frame_actor(&mut self.arena, root, None);
                                    let _ = self.arena.set_actor_data_record(record, None);
                                    let _ = self.arena.retire_actor_data_record(record);
                                }
                            }
                            // Actor binding failed: release actor without leaking its frame or memory.
                            let _ = self.arena.link_frame(root, None, 0);
                            if let Some(loader) = self.loader.as_mut() {
                                loader.content.actors.world.unload_actor(Some(actor));
                                let _ = loader.content.release_diff_actor(actor, &mut self.arena);
                            }
                            // If `attached == true`, `release_diff_actor` already released `root`.
                            // Re-open or try next candidate; if `!attached`, keep static fallback below.
                            if attached {
                                if self.arena.lookup_reference(root) == reference
                                    && self.arena.frame(root).is_ok()
                                {
                                    let _ = self.arena.close(model);
                                    let _ = self.arena.release(root);
                                }
                                continue;
                            }
                            let _ = self.arena.link_frame(root, primary_sector, 0);
                            let _ = self.arena.update_frame(root);
                        }
                    }

                    // Safe static-model fallback when no actor factory is available (zero leaks).
                    self.gameplay_tick.garage_spawned_car = Some(model);
                    self.gameplay_tick.garage_spawned_car_actor = None;
                    self.gameplay_tick.garage_spawned_car_record = None;
                    self.gameplay_tick.garage_spawned_car_name = Some(model_id.to_string());
                    return Ok(true);
                }
                Err(mut failure) => {
                    let _ = self
                        .arena
                        .transfer_shared_model_content(&mut failure.partial);
                    let _ = self.arena.close(model);
                    let _ = self.arena.release(model.root());
                }
            }
        }
        Ok(false)
    }

    /// The occupied vehicle follows the mission lighting unless its driver
    /// has switched the lamps manually. Other vehicles keep their own lights.
    pub fn headlights_active(&self) -> bool {
        self.gameplay_tick.in_car.is_some()
            && !self.gameplay_tick.player_vehicle_disabled()
            && self
                .gameplay_tick
                .city_tick
                .driver_headlights(self)
                .or_else(|| {
                    self.gameplay_tick
                        .in_car
                        .and_then(|car| self.vehicle_main_lights(car))
                })
                .unwrap_or_else(|| self.game_inline.night_mission())
    }

    pub(super) fn board_car_immediately(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        player_actor: Option<ActorReferenceId>,
        pframe: FrameKey,
    ) -> Result<(), String> {
        self.board_driver_with_fallback(
            car_actor,
            car_frame,
            player_actor,
            pframe,
            self.gameplay_tick.driver_seat(car_actor),
        )
    }

    /// Freeride and interactive entry share the live seat transfer. Only a
    /// legacy host model without a seat table needs a caller-provided offset.
    pub(in crate::mission_load_session) fn board_driver_with_fallback(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        player_actor: Option<ActorReferenceId>,
        pframe: FrameKey,
        fallback_pos: [f32; 3],
    ) -> Result<(), String> {
        if !self.gameplay_tick.race_allows_car(car_actor) {
            return Err("a rival occupies this racer".into());
        }
        // Carjacking: if boarding an occupied active traffic car, eject the traffic
        // driver cleanly outside the door with panic reaction and police witness alert.
        self.eject_carjacked_traffic_driver(car_actor, car_frame);
        self.begin_car_entry_transition(CarEntryPhase::Entering, car_frame, false);
        self.gameplay_tick.ledge_vault = None;
        if self.board_live_driver(player_actor, car_actor)? {
            if let Ok(car_pos) = self.arena.frame_world_position(car_frame) {
                self.gameplay_tick.vehicle_drive.current_y = flush_pc24(car_pos[1]);
            }
            return Ok(());
        }
        self.gameplay_tick
            .commandeer_traffic_car(car_actor, car_frame);

        self.gameplay_tick.player_pre_car_parent =
            self.arena.links(pframe).ok().and_then(|links| links.parent);

        self.arena
            .link_frame(pframe, Some(car_frame), 0)
            .map_err(|error| format!("board car LinkTo: {error:?}"))?;
        self.arena
            .set_frame_position(pframe, fallback_pos)
            .map_err(|error| format!("board car SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(pframe, [0.0, 0.0, 1.0], 0.0)
            .map_err(|error| format!("board car SetDir: {error:?}"))?;
        self.arena
            .set_frame_on(pframe, 1)
            .map_err(|error| format!("board car SetOn(1): {error:?}"))?;
        self.arena
            .update_frame(pframe)
            .map_err(|error| format!("board car Update: {error:?}"))?;
        self.apply_player_blended_animation(
            pframe,
            self.desired_player_anim_key(&GameplayInputState::default(), true, false),
            0,
            0.0,
            true,
        )?;

        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            let world = &mut loader.content.actors.world;
            if let Ok(human) = world.human_mut(actor) {
                // Legacy host entry for models without a parsed seat table.
                human.apply_do_aimed(false);
                script_vehicle::rider_collisions(
                    human,
                    &mut self.collision,
                    &mut self.arena,
                    false,
                )?;
                human.apply_intern_use_car(car_actor, 0, 1);
                human
                    .inventory_mut()
                    .system_mut()
                    .set_in_car(true, None, &[]);
                human.runtime.last_car = Some(car_actor);
                human.runtime.pos = fallback_pos;
                human.set_dir([0.0, 0.0, 1.0]);
                if let Ok(base) = world.state_mut_inner(actor) {
                    base.set_pos(fallback_pos);
                    base.set_dir([0.0, 0.0, 1.0]);
                }
                if let Ok(player) = world.player_mut(actor) {
                    player.apply_fade_reset();
                }
                if let Ok(car) = world.car_mut(car_actor) {
                    car.set_dynamic_colls_on(true, car.dynamic_colls_unknown());
                }
            }
        }

        let car_dir = self
            .arena
            .frame_world_direction(car_frame)
            .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
        self.gameplay_tick.in_car = Some(car_actor);
        self.sync_driver_limiter();
        if !self.gameplay_tick.unlocked_cars.contains(&car_actor) {
            self.gameplay_tick.unlocked_cars.push(car_actor);
        }
        self.sync_driven_vehicle();
        self.gameplay_tick.crouching = false;
        self.gameplay_tick.airborne = false;
        self.gameplay_tick.vertical_vel_mps = 0.0;
        self.gameplay_tick.player_yaw = yaw_from_direction(car_dir);
        self.gameplay_tick.car_speed_mps = 0.0;
        self.gameplay_tick.prev_car_speed_mps = 0.0;
        self.gameplay_tick.car_steer_rad = 0.0;
        self.gameplay_tick.car_gear = 1;
        self.gameplay_tick.car_rpm = 0.15;
        self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
        if let Ok(car_pos) = self.arena.frame_world_position(car_frame) {
            self.gameplay_tick.vehicle_drive.current_y = flush_pc24(car_pos[1]);
        }

        let mut settings = GameplayCameraSettings;
        let _ = self
            .camera_runtime
            .set_car(&mut self.arena, Some(car_frame), &mut settings);

        if let Some(indicators) = self.indicators.as_mut() {
            indicators.radar_set_player_car(Some(car_actor));
            indicators.add_flags(INDF_TACHOMETR);
        }

        Ok(())
    }

    pub(super) fn find_nearest_boardable_car(
        &mut self,
        player_pos: [f32; 3],
    ) -> Option<(ActorReferenceId, FrameKey)> {
        let mut candidates: Vec<(ActorReferenceId, FrameKey)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if candidates.iter().any(|(existing, _)| *existing == actor) {
                        continue;
                    }
                    let Ok(state) = world.state(actor) else {
                        continue;
                    };
                    if !matches!(state.vtable, ActorVtable::Car | ActorVtable::CarEx) {
                        continue;
                    }
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    if !self.arena.graph.frame_is_on(frame).unwrap_or(false) {
                        continue;
                    }
                    candidates.push((actor, frame));
                }
            }
        }

        // Also admit active pooled city traffic cars and previously commandeered
        // traffic cars that carry a live `C_car` actor.
        for traffic in &self.gameplay_tick.city_tick.traffic_cars {
            let Some(actor) = traffic.car_actor else {
                continue;
            };
            if candidates
                .iter()
                .any(|(existing, frame)| *existing == actor || *frame == traffic.frame)
            {
                continue;
            }
            if self.arena.frame(traffic.frame).is_ok()
                && self.arena.graph.frame_is_on(traffic.frame).unwrap_or(false)
            {
                candidates.push((actor, traffic.frame));
            }
        }
        for &(_, actor, frame) in &self.gameplay_tick.city_tick.commandeered_traffic_cars {
            if candidates
                .iter()
                .any(|(existing, existing_frame)| *existing == actor || *existing_frame == frame)
            {
                continue;
            }
            if self.arena.frame(frame).is_ok()
                && self.arena.graph.frame_is_on(frame).unwrap_or(false)
            {
                candidates.push((actor, frame));
            }
        }

        let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
        for (actor, frame) in candidates {
            if !self.gameplay_tick.race_allows_car(actor) {
                continue;
            }
            if self.resolve_live_actor_frame(actor) != Some(frame)
                || self.gameplay_tick.vehicle_disabled(frame)
                || !self.script_allows_boarding(actor)
            {
                continue;
            }
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let dx = pos[0] - player_pos[0];
            let dy = pos[1] - player_pos[1];
            let dz = pos[2] - player_pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if dist_sq <= CAR_BOARD_MAX_DIST_SQ {
                let is_better = match best {
                    Some((_, _, best_dist)) => dist_sq < best_dist,
                    None => true,
                };
                if is_better {
                    best = Some((actor, frame, dist_sq));
                }
            }
        }
        best.map(|(actor, frame, _)| (actor, frame))
    }

    pub(super) fn sync_player_car_brake_lights(&mut self, car_frame: FrameKey, braking: bool) {
        let frames = match self.gameplay_tick.active_car_brake_lights.as_ref() {
            Some((cached_root, cached_frames)) if *cached_root == car_frame => {
                cached_frames.clone()
            }
            _ => {
                let discovered = collect_car_brake_light_frames(&self.arena, car_frame);
                self.gameplay_tick.active_car_brake_lights = Some((car_frame, discovered.clone()));
                discovered
            }
        };
        let target_on = u32::from(braking);
        for frame in frames {
            if self.arena.frame(frame).is_err() {
                continue;
            }
            let current_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
            if !self
                .gameplay_tick
                .saved_brake_light_states
                .iter()
                .any(|(saved, _)| *saved == frame)
            {
                self.gameplay_tick
                    .saved_brake_light_states
                    .push((frame, current_on));
            }
            if current_on != target_on {
                let _ = self.arena.set_frame_on(frame, target_on);
            }
        }
    }

    pub(super) fn restore_saved_brake_lights(&mut self) {
        Self::restore_brake_lights_in_arena(&mut self.gameplay_tick, &mut self.arena);
    }

    pub(super) fn restore_brake_lights_in_arena(
        gt: &mut GameplaySessionState,
        arena: &mut ModelArena,
    ) {
        for (frame, orig_on) in gt.saved_brake_light_states.drain(..) {
            if arena.frame(frame).is_ok() {
                let _ = arena.set_frame_on(frame, orig_on);
            }
        }
        gt.active_car_brake_lights = None;
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::type_complexity)]
    pub(super) fn tick_driving_in_car(
        &mut self,
        car_actor: ActorReferenceId,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
        player_anim_ticked: &mut bool,
    ) -> Result<
        (
            [f32; 3],
            Option<VehicleDriveStepOutput>,
            Option<super::super::VehicleCollisionResolution>,
        ),
        String,
    > {
        self.gameplay_tick.player_moving = false;
        self.gameplay_tick.punctured_wheel_spark_positions.clear();
        let Some(car_frame) = self.resolve_live_actor_frame(car_actor) else {
            return Ok((self.game_inline.player_pos(), None, None));
        };
        let cur_pos = self
            .arena
            .frame_world_position(car_frame)
            .map_err(|error| format!("car GetWorldPos: {error:?}"))?;

        if self.gameplay_tick.vehicle_disabled(car_frame) {
            self.stop_disabled_vehicle(car_actor);
            self.game_inline.set_player_pos(cur_pos);
            return Ok((cur_pos, None, None));
        }
        if self.follow_script_car(
            car_actor,
            car_frame,
            cur_pos,
            player_frame,
            dt_ms,
            player_anim_ticked,
        )? {
            return Ok((cur_pos, None, None));
        }

        let ctx = self.prepare_driving_step_context(car_actor, car_frame, dt_ms, input)?;
        let ground = self.sample_ground_for_drive(cur_pos);
        let (native_contacts, native_drivetrain) =
            self.evaluate_native_vehicle_sim(car_actor, car_frame, &ctx, input, dt_sec);
        let step = self.step_vehicle_drive_integration(
            &ctx,
            ground,
            native_contacts.as_ref(),
            native_drivetrain,
            input,
            dt_sec,
        );
        let move_res = self.resolve_driving_collisions(
            car_actor,
            car_frame,
            cur_pos,
            &step,
            ctx.params.mass_kg,
            dt_sec,
        );
        let (car_dir, slope_dy) = self.apply_chassis_pose(
            car_frame,
            move_res.next_pos,
            &ctx.punctured,
            &step.drive,
            native_contacts.as_ref(),
        )?;
        self.emit_rear_tire_skidmarks(move_res.next_pos, move_res.speed, &step.drive, dt_sec);
        self.update_car_wheels_and_rim_sparks(
            car_frame,
            &move_res,
            slope_dy,
            &ctx,
            &step,
            native_contacts.as_ref(),
        );
        self.forward_native_wheel_bottom_out_impacts(car_frame, native_contacts.as_ref());

        let braking = ctx.brake_or_rev > 0.05 || ctx.handbrake;
        self.sync_driving_brake_lights(car_actor, car_frame, braking, step.steer)?;

        // Keep Tommy's seated frame world transform synchronized with the car
        // and play his live seated driver animation inside the cab.
        if let Some(pframe) = player_frame {
            let _ = self.arena.update_frame(pframe);
            let driver_key = self.desired_player_anim_key(input, true, false);
            *player_anim_ticked =
                self.apply_player_blended_animation(pframe, driver_key, dt_ms, 0.0, false)?;
        }

        self.sync_driving_world_state(
            car_actor,
            player_actor,
            move_res.next_pos,
            car_dir,
            move_res.speed,
            &step,
        )?;

        Ok((move_res.next_pos, Some(step.drive), Some(move_res.coll)))
    }

    fn prepare_driving_step_context(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        dt_ms: u32,
        input: &GameplayInputState,
    ) -> Result<DrivingStepContext, String> {
        let pw = self.gameplay_tick.punctured_wheels_for_car(car_frame);
        let any_punctured = pw.iter().any(|&p| p);
        let left_flats = u8::from(pw[0]) + u8::from(pw[2]);
        let right_flats = u8::from(pw[1]) + u8::from(pw[3]);
        let front_flats = u8::from(pw[0]) + u8::from(pw[1]);
        let rear_flats = u8::from(pw[2]) + u8::from(pw[3]);
        let flat_lateral_bias = (right_flats as f32 - left_flats as f32).clamp(-1.0, 1.0);

        let championship_hold_grid = self.gameplay_tick.championship.active
            && self.gameplay_tick.championship.phase
                != crate::racing_championship::ChampionshipPhase::Racing;
        let (throttle, brake_or_rev) = if championship_hold_grid {
            (0.0, 0.0)
        } else {
            self.script_drive_pedals(car_actor, clamp01(input.forward), clamp01(input.backward))?
        };
        // Both the native drivetrain and the host tire model see the cutoff.
        let throttle = if self.gameplay_tick.speed_limiter_enabled
            && self.gameplay_tick.vehicle_drive.speed_mps >= SPEED_LIMITER_MAX_MPS
        {
            0.0
        } else {
            throttle
        };
        let raw_steer_input = if championship_hold_grid {
            0.0
        } else {
            clamp01(input.right) - clamp01(input.left)
        };
        let roll_factor = (self.gameplay_tick.car_speed_mps.abs() / 6.0).clamp(0.0, 1.0);
        let steer_input =
            if any_punctured && flat_lateral_bias.abs() > 0.01 && !championship_hold_grid {
                (raw_steer_input + flat_lateral_bias * 0.16 * roll_factor).clamp(-1.0, 1.0)
            } else {
                raw_steer_input
            };

        // Extract per-vehicle `C_Vehicle` drivetrain/suspension parameters and
        // advance authentic gear-ratio torque, clutch, aero drag, suspension
        // squat/dive/roll, and 4-wheel spin + steering lock.
        let mut params = VehicleDriveParams::from_session_car(self, car_actor);
        // Only synthetic harnesses lack the selected class's own tuning.
        if self.gameplay_tick.race_grid.is_none()
            && self.gameplay_tick.championship.active
            && self.gameplay_tick.championship.phase
                == crate::racing_championship::ChampionshipPhase::Racing
        {
            let speed_mult = self
                .gameplay_tick
                .championship
                .car_class
                .top_speed_multiplier();
            let accel_mult = self
                .gameplay_tick
                .championship
                .car_class
                .acceleration_multiplier();
            params.max_forward_speed_mps *= speed_mult;
            params.max_reverse_speed_mps *= speed_mult;
            params.torque_idle_nm *= accel_mult;
            params.torque_peak_nm *= accel_mult;
            params.torque_power_nm *= accel_mult;
            params.torque_redline_nm *= accel_mult;
        }
        if any_punctured {
            params.max_forward_speed_mps *= PUNCTURED_WHEEL_SPEED_CAP_FACTOR;
            params.max_reverse_speed_mps *= PUNCTURED_WHEEL_SPEED_CAP_FACTOR;
        }
        self.apply_missing_wheel_penalty(car_frame, &mut params);
        let handbrake = championship_hold_grid || input.sprint_or_handbrake || input.handbrake;
        if championship_hold_grid {
            // The results screen stops the simulation without an impact.
            self.gameplay_tick.prev_car_speed_mps = 0.0;
            self.gameplay_tick.vehicle_drive.speed_mps = 0.0;
        }
        self.gameplay_tick.fuel_empty_toast_cooldown_ms = self
            .gameplay_tick
            .fuel_empty_toast_cooldown_ms
            .saturating_sub(dt_ms);
        let fuel_empty = !self.gameplay_tick.combat.car_fuel.is_finite()
            || self.gameplay_tick.combat.car_fuel <= 0.0001;
        if fuel_empty
            && !championship_hold_grid
            && throttle > 0.05
            && self.gameplay_tick.fuel_empty_toast_cooldown_ms == 0
        {
            self.gameplay_tick
                .combat
                .set_toast("Došlo palivo! Natankuj u čerpací stanice [G].", 3000);
            self.gameplay_tick.fuel_empty_toast_cooldown_ms = 3500;
        }
        // Flip recovery: when rolled onto its roof, allow pressing `R` or `F` to right
        // the vehicle cleanly, otherwise surface the Czech flip recovery prompt.
        if self.gameplay_tick.vehicle_drive.flipped {
            if input.reload_weapon || input.retry_game_over || input.fire_weapon {
                self.gameplay_tick.vehicle_drive.right_flipped_vehicle();
                self.gameplay_tick
                    .combat
                    .set_toast("Vozidlo postaveno zpět na kola.", 1800);
            } else if self.gameplay_tick.combat.active_toast().is_none() {
                self.gameplay_tick.combat.set_toast(
                    "Vozidlo převráceno — stiskni [R] pro postavení na kola.",
                    1600,
                );
            }
        }

        Ok(DrivingStepContext {
            punctured: PuncturedWheelSummary {
                flags: pw,
                any: any_punctured,
                left_flats,
                right_flats,
                front_flats,
                rear_flats,
            },
            championship_hold_grid,
            throttle,
            brake_or_rev,
            steer_input,
            handbrake,
            fuel_empty,
            params,
        })
    }

    fn sample_ground_for_drive(&mut self, cur_pos: [f32; 3]) -> DriveGroundSample {
        // Sample terrain slope, surface grip (material + wet rain multiplier), and ground height
        // for full 6-DOF vehicle physics (`step_vehicle_drive_6dof`).
        let (pre_fwd_x, pre_fwd_z) = self.gameplay_tick.player_yaw.sin_cos();
        let pre_front_y = self.query_ground_height([
            cur_pos[0] + pre_fwd_x * CAR_SLOPE_HALF_SPAN_M,
            cur_pos[1],
            cur_pos[2] + pre_fwd_z * CAR_SLOPE_HALF_SPAN_M,
        ]);
        let pre_rear_y = self.query_ground_height([
            cur_pos[0] - pre_fwd_x * CAR_SLOPE_HALF_SPAN_M,
            cur_pos[1],
            cur_pos[2] - pre_fwd_z * CAR_SLOPE_HALF_SPAN_M,
        ]);
        let slope_sin =
            ((pre_front_y - pre_rear_y) / (CAR_SLOPE_HALF_SPAN_M * 2.0)).clamp(-0.65, 0.65);
        let ground_sample = on_foot::query_ground_hit_y_and_material(&self.collision, cur_pos);
        let ground_y_opt = ground_sample.map(|(y, _)| y);
        let surface_grip = on_foot::surface_grip_for_material(
            ground_sample.and_then(|(_, m)| m),
            self.gameplay_tick.weather_particles.rain_intensity,
        );
        if !self.gameplay_tick.vehicle_drive.airborne
            && self.gameplay_tick.vehicle_drive.vertical_vel_mps.abs() < 1e-4
        {
            self.gameplay_tick.vehicle_drive.current_y = flush_pc24(cur_pos[1]);
        }
        DriveGroundSample {
            slope_sin,
            ground_y_opt,
            surface_grip,
        }
    }

    fn evaluate_native_vehicle_sim(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        ctx: &DrivingStepContext,
        input: &GameplayInputState,
        dt_sec: f32,
    ) -> (
        Option<crate::session_vehicle_native_sim::NativeWheelSuspensionSnapshot>,
        Option<crate::session_vehicle_native_sim::NativeDrivetrainStep>,
    ) {
        // Evaluate ported `C_Vehicle` 4-wheel raycast suspension (`vehicle_contacts`)
        // and native drivetrain (`vehicle_controls` + `vehicle_drivetrain`) before
        // stepping 6-DOF integration, falling back cleanly when unavailable.
        let pre_vel_xz = self
            .gameplay_tick
            .vehicle_drive
            .world_velocity_xz(self.gameplay_tick.player_yaw);
        let pre_vel_3d = [
            pre_vel_xz[0],
            self.gameplay_tick.vehicle_drive.vertical_vel_mps,
            pre_vel_xz[1],
        ];
        let pre_ang_vel = [
            self.gameplay_tick.vehicle_drive.body_pitch_vel,
            self.gameplay_tick.vehicle_drive.yaw_vel_rps,
            self.gameplay_tick.vehicle_drive.body_roll_vel,
        ];
        let pre_speed_mps = self.gameplay_tick.vehicle_drive.speed_mps;
        let rain_intensity = self.gameplay_tick.weather_particles.rain_intensity;
        let engine_stalled =
            self.gameplay_tick.player_vehicle_disabled() || ctx.championship_hold_grid;

        let Some(loader) = self.loader.as_mut() else {
            return (None, None);
        };
        let Ok((car, services)) = loader.content.actors.world.car_and_services_mut(car_actor)
        else {
            return (None, None);
        };
        let contacts = crate::session_vehicle_native_sim::step_native_wheel_contacts(
            car,
            services,
            &mut self.arena,
            Some(self.installation.as_ref()),
            &self.collision,
            car_frame,
            pre_vel_3d,
            pre_ang_vel,
            pre_speed_mps,
            rain_intensity,
            dt_sec,
        );
        let drivetrain = crate::session_vehicle_native_sim::step_native_drivetrain(
            car,
            services,
            &mut self.arena,
            Some(self.installation.as_ref()),
            crate::session_vehicle_native_sim::NativeDrivetrainInput {
                throttle: ctx.throttle,
                brake: ctx.brake_or_rev,
                handbrake: ctx.handbrake,
                steer: ctx.steer_input,
                manual_transmission: input.manual_transmission,
                manual_shift_delta: input.manual_shift_delta,
                fuel_empty: ctx.fuel_empty,
                engine_stalled,
                speed_mps: pre_speed_mps,
                dt_s: dt_sec,
            },
        );
        (contacts, drivetrain)
    }

    fn step_vehicle_drive_integration(
        &mut self,
        ctx: &DrivingStepContext,
        ground: DriveGroundSample,
        native_contacts: Option<&crate::session_vehicle_native_sim::NativeWheelSuspensionSnapshot>,
        native_drivetrain: Option<crate::session_vehicle_native_sim::NativeDrivetrainStep>,
        input: &GameplayInputState,
        dt_sec: f32,
    ) -> DriveIntegrationStep {
        let effective_slope_sin = native_contacts
            .filter(|c| c.grounded_wheels >= 2 && c.pitch_rad.is_finite())
            .map_or(ground.slope_sin, |c| c.pitch_rad.sin().clamp(-0.65, 0.65));
        let effective_surface_grip = native_contacts
            .filter(|c| {
                c.grounded_wheels > 0 && c.weighted_grip.is_finite() && c.weighted_grip > 0.0
            })
            .map_or(ground.surface_grip, |c| c.weighted_grip);

        let drive = step_vehicle_drive_with_limit(
            &mut self.gameplay_tick.vehicle_drive,
            &ctx.params,
            VehicleDriveInput {
                throttle: ctx.throttle,
                brake: ctx.brake_or_rev,
                handbrake: ctx.handbrake,
                steer: ctx.steer_input,
                manual_transmission: input.manual_transmission,
                manual_shift_delta: input.manual_shift_delta,
                fuel_empty: ctx.fuel_empty,
            },
            VehicleDrive6DofInput {
                slope_sin: effective_slope_sin,
                surface_grip: effective_surface_grip,
                ground_y: ground.ground_y_opt,
                external_vel_impulse_xz: [0.0, 0.0],
                external_yaw_impulse: 0.0,
                heading_yaw_rad: self.gameplay_tick.player_yaw,
                native_drivetrain,
            },
            dt_sec,
            self.gameplay_tick
                .speed_limiter_enabled
                .then_some(SPEED_LIMITER_MAX_MPS),
        );
        if drive.flipped && self.gameplay_tick.combat.active_toast().is_none() {
            self.gameplay_tick.combat.set_toast(
                "Vozidlo převráceno — stiskni [R] pro postavení na kola.",
                1600,
            );
        }
        // Apply heavy suspension touchdown impact (> 5.5 m/s) as crash damage + camera shake.
        if drive.landing_impact_mps > 5.5 && !self.gameplay_tick.player_vehicle_disabled() {
            let landing_dmg = ((drive.landing_impact_mps - 5.5) * 3.5).clamp(4.0, 28.0);
            self.gameplay_tick
                .combat
                .apply_car_damage(landing_dmg, crate::combat_gameplay::CombatVehicle::Live);
            self.gameplay_tick.crash_shake_ms = self.gameplay_tick.crash_shake_ms.max(280);
            self.gameplay_tick.crash_shake_intensity = self
                .gameplay_tick
                .crash_shake_intensity
                .max((drive.landing_impact_mps / 12.0).clamp(0.25, 1.0));
            self.gameplay_tick.crash_audio_intensity = self
                .gameplay_tick
                .crash_audio_intensity
                .max((drive.landing_impact_mps / 12.0).clamp(0.25, 1.0));
        }
        let mut speed = if ctx.championship_hold_grid {
            self.gameplay_tick.vehicle_drive.speed_mps = 0.0;
            0.0
        } else {
            flush_pc24(drive.speed_mps)
        };
        if ctx.punctured.any {
            let max_fwd = ctx.params.max_forward_speed_mps.max(0.5);
            let max_rev = ctx.params.max_reverse_speed_mps.max(0.5);
            if speed > max_fwd || speed < -max_rev {
                speed = flush_pc24(speed.clamp(-max_rev, max_fwd));
                self.gameplay_tick.vehicle_drive.speed_mps = speed;
            }
        }
        let applied_throttle = drive.applied_throttle;
        if self.gameplay_tick.speed_limiter_enabled && speed > SPEED_LIMITER_MAX_MPS {
            let prev_speed = self.gameplay_tick.car_speed_mps;
            speed = if prev_speed <= SPEED_LIMITER_MAX_MPS + 1e-3 {
                SPEED_LIMITER_MAX_MPS
            } else {
                (prev_speed - SPEED_LIMITER_DECEL_MPS2 * dt_sec).max(SPEED_LIMITER_MAX_MPS)
            };
            speed = flush_pc24(speed);
            self.gameplay_tick.vehicle_drive.speed_mps = speed;
        }
        let steer = flush_pc24(drive.front_steer_rad);
        self.gameplay_tick.car_steer_rad = steer;

        self.gameplay_tick.player_yaw =
            wrap_angle(self.gameplay_tick.player_yaw + drive.yaw_rate_rad_s * dt_sec);

        DriveIntegrationStep {
            drive,
            speed,
            applied_throttle,
            steer,
        }
    }

    fn resolve_driving_collisions(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        cur_pos: [f32; 3],
        step: &DriveIntegrationStep,
        mass_kg: f32,
        dt_sec: f32,
    ) -> DrivingCollisionOutcome {
        let (fwd_x, fwd_z) = self.gameplay_tick.player_yaw.sin_cos();
        let vel_xz = self
            .gameplay_tick
            .vehicle_drive
            .world_velocity_xz(self.gameplay_tick.player_yaw);
        let desired_pos = [
            flush_pc24(cur_pos[0] + vel_xz[0] * dt_sec),
            cur_pos[1],
            flush_pc24(cur_pos[2] + vel_xz[1] * dt_sec),
        ];
        use super::super::collision_response::ContactSweep;
        let mut sweep = ContactSweep::Free(Vec::new());
        let mut coll = self.resolve_vehicle_sweep(
            cur_pos,
            desired_pos,
            self.gameplay_tick.player_yaw,
            step.speed,
            car_actor,
            car_frame,
            &mut sweep,
        );
        let (mut next_x, mut center_y, mut next_z) = (coll.pos[0], coll.pos[1], coll.pos[2]);
        if step.drive.airborne && step.drive.current_y.is_finite() {
            center_y = flush_pc24(step.drive.current_y.max(center_y));
        }
        let lat_before = self.gameplay_tick.vehicle_drive.lateral_slip_mps;
        // A lane-following vehicle has its own speed owner. Do not apply a
        // second, stationary-obstacle speed loss on top of the pair impulse.
        let mut exchanged = false;
        // Count only motion lost in the original direction. A rebound
        // cannot refund the incoming speed or add its own speed to damage.
        let removed =
            |before: f32, after: f32| (before.abs() - (after * before.signum()).max(0.)).max(0.);
        let mut pair_loss = 0.;
        if let (Some(hit), Some(normal)) = (coll.vehicle_contact, coll.vehicle_normal_xz) {
            if !coll.hit_wall && !coll.hit_curb && !self.gameplay_tick.vehicle_disabled(hit.frame) {
                if let Some(car) = self
                    .gameplay_tick
                    .city_tick
                    .traffic_cars
                    .iter_mut()
                    .find(|c| {
                        c.frame == hit.frame
                            && !self
                                .sledovacka
                                .elements()
                                .iter()
                                .any(|e| Some(e.car) == c.car_actor && e.script_owner.is_some())
                    })
                {
                    let imp = super::super::collision_response::exchange_traffic_impulse(
                        car,
                        coll.pos,
                        self.gameplay_tick.player_yaw,
                        vel_xz,
                        mass_kg,
                        normal,
                    );
                    if imp.closing_speed_mps > 0.0 {
                        self.gameplay_tick.vehicle_drive.apply_external_impulse(
                            imp.mover_vel_delta_xz,
                            imp.mover_yaw_delta,
                            self.gameplay_tick.player_yaw,
                        );
                        sweep.update_lane(car);
                        coll.adjusted_speed_mps = self.gameplay_tick.vehicle_drive.speed_mps;
                        let normal_speed = |v: [f32; 2]| v[0] * normal[0] + v[1] * normal[1];
                        let after = self
                            .gameplay_tick
                            .vehicle_drive
                            .world_velocity_xz(self.gameplay_tick.player_yaw);
                        pair_loss = removed(normal_speed(vel_xz).min(0.), normal_speed(after))
                            .min(coll.vehicle_closing_mps);
                        exchanged = true;
                    }
                }
            }
        }
        let mut speed = flush_pc24(coll.adjusted_speed_mps);
        self.gameplay_tick.vehicle_drive.speed_mps = speed;

        // Only a wall or curb damps absolute slip. Moving vehicles use
        // their relative speed at the contact plane, even beside a wall.
        let surface = sweep.static_impact(vel_xz);
        if let Some((n, _)) = surface {
            let lat = self.gameplay_tick.vehicle_drive.lateral_slip_mps;
            let right_dot = (fwd_z * n[0] - fwd_x * n[1]).clamp(-1., 1.);
            let keep = if lat * right_dot < 0. {
                1. - right_dot * right_dot
            } else {
                1.
            };
            self.gameplay_tick.vehicle_drive.lateral_slip_mps = flush_pc24(lat * keep * 0.75);
        }

        // The per-component external impulse cap can leave inward speed.
        // Resolve that residual and the other contacts without a second bounce.
        if coll.hit_traffic {
            let drive = &mut self.gameplay_tick.vehicle_drive;
            sweep.separate(
                self.gameplay_tick.player_yaw,
                &mut drive.speed_mps,
                &mut drive.lateral_slip_mps,
            );
            speed = drive.speed_mps;
            coll.adjusted_speed_mps = speed;
        }
        let lateral_removed = removed(
            lat_before,
            self.gameplay_tick.vehicle_drive.lateral_slip_mps,
        );
        let lateral_loss = |n: [f32; 2]| {
            let inward = (-lat_before * (fwd_z * n[0] - fwd_x * n[1])).max(0.);
            lateral_removed.min(inward)
        };
        if let Some((normal, closing)) = surface {
            coll.lateral_loss_mps = lateral_loss(normal).min(closing);
        }
        // Longitudinal motion has already been resolved. Attribute damage
        // only to the selected pair, bounded by its own approach speed.
        if let (Some(contact), Some(normal)) = (&mut coll.vehicle_contact, coll.vehicle_normal_xz) {
            let side = lateral_loss(normal).min(coll.vehicle_closing_mps);
            coll.lateral_loss_mps = coll.lateral_loss_mps.max(side);
            contact.speed_loss_mps = if exchanged {
                pair_loss
            } else {
                contact.speed_loss_mps.max(side)
            };
        }

        // Resolve against live dynamic `C_railway` tram wagons & raised `C_bridge` leaves/barriers.
        let dynamic_obstacles = self.collect_dynamic_obstacle_obbs();
        if !dynamic_obstacles.is_empty() {
            let (dyn_pos, dyn_contact) = super::super::collision_response::resolve_dynamic_motion(
                cur_pos,
                [next_x, center_y, next_z],
                self.gameplay_tick.player_yaw,
                [
                    super::super::collision_response::VEHICLE_DEFAULT_HALF_WIDTH_M,
                    0.9,
                    super::super::collision_response::VEHICLE_DEFAULT_HALF_LENGTH_M,
                ],
                self.gameplay_tick
                    .vehicle_drive
                    .world_velocity_xz(self.gameplay_tick.player_yaw),
                mass_kg,
                &dynamic_obstacles,
            );
            if let Some(contact) = dyn_contact {
                let imp = contact.impulse;
                self.gameplay_tick.vehicle_drive.apply_external_impulse(
                    imp.mover_vel_delta_xz,
                    imp.mover_yaw_delta,
                    self.gameplay_tick.player_yaw,
                );
                next_x = dyn_pos[0];
                next_z = dyn_pos[2];
                speed = flush_pc24(self.gameplay_tick.vehicle_drive.speed_mps);
                // The chassis stage owns damage and crash effects. A tram
                // rebound also appears there as a speedometer drop.
                contact.record(&mut coll);
            }
        }

        DrivingCollisionOutcome {
            next_pos: [next_x, center_y, next_z],
            speed,
            coll,
        }
    }

    fn apply_chassis_pose(
        &mut self,
        car_frame: FrameKey,
        next_pos: [f32; 3],
        punctured: &PuncturedWheelSummary,
        drive: &VehicleDriveStepOutput,
        native_contacts: Option<&crate::session_vehicle_native_sim::NativeWheelSuspensionSnapshot>,
    ) -> Result<([f32; 3], f32), String> {
        let (fwd_x, fwd_z) = self.gameplay_tick.player_yaw.sin_cos();
        let [next_x, center_y, next_z] = next_pos;
        // Ground height raycast at front/rear samples for slope pitch.
        let front_y = self.query_ground_height([
            next_x + fwd_x * CAR_SLOPE_HALF_SPAN_M,
            center_y,
            next_z + fwd_z * CAR_SLOPE_HALF_SPAN_M,
        ]);
        let rear_y = self.query_ground_height([
            next_x - fwd_x * CAR_SLOPE_HALF_SPAN_M,
            center_y,
            next_z - fwd_z * CAR_SLOPE_HALF_SPAN_M,
        ]);
        let (slope_dy, native_plane_roll) = if let Some(contacts) = native_contacts {
            if contacts.grounded_wheels >= 2
                && contacts.pitch_rad.is_finite()
                && contacts.roll_rad.is_finite()
            {
                (
                    contacts.pitch_rad.tan().clamp(-0.45, 0.45),
                    contacts.roll_rad.clamp(-0.30, 0.30),
                )
            } else {
                (
                    ((front_y - rear_y) / (CAR_SLOPE_HALF_SPAN_M * 2.0)).clamp(-0.45, 0.45),
                    0.0,
                )
            }
        } else {
            (
                ((front_y - rear_y) / (CAR_SLOPE_HALF_SPAN_M * 2.0)).clamp(-0.45, 0.45),
                0.0,
            )
        };
        let droop_pitch = if punctured.any {
            (punctured.rear_flats as f32 - punctured.front_flats as f32).clamp(-1.0, 1.0) * 0.035
        } else {
            0.0
        };
        let droop_roll = if punctured.any {
            (punctured.left_flats as f32 - punctured.right_flats as f32).clamp(-1.0, 1.0) * 0.055
        } else {
            0.0
        };
        let (car_dir, body_roll) = chassis_direction_and_roll(
            self.gameplay_tick.player_yaw,
            slope_dy,
            drive.body_pitch_rad + droop_pitch,
            drive.body_roll_rad + droop_roll + native_plane_roll,
        );
        let total_roll = flush_pc24((body_roll + drive.rollover_angle_rad).clamp(-PI, PI));

        self.arena
            .set_frame_position(car_frame, next_pos)
            .map_err(|error| format!("car SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(car_frame, car_dir, total_roll)
            .map_err(|error| format!("car SetDir: {error:?}"))?;
        self.arena
            .update_frame(car_frame)
            .map_err(|error| format!("car Update: {error:?}"))?;

        Ok((car_dir, slope_dy))
    }

    fn emit_rear_tire_skidmarks(
        &mut self,
        next_pos: [f32; 3],
        speed: f32,
        drive: &VehicleDriveStepOutput,
        dt_sec: f32,
    ) {
        // Emit persistent 3D rear-tire skidmarks when skidding/drifting on the road.
        if drive.skid_intensity > 0.35
            && !drive.airborne
            && speed.abs() > 1.5
            && self.gameplay_tick.tick_count.is_multiple_of(2)
        {
            let (fwd_x, fwd_z) = self.gameplay_tick.player_yaw.sin_cos();
            let [next_x, center_y, next_z] = next_pos;
            let right_x = fwd_z;
            let right_z = -fwd_x;
            let alpha = (0.35 + drive.skid_intensity * 0.42).clamp(0.35, 0.80);
            let strip_len = (speed.abs() * dt_sec * 2.4).clamp(0.45, 1.85);
            for side in [-0.74_f32, 0.74_f32] {
                let wx = flush_pc24(next_x + right_x * side - fwd_x * 1.25);
                let wz = flush_pc24(next_z + right_z * side - fwd_z * 1.25);
                let wy = self.query_ground_height([wx, center_y, wz]);
                self.gameplay_tick.push_world_decal(
                    crate::session_world_fx::PersistentWorldDecal {
                        pos: [wx, wy, wz],
                        yaw: self.gameplay_tick.player_yaw,
                        width: 0.24,
                        length: strip_len,
                        color: [0.06, 0.06, 0.06, alpha],
                        age_ms: 0,
                        max_age_ms: 14_000,
                    },
                );
            }
        }
    }

    fn update_car_wheels_and_rim_sparks(
        &mut self,
        car_frame: FrameKey,
        move_res: &DrivingCollisionOutcome,
        slope_dy: f32,
        ctx: &DrivingStepContext,
        step: &DriveIntegrationStep,
        native_contacts: Option<&crate::session_vehicle_native_sim::NativeWheelSuspensionSnapshot>,
    ) {
        let [next_x, center_y, next_z] = move_res.next_pos;
        let pw = ctx.punctured.flags;
        // Spin & steer all four wheel frames (`WHL0`/`WHR0` front, `WHL1`/`WHR1` rear),
        // applying local +Y droop tuck, sinusoidal camber wobble, and rim-spark contact
        // points for any punctured wheels.
        let wheels = collect_car_wheel_frames(&self.arena, car_frame);
        self.update_wheel_travel(
            car_frame,
            &wheels,
            slope_dy,
            step.drive.body_pitch_rad,
            step.drive.body_roll_rad,
        );
        // Apply per-wheel raycast suspension compression offset on `WHL0/WHR0/WHL1/WHR1`
        // directly from `WheelRest` (preserving `WheelRest` & `PUNCTURED_WHEEL_TUCK_Y_M`).
        if let Some(contacts) = native_contacts {
            for &wheel_frame in wheels.front.iter().chain(&wheels.rear) {
                let slot = classify_wheel_slot_for_frame(&self.arena, wheel_frame, None);
                let sample = contacts
                    .wheels
                    .iter()
                    .find(|w| w.frame_key == Some(wheel_frame))
                    .or_else(|| {
                        let s = slot?;
                        contacts.wheels.iter().find(|w| {
                            let is_front = w.local_pos[2] >= 0.0;
                            let is_right = w.local_pos[0] >= 0.0;
                            let mapped = match (is_front, is_right) {
                                (true, false) => 0,
                                (true, true) => 1,
                                (false, false) => 2,
                                (false, true) => 3,
                            };
                            mapped == s
                        })
                    });
                let Some(sample) = sample else {
                    continue;
                };
                if sample.dropped_out || !sample.compression_m.is_finite() {
                    continue;
                }
                let Some(mut local) = self.resting_wheel_position(wheel_frame) else {
                    continue;
                };
                if slot.is_some_and(|s| pw[s]) {
                    local[1] += PUNCTURED_WHEEL_TUCK_Y_M;
                }
                local[1] = flush_pc24(local[1] + sample.compression_m.clamp(-0.19, 0.19));
                let _ = self.arena.set_frame_position(wheel_frame, local);
            }
        }
        let mut sparked_slots = [false; 4];
        let emit_rim_sparks = move_res.speed.abs() > PUNCTURED_WHEEL_SPARK_MIN_SPEED_MPS;
        if !wheels.front.is_empty() {
            let base_front_rot = wheel_local_rotation_quat(step.steer, step.drive.wheel_spin_rad);
            for wheel in wheels.front {
                let slot = classify_wheel_slot_for_frame(&self.arena, wheel, Some(true));
                let is_flat = slot.is_some_and(|s| pw[s]);
                let rot = if is_flat {
                    apply_wheel_camber_wobble(base_front_rot, step.drive.wheel_spin_rad)
                } else {
                    base_front_rot
                };
                let _ = self.arena.graph.assign_rotation(wheel, rot);
                let _ = self.arena.update_frame(wheel);
                if is_flat && emit_rim_sparks {
                    if let Some(s) = slot {
                        sparked_slots[s] = true;
                    }
                    if let Ok(wpos) = self.arena.frame_world_position(wheel) {
                        let contact_y = flush_pc24(
                            (wpos[1] - ctx.params.wheel_radius_m.min(0.42)).max(center_y + 0.02),
                        );
                        self.gameplay_tick.punctured_wheel_spark_positions.push([
                            flush_pc24(wpos[0]),
                            contact_y,
                            flush_pc24(wpos[2]),
                        ]);
                    }
                }
            }
        }
        if !wheels.rear.is_empty() {
            let base_rear_rot = wheel_local_rotation_quat(0.0, step.drive.rear_wheel_spin_rad);
            for wheel in wheels.rear {
                let slot = classify_wheel_slot_for_frame(&self.arena, wheel, Some(false));
                let is_flat = slot.is_some_and(|s| pw[s]);
                let rot = if is_flat {
                    apply_wheel_camber_wobble(base_rear_rot, step.drive.rear_wheel_spin_rad)
                } else {
                    base_rear_rot
                };
                let _ = self.arena.graph.assign_rotation(wheel, rot);
                let _ = self.arena.update_frame(wheel);
                if is_flat && emit_rim_sparks {
                    if let Some(s) = slot {
                        sparked_slots[s] = true;
                    }
                    if let Ok(wpos) = self.arena.frame_world_position(wheel) {
                        let contact_y = flush_pc24(
                            (wpos[1] - ctx.params.wheel_radius_m.min(0.42)).max(center_y + 0.02),
                        );
                        self.gameplay_tick.punctured_wheel_spark_positions.push([
                            flush_pc24(wpos[0]),
                            contact_y,
                            flush_pc24(wpos[2]),
                        ]);
                    }
                }
            }
        }
        // Fallback rim-spark world contact positions when a punctured wheel slot
        // has no explicit `WHL*`/`WHR*` child frame (e.g. simplified test vehicles).
        if ctx.punctured.any && emit_rim_sparks {
            let (fwd_x, fwd_z) = self.gameplay_tick.player_yaw.sin_cos();
            let right_x = fwd_z;
            let right_z = -fwd_x;
            for (slot, &is_flat) in pw.iter().enumerate() {
                if is_flat && !sparked_slots[slot] {
                    let lat = if slot % 2 == 0 { -0.78 } else { 0.78 };
                    let lon = if slot < 2 { 1.35 } else { -1.35 };
                    self.gameplay_tick.punctured_wheel_spark_positions.push([
                        flush_pc24(next_x + right_x * lat + fwd_x * lon),
                        flush_pc24(center_y + 0.04),
                        flush_pc24(next_z + right_z * lat + fwd_z * lon),
                    ]);
                }
            }
        }
    }

    fn forward_native_wheel_bottom_out_impacts(
        &mut self,
        car_frame: FrameKey,
        native_contacts: Option<&crate::session_vehicle_native_sim::NativeWheelSuspensionSnapshot>,
    ) {
        // Forward heavy native wheel bottom-out impacts captured by
        // `SessionVehicleContactsBackend` into the crash & deformation pipeline.
        let Some(contacts) = native_contacts else {
            return;
        };
        if self.gameplay_tick.player_vehicle_disabled() || contacts.impacts.is_empty() {
            return;
        }
        let mut heavy_mag = 0.0_f32;
        for impact in &contacts.impacts {
            match *impact {
                crate::session_vehicle_native_sim::NativeWheelImpactEvent::BottomOutDamage {
                    magnitude,
                    ..
                }
                | crate::session_vehicle_native_sim::NativeWheelImpactEvent::ImpactSound {
                    magnitude,
                } if magnitude.is_finite() && magnitude > 4.5 => {
                    heavy_mag = heavy_mag.max(magnitude);
                }
                crate::session_vehicle_native_sim::NativeWheelImpactEvent::ImpactDamage => {
                    heavy_mag = heavy_mag.max(6.5);
                }
                _ => {}
            }
        }
        if heavy_mag > 0.0 {
            let drop = heavy_mag.clamp(4.0, 14.0);
            self.handle_vehicle_crash(car_frame, drop, None);
        }
    }

    fn sync_driving_brake_lights(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        braking: bool,
        steer: f32,
    ) -> Result<(), String> {
        // Toggle player car brake lights (`STOP` / `LIGHTBR*`) while braking or
        // holding handbrake, saving original frame state for clean exit/teardown.
        if self.vehicle_main_lights(car_actor).is_some() {
            self.loader
                .as_mut()
                .ok_or("missing driver vehicle owner")?
                .content
                .actors
                .world
                .car_mut(car_actor)
                .map_err(|e| format!("driver lights: {e:?}"))?
                .set_driver_light_inputs(braking, steer)?;
        } else {
            self.sync_player_car_brake_lights(car_frame, braking);
        }
        Ok(())
    }

    fn sync_driving_world_state(
        &mut self,
        car_actor: ActorReferenceId,
        player_actor: Option<ActorReferenceId>,
        next_pos: [f32; 3],
        car_dir: [f32; 3],
        speed: f32,
        step: &DriveIntegrationStep,
    ) -> Result<(), String> {
        let gear = step.drive.gear;
        let rpm = step.drive.rpm_norm;
        self.gameplay_tick.car_speed_mps = speed;
        self.gameplay_tick.car_gear = gear;
        self.gameplay_tick.car_rpm = rpm;

        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            if let Ok(car) = world.car_mut(car_actor) {
                let _ = car.set_gear(gear);
                car.set_script_speed_mps(speed);
                car.publish_drive_power(step.applied_throttle)?;
            }
            if let Ok(base) = world.state_mut_inner(car_actor) {
                base.set_pos(next_pos);
                base.set_dir(car_dir);
            }
            if let Some(pactor) = player_actor {
                if let Ok(base) = world.state_mut_inner(pactor) {
                    base.set_pos(next_pos);
                    base.set_dir(car_dir);
                }
            }
        }
        self.game_inline.set_player_pos(next_pos);
        self.game_inline.set_player_speed(speed.abs());
        Ok(())
    }

    /// Return `("NGon02" turntable world pos, "autosalon2"/"autosalon" camera world pos)`
    /// in PC LH space for anchoring the Carcyclopedia showroom orbit camera.
    pub fn carcyclopedia_showroom_anchors(&self) -> (Option<[f32; 3]>, Option<[f32; 3]>) {
        let turntable_pos = self
            .find_scene_frame_ci("NGon02")
            .and_then(|key| self.frame_world_or_local_pos(key));
        let camera_pos = self
            .find_scene_frame_ci("autosalon2")
            .or_else(|| self.find_scene_frame_ci("autosalon"))
            .and_then(|key| self.frame_world_or_local_pos(key));
        (turntable_pos, camera_pos)
    }

    /// Cleanly unlink, close, and release any currently attached Carcyclopedia
    /// 3D `.4ds` car model and restore `"NGon02"` turntable state with zero leaks.
    pub fn detach_carcyclopedia_car_model(&mut self) {
        let model = self.gameplay_tick.carcyclopedia_car_model.take();
        self.gameplay_tick.carcyclopedia_car_key = None;

        if let Some(model) = model {
            let root = model.root();
            if self.arena.frame(root).is_ok() {
                let _ = self.arena.link_frame(root, None, 0);
                if self
                    .arena
                    .state(root)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(model);
                }
                let _ = self.arena.release(root);
            }
        }

        if let Some((turntable_frame, saved, orig_rot)) =
            self.gameplay_tick.carcyclopedia_turntable_saved.take()
        {
            if self.arena.frame(turntable_frame).is_ok() {
                let _ = self.arena.graph.assign_rotation(turntable_frame, orig_rot);
                let _ = self.arena.set_frame_on(turntable_frame, saved.orig_on);
                let _ = self.arena.update_frame(turntable_frame);
            }
        }
    }

    /// Load (on selection change) and rotate the real 3D `.4ds` car model on
    /// the Carcyclopedia `"NGon02"` turntable without calling `scene_add_frame`
    /// so frame refcount remains 1 and `release_gameplay_tick_host` guarantees
    /// zero leaks.
    pub fn sync_carcyclopedia_car_model(
        &mut self,
        model_id: &str,
        color: u32,
        yaw_rad: f32,
    ) -> bool {
        let trimmed = model_id.trim();
        if trimmed.is_empty() {
            self.detach_carcyclopedia_car_model();
            return false;
        }

        let desired_key = (trimmed.to_ascii_lowercase(), color);
        if self.gameplay_tick.carcyclopedia_car_key.as_ref() != Some(&desired_key) {
            self.detach_carcyclopedia_car_model();

            let ngon_frame = self.find_scene_frame_ci("NGon02");
            let primary_sector = self
                .scene()
                .ok()
                .flatten()
                .and_then(|s| self.arena.scene_primary_sector(s).ok())
                .map(|sector| sector.frame());
            let parent_frame = ngon_frame.or(primary_sector);

            let mut candidates = Vec::with_capacity(3);
            let with_color = format!("models/{trimmed}{color:02}.4ds");
            candidates.push(with_color);
            let with_zero = format!("models/{trimmed}00.4ds");
            if !candidates
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&with_zero))
            {
                candidates.push(with_zero);
            }
            let plain = format!("models/{trimmed}.4ds");
            if !candidates.iter().any(|c| c.eq_ignore_ascii_case(&plain)) {
                candidates.push(plain);
            }

            let mut opened_model: Option<ModelKey> = None;
            for candidate in &candidates {
                if self
                    .installation
                    .read_optional(candidate)
                    .ok()
                    .flatten()
                    .is_none()
                {
                    continue;
                }
                let Ok(model) = self.arena.create_model() else {
                    break;
                };
                let input_name = weapon_open_input_name(candidate);
                match self
                    .arena
                    .open_original_static_model(model, &self.installation, &input_name)
                {
                    Ok(_content) => {
                        opened_model = Some(model);
                        break;
                    }
                    Err(mut failure) => {
                        let _ = self
                            .arena
                            .transfer_shared_model_content(&mut failure.partial);
                        let _ = self.arena.close(model);
                        let _ = self.arena.release(model.root());
                    }
                }
            }

            self.gameplay_tick.carcyclopedia_car_key = Some(desired_key);
            if let Some(model) = opened_model {
                if let Some(tf) = ngon_frame {
                    if self.gameplay_tick.carcyclopedia_turntable_saved.is_none()
                        && self.arena.frame(tf).is_ok()
                    {
                        let orig_on = u32::from(self.arena.graph.frame_is_on(tf).unwrap_or(true));
                        let orig_parent = self.arena.links(tf).ok().and_then(|links| links.parent);
                        let orig_rot = self.arena.graph.frame_rotation(tf).unwrap_or(SQuat {
                            wxyz: [1.0, 0.0, 0.0, 0.0],
                        });
                        self.gameplay_tick.carcyclopedia_turntable_saved = Some((
                            tf,
                            SavedFrameState {
                                frame: tf,
                                orig_on,
                                orig_parent,
                            },
                            orig_rot,
                        ));
                        let _ = self.arena.set_frame_on(tf, 1);
                        let _ = self.arena.update_frame(tf);
                    }
                }

                let root = model.root();
                let _ = self.arena.link_frame(root, parent_frame, 0);
                let _ = self.arena.set_frame_position(root, [0.0, -0.01, 0.0]);
                let _ = self.arena.set_frame_on(root, 1);
                self.gameplay_tick.carcyclopedia_car_model = Some(model);
            }
        }

        let Some(model) = self.gameplay_tick.carcyclopedia_car_model else {
            return false;
        };
        let root = model.root();
        if self.arena.frame(root).is_err() {
            self.detach_carcyclopedia_car_model();
            return false;
        }
        let yaw = if yaw_rad.is_finite() { yaw_rad } else { 0.0 };
        let _ = self.arena.set_frame_position(root, [0.0, -0.01, 0.0]);
        if let Ok(rot) = SQuat::try_make_axis_angle_reduced([0.0, 1.0, 0.0], yaw) {
            let _ = self.arena.graph.assign_rotation(root, rot);
        }
        let _ = self.arena.set_frame_on(root, 1);
        let _ = self.arena.update_frame(root);
        true
    }

    pub(in crate::mission_load_session) fn live_vehicle_frames(&self) -> Vec<FrameKey> {
        // Some live vehicles (in particular dedicated roadblocks) have no
        // scene car actor. The blast and projectile passes use this same set.
        let mut car_frames: Vec<FrameKey> = Vec::new();
        if let Some(car_actor) = self.gameplay_tick.in_car {
            if let Some(cf) = self.resolve_live_actor_frame(car_actor) {
                car_frames.push(cf);
            }
        }
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if !matches!(
                        st.vtable,
                        ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar
                    ) {
                        continue;
                    }
                    if let Some(frame_ref) = st.frame {
                        let key = FrameKey(frame_ref.identity());
                        // A pooled car can also be present in an actor source.
                        // A hidden slot must not stop projectiles or a blast.
                        if !self.city_traffic_visible()
                            && self
                                .gameplay_tick
                                .city_tick
                                .traffic_cars
                                .iter()
                                .any(|c| c.car_actor == Some(actor) && c.frame == key)
                            && !self.arena.graph.frame_is_on(key).unwrap_or(false)
                        {
                            continue;
                        }
                        if self.arena.lookup_reference(key) == frame_ref
                            && self.arena.frame(key).is_ok()
                            && !car_frames.contains(&key)
                        {
                            car_frames.push(key);
                        }
                    }
                }
            }
        }
        for frame in self
            .visible_traffic_cars()
            .iter()
            .map(|car| car.frame)
            .chain(self.gameplay_tick.race_opponents().map(|car| car.frame))
            .chain(self.parked_collision_cars().map(|car| car.frame))
            .chain(self.gameplay_tick.police_roadblock_frames())
        {
            if self.arena.frame(frame).is_ok() && !car_frames.contains(&frame) {
                car_frames.push(frame);
            }
        }
        for &(_, actor, frame) in &self.gameplay_tick.city_tick.commandeered_traffic_cars {
            if self.resolve_live_actor_frame(actor) == Some(frame) && !car_frames.contains(&frame) {
                car_frames.push(frame);
            }
        }

        car_frames.retain(|&frame| self.arena.graph.frame_is_on(frame).unwrap_or(false));
        car_frames
    }

    /// Returns the scene frame/model name of the player's currently occupied vehicle.
    pub fn active_car_model_name(&self) -> Option<String> {
        let car_actor = self.gameplay_tick.in_car?;
        let car_frame = self.resolve_live_actor_frame(car_actor)?;
        let raw = actor_frame_name(&self.arena, car_frame);
        let text = std::str::from_utf8(raw).ok()?.trim();
        if text.is_empty() {
            return None;
        }
        Some(text.to_string())
    }

    /// Returns `true` when the currently occupied vehicle has hull damage, burning
    /// status, or any punctured tires.
    pub fn active_car_needs_repair(&self) -> bool {
        if self.gameplay_tick.combat.car_health < 99.9 {
            return true;
        }
        if self.gameplay_tick.vehicle_fire_warning_ms().is_some() {
            return true;
        }
        if let Some(car_actor) = self.gameplay_tick.in_car {
            if let Some(car_frame) = self.resolve_live_actor_frame(car_actor) {
                if self
                    .gameplay_tick
                    .punctured_wheels_for_car(car_frame)
                    .iter()
                    .any(|&p| p)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Repairs the player's currently occupied vehicle cleanly: restores full hull
    /// health, clears smoke/burning/detached damage state, and restores punctured
    /// wheels while preserving the current fuel level.
    pub fn repair_active_car(&mut self) {
        let prev_fuel = self.gameplay_tick.combat.car_fuel;
        let _ = self.restore_vehicle_damage();
        self.restore_punctured_wheels();
        self.gameplay_tick.combat.car_health = 100.0;
        self.gameplay_tick.combat.car_fuel = prev_fuel;
        self.gameplay_tick.engine_smoke_alpha = 0.0;
    }

    /// Resolve a car exit position checking left-door obstruction via `TestLineV`
    /// and falling back to the right/passenger side if the left door is blocked by a wall.
    pub(in crate::mission_load_session) fn resolve_car_exit_position(
        &self,
        car_pos: [f32; 3],
        horiz_dir: [f32; 3],
    ) -> ([f32; 3], bool) {
        let left = sanitize_direction([-horiz_dir[2], 0.0, horiz_dir[0]]);
        let right = [-left[0], 0.0, -left[2]];
        let origin = [
            flush_pc24(car_pos[0]),
            flush_pc24(car_pos[1] + 0.9),
            flush_pc24(car_pos[2]),
        ];
        let left_x = flush_pc24(car_pos[0] + left[0] * CAR_EXIT_LEFT_OFFSET_M);
        let left_z = flush_pc24(car_pos[2] + left[2] * CAR_EXIT_LEFT_OFFSET_M);
        let left_hit = self.raycast_static_fraction(origin, [left_x, origin[1], left_z]);
        let right_x = flush_pc24(car_pos[0] + right[0] * CAR_EXIT_LEFT_OFFSET_M);
        let right_z = flush_pc24(car_pos[2] + right[2] * CAR_EXIT_LEFT_OFFSET_M);

        let (chosen_x, chosen_z, use_right) = if left_hit.is_none() {
            (left_x, left_z, false)
        } else {
            let right_hit = self.raycast_static_fraction(origin, [right_x, origin[1], right_z]);
            if right_hit.is_none() || right_hit.unwrap_or(0.0) > left_hit.unwrap_or(0.0) {
                (right_x, right_z, true)
            } else {
                let safe_frac = (left_hit.unwrap_or(0.5) - 0.15).clamp(0.25, 0.95);
                (
                    flush_pc24(car_pos[0] + left[0] * CAR_EXIT_LEFT_OFFSET_M * safe_frac),
                    flush_pc24(car_pos[2] + left[2] * CAR_EXIT_LEFT_OFFSET_M * safe_frac),
                    false,
                )
            }
        };
        let exit_y = self.query_ground_height([chosen_x, car_pos[1], chosen_z]);
        ([chosen_x, exit_y, chosen_z], use_right)
    }

    pub(super) fn find_car_door_frame(
        &self,
        car_frame: FrameKey,
        right_side: bool,
    ) -> Option<FrameKey> {
        let mut stack = vec![car_frame];
        let mut visited = 0usize;
        let mut fallback = None;
        while let Some(key) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            if key != car_frame {
                let name = trim_nul_and_local_name(actor_frame_name(&self.arena, key));
                let is_door =
                    bytes_contain_ascii_ci(name, b"DOOR") || bytes_contain_ascii_ci(name, b"DVERE");
                if is_door {
                    let matches_side = if right_side {
                        bytes_contain_ascii_ci(name, b"_R")
                            || bytes_contain_ascii_ci(name, b"FR")
                            || bytes_contain_ascii_ci(name, b"DOOR1")
                            || bytes_contain_ascii_ci(name, b"RDOOR")
                    } else {
                        bytes_contain_ascii_ci(name, b"_L")
                            || bytes_contain_ascii_ci(name, b"FL")
                            || bytes_contain_ascii_ci(name, b"DOOR0")
                            || bytes_contain_ascii_ci(name, b"LDOOR")
                    };
                    if matches_side {
                        return Some(key);
                    }
                    if fallback.is_none() {
                        fallback = Some(key);
                    }
                }
            }
            if let Ok(links) = self.arena.links(key) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
        }
        fallback
    }

    pub(super) fn begin_car_entry_transition(
        &mut self,
        phase: CarEntryPhase,
        car_frame: FrameKey,
        exit_right_side: bool,
    ) {
        self.restore_car_entry_transition();
        let door_frame = self
            .find_car_door_frame(car_frame, exit_right_side)
            .and_then(|df| {
                let rot = self.arena.graph.frame_rotation(df).ok()?;
                Some((df, rot))
            });
        self.gameplay_tick.car_entry_transition = Some(CarEntryTransition {
            phase,
            car_frame,
            door_frame,
            exit_right_side,
            elapsed_ms: 0,
            duration_ms: CAR_ENTRY_TRANSITION_DURATION_MS,
        });
    }

    pub(super) fn tick_car_entry_transition(&mut self, dt_ms: u32) {
        let Some(mut trans) = self.gameplay_tick.car_entry_transition else {
            return;
        };
        trans.elapsed_ms = trans.elapsed_ms.saturating_add(dt_ms);
        let finished = trans.elapsed_ms >= trans.duration_ms;
        if let Some((door_frame, orig_rot)) = trans.door_frame {
            if self.arena.frame(door_frame).is_ok() {
                if finished {
                    let _ = self.arena.graph.assign_rotation(door_frame, orig_rot);
                } else {
                    let t =
                        (trans.elapsed_ms as f32 / trans.duration_ms.max(1) as f32).clamp(0.0, 1.0);
                    let swing_rad = (t * PI).sin() * 0.96;
                    let axis = if trans.exit_right_side {
                        [0.0, -1.0, 0.0]
                    } else {
                        [0.0, 1.0, 0.0]
                    };
                    if let Ok(turn) = SQuat::try_make_axis_angle_reduced(axis, swing_rad) {
                        let _ = self
                            .arena
                            .graph
                            .assign_rotation(door_frame, orig_rot.compose(turn));
                    }
                }
                let _ = self.arena.update_frame(door_frame);
            }
        }
        self.gameplay_tick.car_entry_transition = if finished { None } else { Some(trans) };
    }

    pub(super) fn restore_car_entry_transition(&mut self) {
        if let Some(trans) = self.gameplay_tick.car_entry_transition.take() {
            if let Some((door_frame, orig_rot)) = trans.door_frame {
                if self.arena.frame(door_frame).is_ok() {
                    let _ = self.arena.graph.assign_rotation(door_frame, orig_rot);
                    let _ = self.arena.update_frame(door_frame);
                }
            }
        }
    }

    /// Eject the traffic driver cleanly outside the door when carjacking an occupied
    /// traffic car, triggering panic fleeing and alerting any nearby police witness.
    pub(super) fn eject_carjacked_traffic_driver(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
    ) {
        let pool_index = self
            .gameplay_tick
            .city_tick
            .traffic_cars
            .iter()
            .find(|car| car.frame == car_frame || car.car_actor == Some(car_actor))
            .map(|car| car.pool_index);
        let Some(pool_index) = pool_index else {
            return;
        };
        let car_pos = self
            .arena
            .frame_world_position(car_frame)
            .unwrap_or_else(|_| self.game_inline.player_pos());
        let car_dir = self
            .arena
            .frame_world_direction(car_frame)
            .unwrap_or([0.0, 0.0, 1.0]);
        let horiz_dir = sanitize_direction([car_dir[0], 0.0, car_dir[2]]);
        let left = sanitize_direction([-horiz_dir[2], 0.0, horiz_dir[0]]);
        let driver_model = self
            .traffic_car_statics
            .v_elems_external
            .get(pool_index)
            .and_then(|elem| {
                if elem.driver_out {
                    return None;
                }
                let df = elem.driver_model?;
                (self.arena.frame(df).is_ok() && self.arena.graph.frame_is_on(df).unwrap_or(false))
                    .then_some(df)
            });
        let Some(driver_frame) = driver_model else {
            return;
        };
        if let Some(elem) = self
            .traffic_car_statics
            .v_elems_external
            .get_mut(pool_index)
        {
            elem.driver_out = true;
        }

        if !self
            .gameplay_tick
            .carjacked_drivers
            .iter()
            .any(|d| d.frame == driver_frame)
        {
            let orig_parent = self
                .arena
                .links(driver_frame)
                .ok()
                .and_then(|links| links.parent);
            let orig_local_pos = self
                .arena
                .frame_local_position(driver_frame)
                .unwrap_or([0.0; 3]);
            let orig_local_rot = self
                .arena
                .graph
                .frame_rotation(driver_frame)
                .unwrap_or(SQuat {
                    wxyz: [1.0, 0.0, 0.0, 0.0],
                });
            city_tick::save_frame_state_once(
                &self.arena,
                &mut self.gameplay_tick.city_tick.saved_frames,
                driver_frame,
            );
            let primary_sector = self
                .scene()
                .ok()
                .flatten()
                .and_then(|s| self.arena.scene_primary_sector(s).ok())
                .map(|sector| sector.frame());
            let eject_x = flush_pc24(car_pos[0] + left[0] * 2.25);
            let eject_z = flush_pc24(car_pos[2] + left[2] * 2.25);
            let eject_y = self.query_ground_height([eject_x, car_pos[1], eject_z]);
            let eject_pos = [eject_x, eject_y, eject_z];
            let _ = self.arena.link_frame(driver_frame, primary_sector, 0);
            let _ = self.arena.set_frame_position(driver_frame, eject_pos);
            let _ = self.arena.set_frame_direction(driver_frame, left, 0.0);
            let _ = self.arena.set_frame_on(driver_frame, 1);
            let _ = self.arena.update_frame(driver_frame);
            self.gameplay_tick
                .carjacked_drivers
                .push(CarjackedDriverState {
                    pool_index,
                    frame: driver_frame,
                    orig_parent,
                    orig_local_pos,
                    orig_local_rot,
                    pos: eject_pos,
                    flee_dir: [left[0], left[2]],
                    panic_remaining_ms: crate::session_city_tick::PED_PANIC_DURATION_MS,
                });
        }

        self.gameplay_tick
            .city_tick
            .trigger_pedestrian_panic(car_pos, 18.0);
        self.gameplay_tick
            .combat
            .set_toast("Vytáhl jsi řidiče z auta!", 2400);

        // Alert nearby police witness if a cruiser or officer is within witness range (<= 70 m).
        if self.police_enabled() && !self.gameplay_tick.combat.game_over {
            let officer_dist = self.nearest_police_officer(car_pos);
            let cruiser_dist = self.nearest_ambient_police_cruiser(car_pos);
            let witness_dist = officer_dist
                .into_iter()
                .chain(cruiser_dist)
                .reduce(f32::min);
            if witness_dist.is_some_and(|d| d <= crate::police_pursuit::POLICE_WITNESS_RANGE_M) {
                let _ = self.gameplay_tick.police.request_script_arrest(car_pos);
                self.gameplay_tick
                    .freeride_economy
                    .set_toast("POLICIE — KRÁDEŽ AUTA!", 2800);
            }
        }
    }

    pub(super) fn tick_carjacked_drivers(&mut self, dt_ms: u32, dt_sec: f32) {
        if self.gameplay_tick.carjacked_drivers.is_empty() {
            return;
        }
        let step_dist = crate::session_city_tick::PED_PANIC_RUN_SPEED_MPS * dt_sec;
        for i in 0..self.gameplay_tick.carjacked_drivers.len() {
            let (frame, pos, flee_dir, rem) = {
                let d = &mut self.gameplay_tick.carjacked_drivers[i];
                d.panic_remaining_ms = d.panic_remaining_ms.saturating_sub(dt_ms);
                (d.frame, d.pos, d.flee_dir, d.panic_remaining_ms)
            };
            if rem == 0 || self.arena.frame(frame).is_err() {
                continue;
            }
            let desired = [
                flush_pc24(pos[0] + flee_dir[0] * step_dist),
                pos[1],
                flush_pc24(pos[2] + flee_dir[1] * step_dist),
            ];
            let next_pos = self.resolve_session_npc_move(pos, desired).pos;
            self.gameplay_tick.carjacked_drivers[i].pos = next_pos;
            let local_pos = self.world_pos_to_frame_local(frame, next_pos);
            let _ = self.arena.set_frame_position(frame, local_pos);
            let _ = self.arena.set_frame_direction(
                frame,
                sanitize_direction([flee_dir[0], 0.0, flee_dir[1]]),
                0.0,
            );
            let _ = self.arena.update_frame(frame);
        }
    }

    pub(super) fn restore_carjacked_drivers(&mut self) {
        for driver in self.gameplay_tick.carjacked_drivers.drain(..) {
            if let Some(elem) = self
                .traffic_car_statics
                .v_elems_external
                .get_mut(driver.pool_index)
            {
                elem.driver_out = false;
            }
            if self.arena.frame(driver.frame).is_ok() {
                let restore_parent = driver
                    .orig_parent
                    .filter(|&parent| self.arena.frame(parent).is_ok());
                let current_parent = self
                    .arena
                    .links(driver.frame)
                    .ok()
                    .and_then(|links| links.parent);
                if current_parent != restore_parent {
                    let _ = self.arena.link_frame(driver.frame, restore_parent, 0);
                }
                let _ = self
                    .arena
                    .set_frame_position(driver.frame, driver.orig_local_pos);
                let _ = self
                    .arena
                    .graph
                    .assign_rotation(driver.frame, driver.orig_local_rot);
                let _ = self.arena.update_frame(driver.frame);
            }
        }
    }

    /// Returns `true` when Tommy's currently driven vehicle is a Lost Heaven taxi cab
    /// (matched by car model name or scene frame name).
    pub(crate) fn is_driven_car_taxi(&self) -> bool {
        let Some(car_actor) = self.gameplay_tick.in_car else {
            return false;
        };
        let is_taxi_name = |raw: &[u8]| {
            bytes_contain_ascii_ci(raw, b"TAXI")
                || bytes_contain_ascii_ci(raw, b"YELLOW")
                || bytes_contain_ascii_ci(raw, b"CAB")
                || bytes_contain_ascii_ci(raw, b"BLACKHA")
                || bytes_contain_ascii_ci(raw, b"SHUBERT")
        };
        if let Some(loader) = self.loader.as_ref() {
            if let Ok(car) = loader.content.actors.world.car(car_actor) {
                if car.model_name().is_some_and(is_taxi_name) {
                    return true;
                }
            }
        }
        if let Some(car_frame) = self.resolve_live_actor_frame(car_actor) {
            if self
                .arena
                .model_file_name_or_empty(ModelKey(car_frame))
                .is_ok_and(is_taxi_name)
                || is_taxi_name(actor_frame_name(&self.arena, car_frame))
            {
                return true;
            }
        }
        false
    }

    /// Collect live dynamic 3D OBB obstacles for active `C_railway` tram wagons
    /// and raised `C_bridge` leaves/barriers for 6-DOF vehicle collision resolution.
    pub(in crate::mission_load_session) fn collect_dynamic_obstacle_obbs(
        &mut self,
    ) -> Vec<super::super::collision_response::DynamicObstacleObb> {
        let mut tram_entries: Vec<(FrameKey, u32, f32)> = Vec::new();
        let mut bridge_entries: Vec<(FrameKey, u32)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            let globals = world.bridge_globals();
            for source in [ActorSource::Primary, ActorSource::Static] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    match st.vtable {
                        ActorVtable::Railway => {
                            let mut frames = Vec::new();
                            let mut drive_speed = 0.0_f32;
                            if let Some(f) = self.resolve_live_actor_frame(actor) {
                                frames.push(f);
                            }
                            if let Ok(rail) = world.railway(actor) {
                                if let Some(rt) = rail.runtime() {
                                    drive_speed = finite_or_zero(rt.drive_speed);
                                    for wf in rt.wagon_frames.iter().flatten() {
                                        if !frames.contains(wf) {
                                            frames.push(*wf);
                                        }
                                    }
                                }
                            }
                            for (w_idx, frame) in frames.into_iter().enumerate() {
                                tram_entries.push((
                                    frame,
                                    actor.identity().wrapping_add(w_idx as u32),
                                    drive_speed,
                                ));
                            }
                        }
                        ActorVtable::Bridge => {
                            let Ok(bridge) = world.bridge(actor) else {
                                continue;
                            };
                            let is_raised = bridge.state != crate::bridge_actor::BRIDGE_DOWN
                                || bridge.angle.abs() > 0.02
                                || (bridge.index < globals.bridge_is_up.len()
                                    && (globals.bridge_is_up[bridge.index] != 0
                                        || globals.bridge_need_up[bridge.index] != 0));
                            if !is_raised {
                                continue;
                            }
                            let mut leaf_frames = Vec::new();
                            if let Some(f) = self.resolve_live_actor_frame(actor) {
                                leaf_frames.push(f);
                            }
                            if let Some(other_ref) = bridge.other_frame {
                                let other_key = FrameKey(other_ref.identity());
                                if self.arena.lookup_reference(other_key) == other_ref
                                    && !leaf_frames.contains(&other_key)
                                {
                                    leaf_frames.push(other_key);
                                }
                            }
                            for (b_idx, frame) in leaf_frames.into_iter().enumerate() {
                                bridge_entries
                                    .push((frame, actor.identity().wrapping_add(b_idx as u32)));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        let mut out = Vec::with_capacity(tram_entries.len() + bridge_entries.len());
        for (frame, id, drive_speed) in tram_entries {
            if !self.arena.graph.frame_is_on(frame).unwrap_or(false) {
                continue;
            }
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let dir = self
                .arena
                .frame_world_direction(frame)
                .unwrap_or([0.0, 0.0, 1.0]);
            if pos.iter().all(|v| v.is_finite()) {
                let horiz = sanitize_direction([dir[0], 0.0, dir[2]]);
                let spd = finite_or_zero(drive_speed);
                out.push(super::super::collision_response::DynamicObstacleObb {
                    center: [
                        flush_pc24(pos[0]),
                        flush_pc24(pos[1] + 1.4),
                        flush_pc24(pos[2]),
                    ],
                    half_extents: [1.35, 1.5, 5.2],
                    yaw: yaw_from_direction(dir),
                    vel_xz: [flush_pc24(horiz[0] * spd), flush_pc24(horiz[2] * spd)],
                    mass_kg: 32_000.0,
                    movable: false,
                    id,
                });
            }
        }
        for (frame, id) in bridge_entries {
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let dir = self
                .arena
                .frame_world_direction(frame)
                .unwrap_or([0.0, 0.0, 1.0]);
            if pos.iter().all(|v| v.is_finite()) {
                out.push(super::super::collision_response::DynamicObstacleObb {
                    center: [
                        flush_pc24(pos[0]),
                        flush_pc24(pos[1] + 1.2),
                        flush_pc24(pos[2]),
                    ],
                    half_extents: [5.5, 2.0, 2.2],
                    yaw: yaw_from_direction(dir),
                    vel_xz: [0.0, 0.0],
                    mass_kg: 100_000.0,
                    movable: false,
                    id,
                });
            }
        }
        out
    }
}

#[test]
fn driving_tick_transfers_a_pure_side_slide_to_live_lane_traffic() {
    use super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use crate::session_city_tick::ActiveTrafficCarState;
    let fixture = TestFixture::new("traffic-sideswipe");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let forward = [0., 0., 1.];
    let (driver, own) = spawn_dummy_actor(&mut session, scene, 4, [0.; 3], forward);
    let pos = [2., 0., 0.];
    let (target, frame) = spawn_dummy_actor(&mut session, scene, 4, pos, forward);
    session.gameplay_tick.in_car = Some(driver);
    session.gameplay_tick.player_yaw = 0.;
    session.gameplay_tick.vehicle_drive.speed_mps = 0.;
    session.gameplay_tick.vehicle_drive.lateral_slip_mps = 8.;
    session
        .gameplay_tick
        .city_tick
        .traffic_cars
        .push(ActiveTrafficCarState {
            frame,
            car_actor: Some(target),
            pool_index: 0,
            from_id: 0,
            to_id: 1,
            seg_progress: 0.,
            seg_length: 50.,
            pos,
            dir: forward,
            speed_mps: 4.,
            target_speed_mps: 10.,
            lane_offset_m: 0.,
            wheel_spin_rad: 0.,
            wheel_frames: vec![],
        });
    let step = DriveIntegrationStep {
        drive: Default::default(),
        speed: 0.,
        applied_throttle: 0.,
        steer: 0.,
    };
    let hit = session.resolve_driving_collisions(driver, own, [0.; 3], &step, 1200., 0.075);
    assert_eq!(hit.coll.vehicle_contact.unwrap().frame, frame);
    assert!(hit.coll.lateral_loss_mps > 3.5);
    assert!(session.gameplay_tick.city_tick.traffic_cars[0].speed_mps < 4.);
    assert!(hit.speed > 0.);
    let contact = hit.coll.vehicle_contact.unwrap();
    assert_eq!(contact.speed_loss_mps, hit.coll.lateral_loss_mps);
    assert!(!session.rammed_police(Some(hit.coll)));
    session
        .arena
        .set_frame_name(frame, Some(b"POLI01"))
        .unwrap();
    assert!(session.rammed_police(Some(hit.coll)));
    session
        .damage_vehicle_at_impact(contact, hit.coll.lateral_loss_mps)
        .unwrap();
    assert!(session.gameplay_tick.vehicle_health(frame) < 100.);
    // A harder front hit must not leave the side plane unprotected.
    let front_pos = [0., 0., 4.2];
    let (front_actor, front_frame) = spawn_dummy_actor(&mut session, scene, 4, front_pos, forward);
    let mut front = session.gameplay_tick.city_tick.traffic_cars[0].clone();
    front.pos = front_pos;
    front.car_actor = Some(front_actor);
    front.frame = front_frame;
    front.speed_mps = 0.;
    front.pool_index = 1;
    session.gameplay_tick.city_tick.traffic_cars[0].pos[0] = 1.9;
    session.gameplay_tick.city_tick.traffic_cars.push(front);
    for _ in 0..2 {
        session.gameplay_tick.city_tick.traffic_cars.reverse();
        for other in &mut session.gameplay_tick.city_tick.traffic_cars {
            other.speed_mps = 0.;
        }
        session.gameplay_tick.vehicle_drive.speed_mps = 10.;
        session.gameplay_tick.vehicle_drive.lateral_slip_mps = 8.;
        let both = DriveIntegrationStep {
            speed: 10.,
            drive: Default::default(),
            applied_throttle: 0.,
            steer: 0.,
        };
        let hit = session.resolve_driving_collisions(driver, own, [0.; 3], &both, 1200., 0.033);
        assert_eq!(hit.coll.vehicle_contact.unwrap().frame, front_frame);
        assert!(session.gameplay_tick.vehicle_drive.lateral_slip_mps <= 1e-4);
    }
    session.gameplay_tick.city_tick.traffic_cars.pop();
    // A perpendicular lane cannot absorb a 45 m/s hit along Z. The
    // external impulse cap alone would leave 5 m/s of inward motion.
    let car = &mut session.gameplay_tick.city_tick.traffic_cars[0];
    car.pos = [0., 0., 3.2];
    car.dir = [1., 0., 0.];
    car.speed_mps = 0.;
    session.arena.set_frame_position(frame, car.pos).unwrap();
    session
        .arena
        .set_frame_direction(frame, car.dir, 0.)
        .unwrap();
    session.arena.update_frame(frame).unwrap();
    session.gameplay_tick.vehicle_drive.lateral_slip_mps = 0.;
    session.gameplay_tick.vehicle_drive.speed_mps = 45.;
    let fast = DriveIntegrationStep { speed: 45., ..step };
    let stopped = session.resolve_driving_collisions(driver, own, [0.; 3], &fast, 1200., 0.033);
    assert_eq!(stopped.coll.vehicle_contact.unwrap().frame, frame);
    assert!(
        stopped.speed <= 1e-4,
        "still closing at {} m/s",
        stopped.speed
    );
    session.gameplay_tick.city_tick.traffic_cars.clear();
    session.discard_terminal().unwrap();
}

#[test]
fn tram_rebound_charges_one_chassis_impact() {
    use super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    let fixture = TestFixture::new("tram-rebound");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let forward = [0., 0., 1.];
    let (driver, own) = spawn_dummy_actor(&mut session, scene, 4, [0.; 3], forward);
    spawn_dummy_actor(&mut session, scene, 8, [0., 0., 7.6], forward);
    session.gameplay_tick.in_car = Some(driver);
    session.gameplay_tick.player_yaw = 0.;
    session.gameplay_tick.prev_car_speed_mps = 18.;
    session.gameplay_tick.vehicle_drive.speed_mps = 18.;
    let step = DriveIntegrationStep {
        drive: Default::default(),
        speed: 18.,
        applied_throttle: 0.,
        steer: 0.,
    };
    let hit = session.resolve_driving_collisions(driver, own, [0.; 3], &step, 1200., 0.060);
    assert!(hit.speed < 0.);
    assert_eq!(hit.coll.obstacle_closing_mps, 18.);
    assert_eq!(session.gameplay_tick.combat.car_health, 100.);
    session.gameplay_tick.car_speed_mps = hit.speed;
    session
        .tick_stage_vehicle_and_world_weather(
            60,
            &GameplayInputState::default(),
            &super::tick_pipeline::LocomotionStageOutput {
                player_pos: hit.next_pos,
                player_anim_ticked: false,
                drive_step: Some(step.drive),
                collision_impact: true,
                car_collision_res: Some(hit.coll),
            },
        )
        .unwrap()
        .unwrap();
    assert_eq!(session.gameplay_tick.combat.car_health, 72.);
    session.discard_terminal().unwrap();
}

#[test]
fn head_on_rebound_damages_both_cars_and_reports_police_contact() {
    use super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use crate::session_city_tick::ActiveTrafficCarState;
    let fixture = TestFixture::new("oncoming-patrol");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (driver, own) = spawn_dummy_actor(&mut session, scene, 4, [0.; 3], [0., 0., 1.]);
    let pos = [0., 0., 4.2];
    let dir = [0., 0., -1.];
    let (target, frame) = spawn_dummy_actor(&mut session, scene, 4, pos, dir);
    session
        .arena
        .set_frame_name(frame, Some(b"POLI01"))
        .unwrap();
    session.gameplay_tick.in_car = Some(driver);
    session.gameplay_tick.player_yaw = 0.;
    session.gameplay_tick.prev_car_speed_mps = 5.;
    session
        .gameplay_tick
        .city_tick
        .traffic_cars
        .push(ActiveTrafficCarState {
            frame,
            car_actor: Some(target),
            pool_index: 0,
            from_id: 0,
            to_id: 1,
            seg_progress: 0.,
            seg_length: 50.,
            pos,
            dir,
            speed_mps: 12.,
            target_speed_mps: 12.,
            lane_offset_m: 0.,
            wheel_spin_rad: 0.,
            wheel_frames: vec![],
        });
    // Before the head-on run, sweep into the patrol's old position at
    // equal world velocity. An overlap alone must not create crash damage.
    let patrol = &mut session.gameplay_tick.city_tick.traffic_cars[0];
    patrol.pos = [3., 0., 0.];
    patrol.dir = [1., 0., 0.];
    patrol.speed_mps = 8.;
    session.gameplay_tick.vehicle_drive.speed_mps = 0.;
    session.gameplay_tick.vehicle_drive.lateral_slip_mps = 8.;
    let coasting = DriveIntegrationStep {
        drive: Default::default(),
        speed: 0.,
        applied_throttle: 0.,
        steer: 0.,
    };
    let overlap = session.resolve_driving_collisions(driver, own, [0.; 3], &coasting, 1200., 0.033);
    assert_eq!(overlap.coll.vehicle_contact.unwrap().speed_loss_mps, 0.);
    assert_eq!(overlap.coll.lateral_loss_mps, 0.);
    assert_eq!(session.gameplay_tick.vehicle_drive.lateral_slip_mps, 8.);
    assert!(!session.rammed_police(Some(overlap.coll)));
    // A weak wall tap in Z must not convert 2 m/s relative closure in X
    // into the entire absolute slip speed of the player.
    session.collision = super::super::collision_response::wall_at_five();
    let patrol = &mut session.gameplay_tick.city_tick.traffic_cars[0];
    patrol.pos = [3., 0., 2.90];
    patrol.speed_mps = 6.;
    session.gameplay_tick.vehicle_drive.speed_mps = 1.;
    let brushing = DriveIntegrationStep {
        speed: 1.,
        ..coasting
    };
    let mixed =
        session.resolve_driving_collisions(driver, own, [0., 0., 2.90], &brushing, 1200., 0.033);
    assert!(mixed.coll.hit_wall && mixed.coll.hit_traffic);
    assert!((mixed.coll.vehicle_closing_mps - 2.).abs() < 1e-4);
    assert!(mixed.coll.lateral_loss_mps <= 2.);
    assert!(mixed.coll.vehicle_contact.unwrap().speed_loss_mps <= 2.);
    assert!(!session.rammed_police(Some(mixed.coll)));
    session.collision = Default::default();
    let patrol = &mut session.gameplay_tick.city_tick.traffic_cars[0];
    patrol.pos = pos;
    patrol.dir = dir;
    patrol.speed_mps = 12.;
    session.gameplay_tick.vehicle_drive.speed_mps = 5.;
    session.gameplay_tick.vehicle_drive.lateral_slip_mps = 0.;
    let step = DriveIntegrationStep {
        drive: Default::default(),
        speed: 5.,
        applied_throttle: 0.,
        steer: 0.,
    };
    let hit = session.resolve_driving_collisions(driver, own, [0.; 3], &step, 1200., 0.033);
    assert!(hit.speed < -5.);
    assert_eq!(hit.coll.vehicle_contact.unwrap().speed_loss_mps, 5.);
    session.gameplay_tick.car_speed_mps = hit.speed;
    let outcome = session
        .tick_stage_vehicle_and_world_weather(
            33,
            &GameplayInputState::default(),
            &super::tick_pipeline::LocomotionStageOutput {
                player_pos: hit.next_pos,
                player_anim_ticked: false,
                drive_step: Some(step.drive),
                collision_impact: true,
                car_collision_res: Some(hit.coll),
            },
        )
        .unwrap()
        .unwrap();
    assert!(outcome.rammed_police);
    assert_eq!(session.gameplay_tick.combat.car_health, 84.);
    assert_eq!(session.gameplay_tick.vehicle_health(frame), 84.);
    session.gameplay_tick.city_tick.traffic_cars.clear();
    session.discard_terminal().unwrap();
}

#[test]
fn limiter_cuts_power_before_the_drivetrain_and_wet_cornering() {
    use super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    let fixture = TestFixture::new("limiter-wet");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (driver, own) = spawn_dummy_actor(&mut session, scene, 4, [0.; 3], [0., 0., 1.]);
    session.gameplay_tick.speed_limiter_enabled = true;
    session.gameplay_tick.vehicle_drive.speed_mps = SPEED_LIMITER_MAX_MPS;
    session.gameplay_tick.car_speed_mps = SPEED_LIMITER_MAX_MPS;
    let input = GameplayInputState {
        forward: 1.,
        right: 1.,
        ..Default::default()
    };
    let ctx = session
        .prepare_driving_step_context(driver, own, 33, &input)
        .unwrap();
    assert_eq!(ctx.throttle, 0.);
    let step = session.step_vehicle_drive_integration(
        &ctx,
        DriveGroundSample {
            slope_sin: 0.,
            ground_y_opt: Some(0.),
            surface_grip: 0.5,
        },
        None,
        None,
        &input,
        0.033,
    );
    assert_eq!(step.drive.applied_throttle, 0.);
    session.gameplay_tick.speed_limiter_enabled = false;
    assert_eq!(
        session
            .prepare_driving_step_context(driver, own, 33, &input)
            .unwrap()
            .throttle,
        1.
    );
    session.discard_terminal().unwrap();
}
