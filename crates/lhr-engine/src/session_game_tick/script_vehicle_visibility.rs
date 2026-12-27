//! Immediate SETCITYTRAFFICVISIBLE over the session's active traffic.
//! The pool also contains unused and commandeered cars. Showing those would
//! respawn cars at their staging positions or take them back from a driver.
#![forbid(unsafe_code)]

use super::*;

impl MissionLoadSession {
    /// Traffic cars have their own visibility owner even in scenes with no
    /// pedestrian generator. This is the live Scipni flag, not VM telemetry.
    pub fn city_traffic_visible(&self) -> bool {
        !self.traffic_car_statics.scipni_vcil
    }

    pub(crate) fn visible_traffic_cars(&self) -> &[city_tick::ActiveTrafficCarState] {
        if self.city_traffic_visible() {
            &self.gameplay_tick.city_tick.traffic_cars
        } else {
            &[]
        }
    }
}

impl ScriptVehicleOwners<'_> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:6169-6172,
    // game/mission/game.cpp:2732-2738 and game/ai/C_person_traffic.cpp:699-709.
    // Preserve the order and failure prefix, including the early return
    // inside SetVisible when a repeated command only affects cars and rail.
    pub(in crate::mission_load_session) fn set_traffic_visible(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        visible: bool,
    ) -> Result<(), String> {
        if self.pedestrians.set_visible(visible)? {
            for ped in self.gameplay.city_tick.pedestrians.iter().rev() {
                arena
                    .set_frame_on(ped.frame, u32::from(visible))
                    .map_err(|e| format!("traffic pedestrian SetOn: {e:?}"))?;
                // Remove the host hit volume along with the frame. Retain the
                // same health and target slot across a cutscene, even if a
                // second command shoots or explodes in this very tick.
                let id = PEDESTRIAN_TARGET_ID_BASE.saturating_add(ped.frame.0);
                if let Some(target) = self.gameplay.combat_targets.iter_mut().find(|t| t.id == id) {
                    target.radius_m = if visible {
                        PEDESTRIAN_TARGET_RADIUS_M
                    } else {
                        0.0
                    };
                }
            }
        }

        // mafia-re 2a0d9f5 game/vehicles/C_trf_c.cpp:142-165. In the host
        // the typed active list is CityTickState::traffic_cars. Recheck
        // each pool binding before touching a frame or changing collisions.
        self.traffic.scipni_vcil = !visible;
        for i in (0..self.gameplay.city_tick.traffic_cars.len()).rev() {
            let active = &self.gameplay.city_tick.traffic_cars[i];
            let Some(elem) = self.traffic.v_elems_external.get(active.pool_index) else {
                continue;
            };
            let frame = active.frame;
            if !elem.active
                || elem.taken_over
                || elem.driver_out
                || elem.swapped
                || elem.frame != Some(frame)
                || elem.car != active.car_actor
            {
                continue;
            }
            let car = active.car_actor;
            if let Some(car) = car {
                if self.gameplay.in_car == Some(car) || live_frame(world, arena, car)? != frame {
                    continue;
                }
                if visible || game.night_mission() {
                    lights::set_main(world, game, car, visible)?;
                }
                self.switch_collisions(
                    world.car_mut(car).map_err(actor_error)?,
                    arena,
                    frame,
                    visible,
                )?;
            }
            arena
                .set_frame_on(frame, u32::from(visible))
                .map_err(|e| format!("traffic car SetOn: {e:?}"))?;
            arena
                .update_frame(frame)
                .map_err(|e| format!("traffic car Update: {e:?}"))?;
            if let Some(car) = car {
                // The host updates the car's visible lights for this one
                // millisecond call. Its road motion belongs to the city tick.
                lights::update_frames(world, arena, car, 1)?;
            }
        }
        self.railways.set_salina_v_kine(!visible);
        Ok(())
    }
}
