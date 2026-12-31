//! Interactive doors, trams, on-foot locomotion, chase camera, pumpers, bridges, HUD, and championship.
#![forbid(unsafe_code)]

use super::*;

impl MissionLoadSession {
    /// Activate the 3-round Lost Heaven Grand Prix Racing Championship in
    /// [`crate::racing_championship::ChampionshipPhase::PreRaceSetup`] and
    /// initialize `autodrom_race` on the active track pose.
    pub fn enable_racing_championship(&mut self) -> Result<(), String> {
        self.ensure_initialized_from_scene()?;

        // Stop and release any story cutscene/dialog immediately so story scripts
        // (e.g. `mise06-autodrom` garage `RECLOADFULL`) never hijack Championship mode.
        crate::session_cutscene_host::release_session_cutscene_host(self);
        self.gameplay_tick
            .mission_scripts
            .pending_cutscene_commands
            .clear();
        self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;

        self.release_police_roadblocks();
        self.gameplay_tick.police.reset();
        self.gameplay_tick.police_alert = PoliceAlertKind::None;
        self.gameplay_tick.police_progress = 0.0;

        let start_pos = self
            .gameplay_tick
            .in_car
            .and_then(|car| self.resolve_live_actor_frame(car))
            .and_then(|f| self.arena.frame_world_position(f).ok())
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .or_else(|| {
                self.gameplay_tick
                    .initial_spawn_pos
                    .filter(|p| p.iter().all(|v| v.is_finite()))
            })
            .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()));
        let start_yaw = if self.gameplay_tick.player_yaw.is_finite() {
            wrap_angle(self.gameplay_tick.player_yaw)
        } else if self.gameplay_tick.initial_spawn_yaw.is_finite() {
            wrap_angle(self.gameplay_tick.initial_spawn_yaw)
        } else {
            0.0
        };

        if self.gameplay_tick.initial_spawn_pos.is_none() {
            self.gameplay_tick.initial_spawn_pos = Some(flush_vec3(start_pos));
            self.gameplay_tick.initial_spawn_yaw = start_yaw;
        }

        self.gameplay_tick.championship =
            crate::racing_championship::RacingChampionshipState::new(start_pos, start_yaw);
        self.gameplay_tick.autodrom_race = crate::campaign_missions::AutodromRaceState::for_mission(
            "mise06-autodrom",
            start_pos,
            start_yaw,
        );
        self.gameplay_tick.car_speed_mps = 0.0;
        self.gameplay_tick.prev_car_speed_mps = 0.0;
        self.gameplay_tick.vehicle_drive.speed_mps = 0.0;
        self.sync_autodrom_from_championship();
        if let Some(grid) = &mut self.gameplay_tick.race_grid {
            grid.reset = true;
        }
        self.reset_race_grid_if_requested()
    }

    /// Cycle Racing Championship AI difficulty (`Easy` / `Normal` / `Hard`) while in `PreRaceSetup`.
    pub fn championship_cycle_difficulty(&mut self, delta: i32) {
        if !self.gameplay_tick.championship.active
            || self.gameplay_tick.championship.phase
                != crate::racing_championship::ChampionshipPhase::PreRaceSetup
        {
            return;
        }
        let steps = delta.unsigned_abs().min(8);
        if delta > 0 {
            for _ in 0..steps {
                self.gameplay_tick.championship.cycle_difficulty();
            }
        } else if delta < 0 {
            for _ in 0..steps {
                self.gameplay_tick.championship.difficulty =
                    self.gameplay_tick.championship.difficulty.cycle_prev();
            }
        }
    }

    /// Cycle Racing Championship car class while in `PreRaceSetup`.
    pub fn championship_cycle_car(&mut self, delta: i32) -> Result<(), String> {
        if !self.gameplay_tick.championship.active
            || self.gameplay_tick.championship.phase
                != crate::racing_championship::ChampionshipPhase::PreRaceSetup
        {
            return Ok(());
        }
        let steps = delta.unsigned_abs().min(8);
        if delta > 0 {
            for _ in 0..steps {
                self.gameplay_tick.championship.cycle_car_class();
            }
        } else if delta < 0 {
            for _ in 0..steps {
                self.gameplay_tick.championship.car_class =
                    self.gameplay_tick.championship.car_class.cycle_prev();
            }
        }
        if let Some(grid) = &mut self.gameplay_tick.race_grid {
            grid.reset = true;
        }
        // A pause-menu save may be requested before the next simulation tick.
        self.reset_race_grid_if_requested()
    }

    /// Confirm pre-race setup (`PreRaceSetup -> Racing`), advance to Round 2/3
    /// from `RoundStandings` (configuring reversed checkpoints on Round 2 and 5
    /// laps on Round 3 and teleporting the player car back to the start grid),
    /// or restart the championship from `PodiumFinish`.
    pub fn championship_confirm_or_advance(&mut self) -> Result<(), String> {
        if !self.gameplay_tick.championship.active {
            return Ok(());
        }
        match self.gameplay_tick.championship.phase {
            crate::racing_championship::ChampionshipPhase::PreRaceSetup => {
                self.reset_player_to_championship_grid();
                self.gameplay_tick.championship.start_race();
                self.sync_autodrom_from_championship();
            }
            crate::racing_championship::ChampionshipPhase::RoundStandings => {
                if self.gameplay_tick.championship.advance_to_next_round() {
                    self.reset_player_to_championship_grid();
                }
                self.sync_autodrom_from_championship();
            }
            crate::racing_championship::ChampionshipPhase::PodiumFinish => {
                self.gameplay_tick.championship.restart_championship();
                self.reset_player_to_championship_grid();
                self.sync_autodrom_from_championship();
            }
            crate::racing_championship::ChampionshipPhase::Racing => {}
        }
        self.reset_race_grid_if_requested()
    }

    pub(super) fn reset_player_to_championship_grid(&mut self) {
        if let Some(grid) = &mut self.gameplay_tick.race_grid {
            grid.reset = true;
            return;
        }
        let origin_xz = self.gameplay_tick.championship.track_origin_xz;
        let reversed = self
            .gameplay_tick
            .championship
            .current_round_spec()
            .reversed;
        let grid_yaw = if reversed {
            wrap_angle(self.gameplay_tick.championship.track_yaw + PI)
        } else {
            wrap_angle(self.gameplay_tick.championship.track_yaw)
        };
        let base_y = self
            .gameplay_tick
            .initial_spawn_pos
            .map_or_else(|| self.game_inline.player_pos()[1], |p| p[1]);
        let grid_y = self.query_ground_height([origin_xz[0], base_y, origin_xz[1]]);
        let grid_pos = [flush_pc24(origin_xz[0]), grid_y, flush_pc24(origin_xz[1])];

        self.gameplay_tick.car_speed_mps = 0.0;
        self.gameplay_tick.prev_car_speed_mps = 0.0;
        self.gameplay_tick.car_steer_rad = 0.0;
        self.gameplay_tick.car_gear = 1;
        self.gameplay_tick.car_rpm = 0.15;
        self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
        self.gameplay_tick.vehicle_drive.current_y = grid_y;
        let _ = self.apply_saved_player_pose(grid_pos, grid_yaw);
    }

    pub(super) fn sync_autodrom_from_championship(&mut self) {
        if !self.gameplay_tick.championship.active {
            return;
        }
        let champ = &self.gameplay_tick.championship;
        let race = &mut self.gameplay_tick.autodrom_race;
        race.active = true;
        race.checkpoints_xz = champ.checkpoints_xz;
        race.course_target = champ.course_target;
        race.current_lap = champ.current_lap;
        race.checkpoint_index = champ.checkpoint_index;
        race.checkpoints_passed = champ.checkpoints_passed;
        race.race_elapsed_ms = champ.round_elapsed_ms;
        race.position = champ.live_position;
        race.rival_progress = champ.rival_progress;
        race.rival_xz = champ.rival_xz;
        race.distance_to_checkpoint_m = champ.distance_to_checkpoint_m;
        race.finished = matches!(
            champ.phase,
            crate::racing_championship::ChampionshipPhase::RoundStandings
                | crate::racing_championship::ChampionshipPhase::PodiumFinish
        );
        race.won = race.finished && champ.competitors[0].last_round_place == 1;
        race.banner_timer_ms = champ.banner_timer_ms;
        race.last_banner = champ.last_banner.clone();
    }

    /// Compute nearest XZ distances (meters) from `player_pos` to active living-city
    /// traffic cars, active railway trams/wagons and scripted chase cars for 3D
    /// spatial ambient audio attenuation.
    pub(super) fn compute_spatial_audio_distances(
        &mut self,
        player_pos: [f32; 3],
    ) -> (Option<f32>, Option<f32>, Option<f32>) {
        let player_xz = [player_pos[0], player_pos[2]];

        let mut nearest_traffic: Option<(f32, [f32; 3])> = None;
        if self.city_traffic_visible() {
            for car in &self.gameplay_tick.city_tick.traffic_cars {
                let pos = self
                    .arena
                    .frame_world_position(car.frame)
                    .unwrap_or(car.pos);
                if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                    if nearest_traffic.is_none_or(|(cur, _)| d < cur) {
                        nearest_traffic = Some((d, pos));
                    }
                }
            }
        }

        let mut tram_frames: Vec<FrameKey> = Vec::new();
        let mut tram_fallback_positions: Vec<[f32; 3]> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [ActorSource::Primary, ActorSource::Static] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Railway {
                        continue;
                    }
                    let Some(rt) = world
                        .railway(actor)
                        .ok()
                        .and_then(|r| r.runtime())
                        .filter(|rt| !rt.back_nodes.is_empty())
                    else {
                        continue;
                    };
                    if let Some(frame_ref) = st.frame {
                        let key = FrameKey(frame_ref.identity());
                        if self.arena.lookup_reference(key) == frame_ref
                            && self.arena.frame(key).is_ok()
                        {
                            tram_frames.push(key);
                        } else {
                            tram_fallback_positions.push(rt.pos);
                        }
                    } else {
                        tram_fallback_positions.push(rt.pos);
                    }
                    for wf in rt.wagon_frames.iter().flatten() {
                        tram_frames.push(*wf);
                    }
                }
            }
        }

        let mut nearest_tram: Option<(f32, [f32; 3])> = None;
        for frame in tram_frames {
            if let Ok(pos) = self.arena.frame_world_position(frame) {
                if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                    if nearest_tram.is_none_or(|(cur, _)| d < cur) {
                        nearest_tram = Some((d, pos));
                    }
                }
            }
        }
        for pos in tram_fallback_positions {
            if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                if nearest_tram.is_none_or(|(cur, _)| d < cur) {
                    nearest_tram = Some((d, pos));
                }
            }
        }

        let nearest_pursuer = self.nearest_script_pursuer_pos(player_xz);
        self.gameplay_tick.nearest_traffic_pos = nearest_traffic.map(|(_, pos)| pos);
        self.gameplay_tick.nearest_tram_pos = nearest_tram.map(|(_, pos)| pos);
        self.gameplay_tick.pursuer_pos = nearest_pursuer.map(|(_, pos)| pos);
        (
            nearest_traffic.map(|(d, _)| d),
            nearest_tram.map(|(d, _)| d),
            nearest_pursuer.map(|(d, _)| d),
        )
    }

    pub(super) fn handle_interact_pressed(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        primary_sector: Option<FrameKey>,
    ) -> Result<bool, String> {
        let Some(pframe) = player_frame else {
            return Ok(false);
        };

        // Priority 1a: Exit current car (with left-door TestLineV obstruction fallback
        // to the right/passenger side and ~220 ms animated door swing).
        if let Some(car_actor) = self.gameplay_tick.in_car {
            let car_frame = self.resolve_live_actor_frame(car_actor);
            let (car_pos, car_dir) = if let Some(cframe) = car_frame {
                let pos = self
                    .arena
                    .frame_world_position(cframe)
                    .unwrap_or_else(|_| self.game_inline.player_pos());
                let dir = self
                    .arena
                    .frame_world_direction(cframe)
                    .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
                (pos, dir)
            } else {
                (
                    self.game_inline.player_pos(),
                    direction_from_yaw(self.gameplay_tick.player_yaw),
                )
            };

            let horiz_dir = sanitize_direction([car_dir[0], 0.0, car_dir[2]]);
            let (exit_pos, exit_right_side) = self.resolve_car_exit_position(car_pos, horiz_dir);

            let restore_parent = self
                .gameplay_tick
                .player_pre_car_parent
                .take()
                .filter(|&parent| self.arena.frame(parent).is_ok())
                .or(primary_sector);

            self.arena
                .link_frame(pframe, restore_parent, 0)
                .map_err(|error| format!("exit car LinkTo: {error:?}"))?;
            self.arena
                .set_frame_position(pframe, exit_pos)
                .map_err(|error| format!("exit car SetPos: {error:?}"))?;
            self.arena
                .set_frame_direction(pframe, horiz_dir, 0.0)
                .map_err(|error| format!("exit car SetDir: {error:?}"))?;
            self.arena
                .set_frame_on(pframe, 1)
                .map_err(|error| format!("exit car SetOn(1): {error:?}"))?;
            self.arena
                .update_frame(pframe)
                .map_err(|error| format!("exit car Update: {error:?}"))?;

            self.leave_gameplay_seat(player_actor)?;
            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                let world = &mut loader.content.actors.world;
                if let Ok(human) = world.human_mut(actor) {
                    human.runtime.pos = exit_pos;
                    human.set_dir(horiz_dir);
                }
                if let Ok(base) = world.state_mut_inner(actor) {
                    base.set_pos(exit_pos);
                    base.set_dir(horiz_dir);
                }
            }

            self.restore_saved_brake_lights();
            self.gameplay_tick.punctured_wheel_spark_positions.clear();
            self.gameplay_tick.in_car = None;
            self.gameplay_tick.player_police_siren_active = false;
            self.gameplay_tick.player_turn_signal = 0;
            self.sync_driven_vehicle();
            if let Some(cframe) = car_frame {
                self.begin_car_entry_transition(CarEntryPhase::Exiting, cframe, exit_right_side);
            }
            self.gameplay_tick.player_yaw = yaw_from_direction(horiz_dir);
            self.gameplay_tick.car_speed_mps = 0.0;
            self.gameplay_tick.prev_car_speed_mps = 0.0;
            self.gameplay_tick.car_steer_rad = 0.0;
            self.gameplay_tick.car_gear = 0;
            self.gameplay_tick.car_rpm = 0.0;
            self.gameplay_tick.engine_smoke_alpha = 0.0;
            self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
            self.game_inline.set_player_pos(exit_pos);
            self.game_inline.set_player_speed(0.0);

            let mut settings = GameplayCameraSettings;
            let _ = self
                .camera_runtime
                .set_car(&mut self.arena, None, &mut settings);

            if let Some(indicators) = self.indicators.as_mut() {
                indicators.radar_set_player_car(None);
                indicators.remove_flags(INDF_TACHOMETR);
            }

            let exit_key =
                self.desired_player_anim_key(&GameplayInputState::default(), false, false);
            self.apply_player_blended_animation(pframe, exit_key, 0, 0.0, true)?;

            return Ok(true);
        }

        // Priority 1b: Exit current tram/railway wagon.
        if self.gameplay_tick.in_tram.is_some() {
            return self.exit_tram(player_actor, pframe, primary_sector);
        }

        let player_pos = self
            .arena
            .frame_world_position(pframe)
            .unwrap_or_else(|_| self.game_inline.player_pos());

        // Priority 2: Collect nearest dropped weapon within 2.2m.
        if self.collect_nearest_dropped_weapon(player_pos, DROPPED_WEAPON_USE_DIST_M) {
            return Ok(false);
        }

        if let Some(target) = self.registered_use_target() {
            match target {
                detector::RegisteredUse::Detector(actor, _) => {
                    self.gameplay_tick
                        .mission_scripts
                        .trigger_detector_use(actor);
                }
                detector::RegisteredUse::Entity(actor, _) => self.use_entity_button(actor)?,
                detector::RegisteredUse::Item(player, id) => self.pick_up_world_item(player, id)?,
                detector::RegisteredUse::Body(choice) => self.take_body_weapon(choice)?,
                detector::RegisteredUse::Box(player, id) => self.use_box_action(player, id)?,
            }
            return Ok(false);
        }

        // Priority 3: Toggle nearest usable `C_door` within 2.4m.
        if let Some((door_actor, door_frame)) = self.find_nearest_usable_door(player_pos) {
            if !self.use_initialized_door(door_actor, player_actor)? {
                // Legacy host interaction for scenes without ActorsGameInit.
                self.toggle_door_actor(door_actor, door_frame, player_pos);
            }
            return Ok(false);
        }

        // Priority 4: Board nearest `C_railway` tram/wagon within 4.5m.
        if let Some((tram_actor, tram_frame)) = self.find_nearest_boardable_tram(player_pos) {
            return self.board_tram(player_actor, tram_actor, tram_frame, pframe);
        }

        // Priority 5: Board or lockpick nearest parked/traffic car within 6.0m.
        let Some((car_actor, car_frame)) = self.find_nearest_boardable_car(player_pos) else {
            return Ok(false);
        };

        self.interact_with_car(car_actor, car_frame, player_actor, pframe)
    }

    pub(super) fn find_nearest_usable_door(
        &mut self,
        player_pos: [f32; 3],
    ) -> Option<(ActorReferenceId, FrameKey)> {
        let max_d2 = DOOR_INTERACT_MAX_DIST_M * DOOR_INTERACT_MAX_DIST_M;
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
                    if candidates.iter().any(|&(a, _)| a == actor) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Door {
                        continue;
                    }
                    let Ok(door) = world.door(actor) else {
                        continue;
                    };
                    let usable = self
                        .gameplay_tick
                        .restored_door_usable
                        .get(&actor.identity())
                        .copied()
                        .unwrap_or(
                            (door.flags & DOORF_NO_USE) == 0
                                && (door.flags & DOORF_IN_GAMEINIT == 0 || door.using_listed),
                        );
                    if !usable {
                        continue;
                    }
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    candidates.push((actor, frame));
                }
            }
        }
        let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
        for (actor, frame) in candidates {
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let dx = pos[0] - player_pos[0];
            let dy = pos[1] - player_pos[1];
            let dz = pos[2] - player_pos[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= max_d2 && best.is_none_or(|(_, _, bd)| d2 < bd) {
                best = Some((actor, frame, d2));
            }
        }
        best.map(|(a, f, _)| (a, f))
    }

    pub(super) fn door_current_motion(&self, door_actor: ActorReferenceId) -> DoorMotionState {
        if let Some(active) = self
            .gameplay_tick
            .active_doors
            .iter()
            .find(|d| d.actor == door_actor)
        {
            return active.motion;
        }
        if let Some(loader) = self.loader.as_ref() {
            if let Ok(door) = loader.content.actors.world.door(door_actor) {
                if (door.flags & DOORF_IN_GAMEINIT) != 0 {
                    if let Some(m) = door.motion_state() {
                        return m;
                    }
                    if door.open != 0 {
                        return DoorMotionState::Open;
                    }
                }
            }
        }
        DoorMotionState::Closed
    }

    pub(super) fn apply_door_frame_rotation(
        arena: &mut ModelArena,
        frame: FrameKey,
        base_rot: SQuat,
        reverse: bool,
        angle: f32,
    ) {
        let axis = if reverse {
            [0.0, -1.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let clamped_angle = if angle.is_finite() {
            angle.clamp(-std::f32::consts::PI, std::f32::consts::PI)
        } else {
            0.0
        };
        if let Ok(turn) = SQuat::try_make_axis_angle_reduced(axis, clamped_angle) {
            let _ = arena.graph.assign_rotation(frame, base_rot.compose(turn));
            let _ = arena.update_frame(frame);
        }
    }

    pub(super) fn toggle_single_door_leaf(
        &mut self,
        door_actor: ActorReferenceId,
        door_frame: FrameKey,
        player_pos: [f32; 3],
        target_motion: DoorMotionState,
    ) {
        let door_meta = self.loader.as_ref().and_then(|l| {
            let d = l.content.actors.world.door(door_actor).ok()?;
            let max_angle = if d.max_angle.is_finite() && d.max_angle.abs() > 0.05 {
                d.max_angle.abs().clamp(0.1, 3.0)
            } else {
                std::f32::consts::FRAC_PI_2
            };
            let open_speed = if d.open_speed.is_finite() && d.open_speed > 1e-5 {
                d.open_speed.clamp(0.0005, 0.05)
            } else {
                0.004
            };
            let close_speed = if d.close_speed.is_finite() && d.close_speed > 1e-5 {
                d.close_speed.clamp(0.0005, 0.05)
            } else {
                0.004
            };
            let init_open = (d.flags & DOORF_IN_GAMEINIT) != 0
                && (d.open != 0
                    || matches!(
                        d.motion_state(),
                        Some(DoorMotionState::Open | DoorMotionState::Opening)
                    ));
            let rot_valid = (d.flags & DOORF_IN_GAMEINIT) != 0
                && d.rot.wxyz.iter().all(|c| c.is_finite())
                && d.rot.wxyz.iter().map(|c| c * c).sum::<f32>() > 0.1;
            Some((
                max_angle,
                open_speed,
                close_speed,
                init_open,
                d.reverse != 0,
                d.open_away != 0 && d.normal_known,
                d.normal,
                rot_valid.then_some(d.rot),
            ))
        });
        let Some((
            max_angle,
            open_speed,
            close_speed,
            init_open,
            default_reverse,
            use_open_away,
            normal,
            door_rot,
        )) = door_meta
        else {
            return;
        };

        let mut chosen_reverse = default_reverse;
        if target_motion == DoorMotionState::Opening && use_open_away {
            if let Ok(door_pos) = self.arena.frame_world_position(door_frame) {
                let away = [
                    door_pos[0] - player_pos[0],
                    door_pos[1] - player_pos[1],
                    door_pos[2] - player_pos[2],
                ];
                let dot = normal[0] * away[0] + normal[1] * away[1] + normal[2] * away[2];
                if dot.is_finite() {
                    chosen_reverse = dot < 0.0;
                }
            }
        }

        if let Some(existing) = self
            .gameplay_tick
            .active_doors
            .iter_mut()
            .find(|d| d.actor == door_actor)
        {
            if target_motion == DoorMotionState::Opening
                && existing.motion == DoorMotionState::Closed
            {
                existing.reverse = chosen_reverse;
            }
            existing.motion = target_motion;
            return;
        }

        let orig_rot = self
            .arena
            .graph
            .frame_rotation(door_frame)
            .unwrap_or(SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            });
        let base_rot = door_rot.unwrap_or(orig_rot);
        let init_angle = if init_open { max_angle } else { 0.0 };
        self.gameplay_tick.active_doors.push(ActiveDoorState {
            actor: door_actor,
            frame: door_frame,
            orig_rot,
            base_rot,
            angle: init_angle,
            max_angle,
            open_speed,
            close_speed,
            reverse: chosen_reverse,
            motion: target_motion,
        });
    }

    pub(super) fn toggle_door_actor(
        &mut self,
        door_actor: ActorReferenceId,
        door_frame: FrameKey,
        player_pos: [f32; 3],
    ) {
        let (is_locked, linked_actor) = match self
            .loader
            .as_ref()
            .and_then(|l| l.content.actors.world.door(door_actor).ok())
        {
            Some(door) => (
                door.locked != 0 || (door.flags & DOORF_LOCKED) != 0,
                door.linked.door().ok().flatten(),
            ),
            None => return,
        };
        if is_locked {
            self.gameplay_tick
                .combat
                .set_toast("Dveře jsou zamčené", 2000);
            return;
        }
        let target_motion = match self.door_current_motion(door_actor) {
            DoorMotionState::Open | DoorMotionState::Opening => DoorMotionState::Closing,
            DoorMotionState::Closed | DoorMotionState::Closing => DoorMotionState::Opening,
        };
        self.toggle_single_door_leaf(door_actor, door_frame, player_pos, target_motion);
        if let Some(linked) = linked_actor {
            if let Some(linked_frame) = self.resolve_live_actor_frame(linked) {
                self.toggle_single_door_leaf(linked, linked_frame, player_pos, target_motion);
            }
        }
    }

    pub(super) fn tick_interactive_doors(&mut self, dt_ms: u32) {
        self.gameplay_tick
            .active_doors
            .retain(|d| self.arena.frame(d.frame).is_ok());
        for door in &mut self.gameplay_tick.active_doors {
            match door.motion {
                DoorMotionState::Opening => {
                    door.angle = flush_pc24(
                        (door.angle + door.open_speed * dt_ms as f32).min(door.max_angle),
                    );
                    if door.angle >= door.max_angle - 1e-4 {
                        door.angle = door.max_angle;
                        door.motion = DoorMotionState::Open;
                    }
                    Self::apply_door_frame_rotation(
                        &mut self.arena,
                        door.frame,
                        door.base_rot,
                        door.reverse,
                        door.angle,
                    );
                }
                DoorMotionState::Closing => {
                    door.angle =
                        flush_pc24((door.angle - door.close_speed * dt_ms as f32).max(0.0));
                    if door.angle <= 1e-4 {
                        door.angle = 0.0;
                        door.motion = DoorMotionState::Closed;
                    }
                    Self::apply_door_frame_rotation(
                        &mut self.arena,
                        door.frame,
                        door.base_rot,
                        door.reverse,
                        door.angle,
                    );
                }
                DoorMotionState::Open | DoorMotionState::Closed => {}
            }
        }
    }

    pub(super) fn restore_active_doors(&mut self) {
        for door in self.gameplay_tick.active_doors.drain(..) {
            if self.arena.frame(door.frame).is_ok() {
                let _ = self.arena.graph.assign_rotation(door.frame, door.orig_rot);
                let _ = self.arena.update_frame(door.frame);
            }
        }
    }

    pub(super) fn find_nearest_boardable_tram(
        &mut self,
        player_pos: [f32; 3],
    ) -> Option<(ActorReferenceId, FrameKey)> {
        // The prompt and E must observe the same BoardTrain restriction.
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:8628-8638.
        if self
            .using_object
            .invalid_items()
            .contains(&crate::human_actor::USING_ACTION_BOARD_TRAIN)
            || self.player_carry_action().is_some()
        {
            return None;
        }
        let max_d2 = TRAM_BOARD_MAX_DIST_M * TRAM_BOARD_MAX_DIST_M;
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
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Railway {
                        continue;
                    }
                    if let Some(main_frame) = self.resolve_live_actor_frame(actor) {
                        if self.arena.graph.frame_is_on(main_frame).unwrap_or(true)
                            && !candidates.iter().any(|&(_, f)| f == main_frame)
                        {
                            candidates.push((actor, main_frame));
                        }
                    }
                    if let Some(rt) = world.railway(actor).ok().and_then(|r| r.runtime()) {
                        for wf in rt.wagon_frames.iter().flatten() {
                            if self.arena.frame(*wf).is_ok()
                                && self.arena.graph.frame_is_on(*wf).unwrap_or(true)
                                && !candidates.iter().any(|&(_, f)| f == *wf)
                            {
                                candidates.push((actor, *wf));
                            }
                        }
                    }
                }
            }
        }
        let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
        for (actor, frame) in candidates {
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let dx = pos[0] - player_pos[0];
            let dy = pos[1] - player_pos[1];
            let dz = pos[2] - player_pos[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= max_d2 && best.is_none_or(|(_, _, bd)| d2 < bd) {
                best = Some((actor, frame, d2));
            }
        }
        best.map(|(a, f, _)| (a, f))
    }

    pub(super) fn board_tram(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        tram_actor: ActorReferenceId,
        tram_frame: FrameKey,
        pframe: FrameKey,
    ) -> Result<bool, String> {
        self.cancel_lockpick();
        self.gameplay_tick.player_pre_tram_parent =
            self.arena.links(pframe).ok().and_then(|l| l.parent);
        self.arena
            .link_frame(pframe, Some(tram_frame), 0)
            .map_err(|error| format!("board tram LinkTo: {error:?}"))?;
        self.arena
            .set_frame_position(pframe, [0.0, 0.35, 0.0])
            .map_err(|error| format!("board tram SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(pframe, [0.0, 0.0, 1.0], 0.0)
            .map_err(|error| format!("board tram SetDir: {error:?}"))?;
        self.arena
            .set_frame_on(pframe, 1)
            .map_err(|error| format!("board tram SetOn: {error:?}"))?;
        self.arena
            .update_frame(pframe)
            .map_err(|error| format!("board tram Update: {error:?}"))?;
        self.board_tram_collisions(player_actor, tram_actor, tram_frame)?;

        let tram_dir = self
            .arena
            .frame_world_direction(tram_frame)
            .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
        self.gameplay_tick.in_tram = Some(tram_actor);
        self.gameplay_tick.in_tram_frame = Some(tram_frame);
        self.gameplay_tick.ledge_vault = None;
        self.gameplay_tick.crouching = false;
        self.gameplay_tick.airborne = false;
        self.gameplay_tick.vertical_vel_mps = 0.0;
        self.gameplay_tick.player_yaw = yaw_from_direction(tram_dir);
        Ok(true)
    }

    pub(super) fn exit_tram(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        pframe: FrameKey,
        primary_sector: Option<FrameKey>,
    ) -> Result<bool, String> {
        let tram_frame = self.gameplay_tick.in_tram_frame;
        let (tram_pos, tram_dir) = if let Some(tf) = tram_frame {
            let pos = self
                .arena
                .frame_world_position(tf)
                .unwrap_or_else(|_| self.game_inline.player_pos());
            let dir = self
                .arena
                .frame_world_direction(tf)
                .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
            (pos, dir)
        } else {
            (
                self.game_inline.player_pos(),
                direction_from_yaw(self.gameplay_tick.player_yaw),
            )
        };

        // Exit onto the right sidewalk (`+2.2m` right of tram heading).
        let horiz_dir = sanitize_direction([tram_dir[0], 0.0, tram_dir[2]]);
        let right = sanitize_direction([horiz_dir[2], 0.0, -horiz_dir[0]]);
        let exit_x = flush_pc24(tram_pos[0] + right[0] * TRAM_EXIT_RIGHT_OFFSET_M);
        let exit_z = flush_pc24(tram_pos[2] + right[2] * TRAM_EXIT_RIGHT_OFFSET_M);
        let exit_y = self.query_ground_height([exit_x, tram_pos[1], exit_z]);
        let exit_pos = [exit_x, exit_y, exit_z];

        let restore_parent = self
            .gameplay_tick
            .player_pre_tram_parent
            .take()
            .filter(|&p| self.arena.frame(p).is_ok())
            .or(primary_sector);

        self.arena
            .link_frame(pframe, restore_parent, 0)
            .map_err(|error| format!("exit tram LinkTo: {error:?}"))?;
        let local = self.world_pos_to_frame_local(pframe, exit_pos);
        self.arena
            .set_frame_position(pframe, local)
            .map_err(|error| format!("exit tram SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(pframe, horiz_dir, 0.0)
            .map_err(|error| format!("exit tram SetDir: {error:?}"))?;
        self.arena
            .set_frame_on(pframe, 1)
            .map_err(|error| format!("exit tram SetOn: {error:?}"))?;
        self.arena
            .update_frame(pframe)
            .map_err(|error| format!("exit tram Update: {error:?}"))?;

        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                base.set_pos(exit_pos);
                base.set_dir(horiz_dir);
            }
        }

        self.gameplay_tick.player_yaw = yaw_from_direction(horiz_dir);
        self.game_inline.set_player_pos(exit_pos);
        self.game_inline.set_player_speed(0.0);
        let exit_key = self.desired_player_anim_key(&GameplayInputState::default(), false, false);
        self.apply_player_blended_animation(pframe, exit_key, 0, 0.0, true)?;
        self.restore_tram_collisions()?;
        self.gameplay_tick.in_tram = None;
        self.gameplay_tick.in_tram_frame = None;
        Ok(true)
    }

    pub(super) fn tick_riding_in_tram(
        &mut self,
        tram_frame: FrameKey,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        player_anim_ticked: &mut bool,
    ) -> Result<[f32; 3], String> {
        self.gameplay_tick.player_moving = false;
        let tram_dir = self
            .arena
            .frame_world_direction(tram_frame)
            .map(sanitize_direction)
            .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
        self.gameplay_tick.player_yaw = yaw_from_direction(tram_dir);

        let pos = if let Some(pframe) = player_frame {
            let _ = self.arena.update_frame(pframe);
            let idle_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle);
            *player_anim_ticked =
                self.apply_player_blended_animation(pframe, idle_key, dt_ms, 0.0, false)?;
            self.arena
                .frame_world_position(pframe)
                .or_else(|_| self.arena.frame_world_position(tram_frame))
                .unwrap_or_else(|_| self.game_inline.player_pos())
        } else {
            self.arena
                .frame_world_position(tram_frame)
                .unwrap_or_else(|_| self.game_inline.player_pos())
        };
        let clean_pos = flush_vec3(pos);
        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                base.set_pos(clean_pos);
                base.set_dir(tram_dir);
            }
        }
        self.update_tram_collisions(tram_frame)?;
        self.game_inline.set_player_pos(clean_pos);
        self.game_inline.set_player_speed(0.0);
        Ok(clean_pos)
    }

    pub(super) fn update_interaction_prompt(&mut self, player_pos: [f32; 3]) {
        self.gameplay_tick.detector_prompt = None;
        self.gameplay_tick.pickup_prompt = None;
        if self.gameplay_tick.in_car.is_some() {
            self.gameplay_tick.interaction_prompt_text = None;
            return;
        }
        if self.gameplay_tick.in_tram.is_some() {
            self.gameplay_tick.interaction_prompt_text =
                Some("[E] Vystoupit z tramvaje".to_string());
            return;
        }
        if self.gameplay_tick.lockpick.is_some() {
            self.gameplay_tick.interaction_prompt_text = Some("[E] Vypáčit zámek auta".to_string());
            return;
        }
        if self
            .find_nearest_dropped_weapon(player_pos, DROPPED_WEAPON_USE_DIST_M)
            .is_some()
        {
            self.gameplay_tick.interaction_prompt_text = Some("[E] Sebrat zbraň".to_string());
            return;
        }
        if let Some(target) = self.registered_use_target() {
            match target {
                detector::RegisteredUse::Detector(actor, action)
                | detector::RegisteredUse::Entity(actor, action) => {
                    self.gameplay_tick.detector_prompt = Some((actor, action));
                    self.gameplay_tick.interaction_prompt_text = None;
                }
                detector::RegisteredUse::Item(player, id) => {
                    self.gameplay_tick.pickup_prompt =
                        Some(dead_body::PickupPrompt::World(player, id));
                    self.gameplay_tick.interaction_prompt_text = self
                        .weapon_pickup_prompt(None)
                        .or_else(|| Some("[E] Sebrat předmět".to_string()));
                }
                detector::RegisteredUse::Body(choice) => {
                    self.gameplay_tick.pickup_prompt = Some(dead_body::PickupPrompt::Body(choice));
                    self.gameplay_tick.interaction_prompt_text = self.weapon_pickup_prompt(None);
                }
                detector::RegisteredUse::Box(_, id) => {
                    let text = if matches!(id, crate::using_object::UsingObjectId::BoxPlacement(_))
                    {
                        "[E] Zvednout bednu"
                    } else {
                        "[E] Položit bednu"
                    };
                    self.gameplay_tick.interaction_prompt_text = Some(text.to_string());
                }
            }
            return;
        }
        if let Some((door_actor, _)) = self.find_nearest_usable_door(player_pos) {
            let prompt = match self.door_current_motion(door_actor) {
                DoorMotionState::Open | DoorMotionState::Opening => "[E] Zavřít dveře",
                DoorMotionState::Closed | DoorMotionState::Closing => "[E] Otevřít dveře",
            };
            self.gameplay_tick.interaction_prompt_text = Some(prompt.to_string());
            return;
        }
        if self.find_nearest_boardable_tram(player_pos).is_some() {
            self.gameplay_tick.interaction_prompt_text =
                Some("[E] Nastoupit do tramvaje".to_string());
            return;
        }
        if let Some((car_actor, _)) = self.find_nearest_boardable_car(player_pos) {
            self.gameplay_tick.interaction_prompt_text =
                self.car_entry_prompt(car_actor).map(str::to_owned);
            return;
        }
        self.gameplay_tick.interaction_prompt_text = None;
    }

    pub(super) fn tick_free_camera_on_foot_movement(
        &mut self,
        dt_sec: f32,
        input: &GameplayInputState,
    ) -> [f32; 3] {
        let cur_pos = flush_vec3(self.game_inline.player_pos());

        if self.gameplay_tick.lockpick.is_some() {
            self.gameplay_tick.crouching = false;
        } else if input.jump_pressed
            && !self.gameplay_tick.airborne
            && self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
        {
            self.gameplay_tick.vertical_vel_mps = JUMP_INITIAL_VEL_MPS;
            self.gameplay_tick.airborne = true;
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.jump_ground_y = cur_pos[1];
        } else if !self.gameplay_tick.airborne {
            self.gameplay_tick.crouching = input.crouch;
        }

        let cam_yaw =
            wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset);
        self.gameplay_tick.player_yaw = cam_yaw;
        self.gameplay_tick.camera_yaw_offset = 0.0;

        let move_fwd = clamp01(input.forward) - clamp01(input.backward);
        let move_right = clamp01(input.right) - clamp01(input.left);

        let (cam_sin, cam_cos) = cam_yaw.sin_cos();
        let wish_x = cam_sin * move_fwd + cam_cos * move_right;
        let wish_z = cam_cos * move_fwd - cam_sin * move_right;
        let wish_len = (wish_x * wish_x + wish_z * wish_z).sqrt();

        let moving = wish_len > 1e-4;
        self.gameplay_tick.player_moving = moving;

        let grounded_mode = self.gameplay_tick.free_camera_eye_height > 0.1;

        let (mut next_pos, actual_speed) = if moving {
            let dir_x = wish_x / wish_len;
            let dir_z = wish_z / wish_len;
            let base_speed = if input.sprint_or_handbrake && input.forward > 0.1 {
                FOOT_SPRINT_SPEED_MPS
            } else if input.backward > 0.1 && input.forward <= 0.1 {
                FOOT_BACK_SPEED_MPS
            } else if move_fwd.abs() <= 0.1 {
                FOOT_STRAFE_SPEED_MPS
            } else {
                FOOT_WALK_SPEED_MPS
            };
            let speed = if self.gameplay_tick.crouching {
                base_speed * CROUCH_SPEED_MULTIPLIER
            } else {
                base_speed
            };

            let desired_pos = [
                flush_pc24(cur_pos[0] + dir_x * speed * dt_sec),
                cur_pos[1],
                flush_pc24(cur_pos[2] + dir_z * speed * dt_sec),
            ];
            let resolved_pos = if grounded_mode {
                self.resolve_session_on_foot_move(cur_pos, desired_pos).pos
            } else if let Some(hit_frac) = self.raycast_static_fraction(cur_pos, desired_pos) {
                let safe_frac = (hit_frac - 0.15).clamp(0.0, 1.0);
                [
                    flush_pc24(cur_pos[0] + (desired_pos[0] - cur_pos[0]) * safe_frac),
                    cur_pos[1],
                    flush_pc24(cur_pos[2] + (desired_pos[2] - cur_pos[2]) * safe_frac),
                ]
            } else {
                desired_pos
            };

            let actual_dx = resolved_pos[0] - cur_pos[0];
            let actual_dz = resolved_pos[2] - cur_pos[2];
            let actual_speed = if dt_sec > 1e-5 {
                ((actual_dx * actual_dx + actual_dz * actual_dz).sqrt() / dt_sec).min(speed)
            } else {
                speed
            };
            (resolved_pos, actual_speed)
        } else if grounded_mode && !self.gameplay_tick.airborne {
            let grounded_y = self.query_ground_height(cur_pos);
            ([cur_pos[0], grounded_y, cur_pos[2]], 0.0)
        } else {
            (cur_pos, 0.0)
        };

        if self.gameplay_tick.airborne {
            let ground_y = self
                .query_ground_hit_y([next_pos[0], cur_pos[1], next_pos[2]])
                .unwrap_or(self.gameplay_tick.jump_ground_y);
            let mut next_y = flush_pc24(cur_pos[1] + self.gameplay_tick.vertical_vel_mps * dt_sec);
            self.gameplay_tick.vertical_vel_mps =
                flush_pc24(self.gameplay_tick.vertical_vel_mps - JUMP_GRAVITY_MPS2 * dt_sec);
            if next_y <= ground_y && self.gameplay_tick.vertical_vel_mps <= 0.0 {
                next_y = ground_y;
                self.gameplay_tick.vertical_vel_mps = 0.0;
                self.gameplay_tick.airborne = false;
            }
            next_pos[1] = next_y;
        }

        self.game_inline.set_player_pos(next_pos);
        self.game_inline.set_player_speed(actual_speed);
        next_pos
    }

    pub(super) fn tick_on_foot_movement(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
        player_anim_ticked: &mut bool,
    ) -> Result<[f32; 3], String> {
        if self.gameplay_tick.free_camera_anchor_active || player_frame.is_none() {
            return Ok(self.tick_free_camera_on_foot_movement(dt_sec, input));
        }
        let Some(pframe) = player_frame else {
            self.gameplay_tick.player_moving = false;
            return Ok(self.game_inline.player_pos());
        };
        let cur_pos = self
            .arena
            .frame_world_position(pframe)
            .map_err(|error| format!("on-foot GetWorldPos: {error:?}"))?;

        // Continue active smooth `Do_Jump` waist-high ledge vault arc before regular walk.
        if let Some(mut vault) = self.gameplay_tick.ledge_vault {
            let (vault_pos, finished) = vault.step(dt_ms);
            self.gameplay_tick.ledge_vault = if finished { None } else { Some(vault) };
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.airborne = false;
            self.gameplay_tick.vertical_vel_mps = 0.0;
            self.gameplay_tick.player_moving = !finished;
            let facing = direction_from_yaw(self.gameplay_tick.player_yaw);
            self.arena
                .set_frame_position(pframe, vault_pos)
                .map_err(|error| format!("ledge vault SetPos: {error:?}"))?;
            self.arena
                .set_frame_direction(pframe, facing, 0.0)
                .map_err(|error| format!("ledge vault SetDir: {error:?}"))?;
            self.arena
                .update_frame(pframe)
                .map_err(|error| format!("ledge vault Update: {error:?}"))?;
            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                    base.set_pos(vault_pos);
                    base.set_dir(facing);
                }
            }
            self.game_inline.set_player_pos(vault_pos);
            self.game_inline.set_player_speed(FOOT_WALK_SPEED_MPS);
            let jump_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Jump);
            *player_anim_ticked =
                self.apply_player_blended_animation(pframe, jump_key, dt_ms, 0.0, false)?;
            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                loader.content.actors.world.sync_on_foot_collisions(
                    &mut self.arena,
                    &mut self.collision,
                    actor,
                )?;
            }
            return Ok(vault_pos);
        }

        // mafia-re 2a0d9f5 game/actors/C_human.cpp:6133-6139,7691-7695.
        let carrying = self.player_carry_action().is_some();
        if carrying || self.gameplay_tick.lockpick.is_some() {
            self.gameplay_tick.crouching = false;
        } else if input.jump_pressed
            && !self.gameplay_tick.airborne
            && self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
        {
            if let Some(vault_target) = on_foot::detect_ledge_vault_target(
                &self.collision,
                cur_pos,
                self.gameplay_tick.player_yaw,
            ) {
                let mut vault = on_foot::LedgeVaultState::new(cur_pos, vault_target);
                let (vault_pos, finished) = vault.step(dt_ms);
                self.gameplay_tick.ledge_vault = if finished { None } else { Some(vault) };
                self.gameplay_tick.crouching = false;
                self.gameplay_tick.airborne = false;
                self.gameplay_tick.vertical_vel_mps = 0.0;
                self.gameplay_tick.player_moving = true;
                let facing = direction_from_yaw(self.gameplay_tick.player_yaw);
                self.arena
                    .set_frame_position(pframe, vault_pos)
                    .map_err(|error| format!("ledge vault start SetPos: {error:?}"))?;
                self.arena
                    .set_frame_direction(pframe, facing, 0.0)
                    .map_err(|error| format!("ledge vault start SetDir: {error:?}"))?;
                self.arena
                    .update_frame(pframe)
                    .map_err(|error| format!("ledge vault start Update: {error:?}"))?;
                if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                    if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                        base.set_pos(vault_pos);
                        base.set_dir(facing);
                    }
                }
                self.game_inline.set_player_pos(vault_pos);
                self.game_inline.set_player_speed(FOOT_WALK_SPEED_MPS);
                let jump_key =
                    HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Jump);
                *player_anim_ticked =
                    self.apply_player_blended_animation(pframe, jump_key, dt_ms, 0.0, true)?;
                if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                    loader.content.actors.world.sync_on_foot_collisions(
                        &mut self.arena,
                        &mut self.collision,
                        actor,
                    )?;
                }
                return Ok(vault_pos);
            }
            self.gameplay_tick.vertical_vel_mps = JUMP_INITIAL_VEL_MPS;
            self.gameplay_tick.airborne = true;
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.jump_ground_y = cur_pos[1];
        } else if !self.gameplay_tick.airborne {
            self.gameplay_tick.crouching = input.crouch;
        }

        let move_fwd = clamp01(input.forward) - clamp01(input.backward);
        let move_right = clamp01(input.right) - clamp01(input.left);

        let cam_yaw =
            wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset);
        let (cam_sin, cam_cos) = cam_yaw.sin_cos();
        let wish_x = cam_sin * move_fwd + cam_cos * move_right;
        let wish_z = cam_cos * move_fwd - cam_sin * move_right;
        let wish_len = (wish_x * wish_x + wish_z * wish_z).sqrt();

        let moving = wish_len > 1e-4;
        self.gameplay_tick.player_moving = moving;
        let anim_key = self.desired_player_anim_key(input, false, moving);
        let weapon_drawn = !carrying && !self.gameplay_tick.weapons.holstered;

        let (new_pos, actual_speed_mps) = if moving {
            let dir_x = wish_x / wish_len;
            let dir_z = wish_z / wish_len;
            let base_speed = match anim_key.loco {
                HumanLocomotionKind::Run => FOOT_SPRINT_SPEED_MPS,
                HumanLocomotionKind::Back => FOOT_BACK_SPEED_MPS,
                HumanLocomotionKind::StrafeLeft | HumanLocomotionKind::StrafeRight => {
                    FOOT_STRAFE_SPEED_MPS
                }
                _ => FOOT_WALK_SPEED_MPS,
            };
            let speed = if self.gameplay_tick.crouching {
                base_speed * CROUCH_SPEED_MULTIPLIER
            } else {
                base_speed
            };

            let target_yaw = if weapon_drawn
                || matches!(
                    anim_key.loco,
                    HumanLocomotionKind::Back
                        | HumanLocomotionKind::StrafeLeft
                        | HumanLocomotionKind::StrafeRight
                ) {
                cam_yaw
            } else {
                wrap_angle(dir_x.atan2(dir_z))
            };
            let yaw_diff = wrap_angle(target_yaw - self.gameplay_tick.player_yaw);
            let turn_alpha = (FOOT_TURN_RATE * dt_sec).min(1.0);
            let yaw_step = yaw_diff * turn_alpha;
            self.gameplay_tick.player_yaw = wrap_angle(self.gameplay_tick.player_yaw + yaw_step);
            // Keep camera world heading steady during on-foot turns so strafing
            // moves cleanly in screen space instead of spinning in circles.
            self.gameplay_tick.camera_yaw_offset =
                wrap_angle(self.gameplay_tick.camera_yaw_offset - yaw_step);

            let desired_pos = [
                flush_pc24(cur_pos[0] + dir_x * speed * dt_sec),
                cur_pos[1],
                flush_pc24(cur_pos[2] + dir_z * speed * dt_sec),
            ];
            let mut next_pos = self.resolve_session_on_foot_move(cur_pos, desired_pos).pos;
            let jumping = self.gameplay_tick.airborne;
            if jumping {
                let ground_y = self
                    .query_ground_hit_y([next_pos[0], cur_pos[1], next_pos[2]])
                    .unwrap_or(self.gameplay_tick.jump_ground_y);
                let mut next_y =
                    flush_pc24(cur_pos[1] + self.gameplay_tick.vertical_vel_mps * dt_sec);
                self.gameplay_tick.vertical_vel_mps =
                    flush_pc24(self.gameplay_tick.vertical_vel_mps - JUMP_GRAVITY_MPS2 * dt_sec);
                if next_y <= ground_y && self.gameplay_tick.vertical_vel_mps <= 0.0 {
                    next_y = ground_y;
                    self.gameplay_tick.vertical_vel_mps = 0.0;
                    self.gameplay_tick.airborne = false;
                }
                next_pos[1] = next_y;
            }
            next_pos = self.player_dynamic_step(player_actor, cur_pos, next_pos, jumping)?;
            let facing = direction_from_yaw(self.gameplay_tick.player_yaw);

            self.arena
                .set_frame_position(pframe, next_pos)
                .map_err(|error| format!("on-foot SetPos: {error:?}"))?;
            self.arena
                .set_frame_direction(pframe, facing, 0.0)
                .map_err(|error| format!("on-foot SetDir: {error:?}"))?;
            self.arena
                .update_frame(pframe)
                .map_err(|error| format!("on-foot Update: {error:?}"))?;

            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                    base.set_pos(next_pos);
                    base.set_dir(facing);
                }
            }
            let actual_dx = next_pos[0] - cur_pos[0];
            let actual_dz = next_pos[2] - cur_pos[2];
            let actual_speed = if dt_sec > 1e-5 {
                ((actual_dx * actual_dx + actual_dz * actual_dz).sqrt() / dt_sec).min(speed)
            } else {
                speed
            };
            self.game_inline.set_player_pos(next_pos);
            self.game_inline.set_player_speed(actual_speed);
            (next_pos, actual_speed)
        } else {
            let next_y = if self.gameplay_tick.airborne {
                let ground_y = self
                    .query_ground_hit_y([cur_pos[0], cur_pos[1], cur_pos[2]])
                    .unwrap_or(self.gameplay_tick.jump_ground_y);
                let mut y = flush_pc24(cur_pos[1] + self.gameplay_tick.vertical_vel_mps * dt_sec);
                self.gameplay_tick.vertical_vel_mps =
                    flush_pc24(self.gameplay_tick.vertical_vel_mps - JUMP_GRAVITY_MPS2 * dt_sec);
                if y <= ground_y && self.gameplay_tick.vertical_vel_mps <= 0.0 {
                    y = ground_y;
                    self.gameplay_tick.vertical_vel_mps = 0.0;
                    self.gameplay_tick.airborne = false;
                }
                y
            } else {
                self.query_ground_height(cur_pos)
            };
            let next_pos = [flush_pc24(cur_pos[0]), next_y, flush_pc24(cur_pos[2])];
            let next_pos = self.player_dynamic_step(player_actor, cur_pos, next_pos, false)?;
            let mut needs_update = false;
            if (next_pos[1] - cur_pos[1]).abs() > 1e-4 {
                self.arena
                    .set_frame_position(pframe, next_pos)
                    .map_err(|error| format!("on-foot idle ground SetPos: {error:?}"))?;
                if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                    if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                        base.set_pos(next_pos);
                    }
                }
                needs_update = true;
            }
            if weapon_drawn
                && !self.gameplay_tick.combat.game_over
                && self.gameplay_tick.camera_yaw_offset.abs() > 1e-4
            {
                let yaw_diff = wrap_angle(cam_yaw - self.gameplay_tick.player_yaw);
                let turn_alpha = (FOOT_TURN_RATE * dt_sec).min(1.0);
                let yaw_step = yaw_diff * turn_alpha;
                self.gameplay_tick.player_yaw =
                    wrap_angle(self.gameplay_tick.player_yaw + yaw_step);
                self.gameplay_tick.camera_yaw_offset =
                    wrap_angle(self.gameplay_tick.camera_yaw_offset - yaw_step);
                let facing = direction_from_yaw(self.gameplay_tick.player_yaw);
                self.arena
                    .set_frame_direction(pframe, facing, 0.0)
                    .map_err(|error| format!("on-foot aim SetDir: {error:?}"))?;
                if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                    if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                        base.set_dir(facing);
                    }
                }
                needs_update = true;
            }
            if needs_update {
                self.arena
                    .update_frame(pframe)
                    .map_err(|error| format!("on-foot idle Update: {error:?}"))?;
            }
            self.game_inline.set_player_pos(next_pos);
            self.game_inline.set_player_speed(0.0);
            (next_pos, 0.0)
        };

        *player_anim_ticked =
            self.apply_player_blended_animation(pframe, anim_key, dt_ms, actual_speed_mps, false)?;
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:2667-2699. REA
        // ev_63ab4eb84220a7711aa33850b94bd3a756dc4cf7f1ea493f70e0ad9705dce678
        // and LLVM confirm the UpdateDynColl call at GAME 0x573c0a after
        // frame placement and idle animation. Use the host's final pose here.
        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            loader.content.actors.world.sync_on_foot_collisions(
                &mut self.arena,
                &mut self.collision,
                actor,
            )?;
        }

        Ok(new_pos)
    }

    pub(super) fn tick_chase_camera(
        &mut self,
        active_camera: Option<CameraKey>,
        primary_sector: Option<FrameKey>,
        anchor_pos: [f32; 3],
        dt_sec: f32,
        snap: bool,
        orbit_moved: bool,
    ) -> Result<([f32; 3], [f32; 3]), String> {
        if let Some(pose) = self.locked_camera_pose(active_camera)? {
            return Ok(pose);
        }
        let orbit_yaw =
            wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset);
        let recoil_pitch = if self.gameplay_tick.combat.recoil_pitch_rad.is_finite() {
            self.gameplay_tick.combat.recoil_pitch_rad
        } else {
            0.0
        };
        let pitch = (self.gameplay_tick.camera_pitch - recoil_pitch)
            .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
        let in_car = self.gameplay_tick.in_car.is_some();
        let mode = self.gameplay_tick.camera_distance_mode;

        let (sin_y, cos_y) = orbit_yaw.sin_cos();
        let (sin_p, cos_p) = pitch.sin_cos();
        let crouch_y_offset =
            if !in_car && self.gameplay_tick.in_tram.is_none() && self.gameplay_tick.crouching {
                CROUCH_CAMERA_Y_OFFSET_M
            } else {
                0.0
            };

        let (desired_pos, target) = if mode == 2 {
            // Mode 2: hood / first-person close camera.
            let (fwd_offset, eye_height) = if in_car {
                (0.45, 1.45)
            } else if self.gameplay_tick.free_camera_anchor_active {
                (
                    flush_pc24(self.gameplay_tick.free_camera_forward_offset),
                    flush_pc24(self.gameplay_tick.free_camera_eye_height + crouch_y_offset),
                )
            } else {
                (0.15, flush_pc24(1.65 + crouch_y_offset))
            };
            let mut cam_pos = [
                flush_pc24(anchor_pos[0] + sin_y * fwd_offset),
                flush_pc24(anchor_pos[1] + eye_height),
                flush_pc24(anchor_pos[2] + cos_y * fwd_offset),
            ];
            if self.gameplay_tick.free_camera_anchor_active && fwd_offset > 1e-4 {
                let eye_origin = [
                    flush_pc24(anchor_pos[0]),
                    flush_pc24(anchor_pos[1] + eye_height),
                    flush_pc24(anchor_pos[2]),
                ];
                if let Some(hit_frac) = self.raycast_static_fraction(eye_origin, cam_pos) {
                    let safe_frac = (hit_frac - 0.1).clamp(0.0, 1.0);
                    cam_pos = [
                        flush_pc24(eye_origin[0] + (cam_pos[0] - eye_origin[0]) * safe_frac),
                        flush_pc24(eye_origin[1] + (cam_pos[1] - eye_origin[1]) * safe_frac),
                        flush_pc24(eye_origin[2] + (cam_pos[2] - eye_origin[2]) * safe_frac),
                    ];
                }
            }
            let look_dir = sanitize_direction([sin_y * cos_p, -sin_p, cos_y * cos_p]);
            let cam_target = [
                flush_pc24(cam_pos[0] + look_dir[0] * 10.0),
                flush_pc24(cam_pos[1] + look_dir[1] * 10.0),
                flush_pc24(cam_pos[2] + look_dir[2] * 10.0),
            ];
            (cam_pos, cam_target)
        } else {
            // Mode 0 = normal behind, Mode 1 = far behind.
            let aim_active = !in_car
                && self.gameplay_tick.in_tram.is_none()
                && !self.gameplay_tick.weapons.holstered
                && self.gameplay_tick.current_input.aim_held;
            let speed_pullback = if in_car {
                let kmh = (self.gameplay_tick.car_speed_mps.abs() * 3.6).clamp(0.0, 140.0);
                (kmh / 120.0).clamp(0.0, 1.0) * 0.85
            } else {
                0.0
            };
            let (dist, height, target_height, shoulder_right) = match (in_car, mode, aim_active) {
                (true, 1, _) => (7.8_f32 + speed_pullback, 2.8_f32, 1.35_f32, 0.0_f32),
                (true, _, _) => (5.8_f32 + speed_pullback, 2.15_f32, 1.25_f32, 0.0_f32),
                (false, _, true) => (2.45_f32, 1.72_f32, 1.50_f32, 0.42_f32),
                (false, 1, false) => (5.2_f32, 2.2_f32, 1.50_f32, 0.0_f32),
                (false, _, false) => (3.6_f32, 1.85_f32, 1.45_f32, 0.0_f32),
            };
            let free_cam_y_adj = if !in_car && self.gameplay_tick.free_camera_anchor_active {
                flush_pc24(self.gameplay_tick.free_camera_eye_height - FREE_CAM_EYE_HEIGHT_M)
            } else {
                0.0
            };
            let right_x = cos_y * shoulder_right;
            let right_z = -sin_y * shoulder_right;
            let cam_target = [
                flush_pc24(anchor_pos[0] + right_x * 0.65),
                flush_pc24(anchor_pos[1] + target_height + free_cam_y_adj + crouch_y_offset),
                flush_pc24(anchor_pos[2] + right_z * 0.65),
            ];
            let horiz = dist * cos_p.max(0.25);
            let extra_y = dist * sin_p;
            let mut cam_pos = [
                flush_pc24(anchor_pos[0] - sin_y * horiz + right_x),
                flush_pc24(anchor_pos[1] + height + free_cam_y_adj + crouch_y_offset + extra_y),
                flush_pc24(anchor_pos[2] - cos_y * horiz + right_z),
            ];

            // Pull camera forward if static level geometry blocks the line of sight.
            if let Some(hit_frac) = self.raycast_static_fraction(cam_target, cam_pos) {
                let safe_frac = (hit_frac - 0.12).clamp(0.2, 1.0);
                cam_pos = [
                    flush_pc24(cam_target[0] + (cam_pos[0] - cam_target[0]) * safe_frac),
                    flush_pc24(cam_target[1] + (cam_pos[1] - cam_target[1]) * safe_frac),
                    flush_pc24(cam_target[2] + (cam_pos[2] - cam_target[2]) * safe_frac),
                ];
            }
            (cam_pos, cam_target)
        };

        let mut shake_offset = if self.gameplay_tick.crash_shake_ms > 0 {
            let intensity = clamp01(self.gameplay_tick.crash_shake_intensity);
            let decay = (self.gameplay_tick.crash_shake_ms as f32 / 280.0).clamp(0.0, 1.0);
            let amp = 0.14 * intensity * decay;
            let phase = (self.gameplay_tick.elapsed_ms as f32) * 0.045 + 0.7;
            let sx = flush_pc24(amp * phase.sin());
            let sy = flush_pc24(amp * (phase * 1.7 + 1.1).cos());
            let sz = flush_pc24(amp * (phase * 1.3 + 2.3).sin());
            if sx.is_finite() && sy.is_finite() && sz.is_finite() {
                [sx, sy, sz]
            } else {
                [0.0; 3]
            }
        } else {
            [0.0; 3]
        };

        let swing = self.gameplay_tick.mission_scripts.m62.camera_swing;
        if swing.enabled && swing.amplitude.is_finite() && swing.amplitude > 0.0 {
            let amp = (swing.amplitude * 0.35).min(0.6);
            let sw_x = flush_pc24(amp * swing.phase_rad.sin());
            let sw_y = flush_pc24(amp * 0.5 * (swing.phase_rad * 0.85).cos());
            if sw_x.is_finite() && sw_y.is_finite() {
                shake_offset[0] = flush_pc24(shake_offset[0] + sw_x);
                shake_offset[1] = flush_pc24(shake_offset[1] + sw_y);
            }
        }

        let shaken_target = [
            flush_pc24(target[0] + shake_offset[0] * 0.5),
            flush_pc24(target[1] - shake_offset[1] * 0.5),
            flush_pc24(target[2] + shake_offset[2] * 0.5),
        ];

        let Some(cam) = active_camera else {
            let shaken_desired = [
                flush_pc24(desired_pos[0] + shake_offset[0]),
                flush_pc24(desired_pos[1] + shake_offset[1]),
                flush_pc24(desired_pos[2] + shake_offset[2]),
            ];
            return Ok((shaken_desired, shaken_target));
        };

        let smoothed_pos = if snap || mode == 2 {
            desired_pos
        } else {
            let cur_pos = self
                .arena
                .frame_world_position(cam.frame())
                .unwrap_or(desired_pos);
            let rate = if orbit_moved { 18.0 } else { 10.0 };
            let alpha = (1.0 - (-rate * dt_sec).exp()).clamp(0.0, 1.0);
            [
                flush_pc24(cur_pos[0] + (desired_pos[0] - cur_pos[0]) * alpha),
                flush_pc24(cur_pos[1] + (desired_pos[1] - cur_pos[1]) * alpha),
                flush_pc24(cur_pos[2] + (desired_pos[2] - cur_pos[2]) * alpha),
            ]
        };

        let final_pos = [
            flush_pc24(smoothed_pos[0] + shake_offset[0]),
            flush_pc24(smoothed_pos[1] + shake_offset[1]),
            flush_pc24(smoothed_pos[2] + shake_offset[2]),
        ];

        let look_dir = sanitize_direction([
            shaken_target[0] - final_pos[0],
            shaken_target[1] - final_pos[1],
            shaken_target[2] - final_pos[2],
        ]);

        // Ensure the camera frame is parented to the primary sector when unlinked.
        if let Some(primary) = primary_sector {
            if self
                .arena
                .links(cam.frame())
                .is_ok_and(|links| links.parent.is_none())
            {
                let _ = self.arena.link_frame(cam.frame(), Some(primary), 0);
            }
        }

        self.arena
            .set_frame_position(cam.frame(), final_pos)
            .map_err(|error| format!("chase camera SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(cam.frame(), look_dir, 0.0)
            .map_err(|error| format!("chase camera SetDir: {error:?}"))?;
        self.arena
            .update_frame(cam.frame())
            .map_err(|error| format!("chase camera Update: {error:?}"))?;

        Ok((final_pos, shaken_target))
    }

    pub(super) fn update_gameplay_hud(&mut self) {
        let driver_car = self
            .gameplay_tick
            .in_car
            .filter(|_| !self.player_is_passenger());
        let Some(indicators) = self.indicators.as_mut() else {
            return;
        };
        indicators.add_flags(INDF_PLAYER);
        let clamped_health =
            self.gameplay_tick
                .combat
                .player_health
                .clamp(0, self.gameplay_tick.combat.player_max_health) as u32;
        indicators.player_set_lives(clamped_health);
        if let Some(car_actor) = driver_car {
            indicators.add_flags(INDF_TACHOMETR);
            indicators.radar_set_player_car(Some(car_actor));
            indicators.tachometr_set_gear(self.gameplay_tick.car_gear, true);
            indicators.tachometr_set_values(
                self.gameplay_tick.car_speed_mps.abs(),
                self.gameplay_tick.car_rpm,
                self.gameplay_tick.combat.car_fuel,
                0.0,
            );
        } else {
            indicators.remove_flags(INDF_TACHOMETR);
            indicators.radar_set_player_car(None);
            indicators.tachometr_set_gear(0, true);
            indicators.tachometr_set_values(0.0, 0.0, 1.0, 0.0);
        }
    }

    /// Collects world-space positions of any live `C_pumper` actors in the scene
    /// for gas station refueling proximity checks.
    pub(super) fn collect_live_pumper_positions(&self) -> Vec<[f32; 3]> {
        let Some(loader) = self.loader.as_ref() else {
            return Vec::new();
        };
        let world = &loader.content.actors.world;
        let mut out = Vec::new();
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(st) = world.state(actor) else {
                    continue;
                };
                if st.vtable != ActorVtable::Pumper {
                    continue;
                }
                let pos = self
                    .resolve_live_actor_frame(actor)
                    .and_then(|f| self.frame_world_or_local_pos(f))
                    .unwrap_or_else(|| st.pos());
                if pos.iter().all(|v| v.is_finite()) {
                    out.push(pos);
                }
            }
        }
        out
    }

    /// Gently orient nearby `C_pumper` gas station attendants toward Tommy when he
    /// pulls into a Lost Heaven gas station, saving original directions for zero-leak teardown.
    pub(super) fn tick_pumper_attendants(&mut self, player_pos: [f32; 3]) {
        let mut pumpers: Vec<(FrameKey, [f32; 3])> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [ActorSource::Primary, ActorSource::Static] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Pumper {
                        continue;
                    }
                    if let Some(frame) = self.resolve_live_actor_frame(actor) {
                        if let Some(pos) = self.frame_world_or_local_pos(frame) {
                            if dist_xz_finite([player_pos[0], player_pos[2]], [pos[0], pos[2]])
                                .is_some_and(|d| d <= 14.0 && d > 0.25)
                            {
                                pumpers.push((frame, pos));
                            }
                        }
                    }
                }
            }
        }
        for (frame, pos) in pumpers {
            if !self
                .gameplay_tick
                .saved_pumper_dirs
                .iter()
                .any(|&(f, _)| f == frame)
            {
                if let Ok(orig_dir) = self.arena.frame_world_direction(frame) {
                    self.gameplay_tick.saved_pumper_dirs.push((frame, orig_dir));
                }
            }
            let dir = sanitize_direction([player_pos[0] - pos[0], 0.0, player_pos[2] - pos[2]]);
            let _ = self.arena.set_frame_direction(frame, dir, 0.0);
            let _ = self.arena.update_frame(frame);
        }
    }

    pub(super) fn restore_pumper_dirs(&mut self) {
        for (frame, orig_dir) in self.gameplay_tick.saved_pumper_dirs.drain(..) {
            if self.arena.frame(frame).is_ok() {
                let _ = self
                    .arena
                    .set_frame_direction(frame, sanitize_direction(orig_dir), 0.0);
                let _ = self.arena.update_frame(frame);
            }
        }
    }

    /// Populate `city_tick.set_raised_bridge_zones` from all live raised `C_bridge` actors.
    pub(super) fn sync_raised_bridge_zones(&mut self) {
        let mut zones = Vec::new();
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
                    if st.vtable != ActorVtable::Bridge {
                        continue;
                    }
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
                    if let Some(frame) = self.resolve_live_actor_frame(actor) {
                        if let Ok(pos) = self.arena.frame_world_position(frame) {
                            if pos.iter().all(|v| v.is_finite()) {
                                zones.push(flush_vec3(pos));
                            }
                        }
                    }
                }
            }
        }
        self.gameplay_tick.city_tick.set_raised_bridge_zones(&zones);
    }
}
