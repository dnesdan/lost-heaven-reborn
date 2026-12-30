//! Bind the installed course and its racers to mission actors.
//!
//! Mission races use the script settings and installed car and driver tables.
//! Standalone Fairplay and the championship share the original four-car field.
#![forbid(unsafe_code)]

#[path = "race/field.rs"]
mod field;
#[cfg(test)]
#[path = "race/tests.rs"]
mod tests;

use super::vehicle_spawn::BoundActor;
use super::*;
use crate::mission_content_loading::SetupActorKind;
use crate::mission_load_session::collision_response::{
    racing_car_contact, MovingCar, VehicleContact,
};
use crate::race_course::{
    GridPose, RaceCourse, RaceRival, RaceRun, RaceTraffic, ScriptRaceSettings, MAX_RIVALS,
};
use crate::racing_championship::{ChampionshipCarClass as Class, ChampionshipPhase};
use crate::session_vehicle_audio_bridge::CarWheelFrames;
use field::{Field, Opponent};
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
    starts: Vec<GridPose>,
    cars: Vec<Racer>,
    driver: BoundActor,
    opponents: Vec<Opponent>,
    rival_dynamics: Vec<RaceRival>,
    player_slot: usize,
    first_car: usize,
    script: Option<ScriptRaceSettings>,
    pub(super) run: RaceRun,
    pub(super) reset: bool,
}

impl RaceGrid {
    fn car_at(&self, slot: usize) -> &Racer {
        &self.cars[(self.first_car + slot) % self.cars.len()]
    }

    fn player(&self) -> &Racer {
        self.car_at(self.player_slot)
    }

    fn rival_slot(&self, i: usize) -> usize {
        i + usize::from(i >= self.player_slot)
    }

    fn rival_car(&self, i: usize) -> &Racer {
        self.car_at(self.rival_slot(i))
    }

    fn rival_pose(&self, i: usize) -> GridPose {
        if self.run.elapsed_ms == 0 {
            self.start_pose(self.rival_slot(i), self.run.sign < 0.0)
        } else {
            let base = self.run.rival_pose(&self.course, i);
            self.rival_dynamics
                .get(i)
                .map_or(base, |dyn_state| dyn_state.apply_to_pose(base, 3.5))
        }
    }

    fn start_pose(&self, slot: usize, reverse: bool) -> GridPose {
        if reverse {
            let pose = self.starts[self.starts.len() - 1 - slot];
            GridPose {
                dir: -pose.dir,
                ..pose
            }
        } else {
            self.starts[slot]
        }
    }
}

impl GameplaySessionState {
    // The ticking code temporarily owns the grid while advancing the field.
    fn race_lap_limit(&self, script: Option<ScriptRaceSettings>) -> u32 {
        if let Some(script) = script {
            script.laps
        } else if self.championship.active {
            self.championship.current_round_spec().laps
        } else {
            crate::campaign_missions::AUTODROM_TOTAL_LAPS
        }
    }

    pub fn race_total_laps(&self) -> u32 {
        self.race_lap_limit(self.race_grid.as_ref().and_then(|grid| grid.script))
    }

    pub fn race_competitor_count(&self) -> u32 {
        self.race_grid
            .as_ref()
            .map_or(CLASSES.len(), |grid| grid.cars.len()) as u32
    }

    pub(crate) fn script_race_clock(&self) -> Option<(u32, Option<u32>)> {
        let grid = self.race_grid.as_ref()?;
        grid.script.map(|_| (grid.run.lap_ms, grid.run.best_ms))
    }

    pub(crate) fn race_rival_positions(&self) -> impl Iterator<Item = [f32; 2]> + '_ {
        let legacy = self.autodrom_race.rival_positions_xz();
        (0..self.race_competitor_count() as usize - 1).map(move |i| {
            self.race_grid
                .as_ref()
                .map_or_else(|| legacy[i], |grid| grid.rival_pose(i).pos.xz().to_array())
        })
    }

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
                grid.opponents.iter().filter(|o| o.frame.is_some()).count(),
                grid.run.meters,
            )
        })
    }

    pub(crate) fn race_opponents(
        &self,
    ) -> impl Iterator<Item = super::super::collision_response::MovingCar> + Clone + '_ {
        self.race_grid.iter().flat_map(|grid| {
            (0..grid.opponents.len()).map(move |i| {
                let pose = grid.rival_pose(i);
                let actor = grid.rival_car(i).actor;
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
        let champ = self.championship.active.then_some(&self.championship);
        Some(crate::binary_savegame::SavedRace {
            script: grid.script,
            gates: grid.course.gate_count(),
            class: champ.map(|c| c.car_class).unwrap_or_default(),
            difficulty: champ.map(|c| c.difficulty).unwrap_or_default(),
            phase: champ.map_or(ChampionshipPhase::Racing, |c| c.phase),
            run: grid.run.clone(),
            best: std::array::from_fn(|i| champ.and_then(|c| c.competitors[i].best_lap_ms)),
            places: std::array::from_fn(|i| champ.map_or(0, |c| c.competitors[i].last_round_place)),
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
        self.prepare_race_grid(Field::standalone(), None)
    }

    /// Bind the race requested by RACING_MISSION6_INIT, or reconstruct its
    /// field before restoring a RAC2 save. Re-entering the same race must not
    /// respawn actors or reset a running clock.
    pub fn prepare_script_race(
        &mut self,
        laps: u32,
        opponents: u32,
        circuit: u32,
        car_id: u32,
    ) -> Result<(), String> {
        let settings = ScriptRaceSettings {
            laps,
            opponents,
            circuit,
            car_id,
        };
        settings.validate()?;
        if self.gameplay_tick.championship.active {
            return Err("cannot start a mission race during a championship".into());
        }
        if let Some(grid) = &self.gameplay_tick.race_grid {
            return if grid.script == Some(settings)
                && grid.opponents.iter().all(|o| o.frame.is_some())
            {
                Ok(())
            } else {
                Err("a different or incomplete racing grid is already bound".into())
            };
        }
        let installation = &self.installation;
        let circuits = installation
            .read_original_path(crate::racing_manager::CIRCUITS_DEF_PATH)
            .map_err(|e| format!("race circuit table: {e}"))?;
        let acquired = !self.car_database.details_loaded();
        if acquired {
            self.car_database
                .load_details(|path| {
                    installation
                        .read_optional_original_path(path)
                        .map_err(|e| e.to_string())
                })
                .map_err(|e| format!("race car details: {e:?}"))?;
        }
        // An alternate may exist in an older 4DS format. Use the same
        // reader as the actor loader before creating any frames and only
        // check each shared model once during this binding.
        let mut models = std::collections::HashMap::new();
        let permissive = self.arena.permissive_original_data();
        let field = Field::mission(
            settings,
            self.open_mission_name()
                .unwrap_or(self.gameplay_tick.active_mission_name.as_bytes()),
            circuits,
            &self.car_database,
            |name| {
                if let Some(&usable) = models.get(name) {
                    return Ok(usable);
                }
                let stem = &name[..name.len() - 4];
                let usable = installation
                    .read_optional(&format!("models/{stem}.4ds"))
                    .map_err(|e| format!("race model {name}: {e}"))?
                    .is_some_and(|bytes| field::usable_model(&bytes, permissive));
                models.insert(name.to_owned(), usable);
                Ok(usable)
            },
        );
        if acquired {
            self.car_database.unload_details();
        }
        self.prepare_race_grid(field?, Some(settings))
    }

    fn prepare_race_grid(
        &mut self,
        field: Field,
        script: Option<ScriptRaceSettings>,
    ) -> Result<(), String> {
        let course = RaceCourse::from_web(
            self.navigation()
                .web_path()
                .ok_or("circuit needs check.bin")?,
        )?;
        let mut starts = Vec::with_capacity(field.cars.len());
        let forward = course.pose(0.0, 0.0, 1.0).dir;
        for i in 0..field.cars.len() {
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
            starts.push(GridPose {
                pos,
                dir: if dir.dot(forward) >= 0.0 { dir } else { -dir },
            });
        }
        let mut cars = Vec::with_capacity(field.cars.len());
        for (i, model) in field.cars.iter().enumerate() {
            let (slot, label) = if script.is_some() {
                (i, format!("racing_car{i}"))
            } else {
                (
                    (i + field.player_slot) % starts.len(),
                    format!("race_car_{i}"),
                )
            };
            let pose = starts[slot];
            let actor = self.spawn_gameplay_actor(
                SetupActorKind::Car,
                model,
                &label,
                pose.pos.to_array(),
                pose.dir.to_array(),
            )?;
            if self.car_driving_level(actor.id) != Some(0) {
                return Err(format!("missing base driving level for {model}"));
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
                .ok_or_else(|| format!("invalid driver origin for {model}"))?;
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
            let start = starts[field.player_slot];
            self.spawn_gameplay_actor(
                SetupActorKind::Player,
                &field.player_model,
                if script.is_some() {
                    "racing_player"
                } else {
                    "race_driver"
                },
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
        self.gameplay_tick.native_ai.reset_dynamic_state();
        let run = RaceRun::new(&course, &starts, field.player_slot, false);
        let rival_dynamics = vec![RaceRival::default(); field.opponents.len()];
        let mut grid = RaceGrid {
            course,
            starts,
            cars,
            driver,
            player_slot: field.player_slot,
            opponents: field.opponents,
            rival_dynamics,
            first_car: 0,
            script,
            run,
            reset: false,
        };
        let result = self.place_grid(&mut grid);
        self.gameplay_tick.race_grid = Some(grid);
        result
    }

    fn place_grid(&mut self, grid: &mut RaceGrid) -> Result<(), String> {
        let champ = &self.gameplay_tick.championship;
        if grid.script.is_some() && champ.active {
            return Err("cannot turn a mission grid into a championship".into());
        }
        grid.first_car = if grid.script.is_some() {
            0
        } else {
            let selected = if champ.active {
                champ.car_class
            } else {
                Class::default()
            };
            CLASSES
                .iter()
                .position(|&v| v == selected)
                .ok_or("unknown championship car")?
                + 1
        };
        let reverse = champ.active && champ.current_round_spec().reversed;
        let poses: Vec<_> = (0..grid.starts.len())
            .map(|slot| grid.start_pose(slot, reverse))
            .collect();
        grid.run = RaceRun::new(&grid.course, &poses, grid.player_slot, reverse);
        grid.rival_dynamics = vec![RaceRival::default(); grid.opponents.len()];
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
            self.exit_car_for_restore(Some(driver.id), Some(driver.frame), Some(primary))?;
        }
        let set = if grid.script.is_some() {
            self.resolve_player_anim_code(crate::racing_manager::ANIM_AUTO_RIDIC_STATIV)
        } else {
            self.resolve_player_anim_code(0x00f7)
                .or_else(|| self.resolve_player_anim_code(0x00fa))
                .or_else(|| self.resolve_player_anim_code(0x00f6))
        };
        for (slot, &pose) in poses.iter().enumerate() {
            let racer = grid.car_at(slot);
            self.position_race_car(racer, pose, 0.0, 0.0)?;
            if slot == grid.player_slot {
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
                continue;
            }
            let i = slot - usize::from(slot > grid.player_slot);
            if let Some(npc) = grid.opponents[i].frame {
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
                let name = if grid.script.is_some() {
                    format!("racing_driver{slot}")
                } else {
                    format!("race_opponent_{slot}")
                };
                let npc = self
                    .traffic_car_spawn_driver_model(
                        scene,
                        racer.actor.frame,
                        grid.opponents[i].model.as_bytes(),
                        name.as_bytes(),
                        racer.seat,
                        set,
                    )?
                    .ok_or_else(|| format!("cannot bind driver in grid slot {slot}"))?;
                grid.opponents[i].frame = Some(npc);
            }
        }
        let start = poses[grid.player_slot];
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
        front_steer_rad: f32,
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
        let spin = (distance / racer.radius.max(0.15)).rem_euclid(TAU);
        let front_rot = wheel_local_rotation_quat(front_steer_rad, spin);
        let rear_rot = wheel_local_rotation_quat(0.0, spin);
        for &wheel in &racer.wheels.front {
            self.arena
                .graph
                .assign_rotation(wheel, front_rot)
                .map_err(|e| format!("race front wheel: {e:?}"))?;
            self.arena
                .update_frame(wheel)
                .map_err(|e| format!("race front wheel update: {e:?}"))?;
        }
        for &wheel in &racer.wheels.rear {
            self.arena
                .graph
                .assign_rotation(wheel, rear_rot)
                .map_err(|e| format!("race rear wheel: {e:?}"))?;
            self.arena
                .update_frame(wheel)
                .map_err(|e| format!("race rear wheel update: {e:?}"))?;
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
        self.update_gameplay_hud();
        Ok(CoreTickOutput {
            player_pos,
            camera_pos,
            camera_target,
            player_anim_ticked: false,
            rmorf_entries: self.rmorf.len(),
            debris_active: self.debris.debris().len() + self.debris.flashes().len(),
            drive_step: None,
            shot_fired: false,
            pending_shot: None,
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
            self.restore_vehicle_damage()?;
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
        let saved = snapshot.extensions.race.as_ref();
        if saved.and_then(|race| race.script) != grid.script {
            return Err("saved mission race settings do not match the bound grid".into());
        }
        if let Some(race) = saved {
            race.validate_round(champ.active, snapshot.championship_round)?;
            if race.gates != grid.course.gate_count()
                || race.run.rivals.len() != grid.opponents.len()
            {
                return Err("saved race does not match the installed course and grid".into());
            }
            race.validate_mission_progress(grid.course.length_m(), grid.player_slot)?;
        }
        if champ.active {
            champ.restore_progress(
                snapshot.championship_round as usize,
                snapshot.championship_points,
            );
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
            // The prelude recreated the start notice. It has no bearing
            // on a mid-race restore (the finish notice is derived below).
            if grid.script.is_some() && grid.run.elapsed_ms != 0 {
                self.gameplay_tick.autodrom_race.banner_timer_ms = 0;
                self.gameplay_tick.autodrom_race.last_banner = None;
            }
            self.publish_race_progress(grid, 0, false);
        }
        Ok(())
    }

    pub(super) fn release_race_drivers(&mut self) -> Result<(), String> {
        if let Some(grid) = self.gameplay_tick.race_grid.take() {
            for driver in grid.opponents.into_iter().rev().filter_map(|o| o.frame) {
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
        // Restore the grid before damage looks up either vehicle, including
        // when an error interrupts a contact or the next driver update.
        for (mover, contact) in result? {
            self.damage_driven_vehicle_contact(mover, contact)?;
        }
        Ok(())
    }

    fn drive_rivals(
        &mut self,
        grid: &mut RaceGrid,
        dt: u32,
        pos: [f32; 3],
    ) -> Result<Vec<(FrameKey, VehicleContact)>, String> {
        let mut contacts = Vec::new();
        if self.gameplay_tick.autodrom_race.finished {
            let race = &mut self.gameplay_tick.autodrom_race;
            race.banner_timer_ms = race.banner_timer_ms.saturating_sub(dt);
            return Ok(contacts);
        }
        let state = &self.gameplay_tick;
        let champ = &state.championship;
        if state.combat.game_over || state.championship_modal_open() {
            return Ok(contacts);
        }
        let laps = state.race_lap_limit(grid.script);
        let mut paces = [0.0; MAX_RIVALS];
        let mut racers = [grid.player().actor; MAX_RIVALS];
        for (i, opponent) in grid.opponents.iter().enumerate() {
            let actor = grid.rival_car(i).actor;
            if self.resolve_live_actor_frame(actor.id) != Some(actor.frame) {
                return Err(format!("race car {i} lost its assigned frame"));
            }
            racers[i] = actor;
            paces[i] = if state.vehicle_disabled(actor.frame)
                || !self.arena.graph.frame_is_on(actor.frame).unwrap_or(false)
            {
                0.0
            } else if champ.active {
                champ.difficulty.pace_multiplier()
                    * champ.competitors[i + 1].preset_speed
                    * champ.current_round_spec().rival_pace_multiplier
            } else {
                opponent.pace
            };
        }
        let previous_lap = grid.run.laps_done;
        let driving = state.in_car == Some(grid.player().actor.id);
        let xz = Vec3::from_array(pos).xz();
        let player = if driving { xz } else { grid.run.previous };
        let racers = &racers[..grid.opponents.len()];
        let mut controlled = self.controlled_collision_cars();
        // A racer also referenced by a mission order already occupies its
        // grid slot. Never add a second, stationary copy to its own route.
        controlled.retain(|car| {
            !racers
                .iter()
                .any(|r| car.frame == r.frame || car.car_actor == Some(r.id))
        });
        let cars: Vec<_> = controlled
            .iter()
            .filter_map(|car| {
                grid.course.traffic_car(
                    Vec3::from_array(car.pos),
                    Vec3::from_array(car.dir) * car.speed_mps,
                    grid.run.sign,
                )
            })
            .collect();
        if grid.course.start_countdown_ms > 0 {
            let _ = grid.course.tick_start_countdown(dt);
        }
        let mut rival_ram_impulses: Vec<(usize, f32, f32)> = Vec::new();
        grid.run.step_with_traffic(
            &grid.course,
            dt,
            player,
            laps,
            &paces[..grid.opponents.len()],
            RaceTraffic {
                cars: &cars,
                contact: &mut |i, pose, speed_mps| {
                    let racer = racers[i];
                    let mover = MovingCar {
                        frame: racer.frame,
                        car_actor: Some(racer.id),
                        pos: pose.pos.to_array(),
                        dir: pose.dir.to_array(),
                        speed_mps,
                    };
                    let hit = racing_car_contact(mover, &controlled)?;
                    if hit.speed_loss_mps > 0.0 {
                        let right = Vec3::new(pose.dir.z, 0.0, -pose.dir.x).normalize_or_zero();
                        let delta = Vec3::from_array(hit.point) - pose.pos;
                        let side_sign = if delta.dot(right) >= 0.0 { -1.0 } else { 1.0 };
                        let lat_imp = side_sign * (hit.speed_loss_mps * 0.45).clamp(0.5, 6.0);
                        let spin_imp = side_sign * (hit.speed_loss_mps * 0.20).clamp(0.2, 2.5);
                        rival_ram_impulses.push((i, lat_imp, spin_imp));
                        contacts.push((racer.frame, hit));
                    }
                    Some(hit.speed_loss_mps)
                },
            },
        );
        if grid.rival_dynamics.len() < grid.run.rivals.len() {
            grid.rival_dynamics
                .resize(grid.run.rivals.len(), RaceRival::default());
        }
        for (i, lat_imp, spin_imp) in rival_ram_impulses {
            if let Some(dyn_state) = grid.rival_dynamics.get_mut(i) {
                dyn_state.apply_ram_impulse(lat_imp, spin_imp);
            }
        }
        let dt_s = dt as f32 * 0.001;
        for (i, rival) in grid.run.rivals.iter().enumerate() {
            if let Some(dyn_state) = grid.rival_dynamics.get_mut(i) {
                dyn_state.step_dynamics(&grid.course, rival.meters, grid.run.sign, dt_s);
            }
        }
        self.sync_rival_poses(grid)?;
        self.publish_race_progress(grid, dt, previous_lap != grid.run.laps_done);
        Ok(contacts)
    }

    /// Apply a lateral shove and yaw spin impulse (`RaceRival::apply_ram_impulse`)
    /// when the player's race car contacts a rival OBB.
    pub(super) fn apply_player_rival_ram(
        &mut self,
        rival_frame: FrameKey,
        impact_point: [f32; 3],
        impact_normal_xz: Option<[f32; 2]>,
        closing_speed_mps: f32,
    ) {
        let Some(grid) = self.gameplay_tick.race_grid.as_mut() else {
            return;
        };
        if !closing_speed_mps.is_finite() || closing_speed_mps <= 0.25 {
            return;
        }
        if grid.rival_dynamics.len() < grid.opponents.len() {
            grid.rival_dynamics
                .resize(grid.opponents.len(), RaceRival::default());
        }
        for i in 0..grid.opponents.len() {
            if grid.rival_car(i).actor.frame != rival_frame {
                continue;
            }
            let pose = grid.rival_pose(i);
            let right = Vec3::new(pose.dir.z, 0.0, -pose.dir.x).normalize_or_zero();
            let push_dir = impact_normal_xz.map_or_else(
                || (pose.pos - Vec3::from_array(impact_point)).normalize_or_zero(),
                |n| Vec3::new(-n[0], 0.0, -n[1]).normalize_or_zero(),
            );
            let lat_sign = {
                let d = push_dir.dot(right);
                if d.abs() > 0.05 {
                    d.signum()
                } else {
                    1.0
                }
            };
            let rel_along = (Vec3::from_array(impact_point) - pose.pos).dot(pose.dir);
            let spin_sign = if rel_along < 0.0 { lat_sign } else { -lat_sign };
            let lat_imp = lat_sign * (closing_speed_mps * 0.55).clamp(0.8, 8.0);
            let spin_imp = spin_sign * (closing_speed_mps * 0.24).clamp(0.3, 3.2);
            if let Some(dyn_state) = grid.rival_dynamics.get_mut(i) {
                dyn_state.apply_ram_impulse(lat_imp, spin_imp);
            }
            break;
        }
    }

    fn sync_rival_poses(&mut self, grid: &RaceGrid) -> Result<(), String> {
        for (i, rival) in grid.run.rivals.iter().enumerate() {
            let (distance, front_steer) = if grid.run.elapsed_ms == 0 {
                (0.0, 0.0)
            } else {
                let curve_steer = grid.run.rival_front_steer(&grid.course, i);
                let steer = grid.rival_dynamics.get(i).map_or(curve_steer, |dyn_state| {
                    if dyn_state.spin_offset_rad.abs() > 1e-4
                        || dyn_state.lateral_offset_m.abs() > 1e-4
                    {
                        dyn_state.front_steer_rad
                    } else {
                        curve_steer
                    }
                });
                (rival.meters, steer)
            };
            self.position_race_car(grid.rival_car(i), grid.rival_pose(i), distance, front_steer)?;
        }
        Ok(())
    }

    fn publish_race_progress(&mut self, grid: &RaceGrid, dt: u32, crossed_lap: bool) {
        let run = &grid.run;
        let target = run.target(&grid.course);
        let distance = run.previous.distance(Vec2::from_array(target));
        // Legacy session views have three slots. The HUD, contacts and save
        // read the complete field directly from the grid.
        let mut positions = [[0.0; 2]; 3];
        let mut progress = [0.0; 3];
        for (i, rival) in run.rivals.iter().take(positions.len()).enumerate() {
            positions[i] = grid.rival_pose(i).pos.xz().to_array();
            progress[i] = rival.meters;
        }
        let laps = self.gameplay_tick.race_lap_limit(grid.script);
        let champ = &mut self.gameplay_tick.championship;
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
                let order = run
                    .running_order(true)
                    .try_into()
                    .expect("four-car championship grid");
                champ.assign_round_points(order);
            }
            self.sync_autodrom_from_championship();
        } else {
            let race = &mut self.gameplay_tick.autodrom_race;
            race.active = true;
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
