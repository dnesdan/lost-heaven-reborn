//! Live `G_LoadSaveClass::FreerideSetupAfter` (`GAME 0x60eef0`, mafia-re
//! `game/ui/g_loadsave.cpp:4005-4014`) over [`MissionLoadSession`]'s live
//! actors, arena, camera runtime, HUD indicators, mission counters, and
//! Freeride traffic/weather state.
//!
//! Native `G_LoadSaveClass::FreerideSetupAfter` (`0x60eef0`, 100% match in
//! `mafia-re`):
//! 1. Resolves `"Tommy"` (`C_human*`) and `"TomyhoAuto"` (`C_car*`)
//!    (`g_loadsave.cpp:4007-4008`), seeded by `FreerideSetup` (`0x60e9d0`).
//! 2. Seats Tommy into driver seat `0` via `player->Intern_UseCar(car, 0)`
//!    (`GAME 0x57e020`, `game/actors/C_human.cpp:5607-5688`): binds `car` /
//!    `seat = 0` / `action_state = HUMAN_ACTION_CAR`, disables aim and human
//!    dynamic collisions/shadow/weapons, links Tommy's model frame onto the
//!    car frame at the driver seat offset, binds the live car to `G_Camera`
//!    (`SetCar`), enables car HUD flags (`INDF_RADAR | INDF_TACHOMETR`,
//!    optional `INDF_SPEED_LIMITER` / `INDF_CAR_DAMAGE`, clears
//!    `INDF_CROSSHAIR`), and calls `mafiaIndicators.RadarSetPlayerCar(car)`.
//! 3. Clears mission numbers (`SetMissionNumber(0); KeepMissionNumber();`,
//!    `g_loadsave.cpp:4011-4012`).
//! 4. Consumes `freeride.location = 0` (`g_loadsave.cpp:4013`).
//!
//! Host composition additionally snaps the active `I3D_camera` into the native
//! `CAMERA_C_BEHIND_HELLBOY` chase position behind the car, synchronizes
//! night-variant Freeride mission flags (`freeridenoc` / `freekrajinanoc`) and
//! adopted Freeride traffic/pedestrian/police densities (`g_loadsave.cpp:3943-3953`),
//! and guarantees zero-leak teardown under `MissionLoadSession::discard_terminal`.
#![forbid(unsafe_code)]

use std::convert::Infallible;

use super::MissionLoadSession;
use crate::actor_world::ActorSource;
use crate::driver_scene::DriverSceneOwner;
use crate::frame_shadow::UnownedShadowTextures;
use crate::frame_transform::FrameKey;
use crate::game_camera_begin::{CameraSettings, CAMERA_C_BEHIND_HELLBOY, CAMERA_P_BEHIND};
use crate::game_camera_runtime::{CameraCarKinematics, CameraTickInput, CameraTickOutcome};
use crate::game_housekeeping::{del_frame_for_shadow_live, ShadowFrameOwners};
use crate::indicators::{
    INDF_CAR_DAMAGE, INDF_CROSSHAIR, INDF_PLAYER, INDF_RADAR, INDF_SPEED_LIMITER, INDF_TACHOMETR,
};
use crate::model_loading::ModelArena;
use crate::native_precision::Pc24PrecisionState;
use crate::scene_ownership::SceneKey;
use crate::scene_resources::SceneResources;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// Human shadow list type (`SHADOW_TYPE_HUMAN = 0`, `C_human.cpp:5638`).
const SHADOW_TYPE_HUMAN: i32 = 0;
/// Nominal single-frame delta (ms) used to snap `G_Camera` behind the car.
const SETUP_AFTER_CAMERA_TICK_MS: u32 = 16;
/// Fallback local driver-seat offset when a car model has no parsed `v_seats`/`seats` table.
const DEFAULT_DRIVER_SEAT_LOCAL_POS: [f32; 3] = [-0.35, 0.55, -0.15];
/// Fallback behind-car camera distance (m) when player frame is absent.
const FALLBACK_CHASE_BEHIND_M: f32 = 6.0;
/// Fallback behind-car camera height offset (m) when player frame is absent.
const FALLBACK_CHASE_UP_M: f32 = 2.0;

/// Diagnostic report returned by [`MissionLoadSession::setup_freeride_after`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FreerideSetupAfterReport {
    pub player_actor: Option<ActorReferenceId>,
    pub car_actor: Option<ActorReferenceId>,
    pub player_seated: bool,
    pub camera_bound_to_car: bool,
    pub hud_updated: bool,
    pub mission_numbers_cleared: bool,
    pub location_cleared: bool,
    pub night_mission: bool,
    pub traffic_densities_applied: bool,
    pub car_position: Option<[f32; 3]>,
    pub camera_position: Option<[f32; 3]>,
}

/// Default profile camera selector for Freeride car/foot transitions.
struct FreerideCameraSettings;

impl CameraSettings for FreerideCameraSettings {
    type Error = Infallible;

    fn car_camera(&mut self) -> Result<u32, Self::Error> {
        Ok(CAMERA_C_BEHIND_HELLBOY)
    }

    fn foot_camera(&mut self) -> Result<u32, Self::Error> {
        Ok(CAMERA_P_BEHIND)
    }
}

/// Live [`ShadowFrameOwners`] adapter used to drop the player's on-foot shadow
/// when entering the Freeride car (`C_human.cpp:5638`).
struct FreerideShadowOwners<'a> {
    arena: &'a mut ModelArena,
    driver: &'a mut DriverSceneOwner,
    resources: &'a SceneResources,
    scene: Option<SceneKey>,
}

impl ShadowFrameOwners for FreerideShadowOwners<'_> {
    fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
        let scene = self
            .scene
            .ok_or("no mission Scene for FreerideSetupAfter shadow CreateFrame")?;
        self.driver
            .create_shadow_frame(self.arena, self.resources, scene)
            .map_err(|error| format!("CreateFrame(FRAME_SHADOW): {error:?}"))
    }

    fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .link_shadow_frame(model, None, 0, self.driver.shadow_visuals_mut())
            .map(|_| ())
            .map_err(|error| format!("shadow LinkTo(NULL): {error:?}"))
    }

    fn link_shadow_to_frame(&mut self, model: FrameKey, parent: FrameKey) -> Result<(), String> {
        self.arena
            .link_shadow_frame(model, Some(parent), 0, self.driver.shadow_visuals_mut())
            .map(|_| ())
            .map_err(|error| format!("shadow LinkTo(frame): {error:?}"))
    }

    fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .shadow_close(model, &mut UnownedShadowTextures)
            .map_err(|error| format!("shadow Close: {error:?}"))
    }

    fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .release_shadow_frame(
                model,
                self.driver.shadow_visuals_mut(),
                &mut UnownedShadowTextures,
            )
            .map_err(|error| format!("shadow Release: {error:?}"))
    }

    fn duplicate_shadow(&mut self, dst: FrameKey, src: FrameKey) -> Result<(), String> {
        self.arena
            .duplicate_shadow(dst, src, &mut UnownedShadowTextures)
            .map(|_| ())
            .map_err(|error| format!("shadow Duplicate: {error:?}"))
    }

    fn update_frame(&mut self, frame: FrameKey) -> Result<(), String> {
        self.arena
            .update_frame(frame)
            .map_err(|error| format!("shadow frame Update: {error:?}"))
    }

    fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), String> {
        self.arena
            .set_frame_on(frame, u32::from(on))
            .map_err(|error| format!("shadow frame SetOn({on}): {error:?}"))
    }
}

fn resolve_live_frame_key(arena: &ModelArena, reference: FrameReferenceId) -> Option<FrameKey> {
    let key = FrameKey(reference.identity());
    if arena.lookup_reference(key) == reference && arena.frame(key).is_ok() {
        Some(key)
    } else {
        None
    }
}

fn horizontal_forward_or_default(dir: [f32; 3]) -> [f32; 3] {
    let len_sq = dir[0] * dir[0] + dir[2] * dir[2];
    if len_sq > 1e-12 && len_sq.is_finite() {
        let inv = 1.0 / len_sq.sqrt();
        [dir[0] * inv, 0.0, dir[2] * inv]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn mission_name_is_night_freeride(name: Option<&[u8]>) -> bool {
    let Some(bytes) = name else {
        return false;
    };
    bytes.eq_ignore_ascii_case(b"freeridenoc") || bytes.eq_ignore_ascii_case(b"freekrajinanoc")
}

impl MissionLoadSession {
    /// GAME `0x60eef0` (`G_LoadSaveClass::FreerideSetupAfter`, mafia-re
    /// `game/ui/g_loadsave.cpp:4005-4014`) over this session's live owners.
    ///
    /// Runs after `setup_freeride` and `C_game::Init` (`game_initialized`),
    /// seating Tommy into driver seat `0` of `"TomyhoAuto"`, binding the car
    /// to `G_Camera` in behind-car chase mode, updating `mafiaIndicators` HUD
    /// flags and radar player car, applying night/density Freeride parameters,
    /// clearing mission numbers, and consuming `freeride.location`.
    pub fn setup_freeride_after(&mut self) -> Result<FreerideSetupAfterReport, String> {
        self.open_terminal_guard()?;
        if !self.freeride.active {
            return Err(
                "FreerideSetupAfter requires an active Freeride session (freeride.active == false)"
                    .into(),
            );
        }
        if self.freeride_setup.entered() && !self.freeride_setup.completed() {
            return Err("FreerideSetupAfter cannot follow an interrupted FreerideSetup".into());
        }
        if !self.game_initialized {
            return Err(
                "FreerideSetupAfter requires completed C_game::Init (game_initialized == false)"
                    .into(),
            );
        }
        if self.loader.is_none() {
            return Err("FreerideSetupAfter requires loaded mission actors".into());
        }
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            Self::setup_freeride_after_inner,
        )
    }

    fn setup_freeride_after_inner(&mut self) -> Result<FreerideSetupAfterReport, String> {
        let mut report = FreerideSetupAfterReport::default();

        // 1. Resolve `"Tommy"` (player) and `"TomyhoAuto"` (car) from
        //    `freeride_setup` progress, falling back to `FindActorByName`
        //    (`g_loadsave.cpp:4007-4008`).
        let (player_actor, car_actor) = self.resolve_freeride_actors();
        report.player_actor = player_actor;
        report.car_actor = car_actor;

        if self.game_inline.get_player().is_none() {
            if let Some(player) = player_actor {
                self.game_inline.set_player(Some(player));
                self.game_inline.set_camera_human(Some(player));
            }
        }

        let scene = self
            .scene()
            .map_err(|error| format!("FreerideSetupAfter Scene owner: {error:?}"))?;

        let player_frame = player_actor.and_then(|actor| self.live_actor_frame(actor));
        let car_frame = car_actor.and_then(|actor| self.live_actor_frame(actor));

        if let Some(car_key) = car_frame {
            let pos = self
                .arena
                .frame_world_position(car_key)
                .map_err(|error| format!("FreerideSetupAfter car GetWorldPos: {error:?}"))?;
            report.car_position = Some(pos);
        }

        // 2. Seat player in driver seat 0 (`C_human::Intern_UseCar(car, 0)`,
        //    `GAME 0x57e020`, `C_human.cpp:5607-5688`).
        let mut car_vehicle_size = None;
        if let (Some(player), Some(car)) = (player_actor, car_actor) {
            let seat_outcome =
                self.seat_freeride_player_in_car(scene, player, car, player_frame, car_frame)?;
            report.player_seated = seat_outcome.seated;
            car_vehicle_size = seat_outcome.vehicle_size;
            if report.player_seated {
                if let Some(world_pos) = report.car_position {
                    self.game_inline.set_player_pos(world_pos);
                }
            }
        }

        // 3. Bind live car to `G_Camera` in behind-car chase mode and snap
        //    the active `I3D_camera` behind the car (`C_human.cpp:5650`).
        if report.player_seated {
            if let Some(car_key) = car_frame {
                let (bound, cam_pos) = self.bind_freeride_chase_camera(
                    scene,
                    player_frame,
                    car_key,
                    car_vehicle_size,
                )?;
                report.camera_bound_to_car = bound;
                report.camera_position = cam_pos;
            }
        }

        // 4. Apply Freeride weather / night-vs-day state and traffic/pedestrian/
        //    police densities (`g_loadsave.cpp:3943-3953`).
        let is_night = self.game_inline.night_mission()
            || mission_name_is_night_freeride(self.open_mission_name.as_deref());
        let night_changed = is_night != self.game_inline.night_mission();
        if night_changed {
            self.game_inline.set_night_mission(is_night);
        }
        report.night_mission = is_night;
        report.traffic_densities_applied = self.apply_freeride_traffic_densities();

        // 5. Update `mafiaIndicators` HUD flags & radar player car
        //    (`C_human.cpp:5653-5661`).
        if let Some(indicators) = self.indicators.as_mut() {
            if night_changed && self.load_save_progress.settings.is_some() {
                let _ = indicators.game_init(&self.game_inline, &self.load_save_progress);
            }
            if report.player_seated {
                if let Some(car) = car_actor {
                    indicators.add_flags(INDF_PLAYER | INDF_RADAR | INDF_TACHOMETR);
                    if self.gameplay_tick.speed_limiter_enabled {
                        indicators.add_flags(INDF_SPEED_LIMITER);
                    } else {
                        indicators.remove_flags(INDF_SPEED_LIMITER);
                    }
                    if self.player_statics.can_car_damage() {
                        indicators.add_flags(INDF_CAR_DAMAGE);
                    }
                    indicators.remove_flags(INDF_CROSSHAIR);
                    indicators.radar_set_player_car(Some(car));
                    report.hud_updated = true;
                }
            } else if player_actor.is_some() {
                indicators.add_flags(INDF_PLAYER);
                report.hud_updated = true;
            }
        }

        // 6. Native `FreerideSetupAfter` tail (`g_loadsave.cpp:4011-4013`):
        //    `act_mission->SetMissionNumber(0); act_mission->KeepMissionNumber();`
        //    `freeride.location = 0;`
        self.mission_counters.set_mission_number(0);
        self.mission_counters.keep_mission_number();
        report.mission_numbers_cleared = true;

        self.freeride.location = 0;
        report.location_cleared = true;

        Ok(report)
    }

    /// Host teardown companion for [`Self::setup_freeride_after`]: unlinks the
    /// seated player frame back to the primary sector, clears the human's
    /// in-car seat state, clears HUD car indicators and `radar_player_car`,
    /// and unbinds the car from `camera_runtime`.
    ///
    /// Note: [`Self::discard_terminal`] already tears down every owner cleanly
    /// with zero leaks even if this hook is not called first.
    #[allow(dead_code)] // Host teardown hook for MissionLoadSession::discard_terminal or mission reset.
    pub(crate) fn release_freeride_setup_after_host(&mut self) -> Result<(), String> {
        let scene = self.scene().ok().flatten();
        let primary_frame = scene.and_then(|s| self.arena.primary_sector_frame(s));
        let (player_actor, _) = self.resolve_freeride_actors();

        if let Some(player) = player_actor {
            let player_frame = self.live_actor_frame(player);
            let seated_car = self
                .loader
                .as_ref()
                .and_then(|loader| loader.content.actors.world.human(player).ok())
                .and_then(|human| human.car());

            if let Some(car) = seated_car {
                let car_frame = self.live_actor_frame(car);
                if let Some(p_key) = player_frame {
                    let parent = self.arena.links(p_key).ok().and_then(|links| links.parent);
                    if parent.is_some() && parent == car_frame {
                        self.arena
                            .link_frame(p_key, primary_frame, 0)
                            .map_err(|error| {
                                format!("FreerideSetupAfter release LinkTo(primary): {error:?}")
                            })?;
                        self.arena.update_frame(p_key).map_err(|error| {
                            format!("FreerideSetupAfter release Update: {error:?}")
                        })?;
                    }
                }
                self.leave_gameplay_seat(Some(player))?;
                if self.gameplay_tick.in_car == Some(car) {
                    self.gameplay_tick.in_car = None;
                    self.gameplay_tick.player_pre_car_parent = None;
                }
            }
        }

        if self.camera_runtime.car_frame().is_some() {
            if self.camera_runtime.camera_key().is_some() {
                let mut settings = FreerideCameraSettings;
                self.camera_runtime
                    .set_car(&mut self.arena, None, &mut settings)
                    .map_err(|error| {
                        format!("FreerideSetupAfter release SetCar(NULL): {error:?}")
                    })?;
            } else {
                self.camera_runtime.reset_with_mode(CAMERA_P_BEHIND);
            }
        }

        if let Some(indicators) = self.indicators.as_mut() {
            indicators.radar_set_player_car(None);
            indicators
                .remove_flags(INDF_RADAR | INDF_TACHOMETR | INDF_SPEED_LIMITER | INDF_CAR_DAMAGE);
        }

        Ok(())
    }

    fn resolve_freeride_actors(&self) -> (Option<ActorReferenceId>, Option<ActorReferenceId>) {
        let Some(loader) = self.loader.as_ref() else {
            return (None, None);
        };
        let world = &loader.content.actors.world;

        let player = self
            .freeride_setup
            .player()
            .filter(|&actor| world.human(actor).is_ok())
            .or_else(|| self.find_freeride_actor_by_name(b"Tommy", true));

        let car = self
            .freeride_setup
            .car()
            .filter(|&actor| world.car(actor).is_ok())
            .or_else(|| self.find_freeride_actor_by_name(b"TomyhoAuto", false));

        (player, car)
    }

    fn find_freeride_actor_by_name(
        &self,
        expected_name: &[u8],
        want_human: bool,
    ) -> Option<ActorReferenceId> {
        let world = &self.loader.as_ref()?.content.actors.world;
        for slot in world.source(ActorSource::Primary) {
            let Some(actor) = *slot else {
                continue;
            };
            let matches_kind = if want_human {
                world.human(actor).is_ok()
            } else {
                world.car(actor).is_ok()
            };
            if !matches_kind {
                continue;
            }
            let Ok(state) = world.state(actor) else {
                continue;
            };
            let Some(frame_ref) = state.frame else {
                continue;
            };
            let Some(key) = resolve_live_frame_key(&self.arena, frame_ref) else {
                continue;
            };
            if let Ok(name) = self.arena.frame_name_or_empty(key) {
                if name.eq_ignore_ascii_case(expected_name) {
                    return Some(actor);
                }
            }
        }
        None
    }

    fn live_actor_frame(&self, actor: ActorReferenceId) -> Option<FrameKey> {
        let frame_ref = self
            .loader
            .as_ref()?
            .content
            .actors
            .world
            .state(actor)
            .ok()?
            .frame?;
        resolve_live_frame_key(&self.arena, frame_ref)
    }

    fn seat_freeride_player_in_car(
        &mut self,
        scene: Option<SceneKey>,
        player: ActorReferenceId,
        car: ActorReferenceId,
        player_frame: Option<FrameKey>,
        car_frame: Option<FrameKey>,
    ) -> Result<SeatOutcome, String> {
        // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:4005-4014 calls the same
        // Intern_UseCar as other placements (game/actors/C_human.cpp:5607-5688).
        let vehicle_size = {
            let world = &self
                .loader
                .as_ref()
                .ok_or("FreerideSetupAfter: mission actors unavailable")?
                .content
                .actors
                .world;
            let car_state = world
                .car(car)
                .map_err(|error| format!("FreerideSetupAfter car actor: {error:?}"))?;
            let vehicle_size = car_state.vehicle_size(false);
            let human = world
                .human(player)
                .map_err(|error| format!("FreerideSetupAfter player human: {error:?}"))?;
            if human.carrying_box() || human.carrying_dead_body() {
                return Ok(SeatOutcome {
                    seated: false,
                    vehicle_size,
                });
            }
            vehicle_size
        };
        if self.game_inline.get_player() != Some(player) {
            return Err("FreerideSetupAfter: driver is not the selected player".into());
        }
        let player_frame = player_frame.ok_or("FreerideSetupAfter: missing player frame")?;
        self.board_driver_with_fallback(
            car,
            car_frame.ok_or("FreerideSetupAfter: missing car frame")?,
            Some(player),
            player_frame,
            DEFAULT_DRIVER_SEAT_LOCAL_POS,
        )?;
        if self.player_driven_car() != Some(car) {
            return Err("FreerideSetupAfter: player did not acquire the driver seat".into());
        }

        let legacy_seat = self.script_human_seat(player).is_none();
        let had_shadow = {
            let human = self
                .loader
                .as_mut()
                .ok_or("FreerideSetupAfter: mission actors unavailable")?
                .content
                .actors
                .world
                .human_mut(player)
                .map_err(|error| format!("FreerideSetupAfter player human: {error:?}"))?;
            // The live seat transfer already hid both held models.
            if legacy_seat {
                self.arena
                    .set_rider_weapons_on(player, Some(player_frame), human, false)?;
            }
            human.runtime.shadow_frame.take().is_some()
        };

        // Remove on-foot human shadow (`C_human.cpp:5638-5639`).
        if had_shadow {
            let mut shadow_owners = FreerideShadowOwners {
                arena: &mut self.arena,
                driver: &mut self.driver,
                resources: &self.resources,
                scene,
            };
            let _ = del_frame_for_shadow_live(
                &mut self.game_lists,
                player_frame,
                SHADOW_TYPE_HUMAN,
                &mut shadow_owners,
            )?;
        }

        Ok(SeatOutcome {
            seated: true,
            vehicle_size,
        })
    }

    fn bind_freeride_chase_camera(
        &mut self,
        scene: Option<SceneKey>,
        player_frame: Option<FrameKey>,
        car_frame: FrameKey,
        car_vehicle_size: Option<[f32; 3]>,
    ) -> Result<(bool, Option<[f32; 3]>), String> {
        let active_camera = match scene {
            Some(scene) => self
                .arena
                .scene_active_camera(scene)
                .map_err(|error| format!("FreerideSetupAfter active camera: {error:?}"))?,
            None => None,
        };

        self.camera_runtime.set_scene(scene);
        if self.camera_runtime.camera_key() != active_camera {
            self.camera_runtime
                .set_camera(&mut self.arena, active_camera)
                .map_err(|error| format!("FreerideSetupAfter G_Camera::SetCamera: {error:?}"))?;
        }
        if player_frame.is_some() && self.camera_runtime.player_frame() != player_frame {
            self.camera_runtime
                .set_player(&mut self.arena, player_frame)
                .map_err(|error| format!("FreerideSetupAfter G_Camera::SetPlayer: {error:?}"))?;
        }

        if self.camera_runtime.car_frame() != Some(car_frame) {
            let mut settings = FreerideCameraSettings;
            self.camera_runtime
                .set_car(&mut self.arena, Some(car_frame), &mut settings)
                .map_err(|error| format!("FreerideSetupAfter G_Camera::SetCar: {error:?}"))?;
        }

        let bound = self.camera_runtime.car_frame() == Some(car_frame);

        let camera_position = if let Some(cam) = active_camera {
            let mut kinematics = CameraCarKinematics::default();
            if let Some(size) = car_vehicle_size {
                if size.iter().all(|v| v.is_finite() && *v > 0.0) {
                    kinematics.vehicle_size = size;
                }
            }
            let tick_input = CameraTickInput {
                player_crouching: false,
                car: kinematics,
            };
            let outcome = self
                .camera_runtime
                .tick(&mut self.arena, SETUP_AFTER_CAMERA_TICK_MS, &tick_input)
                .map_err(|error| format!("FreerideSetupAfter G_Camera::Tick: {error:?}"))?;
            match outcome {
                CameraTickOutcome::Updated { position, .. } => Some(position),
                _ => {
                    // Fallback chase placement when `G_Camera::Tick` stops early
                    // (e.g. missing player frame or frozen camera): ~6m behind,
                    // +2m above car, looking slightly forward past the hood.
                    let car_pos = self
                        .arena
                        .frame_world_position(car_frame)
                        .map_err(|error| {
                            format!("FreerideSetupAfter fallback car GetWorldPos: {error:?}")
                        })?;
                    let car_dir = self
                        .arena
                        .frame_world_direction(car_frame)
                        .map_err(|error| {
                            format!("FreerideSetupAfter fallback car GetWorldDir: {error:?}")
                        })?;
                    let fwd = horizontal_forward_or_default(car_dir);
                    let pos = [
                        car_pos[0] - fwd[0] * FALLBACK_CHASE_BEHIND_M,
                        car_pos[1] + FALLBACK_CHASE_UP_M,
                        car_pos[2] - fwd[2] * FALLBACK_CHASE_BEHIND_M,
                    ];
                    let look_dir = [
                        fwd[0] * FALLBACK_CHASE_BEHIND_M,
                        -0.8,
                        fwd[2] * FALLBACK_CHASE_BEHIND_M,
                    ];
                    self.arena
                        .camera_set_position(cam, pos)
                        .map_err(|error| format!("FreerideSetupAfter camera SetPos: {error:?}"))?;
                    self.arena
                        .camera_set_direction(cam, look_dir, 0.0)
                        .map_err(|error| format!("FreerideSetupAfter camera SetDir: {error:?}"))?;
                    self.arena
                        .camera_update(cam)
                        .map_err(|error| format!("FreerideSetupAfter camera Update: {error:?}"))?;
                    Some(pos)
                }
            }
        } else {
            None
        };

        Ok((bound, camera_position))
    }

    fn apply_freeride_traffic_densities(&mut self) -> bool {
        if !self.freeride_selection_adopted {
            return false;
        }
        let traffic = self.freeride.traffic_density;
        let pedestrians = self.freeride.pedestrian_density;
        let police = self.freeride.police_density;
        if !traffic.is_finite()
            || !pedestrians.is_finite()
            || !police.is_finite()
            || traffic < 0.0
            || pedestrians < 0.0
            || police < 0.0
        {
            return false;
        }
        if let Some(loader) = self.loader.as_mut() {
            let tuning = loader.content.actors.world.traffic_tuning_mut();
            tuning.set_elems_coeff_bits(traffic.to_bits());
            tuning.set_police_coeff_bits(police.to_bits());
        }
        self.traffic_ratios.all_bits = pedestrians.to_bits();
        self.traffic_ratios.police_bits = police.to_bits();
        true
    }
}

struct SeatOutcome {
    seated: bool,
    vehicle_size: Option<[f32; 3]>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_database::CAR_INDEX_RECORD_BYTES;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::game_collision::DynamicCollisionGrid;
    use crate::game_loadsave_lifecycle::ProfileSettings;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::human_actor::{HUMAN_ACTION_CAR, HUMAN_ACTION_STAND};
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::scene_projection::{SceneRenderBackend, NOT_INITIALIZED};

    struct TestFixture(std::path::PathBuf);

    impl TestFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-freeride-after-{tag}-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir_all(path.join("missions/freeride")).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }
    }

    impl Drop for TestFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct DummyDevice;

    impl SceneRenderBackend for DummyDevice {
        fn render_scene(
            &mut self,
            _arena: &ModelArena,
            _scene: SceneKey,
        ) -> Result<u32, crate::model_loading::ModelError> {
            Ok(NOT_INITIALIZED)
        }
    }

    impl LoadingScreenDevice for DummyDevice {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn present_loading_screen(&mut self, _: LoadingScreenFrame<'_>) -> Result<(), String> {
            Ok(())
        }
    }

    fn minimal_4ds() -> Vec<u8> {
        let mut world = b"4DS\0".to_vec();
        world.extend(29u16.to_le_bytes());
        world.extend([0; 8]);
        world.extend(0u16.to_le_bytes());
        world.extend(0u16.to_le_bytes());
        world.push(0);
        world
    }

    fn minimal_scene2() -> Vec<u8> {
        fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
            [
                kind.to_le_bytes().as_slice(),
                &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
                payload,
            ]
            .concat()
        }
        chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]))
    }

    fn write_car_index(fixture: &TestFixture) {
        let mut bytes = vec![0u8; 2 * CAR_INDEX_RECORD_BYTES];
        bytes[..6].copy_from_slice(b"unused");
        bytes[0xa8..0xa8 + 5].copy_from_slice(b"alpha");
        fixture.write("tables/carindex.def", &bytes);
    }

    fn open_freeride_session(
        fixture: &TestFixture,
        traffic: f32,
        pedestrians: f32,
        police: f32,
    ) -> (MissionLoadSession, SceneKey) {
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);
        write_car_index(fixture);
        fixture.write("missions/freeride/scene.4ds", &minimal_4ds());
        fixture.write("missions/freeride/scene2.bin", &minimal_scene2());

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 12,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.select_loading_menu_startup_language().unwrap();
        session.create_loading_indicator_assets().unwrap();
        session.read_car_database_for_startup().unwrap();
        session
            .adopt_freeride_selection_host(1, 0, 1, traffic, pedestrians, police)
            .unwrap();

        assert_eq!(
            session.open_source_in_order(
                &mut OpenAttempt::default(),
                super::super::FREERIDE_MISSION,
                false,
                &[],
                GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
                &mut InspectionScreen {
                    size: [800, 600],
                    viewport: [0, 0, 800, 600],
                },
                &mut DummyDevice,
            ),
            Ok(OpenResult::Opened)
        );
        session
            .collision
            .install_dynamic_grid_for_test(DynamicCollisionGrid {
                min_x: -100.0,
                min_z: -100.0,
                cell_size_x: 10.0,
                cell_size_z: 10.0,
                width: 20,
                height: 20,
            });
        let scene = session.scene().unwrap().unwrap();
        (session, scene)
    }

    fn install_start_marker_and_camera(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        pos: [f32; 3],
        dir: [f32; 3],
    ) {
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let marker = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(marker, Some(b"emeth_1"))
            .unwrap();
        session.arena.set_frame_position(marker, pos).unwrap();
        session.arena.set_frame_direction(marker, dir, 0.0).unwrap();
        session.arena.link_frame(marker, Some(primary), 0).unwrap();
        session.arena.update_frame(marker).unwrap();
        session.arena.scene_add_frame(scene, marker).unwrap();
        session.arena.release(marker).unwrap();

        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        let cam = session
            .driver
            .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
            .unwrap();
        session
            .arena
            .scene_set_active_camera(scene, Some(cam))
            .unwrap();
        session.arena.release(cam.frame()).unwrap();
    }

    fn run_freeride_init_prefix(session: &mut MissionLoadSession, scene: SceneKey) {
        session.setup_freeride().unwrap();
        let player = session.freeride_setup_progress().player().unwrap();
        let car = session.freeride_setup_progress().car().unwrap();
        session.player_select_for_init().unwrap();
        session.car_game_init_in_session(scene, car).unwrap();
        session.player_game_init_in_session(scene, player).unwrap();
        session.camera_and_chase_for_init().unwrap();
        session.mark_game_initialized_for_init().unwrap();
    }

    #[test]
    fn setup_freeride_after_rejects_inactive_uninitialized_and_discarded_sessions() {
        let fixture = TestFixture::new("guards");
        let (mut session, _scene) = open_freeride_session(&fixture, 1.0, 1.0, 1.0);

        // 1. Inactive Freeride session refuses.
        let err = session.setup_freeride_after().unwrap_err();
        assert!(err.contains("freeride.active"), "unexpected err: {err}");

        // 2. Active Freeride without completed `C_game::Init` refuses.
        session.freeride.active = true;
        let err = session.setup_freeride_after().unwrap_err();
        assert!(err.contains("game_initialized"), "unexpected err: {err}");

        // 3. After terminal disposal, guard refuses cleanly with zero leaks.
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            super::super::MissionOwnedCounts::default()
        );
        let err = session.setup_freeride_after().unwrap_err();
        assert!(err.contains("terminal discard"), "unexpected err: {err}");
    }

    #[test]
    fn setup_freeride_after_seats_player_binds_chase_camera_updates_hud_and_disposes_cleanly() {
        let fixture = TestFixture::new("full-seat");
        let (mut session, scene) = open_freeride_session(&fixture, 0.75, 0.5, 0.25);
        install_start_marker_and_camera(&mut session, scene, [25.0, 0.0, 40.0], [0.0, 0.0, 1.0]);
        run_freeride_init_prefix(&mut session, scene);

        // Stage non-zero mission numbers and crosshair to verify clearing.
        session.mission_counters.set_mission_number(7);
        session.mission_counters.keep_mission_number();
        session.mission_counters.set_mission_number(9);
        session
            .indicators
            .as_mut()
            .unwrap()
            .add_flags(INDF_CROSSHAIR);

        let report = session.setup_freeride_after().unwrap();
        let expected_player = session.freeride_setup_progress().player();
        let expected_car = session.freeride_setup_progress().car();
        assert_eq!(report.player_actor, expected_player);
        assert_eq!(report.car_actor, expected_car);
        assert!(report.player_seated);
        assert!(report.camera_bound_to_car);
        assert!(report.hud_updated);
        assert!(report.mission_numbers_cleared);
        assert!(report.location_cleared);
        assert!(!report.night_mission);
        assert!(report.traffic_densities_applied);

        let car_pos = report.car_position.unwrap();
        assert!((car_pos[0] - 25.0).abs() < 1e-2, "car_pos={car_pos:?}");
        assert!((car_pos[2] - 40.0).abs() < 1e-2, "car_pos={car_pos:?}");

        // Chase camera sits behind (-Z) and above (+Y) the car, looking forward (+Z).
        let cam_pos = report.camera_position.unwrap();
        assert!(cam_pos[2] < car_pos[2] - 4.0, "cam_pos={cam_pos:?}");
        assert!(cam_pos[1] > car_pos[1] + 1.5, "cam_pos={cam_pos:?}");
        let active_cam = session.arena.scene_active_camera(scene).unwrap().unwrap();
        let cam_dir = session
            .arena
            .frame_world_direction(active_cam.frame())
            .unwrap();
        assert!(cam_dir[2] > 0.5, "cam_dir={cam_dir:?}");

        // Verify player seated state, frame parenting, camera runtime, HUD, counters, and traffic.
        let player = expected_player.unwrap();
        let car = expected_car.unwrap();
        let player_frame = session.live_actor_frame(player).unwrap();
        let car_frame = session.live_actor_frame(car).unwrap();
        assert_eq!(
            session.arena.links(player_frame).unwrap().parent,
            Some(car_frame)
        );
        {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let human = world.human(player).unwrap();
            assert_eq!(human.car(), Some(car));
            assert_eq!(human.seat(), 0);
            assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
            assert!(!human.colls_active());
            assert_eq!(
                world.traffic_tuning().elems_coeff_bits(),
                0.75_f32.to_bits()
            );
            assert_eq!(
                world.traffic_tuning().police_coeff_bits(),
                0.25_f32.to_bits()
            );
        }
        assert_eq!(session.camera_runtime().car_frame(), Some(car_frame));
        assert_eq!(session.camera_runtime().mode(), CAMERA_C_BEHIND_HELLBOY);
        let ind = session.indicators().unwrap();
        assert_eq!(ind.radar_player_car(), Some(car));
        assert!(ind.is_shown(INDF_PLAYER));
        assert!(ind.is_shown(INDF_RADAR));
        assert!(ind.is_shown(INDF_TACHOMETR));
        assert!(!ind.is_shown(INDF_CROSSHAIR));
        assert_eq!(session.mission_counters.get_mission_number(), 0);
        assert_eq!(session.mission_counters.next_mission_number(), 0);
        assert_eq!(session.freeride.location, 0);
        assert_eq!(session.traffic_ratios.all_bits, 0.5_f32.to_bits());
        assert_eq!(session.traffic_ratios.police_bits, 0.25_f32.to_bits());

        // Direct terminal disposal tears down everything with zero leaks.
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            super::super::MissionOwnedCounts::default()
        );
    }

    #[test]
    fn freeride_driver_claims_the_live_seat_and_first_exit_restores_both_collision_objects() {
        use crate::mission_load_session::GameplayInputState;

        let fixture = TestFixture::new("freeride-live-seat");
        let (mut session, scene) = open_freeride_session(&fixture, 0.0, 0.0, 0.0);
        install_start_marker_and_camera(&mut session, scene, [25.0, 0.0, 40.0], [0.0, 0.0, 1.0]);
        session.setup_freeride().unwrap();
        let setup = session.freeride_setup_progress();
        let player = setup.player().unwrap();
        let car = setup.car().unwrap();
        let model = setup.player_model().unwrap();
        let root = model.root();
        // Let player GameInit allocate the real lower and upper spheres.
        let base = session.arena.create_dummy_frame().unwrap();
        session.arena.set_frame_name(base, Some(b"base")).unwrap();
        session.arena.link_frame(base, Some(root), 0).unwrap();
        session.arena.add_frame(model, base).unwrap();
        session.arena.release(base).unwrap();
        let driver = [-0.46, 0.72, 0.14];
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let (state, services) = world.car_and_services_mut(car).unwrap();
        state.set_test_seats(services, &[driver, [0.46, 0.72, 0.14]]);
        session.player_select_for_init().unwrap();
        session.car_game_init_in_session(scene, car).unwrap();
        let init = session.player_game_init_in_session(scene, player).unwrap();
        assert_eq!(init.human.dyn_colls_inserted, 2);
        session.camera_and_chase_for_init().unwrap();
        session.mark_game_initialized_for_init().unwrap();

        let world = &session.loader.as_ref().unwrap().content.actors.world;
        let human = world.human(player).unwrap();
        let keys = human.runtime.coll_objects.each_ref().map(|slot| {
            let object = slot.as_ref().unwrap();
            assert!(object.in_cell());
            object.key()
        });
        assert!(session.setup_freeride_after().unwrap().player_seated);
        assert_eq!(session.gameplay_tick.in_car, Some(car));
        assert_eq!(session.script_human_seat(player), Some(0));
        let world = &session.loader.as_ref().unwrap().content.actors.world;
        let human = world.human(player).unwrap();
        assert_eq!(world.car(car).unwrap().seat_owner(0), Some(player));
        assert_eq!(human.car(), Some(car));
        assert_eq!(human.runtime.last_car, Some(car));
        assert_eq!(human.runtime.pos, driver);
        assert!(human.inventory().system().in_car());
        assert!(!human.colls_active());
        assert_eq!(human.runtime.coll_frames, [Some(root), Some(base)]);
        for (slot, key) in human.runtime.coll_objects.iter().zip(keys) {
            let object = slot.as_ref().unwrap();
            assert_eq!(object.key(), key);
            assert!(!object.in_cell());
        }

        let exit = GameplayInputState {
            enter_exit_car_pressed: true,
            ..Default::default()
        };
        assert!(!session.tick_gameplay(16, &exit).unwrap().in_car);
        assert_eq!(session.script_human_seat(player), None);
        let world = &session.loader.as_ref().unwrap().content.actors.world;
        let human = world.human(player).unwrap();
        assert_eq!(world.car(car).unwrap().seat_owner(0), None);
        assert_eq!(human.car(), None);
        assert_eq!(human.runtime.last_car, Some(car));
        assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
        assert!(!human.inventory().system().in_car());
        assert!(human.colls_active() && human.runtime.colls_active);
        assert_eq!(human.runtime.coll_frames, [Some(root), Some(base)]);
        for (slot, key) in human.runtime.coll_objects.iter().zip(keys) {
            let object = slot.as_ref().unwrap();
            assert_eq!(object.key(), key);
            let cell = session.collision.dynamic_cell(object).unwrap();
            assert!(cell.objects.contains(&key));
        }

        session.release_gameplay_tick_host().unwrap();
        session.car_game_done_in_session(car).unwrap();
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let (state, services) = world.car_and_services_mut(car).unwrap();
        state.set_test_seats(services, &[]);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            super::super::MissionOwnedCounts::default()
        );
    }

    #[test]
    fn setup_freeride_after_applies_night_hud_options_and_host_release_restores_state() {
        let fixture = TestFixture::new("night-release");
        let (mut session, scene) = open_freeride_session(&fixture, 1.0, 1.0, 1.0);
        install_start_marker_and_camera(&mut session, scene, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        run_freeride_init_prefix(&mut session, scene);

        let player = session.freeride_setup_progress().player().unwrap();
        session.open_mission_name = Some(b"freeridenoc".to_vec());
        session.load_save_progress.settings = Some(ProfileSettings {
            speedometer_mph: true,
        });
        session.player_statics.set_can_car_damage(true);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .human_mut(player)
            .unwrap()
            .set_speed_limiter(true);

        let report = session.setup_freeride_after().unwrap();
        assert!(report.player_seated);
        assert!(report.camera_bound_to_car);
        assert!(report.night_mission);
        assert!(session.gameplay_tick.speed_limiter_enabled);
        let ind = session.indicators().unwrap();
        assert!(ind.is_shown(INDF_SPEED_LIMITER));
        assert!(ind.is_shown(INDF_CAR_DAMAGE));
        assert_eq!(ind.dial_asset(), Some("2intnocmph.tga"));
        assert_eq!(ind.icons_asset(), Some("2intauton.tga"));

        // Explicit host release cleanly unseats player, relinks to primary sector,
        // clears car HUD/radar, and unbinds chase camera.
        session.release_freeride_setup_after_host().unwrap();
        assert_eq!(session.gameplay_tick.in_car, None);
        assert!(!session.gameplay_tick.speed_limiter_enabled);
        let primary = session.arena.primary_sector_frame(scene);
        let player_frame = session.live_actor_frame(player).unwrap();
        assert_eq!(session.arena.links(player_frame).unwrap().parent, primary);
        {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let human = world.human(player).unwrap();
            assert_eq!(human.car(), None);
            assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
            assert!(!human.inventory().system().in_car());
            assert!(human.speed_limiter());
        }
        assert_eq!(session.camera_runtime().car_frame(), None);
        assert_eq!(session.camera_runtime().mode(), CAMERA_P_BEHIND);
        let ind = session.indicators().unwrap();
        assert_eq!(ind.radar_player_car(), None);
        assert!(!ind.is_shown(INDF_TACHOMETR));
        assert!(!ind.is_shown(INDF_RADAR));

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            super::super::MissionOwnedCounts::default()
        );
    }

    #[test]
    fn setup_freeride_after_skips_seating_when_player_carries_box() {
        let fixture = TestFixture::new("carrying-box");
        let (mut session, scene) = open_freeride_session(&fixture, 1.0, 1.0, 1.0);
        install_start_marker_and_camera(&mut session, scene, [5.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
        run_freeride_init_prefix(&mut session, scene);

        let player = session.freeride_setup_progress().player().unwrap();
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .human_mut(player)
            .unwrap()
            .set_carrying_box(true);

        let report = session.setup_freeride_after().unwrap();
        assert!(!report.player_seated);
        assert!(!report.camera_bound_to_car);
        assert_eq!(session.gameplay_tick.in_car, None);
        assert_eq!(session.script_human_seat(player), None);
        assert!(report.mission_numbers_cleared);
        assert!(report.location_cleared);
        assert_eq!(session.freeride.location, 0);
        assert_eq!(
            session
                .loader
                .as_ref()
                .unwrap()
                .content
                .actors
                .world
                .human(player)
                .unwrap()
                .car(),
            None
        );

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            super::super::MissionOwnedCounts::default()
        );
    }
}
