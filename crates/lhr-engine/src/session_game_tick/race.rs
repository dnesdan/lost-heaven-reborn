//! Bind the installed course and its four racers to mission actors.
//!
//! Both the menu championship and standalone Fairplay use this owner. The
//! host chooses the field and the pace. The track is the scene's gate chain
//! and paired road edges, never an oval around a fallback camera.
#![forbid(unsafe_code)]

use super::vehicle_spawn::BoundActor;
use super::*;
use crate::mission_content_loading::SetupActorKind;
use crate::race_course::{GridPose, RaceCourse, RaceRun};
use crate::racing_championship::{ChampionshipCarClass as Class, ChampionshipPhase};
use crate::session_vehicle_audio_bridge::CarWheelFrames;
use glam::{Vec2, Vec3, Vec3Swizzles};

const CLASSES: [Class; 4] = [
    Class::Brubaker4wd,
    Class::CarrozellaCOtto4wd,
    Class::TrautenbergRacer4wd,
    Class::Caesar8cMostro,
];

#[derive(Clone, Debug, PartialEq)]
struct Racer {
    actor: BoundActor,
    wheels: CarWheelFrames,
    seat: [f32; 3],
    radius: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct RaceGrid {
    course: RaceCourse,
    starts: [GridPose; 4],
    cars: [Racer; 4],
    driver: BoundActor,
    opponents: Vec<FrameKey>,
    pub(super) run: RaceRun,
    selected: Class,
    pub(super) reset: bool,
}

impl RaceGrid {
    fn car_order(&self) -> [usize; 4] {
        let player = CLASSES
            .iter()
            .position(|&v| v == self.selected)
            .unwrap_or(0);
        [(player + 1) % 4, (player + 2) % 4, (player + 3) % 4, player]
    }

    fn player(&self) -> &Racer {
        &self.cars[self.car_order()[3]]
    }

    fn rival_pose(&self, slot: usize) -> GridPose {
        if self.run.elapsed_ms == 0 {
            self.poses(self.run.sign < 0.0)[slot]
        } else {
            self.run.rival_pose(&self.course, slot)
        }
    }

    fn poses(&self, reverse: bool) -> [GridPose; 4] {
        let mut poses = self.starts;
        if reverse {
            poses.reverse();
            for pose in &mut poses {
                pose.dir = -pose.dir;
            }
        }
        poses
    }
}

impl GameplaySessionState {
    pub fn race_route(&self) -> Option<Vec<[f32; 2]>> {
        self.race_grid.as_ref().map(|grid| grid.course.route())
    }

    /// Course telemetry for the capture harness. A missing course cannot be
    /// mistaken for a successful race on the synthetic test track.
    pub fn race_course_stats(&self) -> Option<(usize, f32, usize, f32)> {
        self.race_grid.as_ref().map(|grid| {
            (
                grid.course.gate_count(),
                grid.course.length_m(),
                grid.opponents.len(),
                grid.run.meters,
            )
        })
    }

    pub(crate) fn race_opponents(
        &self,
    ) -> impl Iterator<Item = super::super::collision_response::MovingCar> + Clone + '_ {
        self.race_grid.iter().flat_map(|grid| {
            let order = grid.car_order();
            (0..3).map(move |i| {
                let pose = grid.rival_pose(i);
                let actor = grid.cars[order[i]].actor;
                super::super::collision_response::MovingCar {
                    frame: actor.frame,
                    car_actor: Some(actor.id),
                    pos: pose.pos.to_array(),
                    dir: pose.dir.to_array(),
                    speed_mps: grid.run.rivals[i].speed,
                }
            })
        })
    }

    pub(super) fn saved_race(&self) -> Option<crate::binary_savegame::SavedRace> {
        let grid = self.race_grid.as_ref()?;
        let champ = &self.championship;
        Some(crate::binary_savegame::SavedRace {
            gates: grid.course.gate_count(),
            class: champ.car_class,
            difficulty: champ.difficulty,
            phase: if champ.active {
                champ.phase
            } else {
                ChampionshipPhase::Racing
            },
            run: grid.run.clone(),
            best: std::array::from_fn(|i| champ.competitors[i].best_lap_ms),
            places: std::array::from_fn(|i| champ.competitors[i].last_round_place),
        })
    }

    pub(super) fn championship_results_open(&self) -> bool {
        self.championship.active
            && matches!(
                self.championship.phase,
                ChampionshipPhase::RoundStandings | ChampionshipPhase::PodiumFinish
            )
    }

    pub fn championship_modal_open(&self) -> bool {
        self.championship.active && self.championship.phase != ChampionshipPhase::Racing
    }

    /// The player may leave a burning racer, but cannot take over a rival.
    pub(super) fn race_allows_car(&self, actor: ActorReferenceId) -> bool {
        self.race_grid
            .as_ref()
            .is_none_or(|g| g.player().actor.id == actor)
    }

    pub(super) fn driver_seat(&self, actor: ActorReferenceId) -> [f32; 3] {
        self.race_grid
            .as_ref()
            .map(RaceGrid::player)
            .filter(|player| player.actor.id == actor)
            .map_or(DRIVER_SEAT_LOCAL_OFFSET, |player| player.seat)
    }

    pub fn race_retry_available(&self) -> bool {
        if self.championship_modal_open() || !self.autodrom_race.active {
            return false;
        }
        if self.autodrom_race.finished {
            return !self.autodrom_race.won;
        }
        self.race_grid.as_ref().is_some_and(|grid| {
            let frame = grid.player().actor.frame;
            self.vehicle_disabled(frame) || self.vehicle_missing_wheel(frame)
        })
    }

    pub(super) fn race_driving(&self) -> bool {
        self.race_grid.is_some() && self.in_car.is_some()
    }
}

impl MissionLoadSession {
    /// Called by the common boot path after mission Open/Init. Fixtures that
    /// only exercise the in-memory controllers never invoke the asset loader.
    pub fn prepare_live_race(&mut self) -> Result<(), String> {
        if !self.gameplay_tick.autodrom_race.active || self.gameplay_tick.race_grid.is_some() {
            return Ok(());
        }
        let course = RaceCourse::from_web(
            self.navigation()
                .web_path()
                .ok_or("circuit needs check.bin")?,
        )?;
        let mut starts = [GridPose {
            pos: Vec3::ZERO,
            dir: Vec3::X,
        }; 4];
        for (i, start) in starts.iter_mut().enumerate() {
            let key = self
                .find_scene_frame_ci(&format!("start{i}"))
                .ok_or_else(|| format!("no grid frame start{i}"))?;
            let pos = Vec3::from_array(
                self.arena
                    .frame_world_position(key)
                    .map_err(|e| format!("start{i} position: {e:?}"))?,
            );
            let dir = Vec3::from_array(
                self.arena
                    .frame_world_direction(key)
                    .map_err(|e| format!("start{i} direction: {e:?}"))?,
            );
            if !pos.is_finite() || !dir.is_finite() || dir.length_squared() < 0.1 {
                return Err(format!("invalid grid frame start{i}"));
            }
            // Use the authored orientation, with the sign given by the ordered road.
            let forward = course.pose(0.0, 0.0, 1.0).dir;
            *start = GridPose {
                pos,
                dir: if dir.dot(forward) >= 0.0 { dir } else { -dir },
            };
        }
        let mut cars = Vec::with_capacity(CLASSES.len());
        for (i, class) in CLASSES.iter().copied().enumerate() {
            let pose = starts[(i + 3) % 4];
            let actor = self.spawn_gameplay_actor(
                SetupActorKind::Car,
                &format!("{}.i3d", class.model_id()),
                &format!("race_car_{i}"),
                pose.pos.to_array(),
                pose.dir.to_array(),
            )?;
            if self.car_driving_level(actor.id) != Some(0) {
                return Err(format!(
                    "missing base driving level for {}",
                    class.model_id()
                ));
            }
            let wheels = collect_car_wheel_frames(&self.arena, actor.frame);
            let radius = VehicleDriveParams::from_session_car(self, actor.id).wheel_radius_m;
            // The pose is relative to the model's driver origin, not the
            // physical seat mass. Zero is a valid origin on open racers.
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:5642, game/ui/racing.cpp:721.
            let seat = self
                .loader()
                .and_then(|loader| loader.content.actors.world.car(actor.id).ok())
                .and_then(|car| car.v_seat_pos(0))
                .filter(|s| s.iter().all(|v| v.is_finite() && v.abs() < 3.0))
                .ok_or_else(|| format!("invalid driver origin for {}", class.model_id()))?;
            cars.push(Racer {
                actor,
                wheels,
                seat,
                radius,
            });
        }
        let driver = if let Some((id, frame)) = self
            .resolve_gameplay_player_actor()
            .and_then(|id| self.resolve_live_actor_frame(id).map(|f| (id, f)))
        {
            BoundActor { id, frame }
        } else {
            let start = starts[3];
            self.spawn_gameplay_actor(
                SetupActorKind::Player,
                "tommyracer.i3d",
                "race_driver",
                start.pos.to_array(),
                start.dir.to_array(),
            )?
        };
        self.game_inline.set_player(Some(driver.id));
        self.ensure_initialized_from_scene()?;
        self.gameplay_tick.free_camera_anchor_active = false;
        self.gameplay_tick.camera_distance_mode = 0;
        self.gameplay_tick.camera_pitch = 0.0;
        self.gameplay_tick.campaign_chapter.active = false;
        self.gameplay_tick.hostile_ai.clear();
        let run = RaceRun::new(&course, &starts, false);
        let mut grid = RaceGrid {
            course,
            starts,
            cars: cars.try_into().map_err(|_| "incomplete racing field")?,
            driver,
            opponents: Vec::with_capacity(3),
            run,
            selected: Class::default(),
            reset: false,
        };
        let result = self.place_grid(&mut grid);
        self.gameplay_tick.race_grid = Some(grid);
        result
    }

    fn place_grid(&mut self, grid: &mut RaceGrid) -> Result<(), String> {
        let champ = &self.gameplay_tick.championship;
        grid.selected = if champ.active {
            champ.car_class
        } else {
            Class::default()
        };
        let reverse = champ.active && champ.current_round_spec().reversed;
        let poses = grid.poses(reverse);
        let order = grid.car_order();
        grid.run = RaceRun::new(&grid.course, &poses, reverse);
        let scene = self
            .scene()
            .map_err(|e| format!("race scene: {e:?}"))?
            .ok_or("missing race scene")?;
        let primary = self
            .arena
            .scene_primary_sector(scene)
            .map_err(|e| format!("race sector: {e:?}"))?
            .frame();
        self.restore_saved_brake_lights();
        let driver = grid.driver;
        if self.gameplay_tick.in_car.is_some() {
            self.exit_car_for_restore(Some(driver.id), Some(driver.frame), Some(primary));
        }
        let set = self
            .resolve_player_anim_code(0x00f7)
            .or_else(|| self.resolve_player_anim_code(0x00fa))
            .or_else(|| self.resolve_player_anim_code(0x00f6));
        for (slot, &index) in order.iter().enumerate() {
            let racer = &grid.cars[index];
            self.position_race_car(racer, poses[slot], 0.0)?;
            if slot == 3 {
                self.board_car_immediately(
                    racer.actor.id,
                    racer.actor.frame,
                    Some(driver.id),
                    driver.frame,
                )?;
                self.arena
                    .set_frame_position(driver.frame, racer.seat)
                    .map_err(|e| format!("seat player: {e:?}"))?;
                self.arena
                    .update_frame(driver.frame)
                    .map_err(|e| format!("seat update: {e:?}"))?;
            } else if let Some(&npc) = grid.opponents.get(slot) {
                self.arena
                    .link_frame(npc, Some(racer.actor.frame), 0)
                    .map_err(|e| format!("link driver: {e:?}"))?;
                self.arena
                    .set_frame_position(npc, racer.seat)
                    .map_err(|e| format!("seat driver: {e:?}"))?;
                self.arena
                    .update_frame(npc)
                    .map_err(|e| format!("update driver: {e:?}"))?;
            } else {
                let name = format!("race_opponent_{slot}");
                let npc = self
                    .traffic_car_spawn_driver_model(
                        scene,
                        racer.actor.frame,
                        b"tommyracer2.i3d",
                        name.as_bytes(),
                        racer.seat,
                        set,
                    )?
                    .ok_or_else(|| format!("cannot bind driver in grid slot {slot}"))?;
                grid.opponents.push(npc);
            }
        }
        let start = poses[3];
        let yaw = yaw_from_direction(start.dir.to_array());
        self.gameplay_tick.initial_spawn_pos = Some(start.pos.to_array());
        self.gameplay_tick.initial_spawn_yaw = yaw;
        self.gameplay_tick.player_yaw = yaw;
        self.gameplay_tick.camera_yaw_offset = 0.0;
        self.game_inline.set_player_pos(start.pos.to_array());
        self.game_inline.set_player_speed(0.0);
        grid.reset = false;
        self.publish_race_progress(grid, 0, false);
        Ok(())
    }

    fn position_race_car(
        &mut self,
        racer: &Racer,
        pose: GridPose,
        distance: f32,
    ) -> Result<(), String> {
        let BoundActor { id, frame } = racer.actor;
        let dir = pose.dir.to_array();
        let pos = pose.pos.to_array();
        self.arena
            .set_frame_position(frame, pos)
            .map_err(|e| format!("race position: {e:?}"))?;
        self.arena
            .set_frame_direction(frame, dir, 0.0)
            .map_err(|e| format!("race direction: {e:?}"))?;
        self.arena
            .update_frame(frame)
            .map_err(|e| format!("race transform: {e:?}"))?;
        if let Some(loader) = &mut self.loader {
            let state = loader
                .content
                .actors
                .world
                .state_mut_inner(id)
                .map_err(|e| format!("race actor: {e:?}"))?;
            state.set_pos(pos);
            state.set_dir(dir);
        }
        let rot =
            wheel_local_rotation_quat(0.0, (distance / racer.radius.max(0.15)).rem_euclid(TAU));
        for &wheel in racer.wheels.front.iter().chain(&racer.wheels.rear) {
            self.arena
                .graph
                .assign_rotation(wheel, rot)
                .map_err(|e| format!("race wheel: {e:?}"))?;
            self.arena
                .update_frame(wheel)
                .map_err(|e| format!("race wheel update: {e:?}"))?;
        }
        Ok(())
    }

    /// Results are modal. Keep the view and HUD live, but advance neither the
    /// driver's physics nor combat until the next grid has been prepared.
    pub(super) fn hold_race_results(
        &mut self,
        camera: Option<CameraKey>,
        sector: Option<FrameKey>,
        dt_sec: f32,
    ) -> Result<CoreTickOutput, String> {
        let player_pos = self.game_inline.player_pos();
        let (camera_pos, camera_target) =
            self.tick_chase_camera(camera, sector, player_pos, dt_sec, false, false)?;
        self.update_gameplay_hud(0);
        Ok(CoreTickOutput {
            player_pos,
            camera_pos,
            camera_target,
            player_anim_ticked: false,
            rmorf_entries: self.rmorf.len(),
            debris_active: self.debris.debris().len() + self.debris.flashes().len(),
            drive_step: None,
            shot_fired: false,
        })
    }

    pub(super) fn restart_current_race(&mut self) {
        let gt = &mut self.gameplay_tick;
        if gt.championship.active {
            gt.championship.start_race();
        }
        let start = gt
            .initial_spawn_pos
            .unwrap_or(self.game_inline.player_pos());
        gt.autodrom_race = crate::campaign_missions::AutodromRaceState::for_mission(
            &gt.active_mission_name,
            start,
            gt.initial_spawn_yaw,
        );
        if let Some(grid) = &mut gt.race_grid {
            grid.reset = true;
        }
    }

    pub(super) fn reset_race_grid_if_requested(&mut self) -> Result<(), String> {
        if self
            .gameplay_tick
            .race_grid
            .as_ref()
            .is_some_and(|g| g.reset)
        {
            // Starting over is a repair. Loading a saved race must bypass this
            // branch so that fuel, dents, flat tyres and fires survive a load.
            self.restore_vehicle_damage();
            self.restore_vehicle_deform_backups();
            self.restore_punctured_wheels();
            self.restore_shattered_glass_frames();
            self.gameplay_tick.crash_shake_ms = 0;
            self.gameplay_tick.crash_shake_intensity = 0.0;
            self.gameplay_tick.prev_car_speed_mps = 0.0;
            self.gameplay_tick.unlocked_cars.clear();
            let mut grid = self.gameplay_tick.race_grid.take().expect("checked above");
            let result = self.place_grid(&mut grid);
            self.gameplay_tick.race_grid = Some(grid);
            result?;
        }
        Ok(())
    }

    pub(super) fn restore_race_grid(
        &mut self,
        snapshot: &crate::binary_savegame::BinarySaveSnapshot,
    ) -> Result<(), String> {
        let Some(mut grid) = self.gameplay_tick.race_grid.take() else {
            return Ok(());
        };
        let result = self.load_race_progress(&mut grid, snapshot);
        self.gameplay_tick.race_grid = Some(grid);
        result
    }

    fn load_race_progress(
        &mut self,
        grid: &mut RaceGrid,
        snapshot: &crate::binary_savegame::BinarySaveSnapshot,
    ) -> Result<(), String> {
        let champ = &mut self.gameplay_tick.championship;
        if champ.active {
            champ.restore_progress(
                snapshot.championship_round as usize,
                snapshot.championship_points,
            );
        }
        let saved = snapshot.extensions.race.as_ref();
        if let Some(race) = saved {
            race.validate_round(champ.active, snapshot.championship_round)?;
            if race.gates != grid.course.gate_count() {
                return Err("saved race does not match the installed course".into());
            }
        }
        if let Some(saved) = saved.filter(|_| champ.active) {
            champ.car_class = saved.class;
            champ.difficulty = saved.difficulty;
            champ.phase = saved.phase;
            for (i, entry) in champ.competitors.iter_mut().enumerate() {
                entry.best_lap_ms = saved.best[i];
                entry.last_round_place = saved.places[i];
                entry.last_round_points = if saved.places[i] == 0 {
                    0
                } else {
                    crate::racing_manager::race_points_for_place(saved.places[i])
                };
            }
        }
        self.place_grid(grid)?;
        if let Some(saved) = saved {
            grid.run = saved.run.clone();
            self.sync_rival_poses(grid)?;
            self.publish_race_progress(grid, 0, false);
        }
        Ok(())
    }

    pub(super) fn release_race_drivers(&mut self) -> Result<(), String> {
        if let Some(mut grid) = self.gameplay_tick.race_grid.take() {
            while let Some(driver) = grid.opponents.pop() {
                self.traffic_car_release_model_frame(driver)?;
            }
        }
        Ok(())
    }

    pub(super) fn tick_race_grid(&mut self, dt: u32, pos: [f32; 3]) -> Result<(), String> {
        let Some(mut grid) = self.gameplay_tick.race_grid.take() else {
            return Ok(());
        };
        let result = self.drive_rivals(&mut grid, dt, pos);
        self.gameplay_tick.race_grid = Some(grid);
        result
    }

    fn drive_rivals(&mut self, grid: &mut RaceGrid, dt: u32, pos: [f32; 3]) -> Result<(), String> {
        if self.gameplay_tick.autodrom_race.finished {
            let race = &mut self.gameplay_tick.autodrom_race;
            race.banner_timer_ms = race.banner_timer_ms.saturating_sub(dt);
            return Ok(());
        }
        let state = &self.gameplay_tick;
        let champ = &state.championship;
        if state.combat.game_over || state.championship_modal_open() {
            return Ok(());
        }
        let spec = champ.current_round_spec();
        let laps = if champ.active {
            spec.laps
        } else {
            crate::campaign_missions::AUTODROM_TOTAL_LAPS
        };
        let order = grid.car_order();
        let paces = std::array::from_fn(|i| {
            if state.vehicle_disabled(grid.cars[order[i]].actor.frame) {
                0.0
            } else if champ.active {
                champ.difficulty.pace_multiplier()
                    * champ.competitors[i + 1].preset_speed
                    * spec.rival_pace_multiplier
            } else {
                [1.0, 0.96, 0.92][i]
            }
        });
        let previous_lap = grid.run.laps_done;
        let driving = state.in_car == Some(grid.cars[order[3]].actor.id);
        let xz = Vec3::from_array(pos).xz();
        let player = if driving { xz } else { grid.run.previous };
        grid.run.step(&grid.course, dt, player, laps, paces);
        self.sync_rival_poses(grid)?;
        self.publish_race_progress(grid, dt, previous_lap != grid.run.laps_done);
        Ok(())
    }

    fn sync_rival_poses(&mut self, grid: &RaceGrid) -> Result<(), String> {
        for (i, &index) in grid.car_order()[..3].iter().enumerate() {
            let distance = if grid.run.elapsed_ms == 0 {
                0.0
            } else {
                grid.run.rivals[i].meters
            };
            self.position_race_car(&grid.cars[index], grid.rival_pose(i), distance)?;
        }
        Ok(())
    }

    fn publish_race_progress(&mut self, grid: &RaceGrid, dt: u32, crossed_lap: bool) {
        let run = &grid.run;
        let target = run.target(&grid.course);
        let distance = run.previous.distance(Vec2::from_array(target));
        let positions = std::array::from_fn(|i| grid.rival_pose(i).pos.xz().to_array());
        let progress = run.rivals.map(|r| r.meters);
        let champ = &mut self.gameplay_tick.championship;
        let laps = if champ.active {
            champ.current_round_spec().laps
        } else {
            crate::campaign_missions::AUTODROM_TOTAL_LAPS
        };
        let finished = run.laps_done >= laps;
        let current_lap = (run.laps_done + 1).min(laps);
        let banner = if crossed_lap && !finished {
            Some(format!("KOLO {current_lap} / {laps}"))
        } else {
            None
        };
        if champ.active {
            champ.current_lap = current_lap;
            champ.current_lap_ms = run.lap_ms;
            champ.best_lap_ms = run.best_ms;
            champ.round_elapsed_ms = run.elapsed_ms;
            champ.checkpoint_index = run.next;
            champ.checkpoints_passed = run.passed;
            champ.course_target = Some(target);
            champ.distance_to_checkpoint_m = if finished { 0.0 } else { distance };
            champ.live_position = run.position;
            champ.rival_progress = progress;
            champ.rival_xz = positions;
            champ.banner_timer_ms = champ.banner_timer_ms.saturating_sub(dt);
            if let Some(text) = banner {
                champ.last_banner = Some(text);
                champ.banner_timer_ms = 2500;
            }
            if finished && dt != 0 && champ.phase == ChampionshipPhase::Racing {
                for (entry, lap) in champ
                    .competitors
                    .iter_mut()
                    .zip(std::iter::once(run.best_ms).chain(run.rivals.iter().map(|r| r.best_ms)))
                {
                    if let Some(time) = lap {
                        entry.best_lap_ms =
                            Some(entry.best_lap_ms.map_or(time, |old| old.min(time)));
                    }
                }
                champ.assign_round_points(run.running_order(true));
            }
            self.sync_autodrom_from_championship();
        } else {
            let race = &mut self.gameplay_tick.autodrom_race;
            race.current_lap = current_lap;
            race.race_elapsed_ms = run.elapsed_ms;
            race.checkpoint_index = run.next;
            race.checkpoints_passed = run.passed;
            race.course_target = Some(target);
            race.distance_to_checkpoint_m = if finished { 0.0 } else { distance };
            race.position = run.position;
            race.rival_progress = progress;
            race.rival_xz = positions;
            race.finished = finished;
            race.won = finished && race.position == 1;
            race.banner_timer_ms = race.banner_timer_ms.saturating_sub(dt);
            if finished {
                race.last_banner = Some(format!("CÍL — {}. MÍSTO", race.position));
                race.banner_timer_ms = 4000;
            } else if let Some(text) = banner {
                race.last_banner = Some(text);
                race.banner_timer_ms = 2500;
            }
        }
    }
}
