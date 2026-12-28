//! CARLIGHT setters on the shared mission and global program path.
#![forbid(unsafe_code)]

use super::{
    activate_car, actor_error, live_frame, ActorReferenceId, ActorWorld, FrameKey, GameInlineState,
    GameplaySessionState, MissionLoadSession, ModelArena,
};
use crate::actor_world::ACTSTATE_INACTIVE;
use crate::ai_entity_combat::{ACTF_CUTSCENE_PLAY, ACTF_CUTSCENE_PLAYED};
use crate::original_program::{ScriptCarLight, ScriptLightMode};
use crate::vehicle_small_accessors::{
    vehicle_get_projectors, vehicle_set_indicator_auto, vehicle_set_indicator_l,
    vehicle_set_indicator_r, vehicle_set_light, vehicle_set_main_lights, vehicle_set_projectors,
    VLIGHT_MAIN, VLIGHT_PROJECTOR_INDICATOR, VLIGHT_PROJECTOR_LIGHT, VLIGHT_PROJECTOR_MAIN,
};

struct Switch<'a> {
    world: &'a mut ActorWorld,
    game: &'a mut GameInlineState,
    car: ActorReferenceId,
}

impl Switch<'_> {
    fn set(&mut self, setter: impl FnOnce(u32) -> (u32, bool)) -> Result<(), String> {
        let state = self.world.car_mut(self.car).map_err(actor_error)?;
        let (requests, wake) = setter(state.light_requests()?);
        state.store_light_requests(requests)?;
        // ChangeState installs Wake_Up for inactive cars. Its sole effect
        // is the guarded SetActState(ACTIVE), before the next setter.
        // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2977-2981,4227-4246.
        if wake
            && self
                .world
                .actor_act_state_word(self.car)
                .map_err(actor_error)?
                == ACTSTATE_INACTIVE
        {
            activate_car(self.world, self.game, self.car)?;
        }
        Ok(())
    }

    fn automatic(&mut self, enabled: bool) -> Result<(), String> {
        self.set(|flags| (vehicle_set_indicator_auto(flags, enabled), false))
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:5869-5991.
    fn apply(&mut self, command: ScriptCarLight) -> Result<(), String> {
        use ScriptCarLight::*;
        let (mode, mask) = match command {
            Main(mode) => (mode, VLIGHT_PROJECTOR_MAIN),
            Light(mode) => (mode, VLIGHT_PROJECTOR_LIGHT),
            Left(mode) | Right(mode) => (mode, VLIGHT_PROJECTOR_INDICATOR),
            IndicatorsOff { automatic } => {
                self.automatic(automatic)?;
                if !automatic {
                    self.set(|flags| vehicle_set_indicator_l(flags, false))?;
                    self.set(|flags| vehicle_set_indicator_r(flags, false))?;
                }
                return Ok(());
            }
        };
        // Snapshot only the projector group. Each setter rereads the live
        // requests after any wake-up, including the final masked replacement.
        let requests = self
            .world
            .car(self.car)
            .map_err(actor_error)?
            .light_requests()?;
        let mut projectors = vehicle_get_projectors(requests) & !mask;
        if mode == ScriptLightMode::Projected {
            projectors |= mask;
        }
        let on = mode != ScriptLightMode::Off;
        match command {
            Main(_) => self.set(|flags| vehicle_set_main_lights(flags, on))?,
            Light(_) => self.set(|flags| vehicle_set_light(flags, on))?,
            Left(_) | Right(_) => {
                // Auto is set first: when disabling one indicator its setter
                // then leaves the current bit for DoLights to resolve.
                self.automatic(!on)?;
                if matches!(command, Left(_)) {
                    self.set(|flags| vehicle_set_indicator_l(flags, on))?;
                } else {
                    self.set(|flags| vehicle_set_indicator_r(flags, on))?;
                }
            }
            IndicatorsOff { .. } => unreachable!(),
        }
        self.set(|flags| vehicle_set_projectors(flags, projectors))?;
        if matches!(command, Main(_)) {
            self.world
                .car_mut(self.car)
                .map_err(actor_error)?
                .set_main_lights_manual(!on)?;
        }
        Ok(())
    }
}

pub(in crate::mission_load_session::game_tick) fn apply(
    world: &mut ActorWorld,
    game: &mut GameInlineState,
    gameplay: &mut GameplaySessionState,
    car: ActorReferenceId,
    command: ScriptCarLight,
) -> Result<(), String> {
    Switch { world, game, car }.apply(command)?;
    if matches!(command, ScriptCarLight::Main(_))
        && gameplay
            .city_tick
            .headlights_override
            .is_some_and(|(owner, _)| owner == car)
    {
        gameplay.city_tick.headlights_override = None;
    }
    Ok(())
}

pub(super) fn set_main(
    world: &mut ActorWorld,
    game: &mut GameInlineState,
    car: ActorReferenceId,
    on: bool,
) -> Result<(), String> {
    Switch { world, game, car }.set(|flags| vehicle_set_main_lights(flags, on))
}

pub(super) fn update_frames(
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    car: ActorReferenceId,
    elapsed_ms: u32,
) -> Result<(), String> {
    let frame = live_frame(world, arena, car)?;
    let base = world.state(car).map_err(actor_error)?;
    let position = base.pos();
    let recording = base.act_flags() & (ACTF_CUTSCENE_PLAY | ACTF_CUTSCENE_PLAYED) != 0;
    let (state, services) = world.car_and_services_mut(car).map_err(actor_error)?;
    let model = state.lighting_model(services, arena, frame)?;
    state.select_light_detail(position, None, false, recording)?;
    state.update_light_frames(services, arena, model, elapsed_ms)?;
    Ok(())
}

impl MissionLoadSession {
    fn vehicle_light_camera(&mut self) -> Result<Option<[f32; 3]>, String> {
        let host = &self.gameplay_tick.cutscene_host;
        if let Some(pose) = host.active_camera_pose.or(host.dialog_camera_pose) {
            return Ok(Some(pose.eye));
        }
        let Some(scene) = self.scene().map_err(|e| format!("DoLights scene: {e:?}"))? else {
            return Ok(None);
        };
        let camera = self
            .arena
            .scene_active_camera(scene)
            .map_err(|e| format!("DoLights camera: {e:?}"))?;
        camera
            .map(|key| self.arena.frame_world_position(key.frame()))
            .transpose()
            .map_err(|e| format!("DoLights camera position: {e:?}"))
    }

    // Construction-only host cars may have discoverable dummy children but
    // no C_Vehicle lamp records. Never let that fallback write a real lamp.
    pub(in crate::mission_load_session) fn vehicle_main_lights(
        &self,
        actor: ActorReferenceId,
    ) -> Option<bool> {
        let state = self.loader.as_ref()?.content.actors.world.car(actor).ok()?;
        if !state.owns_light_frames() {
            return None;
        }
        Some(state.light_requests().ok()? & VLIGHT_MAIN != 0)
    }

    // C_program only changes requests. Once per car update, *after* the
    // recorder and command blocks, C_car applies the automatic main switch
    // and C_Vehicle::DoLights advances both clocks and realizes the result.
    // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1645-1706, PC Game 0x4e120c.
    pub(in crate::mission_load_session::game_tick) fn tick_vehicle_lights(
        &mut self,
        elapsed_ms: u32,
    ) -> Result<usize, String> {
        let night = self.game_inline.night_mission();
        let traffic_visible = self.city_traffic_visible();
        let camera = self.vehicle_light_camera()?;
        let gameplay = &self.gameplay_tick;
        let driver = self.player_driven_car();
        let override_on = gameplay.city_tick.driver_headlights(self);
        let Some(loader) = &mut self.loader else {
            return Ok(0);
        };
        let arena = &mut self.arena;
        let mut lit = 0;
        loader
            .content
            .actors
            .world
            .try_for_each_active_car(|actor, base, state, services| {
                let Some(frame) = base.frame else {
                    return Ok(());
                };
                let key = FrameKey(frame.identity());
                if arena.lookup_reference(key) != frame || arena.frame(key).is_err() {
                    return Err(format!("DoLights stale car frame {frame:?}"));
                }
                let recording = gameplay.cutscene_host.actor_plays_recording(actor)
                    || base.act_flags() & (ACTF_CUTSCENE_PLAY | ACTF_CUTSCENE_PLAYED) != 0;
                let driving = driver == Some(actor);
                // The input and road hosts can move cars without running the
                // original engine simulation. Only their current owners count.
                let traffic = gameplay
                    .city_tick
                    .traffic_cars
                    .iter()
                    .any(|active| active.car_actor == Some(actor) && active.frame == key)
                    && gameplay.in_car != Some(actor);
                // Scipni already applied the one-millisecond refresh. A
                // hidden traffic element must not relight itself at night.
                if traffic && !traffic_visible {
                    return Ok(());
                }
                if state.session_handles().deactivated && !driving && !traffic && !recording {
                    return Ok(());
                }
                let model = state.lighting_model(services, arena, key)?;
                state.select_light_detail(base.pos(), camera, driving, recording)?;
                let visible = state.visible_to_lights(arena, model)?;
                let disabled = gameplay.vehicle_disabled(key);
                let engine = !disabled && (state.drive_engine_on()? || driving || traffic);
                let manual = if disabled {
                    Some(false)
                } else if driving {
                    override_on
                } else {
                    None
                };
                state.prepare_main_lights(
                    (!recording).then_some(engine && visible && night),
                    manual,
                    engine,
                )?;
                let changed = state.update_light_frames(services, arena, model, elapsed_ms)?;
                if driving || traffic {
                    lit += state.lit_main_lamps(services, arena)?;
                }
                if !recording {
                    let name = changed
                        .map(|frame| arena.frame_name_or_empty(frame))
                        .transpose()
                        .map_err(|e| format!("DoLights sector name: {e:?}"))?;
                    state.finish_main_lights(name, night, engine, visible)?;
                }
                Ok(())
            })?;
        Ok(lit)
    }
}
