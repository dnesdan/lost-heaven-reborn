//! Ordered pipeline stages decomposed out of `MissionLoadSession::tick_gameplay_core`.
#![forbid(unsafe_code)]

use super::*;

pub(super) struct TickContext {
    pub(super) scene: Option<SceneKey>,
    pub(super) active_camera: Option<CameraKey>,
    pub(super) primary_sector: Option<FrameKey>,
    pub(super) player_actor: Option<ActorReferenceId>,
    pub(super) player_frame: Option<FrameKey>,
    pub(super) is_first_tick: bool,
}

pub(super) struct InteractStageOutput {
    pub(super) health_before_tick: i32,
    pub(super) car_transitioned: bool,
    pub(super) camera_cycled: bool,
    pub(super) orbit_moved: bool,
}

pub(super) struct LocomotionStageOutput {
    pub(super) player_pos: [f32; 3],
    pub(super) player_anim_ticked: bool,
    pub(super) drive_step: Option<VehicleDriveStepOutput>,
    pub(super) collision_impact: bool,
    pub(super) car_collision_res:
        Option<crate::mission_load_session::collision_response::VehicleCollisionResolution>,
}

pub(super) struct VehicleWorldStageOutput {
    pub(super) in_car_now: bool,
    pub(super) speed_kmh: f32,
    pub(super) rammed_police: bool,
    pub(super) hit_pedestrian_this_tick: bool,
    pub(super) police_response: pursuit::PoliceResponse,
}

pub(super) struct PlayerCombatStageOutput {
    pub(super) trigger_view: Option<([f32; 3], [f32; 3])>,
    pub(super) police_officers_alive_before: usize,
    pub(super) active_slot: usize,
    pub(super) shot_fired: bool,
    pub(super) melee_swung: bool,
    pub(super) attack_triggered: bool,
    pub(super) explosion_near: bool,
    pub(super) pending_shot: Option<gunshot::PlayerRound>,
}

/// Compute a bounded, NaN-safe sinusoidal camera sway offset for active
/// `CAMERA_SETSWING` (`m62.camera_swing`).
fn camera_swing_offset(swing: mission_script_tick::CameraSwingState) -> Option<[f32; 3]> {
    if !swing.enabled || !swing.amplitude.is_finite() || swing.amplitude <= 0.0 {
        return None;
    }
    let amp = (swing.amplitude * 0.35).clamp(0.0, 0.6);
    let phase = if swing.phase_rad.is_finite() {
        swing.phase_rad
    } else {
        0.0
    };
    let sw_x = flush_pc24(amp * phase.sin());
    let sw_y = flush_pc24(amp * 0.5 * (phase * 0.85).cos());
    if sw_x.is_finite() && sw_y.is_finite() {
        Some([sw_x, sw_y, 0.0])
    } else {
        None
    }
}

/// Returns `true` when `entity` is actively owned by a mission VM script
/// (`script_job`, `script_walking != 0`, `ESCRIPTF_JOB_RUNNING`, `ESCRIPTF_ANIM`,
/// or AI blocked).
///
/// `C_entity::GameInit` initializes `process_flags = ESCRIPTF_STOPPED` (`0x10`)
/// to indicate the entity is NOT running a script action, so `ESCRIPTF_STOPPED`
/// must never exclude a combatant from native AI.
pub(super) fn entity_is_vm_script_controlled(entity: &crate::entity_actor::EntityState) -> bool {
    let init = entity.game_init_state();
    let has_script_job = init.action_manager.script_job.is_some();
    let script_walking = init.script_walking != 0;
    let running_script_flag = (entity.script_flags()
        & (crate::ai_entity_core::ESCRIPTF_JOB_RUNNING | crate::ai_entity_core::ESCRIPTF_ANIM))
        != 0;
    let ai_blocked = entity.is_ai_blocked();
    has_script_job || script_walking || running_script_flag || ai_blocked
}

impl MissionLoadSession {
    /// Stage 1: live car/tram frame validation, `E` interaction, doors, vehicle
    /// controls (speed limiter, siren, blinkers), camera orbit/cycle, weapon
    /// selection, and active lockpick progression.
    pub(super) fn tick_stage_doors_and_interact(
        &mut self,
        ctx: &TickContext,
        dt_ms: u32,
        input: &GameplayInputState,
    ) -> Result<InteractStageOutput, String> {
        let primary_sector = ctx.primary_sector;
        let player_actor = ctx.player_actor;
        let player_frame = ctx.player_frame;
        // Ensure `in_car` still names a live car frame if one is stored.
        if let Some(car_actor) = self.gameplay_tick.in_car {
            if self.resolve_live_actor_frame(car_actor).is_none() {
                self.exit_car_for_restore(player_actor, player_frame, primary_sector)?;
            }
        }
        // Ensure `in_tram` still names a live tram/wagon frame if one is stored.
        if self.gameplay_tick.in_tram.is_some()
            && self
                .gameplay_tick
                .in_tram_frame
                .is_none_or(|tf| self.arena.frame(tf).is_err())
        {
            if let Some(pframe) = player_frame {
                let restore_parent = self
                    .gameplay_tick
                    .player_pre_tram_parent
                    .take()
                    .filter(|&p| self.arena.frame(p).is_ok())
                    .or(primary_sector);
                let _ = self.arena.link_frame(pframe, restore_parent, 0);
                let local = self.world_pos_to_frame_local(pframe, self.game_inline.player_pos());
                let _ = self.arena.set_frame_position(pframe, local);
                let _ = self.arena.set_frame_on(pframe, 1);
                let _ = self.arena.update_frame(pframe);
            }
            self.restore_tram_collisions()?;
            self.gameplay_tick.in_tram = None;
            self.gameplay_tick.in_tram_frame = None;
        }

        self.sync_driven_vehicle();
        let health_before_tick = self.gameplay_tick.combat.player_health;

        // Unified `E` interaction priority:
        // 1) Exit car/tram, 2) Pick up dropped weapon or use detector, 3) Toggle usable door,
        // 4) Board railway tram/wagon, 5) Board or lockpick nearest parked car.
        let mut car_transitioned = false;
        if input.enter_exit_car_pressed
            && (!self.gameplay_tick.race_driving()
                || self.gameplay_tick.vehicle_fire_warning_ms().is_some())
        {
            self.refresh_foot_sector()?;
            car_transitioned =
                self.handle_interact_pressed(player_actor, player_frame, primary_sector)?;
        }

        // Advance any active smooth door swings (`Opening` / `Closing`).
        self.tick_interactive_doors(dt_ms);
        self.clear_vehicle_contacts();
        self.finish_vehicle_hit_step()?;
        self.tick_watched_car(player_actor, dt_ms)?;

        // Handle authentic Mafia 1 speed limiter toggle (`F5`).
        if input.toggle_speed_limiter && self.player_controlled_car().is_some() {
            self.set_player_speed_limiter(!self.player_speed_limiter());
        }

        // Handle player-controlled police cruiser siren toggle (`KeyK`) and
        // manual vehicle turn signals (`KeyComma` / `KeyPeriod`).
        if let Some(car_actor) = self.player_controlled_car() {
            if input.siren_toggle_pressed && self.is_driven_car_police(car_actor) {
                self.gameplay_tick.player_police_siren_active =
                    !self.gameplay_tick.player_police_siren_active;
                let msg = if self.gameplay_tick.player_police_siren_active {
                    "SIRÉNA ZAPNUTA"
                } else {
                    "SIRÉNA VYPNUTA"
                };
                self.gameplay_tick.combat.set_toast(msg, 1800);
            }
            if input.turn_signal_delta != 0 {
                let req = input.turn_signal_delta.signum();
                let next = if self.gameplay_tick.player_turn_signal == req {
                    0
                } else {
                    req
                };
                self.gameplay_tick.player_turn_signal = next;
                let msg = match next {
                    -1 => "Levý blinkr",
                    1 => "Pravý blinkr",
                    _ => "Blinkry vypnuty",
                };
                self.gameplay_tick.combat.set_toast(msg, 1200);
                if self.vehicle_main_lights(car_actor).is_some() {
                    if let Some(loader) = self.loader.as_mut() {
                        let cmd = match next {
                            -1 => crate::original_program::ScriptCarLight::Left(
                                crate::original_program::ScriptLightMode::On,
                            ),
                            1 => crate::original_program::ScriptCarLight::Right(
                                crate::original_program::ScriptLightMode::On,
                            ),
                            _ => crate::original_program::ScriptCarLight::IndicatorsOff {
                                automatic: true,
                            },
                        };
                        let _ = script_vehicle::apply_script_car_light(
                            &mut loader.content.actors.world,
                            &mut self.game_inline,
                            &mut self.gameplay_tick,
                            car_actor,
                            cmd,
                        );
                    }
                }
            }
        } else {
            self.gameplay_tick.player_police_siren_active = false;
            self.gameplay_tick.player_turn_signal = 0;
        }

        // Handle camera mode cycling and free-look orbit deltas before movement
        // so WASD moves relative to the updated camera heading.
        let camera_cycled = input.camera_cycle_pressed;
        if camera_cycled {
            self.gameplay_tick.camera_distance_mode =
                (self.gameplay_tick.camera_distance_mode + 1) % 3;
        }
        let look_yaw = finite_or_zero(input.look_yaw_delta);
        let look_pitch = finite_or_zero(input.look_pitch_delta);
        let orbit_moved = look_yaw.abs() > 1e-6 || look_pitch.abs() > 1e-6;
        if orbit_moved {
            self.gameplay_tick.camera_yaw_offset =
                wrap_angle(self.gameplay_tick.camera_yaw_offset + look_yaw);
            self.gameplay_tick.camera_pitch = (self.gameplay_tick.camera_pitch + look_pitch)
                .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
        }

        // Handle weapon selection (`1`/`2`/`3`/`4`/`5`/`6`) and holster toggle (`Q`) before
        // locomotion so stance-specific orientation & animation select immediately.
        self.select_player_weapon(input)?;
        if input.cycle_weapon_delta != 0
            && self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
            && !self.gameplay_tick.combat.game_over
            && self.uses_host_weapons()
            && self
                .gameplay_tick
                .weapons
                .cycle_owned_weapon(input.cycle_weapon_delta)
                .is_some()
        {
            self.gameplay_tick.combat.reload_remaining_ms = 0;
            self.gameplay_tick.combat.fire_cooldown_ms = 0;
            if !self.gameplay_tick.weapons.active_has_scope() {
                self.gameplay_tick.sniper_scope_active = false;
            }
        }

        // Advance active vehicle lockpicking before locomotion (cancels on movement/jump/shoot).
        self.tick_lockpick(dt_ms, input, player_actor, player_frame, health_before_tick)?;
        Ok(InteractStageOutput {
            health_before_tick,
            car_transitioned,
            camera_cycled,
            orbit_moved,
        })
    }

    /// Stage 2: vehicle driving, tram riding, or on-foot locomotion plus water
    /// drowning detection.
    pub(super) fn tick_stage_locomotion(
        &mut self,
        ctx: &TickContext,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
    ) -> Result<LocomotionStageOutput, String> {
        let player_actor = ctx.player_actor;
        let player_frame = ctx.player_frame;
        // Locomotion & animation.
        let mut player_anim_ticked = false;
        let mut drive_step = None;
        let mut collision_impact = false;
        let mut car_collision_res = None;
        let player_pos = if let Some(car_actor) = self.gameplay_tick.in_car {
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.airborne = false;
            self.gameplay_tick.vertical_vel_mps = 0.0;
            let (pos, step_out, coll_res) = self.tick_driving_in_car(
                car_actor,
                player_actor,
                player_frame,
                dt_ms,
                dt_sec,
                input,
                &mut player_anim_ticked,
            )?;
            drive_step = step_out;
            if let Some(res) = coll_res {
                collision_impact = res.hit_wall
                    || res.hit_traffic
                    || res.hit_curb
                    || res.obstacle_closing_mps > 0.;
                car_collision_res = Some(res);
            }
            pos
        } else if let Some(tram_frame) = self.gameplay_tick.in_tram_frame {
            self.gameplay_tick.punctured_wheel_spark_positions.clear();
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.airborne = false;
            self.gameplay_tick.vertical_vel_mps = 0.0;
            self.tick_riding_in_tram(
                tram_frame,
                player_actor,
                player_frame,
                dt_ms,
                &mut player_anim_ticked,
            )?
        } else {
            self.gameplay_tick.punctured_wheel_spark_positions.clear();
            self.tick_on_foot_movement(
                player_actor,
                player_frame,
                dt_ms,
                dt_sec,
                input,
                &mut player_anim_ticked,
            )?
        };
        if self.gameplay_tick.lockpick.is_some() {
            self.gameplay_tick.crouching = false;
        }

        let in_car_now = self.gameplay_tick.in_car.is_some();
        // Broadcast sprinting footstep noise (`ARENA_SOUND_STEP`) to nearby native AI hostiles.
        if !in_car_now
            && self.gameplay_tick.in_tram.is_none()
            && self.gameplay_tick.player_moving
            && input.sprint_or_handbrake
            && !self.gameplay_tick.crouching
            && !self.gameplay_tick.airborne
            && !self.gameplay_tick.combat.game_over
        {
            let now_ms = self.gameplay_tick.elapsed_ms as u32;
            self.gameplay_tick
                .native_ai
                .record_player_sprint_step(player_pos, now_ms);
        }
        // Water drowning check (`MAT_WATER_DEATH` or submerging below `detected_water_plane_y`).
        if !self.gameplay_tick.combat.game_over
            && on_foot::check_water_drowning(
                &self.collision,
                player_pos,
                self.gameplay_tick.detected_water_plane_y,
                in_car_now,
            )
        {
            self.fire_player_wfall_event();
            self.trigger_water_drowning(in_car_now);
        }
        Ok(LocomotionStageOutput {
            player_pos,
            player_anim_ticked,
            drive_step,
            collision_impact,
            car_collision_res,
        })
    }

    /// Stage 3: spike strips, pedestrian hit-and-run, vehicle impact/crash
    /// damage, fuel/wheel sampling, weather/ballistics, and race/championship ticks.
    /// Returns `Ok(None)` when the championship finish screen opens this tick.
    pub(super) fn tick_stage_vehicle_and_world_weather(
        &mut self,
        dt_ms: u32,
        input: &GameplayInputState,
        loco: &LocomotionStageOutput,
    ) -> Result<Option<VehicleWorldStageOutput>, String> {
        let player_pos = loco.player_pos;
        let collision_impact = loco.collision_impact;
        let car_collision_res = loco.car_collision_res;
        let in_car_now = self.gameplay_tick.in_car.is_some();
        // Check crossing a deployed Tier 3 police roadblock `C_irenka` spike strip.
        if in_car_now
            && !self.gameplay_tick.combat.game_over
            && self
                .gameplay_tick
                .police
                .check_spike_strip_puncture(player_pos, self.gameplay_tick.car_speed_mps)
        {
            if let Some(car_actor) = self.gameplay_tick.in_car {
                if let Some(car_frame) = self.resolve_live_actor_frame(car_actor) {
                    self.puncture_vehicle_wheel(car_frame, 0);
                    self.puncture_vehicle_wheel(car_frame, 1);
                }
            }
            self.gameplay_tick.crash_shake_ms = self.gameplay_tick.crash_shake_ms.max(240);
            self.gameplay_tick.crash_shake_intensity =
                self.gameplay_tick.crash_shake_intensity.max(0.55);
            self.gameplay_tick
                .combat
                .set_toast("PŘEJETÍ HŘEBÍKOVÉHO PÁSU — PRORAŽENÉ PNEUMATIKY!", 3200);
        }

        // Check moving-vehicle pedestrian strike (hit-and-run detection + blood decal + panic).
        let mut hit_pedestrian_this_tick = false;
        if in_car_now
            && !self.gameplay_tick.combat.game_over
            && self.gameplay_tick.car_speed_mps.abs() > 2.2
        {
            let struck: Vec<(u32, [f32; 3])> = self
                .gameplay_tick
                .city_tick
                .pedestrians
                .iter()
                .filter(|ped| !ped.defeated && (ped.pos[1] - player_pos[1]).abs() <= 2.0)
                .filter(|ped| {
                    dist_xz_finite([player_pos[0], player_pos[2]], [ped.pos[0], ped.pos[2]])
                        .is_some_and(|d| d <= 2.05)
                })
                .map(|ped| (ped.frame.0, ped.pos))
                .collect();
            if !struck.is_empty() {
                hit_pedestrian_this_tick = true;
                let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                for &(ped_frame_id, ped_pos) in &struck {
                    city_tick::trigger_pedestrian_combat_reaction(
                        self,
                        &mut city_state,
                        ped_frame_id,
                        true,
                    );
                    city_state.trigger_pedestrian_panic(ped_pos, 22.0);
                }
                self.gameplay_tick.city_tick = city_state;
                for &(_, ped_pos) in &struck {
                    let blood_y = self.query_ground_height(ped_pos);
                    self.gameplay_tick.push_world_decal(
                        crate::session_world_fx::PersistentWorldDecal {
                            pos: [ped_pos[0], blood_y, ped_pos[2]],
                            yaw: self.gameplay_tick.player_yaw,
                            width: 0.78,
                            length: 0.92,
                            color: [0.42, 0.03, 0.03, 0.85],
                            age_ms: 0,
                            max_age_ms: 25_000,
                        },
                    );
                }
            }
        }

        // Classify the actual collision before its damage can disable the unit.
        let rammed_police = in_car_now && self.rammed_police(car_collision_res);
        if in_car_now {
            if let Some(res) = car_collision_res {
                if let Some(contact) = res.vehicle_contact {
                    self.apply_player_rival_ram(
                        contact.frame,
                        contact.point,
                        res.vehicle_normal_xz,
                        contact.speed_loss_mps,
                    );
                }
            }
            let prev_speed = finite_or_zero(self.gameplay_tick.prev_car_speed_mps).abs();
            let cur_speed = finite_or_zero(self.gameplay_tick.car_speed_mps).abs();
            // The speedometer loses the sign of a rebound. Count the
            // pair's measured loss once even if the car is now faster in reverse.
            let speed_drop = (prev_speed - cur_speed).max(car_collision_res.map_or(0.0, |r| {
                r.lateral_loss_mps
                    .max(r.obstacle_closing_mps)
                    .max(r.vehicle_contact.map_or(0., |hit| hit.speed_loss_mps))
            }));
            let braking_only =
                clamp01(input.backward) >= 0.5 || input.sprint_or_handbrake || input.handbrake;
            if speed_drop > 3.5
                && (collision_impact || !braking_only)
                && !self.gameplay_tick.player_vehicle_disabled()
            {
                let damage = (speed_drop * 3.2).clamp(4.0, 28.0);
                self.gameplay_tick
                    .combat
                    .apply_car_damage(damage, crate::combat_gameplay::CombatVehicle::Live);
                self.gameplay_tick.crash_shake_ms = 280;
                self.gameplay_tick.crash_shake_intensity = (speed_drop / 12.0).clamp(0.15, 1.0);
                self.gameplay_tick.crash_audio_intensity = self
                    .gameplay_tick
                    .crash_audio_intensity
                    .max((speed_drop / 12.0).clamp(0.2, 1.0));
                if damage >= 10.0 {
                    self.gameplay_tick.combat.set_toast("NÁRAZ!", 1200);
                }
                self.gameplay_tick
                    .city_tick
                    .trigger_pedestrian_panic(player_pos, 20.0);
                if let Some(car_actor) = self.gameplay_tick.in_car {
                    if let Some(car_frame) = self.resolve_live_actor_frame(car_actor) {
                        self.handle_vehicle_crash(car_frame, speed_drop, car_collision_res);
                    }
                }
            }
            // Only a reported contact reaches Was_Collision. A host crash
            // effect can also result from a sudden speed change alone.
            if collision_impact && speed_drop > 0.0 && !self.gameplay_tick.player_vehicle_disabled()
            {
                self.damage_vehicles_on_contact(
                    speed_drop,
                    car_collision_res.and_then(|impact| impact.vehicle_contact),
                )?;
            }
            self.gameplay_tick.prev_car_speed_mps = cur_speed;
        } else {
            self.gameplay_tick.prev_car_speed_mps = 0.0;
        }

        let speed_kmh = if in_car_now && self.gameplay_tick.car_speed_mps.is_finite() {
            self.gameplay_tick.car_speed_mps.abs() * 3.6
        } else {
            0.0
        };

        let police_response = self.prepare_police_response(rammed_police);
        self.sync_combat_targets();
        let engine_running = in_car_now
            && !self.player_is_passenger()
            && !self.gameplay_tick.player_vehicle_disabled();
        self.gameplay_tick
            .combat
            .step_fuel(dt_ms, engine_running, speed_kmh);
        if let (Some(actor), Some(loader)) = (self.gameplay_tick.in_car, self.loader.as_mut()) {
            let (car, services) = loader
                .content
                .actors
                .world
                .car_and_services_mut(actor)
                .map_err(|e| format!("driven car condition: {e:?}"))?;
            if car.game_init_entered() {
                car.publish_host_fuel(self.gameplay_tick.combat.car_fuel)?;
                car.sample_host_wheels(services, &mut self.arena, |bottom| {
                    host_wheel_touches_road(&self.collision, bottom)
                })?;
            }
        }
        let roof_probe_pos = [
            flush_pc24(player_pos[0]),
            flush_pc24(player_pos[1] + 1.5),
            flush_pc24(player_pos[2]),
        ];
        let under_roof =
            crate::session_world_fx::is_camera_under_roof(&self.collision, roof_probe_pos);
        let rain_visible_now = self.gameplay_tick.rain_effects_enabled && !under_roof;
        self.gameplay_tick
            .weather_particles
            .tick(dt_ms, in_car_now, speed_kmh, rain_visible_now);
        let script_weather = self.gameplay_tick.mission_scripts.script_weather;
        if script_weather.active {
            self.gameplay_tick.weather_particles.rain_scene = script_weather.on;
            if let Some(override_rain) = script_weather.rain_intensity_override {
                self.gameplay_tick.weather_particles.rain_intensity = if rain_visible_now {
                    override_rain.clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }
        }
        if under_roof {
            self.gameplay_tick.weather_particles.rain_intensity = 0.0;
        }
        self.gameplay_tick
            .mission_scripts
            .tick_console_toasts(dt_ms);
        if self.gameplay_tick.mission_scripts.car_damage_visible && in_car_now {
            if let Some(hud) = self.indicators.as_mut() {
                let health = self.gameplay_tick.combat.car_health;
                let dmg = if health.is_finite() {
                    (1.0 - (health / 100.0)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                hud.add_flags(crate::indicators::INDF_CAR_DAMAGE);
                hud.set_car_damage(dmg);
            }
        }
        self.gameplay_tick.ballistics_fx.tick(dt_ms);
        if self.gameplay_tick.race_grid.is_some() {
            self.tick_race_grid(dt_ms, player_pos)?;
        } else if self.gameplay_tick.championship.active {
            let race_speed_kmh = if self.gameplay_tick.championship.phase
                == crate::racing_championship::ChampionshipPhase::Racing
            {
                speed_kmh
            } else {
                0.0
            };
            self.gameplay_tick
                .championship
                .tick(dt_ms, player_pos, race_speed_kmh);
            self.sync_autodrom_from_championship();
        } else if self.gameplay_tick.autodrom_race.active {
            self.gameplay_tick
                .autodrom_race
                .tick(dt_ms, player_pos, speed_kmh);
        }
        // The finish tick itself can also be the last millisecond on a
        // vehicle's fuse. Results own the controls from this point onwards.
        if self.gameplay_tick.championship_results_open() {
            return Ok(None);
        }
        Ok(Some(VehicleWorldStageOutput {
            in_car_now,
            speed_kmh,
            rammed_police,
            hit_pedestrian_this_tick,
            police_response,
        }))
    }

    /// Stage 4a: player firearm/melee/throwable/unarmed combat, planned gunshot
    /// and strike delivery, thrown projectiles, vehicle explosions, and fire-zone DPS.
    pub(super) fn tick_stage_combat_and_explosions(
        &mut self,
        ctx: &TickContext,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
        interact: &InteractStageOutput,
        player_pos: [f32; 3],
        in_car_now: bool,
    ) -> Result<PlayerCombatStageOutput, String> {
        let active_camera = ctx.active_camera;
        let primary_sector = ctx.primary_sector;
        let player_actor = ctx.player_actor;
        let orbit_moved = interact.orbit_moved;
        let camera_cycled = interact.camera_cycled;
        let in_vehicle = in_car_now || self.gameplay_tick.in_tram.is_some();
        let unarmed_or_melee = !in_vehicle
            && (self.gameplay_tick.weapons.holstered
                || crate::combat_gameplay::is_melee_slot(self.gameplay_tick.weapons.active_slot));
        self.gameplay_tick
            .combat
            .set_melee_blocking(input.melee_block_held, unarmed_or_melee);
        let player_inventory::WeaponInput {
            fire_requested,
            reload_requested,
            can_fire_weapon,
            can_reload_weapon,
        } = self.player_weapon_input(input, in_vehicle, dt_ms)?;
        let active_slot = self.gameplay_tick.weapons.active_slot;
        let firearm_ready = fire_requested
            && can_fire_weapon
            && !self.gameplay_tick.combat.game_over
            && self.gameplay_tick.combat.reload_remaining_ms <= dt_ms
            && !(reload_requested && can_reload_weapon)
            && self.gameplay_tick.combat.fire_cooldown_ms <= dt_ms
            && !crate::combat_gameplay::is_melee_slot(active_slot)
            && !crate::combat_gameplay::is_throwable_slot(active_slot);
        // A combined turn and trigger press is one command. Present its
        // new orbit immediately and keep that exact view through the shot.
        // A stationary trigger uses the last visible, possibly still
        // smoothing view. Kickback must never affect its own shot.
        let trigger_view = if firearm_ready && (orbit_moved || camera_cycled) {
            let pose = self.tick_chase_camera(
                active_camera,
                primary_sector,
                player_pos,
                dt_sec,
                true,
                orbit_moved,
            )?;
            self.gameplay_tick.last_view = destruction::PlayerView::new(pose.0, pose.1);
            Some(pose)
        } else {
            None
        };

        let aim_yaw = if self.gameplay_tick.weapons.holstered {
            self.gameplay_tick.player_yaw
        } else {
            let orbit =
                wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset);
            if crate::combat_gameplay::is_melee_slot(active_slot)
                || crate::combat_gameplay::is_throwable_slot(active_slot)
            {
                orbit
            } else {
                self.gameplay_tick
                    .camera_ray()
                    .filter(|(_, dir)| dir[0].hypot(dir[2]) > 1e-4)
                    .map_or(orbit, |(_, dir)| dir[0].atan2(dir[2]))
            }
        };

        let police_officers_alive_before = self.gameplay_tick.police_officer_count();

        const CONE_HANDGUN_SMG_RAD: f32 = 18.0_f32 * (PI / 180.0);
        const CONE_MELEE_SHOTGUN_RAD: f32 = 32.0_f32 * (PI / 180.0);
        let active_item_id = self.gameplay_tick.weapons.active_item_id();
        let spec = crate::combat_gameplay::weapon_spec_for_item_id(active_item_id);
        let weapon_slot = spec.slot_index;
        let base_damage = spec.damage as f32;
        let range = spec.range_m;
        let cone_rad = match spec.kind {
            crate::combat_gameplay::MafiaWeaponKind::Shotgun
            | crate::combat_gameplay::MafiaWeaponKind::Melee => CONE_MELEE_SHOTGUN_RAD,
            _ => CONE_HANDGUN_SMG_RAD,
        };
        let host_close_range = spec.close_range;

        // The script hand can hold a different model in the same shortcut
        // family. Read its definition before committing a round or an event.
        let (range, base_damage, close_range) = if fire_requested && can_fire_weapon {
            self.player_hand_weapon()
                .filter(|weapon| weapon.is_firearm())
                .map_or((range, base_damage, host_close_range), |weapon| {
                    (weapon.range, weapon.power, weapon.is_close_range())
                })
        } else {
            (range, base_damage, false)
        };
        // step_combat immediately commits HP, kill credit and hit toasts.
        // With a live grid (or planned 3D multi-pellet firearm shot), leave its target
        // slice empty and apply exact 3D pellet hits cleanly after firing commits.
        let shot = firearm_ready
            .then(|| self.plan_player_gunshot(player_pos, aim_yaw, range, cone_rad))
            .transpose()?;
        // A stroke, like a shot, must select cover before combat can
        // commit a hit, a kill or an assisted hit on a chapter enemy.
        let strike = if fire_requested
            && self.gameplay_tick.combat.fire_cooldown_ms <= dt_ms
            && (self.gameplay_tick.weapons.holstered
                || crate::combat_gameplay::is_melee_slot(active_slot))
        {
            self.plan_player_strike(player_pos, aim_yaw, CONE_MELEE_SHOTGUN_RAD)?
        } else {
            None
        };
        let targets = &mut self.gameplay_tick.combat_targets;
        let candidates: &mut [_] = match &shot {
            Some(_) => &mut [],
            None if strike.is_some() => &mut [],
            None => targets.as_mut_slice(),
        };
        self.gameplay_tick
            .combat
            .set_active_weapon_item_id(active_item_id);
        let mut combat_out = self.gameplay_tick.combat.step_combat_for_item(
            dt_ms,
            [player_pos[0], player_pos[2]],
            aim_yaw,
            if in_car_now {
                crate::combat_gameplay::CombatVehicle::Live
            } else {
                crate::combat_gameplay::CombatVehicle::OnFoot
            },
            fire_requested,
            reload_requested,
            active_item_id,
            can_fire_weapon,
            can_reload_weapon,
            candidates,
            // Live shooters resolve aim, cover, ammunition and damage in their own actions.
            None,
        );
        if combat_out.reload_started {
            self.gameplay_tick.reload_started_this_tick = true;
        }
        self.apply_player_reload(&combat_out, input.fire_weapon)?;

        if combat_out.melee_swung && strike.is_none() {
            let _ = self.reconcile_standalone_hostile_hit(player_pos, &mut combat_out);
            let _ = self.reconcile_chapter_enemy_hit(
                player_pos,
                aim_yaw,
                weapon_slot,
                base_damage,
                range,
                cone_rad,
                &mut combat_out,
            );
        }
        let shot = shot.filter(|_| combat_out.shot_fired);
        let mut pending_shot = None;
        if let Some(shot) = shot {
            self.spend_player_round()?;
            if shot.pending.is_none() {
                self.apply_planned_gunshot_target_hits(
                    &shot,
                    active_item_id,
                    base_damage,
                    &mut combat_out,
                );
            }
            let round = gunshot::PlayerRound {
                shot,
                player_actor,
                player_pos,
                aim_yaw,
                active_slot,
                weapon_slot,
                active_item_id,
                base_damage,
                close_range,
            };
            if round.shot.pending.is_some() {
                pending_shot = Some(round);
            } else {
                self.finish_player_shot(round, None, &mut combat_out)?;
            }
        }
        let mut throw_triggered = false;
        if !in_vehicle {
            if let Some(throw_kind) = combat_out.throwable_thrown {
                let (sin_y, cos_y) = aim_yaw.sin_cos();
                let throw_origin = [
                    flush_pc24(player_pos[0] + cos_y * 0.25),
                    flush_pc24(player_pos[1] + 1.45),
                    flush_pc24(player_pos[2] - sin_y * 0.25),
                ];
                let throw_fwd = [sin_y, 0.0, cos_y];
                let throw_pitch = -finite_or_zero(self.gameplay_tick.camera_pitch);
                if self.gameplay_tick.grenade_explosions.throw_projectile(
                    throw_kind,
                    throw_origin,
                    throw_fwd,
                    throw_pitch,
                ) {
                    self.spend_player_throwable(throw_kind)?;
                    self.gameplay_tick.combat.melee_swing_ms = self
                        .gameplay_tick
                        .combat
                        .melee_swing_ms
                        .max(crate::combat_gameplay::MELEE_SWING_DURATION_MS);
                    throw_triggered = true;
                }
            }
        }
        self.present_combat_hit(&combat_out);
        let mut punch_swung = false;
        let mut melee_swung = combat_out.melee_swung || throw_triggered;
        if fire_requested
            && !throw_triggered
            && self.gameplay_tick.weapons.holstered
            && !self.gameplay_tick.combat.game_over
        {
            let collision = &self.collision;
            let tick = &mut self.gameplay_tick;
            let target_y_map = &tick.combat_target_y;
            let pedestrians = &tick.city_tick.pedestrians;
            let shooters = tick.hostile_ai.shooters();
            let mut punch_out = tick.combat.step_unarmed_punch_filtered(
                [player_pos[0], player_pos[2]],
                aim_yaw,
                if strike.is_some() {
                    &mut []
                } else {
                    &mut tick.combat_targets
                },
                |target| {
                    let target_y = target_y_map
                        .get(&target.id)
                        .copied()
                        .filter(|v| v.is_finite())
                        .or_else(|| {
                            if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE)
                                .contains(&target.id)
                            {
                                let fid = target.id - PEDESTRIAN_TARGET_ID_BASE;
                                pedestrians
                                    .iter()
                                    .find(|p| p.frame.0 == fid)
                                    .map(|p| p.pos[1])
                                    .filter(|v| v.is_finite())
                            } else if (HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END)
                                .contains(&target.id)
                            {
                                let sid = target.id - HOSTILE_AI_TARGET_ID_BASE;
                                shooters
                                    .iter()
                                    .find(|s| s.id == sid)
                                    .map(|s| s.pos[1])
                                    .filter(|v| v.is_finite())
                            } else {
                                None
                            }
                        });
                    if let Some(ty) = target_y {
                        if (ty - player_pos[1]).abs() > 2.2 {
                            return false;
                        }
                    }
                    has_static_line_of_sight_in_collision(collision, player_pos, target.pos_xz)
                },
            );
            punch_swung = punch_out.melee_swung;
            melee_swung |= punch_swung;

            if punch_swung && strike.is_none() {
                let _ = self.reconcile_standalone_hostile_hit(player_pos, &mut punch_out);
                let _ = self.reconcile_chapter_enemy_hit(
                    player_pos,
                    aim_yaw,
                    crate::combat_gameplay::SLOT_BASEBALL_BAT,
                    crate::combat_gameplay::MELEE_FIST_DAMAGE as f32,
                    crate::combat_gameplay::MELEE_FIST_RANGE_M,
                    CONE_MELEE_SHOTGUN_RAD,
                    &mut punch_out,
                );
            }

            if let Some(target_id) = punch_out.hit_target_id {
                self.gameplay_tick.crosshair_hit_flash_ms = 220;
                if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE).contains(&target_id) {
                    let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                    city_tick::trigger_pedestrian_combat_reaction(
                        self,
                        &mut city_state,
                        target_id - PEDESTRIAN_TARGET_ID_BASE,
                        punch_out.enemy_defeated,
                    );
                    self.gameplay_tick.city_tick = city_state;
                }
            }
        }
        if combat_out.shot_fired {
            self.record_player_firearm_shot_noise(player_pos);
            self.gameplay_tick
                .city_tick
                .trigger_pedestrian_panic(player_pos, 32.0);
        }
        let attack_triggered = combat_out.shot_fired || combat_out.melee_swung || punch_swung;
        if combat_out.melee_swung || punch_swung {
            let mut dynamic_hit = false;
            match strike {
                Some(destruction::StrikeContact::Cover { hit, direction }) => {
                    if let Some(impact) = hit.dynamic {
                        let player = player_actor.ok_or("lost player during strike")?;
                        let power = self.player_strike_power(player)?;
                        self.deliver_dynamic_impact(
                            impact,
                            human_target::Attack::Strike,
                            direction,
                            hit.point,
                            power,
                        )?;
                        dynamic_hit = true;
                    } else if let Some(vehicle) = hit.vehicle {
                        self.strike_vehicle(player_actor, vehicle, hit.point, aim_yaw)?;
                    }
                }
                Some(destruction::StrikeContact::Human(contact)) => {
                    let player = player_actor.ok_or("lost player during strike")?;
                    let power = self.player_strike_power(player)?;
                    self.commit_player_hit(
                        player,
                        contact,
                        human_damage::MissionHumanHit::Stroke { power },
                    )?;
                }
                None => {}
            }
            if !dynamic_hit {
                let (sin_y, cos_y) = aim_yaw.sin_cos();
                let strike_pos = [
                    flush_pc24(player_pos[0] + sin_y * 1.4),
                    flush_pc24(player_pos[1] + 0.9),
                    flush_pc24(player_pos[2] + cos_y * 1.4),
                ];
                let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                city_tick::apply_ambient_impact(self, &mut city_state, strike_pos, 2.2, 5.5);
                self.gameplay_tick.city_tick = city_state;
            }
        }

        // Tick thrown Molotovs, Frag Grenades, explosions, fire pools, and smoke trails.
        let mut explosion_events = self.tick_throwables(dt_ms, player_pos[1])?;
        // Vehicle damage appends wrecks whose player hit was already settled.
        let projectile_count = explosion_events.len();
        self.tick_vehicle_damage(dt_ms, player_pos, &mut explosion_events)?;
        let (projectiles, wrecks) = explosion_events.split_at(projectile_count);
        self.apply_gameplay_explosions(projectiles, wrecks, dt_ms)?;
        let mut explosion_near = self.take_script_blast_alert();
        for ev in explosion_events {
            self.gameplay_tick.recent_explosion_pos = Some(ev.pos);
            explosion_near |= self.apply_host_explosion_reactions(ev, player_pos);
        }

        // Apply ongoing Molotov fire-zone DPS each tick to mission targets & chapter hostiles.
        for fz in &self.gameplay_tick.grenade_explosions.fire_zones {
            if fz.remaining_ms == 0 || fz.damage_dps <= 0.0 || fz.radius_m <= 0.0 {
                continue;
            }
            let fire_dmg = fz.damage_dps * dt_sec;
            if self.gameplay_tick.campaign_chapter.active {
                let kills = self.gameplay_tick.campaign_chapter.apply_explosion_damage(
                    fz.pos,
                    fz.radius_m,
                    fire_dmg,
                );
                if kills > 0 {
                    self.gameplay_tick.combat.enemies_defeated = self
                        .gameplay_tick
                        .combat
                        .enemies_defeated
                        .saturating_add(kills as u32);
                }
            }
        }
        Ok(PlayerCombatStageOutput {
            trigger_view,
            police_officers_alive_before,
            active_slot,
            shot_fired: combat_out.shot_fired,
            melee_swung,
            attack_triggered,
            explosion_near,
            pending_shot,
        })
    }

    /// Stage 4b: mission/chapter hostile controllers, tactical enemy return-fire
    /// AI with strafe collision clamping, police pursuit/witness escalation,
    /// 3D hostile visual sync, and dropped weapon pickup collection.
    pub(super) fn tick_stage_hostiles_and_police(
        &mut self,
        ctx: &TickContext,
        dt_ms: u32,
        dt_sec: f32,
        interact: &InteractStageOutput,
        player_pos: [f32; 3],
        vw: &VehicleWorldStageOutput,
        combat: &PlayerCombatStageOutput,
    ) -> Result<(), String> {
        let attack_triggered = combat.attack_triggered;
        let police_response = vw.police_response;
        let health_before_tick = interact.health_before_tick;
        let police_officers_alive_before = combat.police_officers_alive_before;
        let in_car_now = vw.in_car_now;
        let speed_kmh = vw.speed_kmh;
        let shot_fired = combat.shot_fired;
        let explosion_near = combat.explosion_near;
        let rammed_police = vw.rammed_police;
        let hit_pedestrian_this_tick = vw.hit_pedestrian_this_tick;
        let primary_sector = ctx.primary_sector;
        let player_actor = ctx.player_actor;
        let player_frame = ctx.player_frame;
        if self.gameplay_tick.mise14_parnik.active {
            self.gameplay_tick
                .mise14_parnik
                .tick(dt_ms, player_pos, attack_triggered);
            if matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            ) {
                let g = self.gameplay_tick.mise14_parnik.councilman_xz;
                let hint_y = self
                    .gameplay_tick
                    .combat_target_y
                    .get(&(HOSTILE_AI_TARGET_ID_BASE + PARNIK_GUARD_HOSTILE_ID))
                    .copied()
                    .unwrap_or_else(|| finite_or_zero(player_pos[1]));
                let grounded_y = self.query_ground_height([g[0], hint_y, g[1]]);
                let pos = [g[0], grounded_y, g[1]];
                let _ = self
                    .gameplay_tick
                    .hostile_ai
                    .update_shooter_pos_only(PARNIK_GUARD_HOSTILE_ID, pos);
                self.gameplay_tick.combat_target_y.insert(
                    HOSTILE_AI_TARGET_ID_BASE + PARNIK_GUARD_HOSTILE_ID,
                    grounded_y,
                );
            } else {
                self.gameplay_tick
                    .hostile_ai
                    .remove_shooter(PARNIK_GUARD_HOSTILE_ID);
            }
        }

        // Tick universal campaign chapter controller and sync alive hostiles into `hostile_ai`
        // grounded onto real terrain Y via collision raycast (never copying `player_pos[1]`).
        if self.gameplay_tick.campaign_chapter.active {
            self.gameplay_tick.campaign_chapter.tick(dt_ms, player_pos);
            let enemy_count = self.gameplay_tick.campaign_chapter.enemy_count;
            for idx in 0..enemy_count {
                let enemy = self.gameplay_tick.campaign_chapter.enemies[idx];
                let id = (idx + 1) as u32;
                let target_id = CHAPTER_ENEMY_TARGET_ID_BASE + idx as u32;
                if enemy.alive {
                    let hp = enemy.hp.ceil().max(1.0) as i32;
                    let hint_y = self
                        .gameplay_tick
                        .combat_target_y
                        .get(&target_id)
                        .copied()
                        .unwrap_or_else(|| finite_or_zero(player_pos[1]));
                    let grounded_y =
                        self.query_ground_height([enemy.pos_xz[0], hint_y, enemy.pos_xz[1]]);
                    let pos = [enemy.pos_xz[0], grounded_y, enemy.pos_xz[1]];
                    self.gameplay_tick
                        .combat_target_y
                        .insert(target_id, grounded_y);
                    if !self
                        .gameplay_tick
                        .hostile_ai
                        .update_shooter_pos(id, pos, hp)
                    {
                        self.gameplay_tick.hostile_ai.register_shooter(
                            crate::combat_gameplay::HostileCombatant::new(id, pos, hp),
                        );
                    }
                } else {
                    self.gameplay_tick.hostile_ai.remove_shooter(id);
                    self.gameplay_tick.combat_target_y.remove(&target_id);
                }
            }
        }

        // Tick tactical hostile return-fire AI (`step_hostiles_tactical` with crouching,
        // magazine reloads, flanking, and real `TestLineV` LOS gating BEFORE firing).
        let police_may_fire = police_response == pursuit::PoliceResponse::Automatic
            && self.gameplay_tick.police.tier() == crate::police_pursuit::PoliceTier::Shootout;
        let visuals = &self.gameplay_tick.hostile_visuals;
        let ai = &self.gameplay_tick.hostile_ai;
        let previous_splash = (
            ai.blood_splash_ms.saturating_sub(dt_ms),
            ai.blood_splash_screen_xy,
        );
        // Snapshot shooter IDs of any police officers not currently permitted to open fire
        // (e.g. Tier 2 Arrest officers or officers without a visible 3D model) so tactical
        // LOS gating keeps them non-lethal without silencing adjacent non-police hostiles.
        let blocked_police_ids: BTreeSet<u32> = ai
            .shooters()
            .iter()
            .filter(|s| {
                pursuit::is_police_officer(s.id)
                    && (!police_may_fire || !pursuit::officer_present(&self.arena, visuals, s.id))
            })
            .map(|s| s.id)
            .collect();
        let pre_strafe_positions: Vec<(u32, [f32; 3])> =
            ai.shooters().iter().map(|s| (s.id, s.pos)).collect();
        let player_crouching = self.gameplay_tick.crouching;
        let cutscene_active = self.gameplay_tick.cutscene_host.is_playing()
            || self.gameplay_tick.mission_scripts.cutscene_playing_flag;
        // Strict VM script-job guard: never hijack scripted mission NPCs that own
        // an active `script_job`, are script-walking, have `ESCRIPTF_JOB_RUNNING`
        // or `ESCRIPTF_ANIM` set, or have AI blocked.
        let script_controlled_ids: BTreeSet<u32> = if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            self.gameplay_tick
                .hostile_visuals
                .iter()
                .filter_map(|binding| {
                    let actor = binding.actor?;
                    let entity = world.entity(actor).ok()?;
                    entity_is_vm_script_controlled(entity).then_some(binding.hostile_id)
                })
                .collect()
        } else {
            BTreeSet::new()
        };

        let mut hostile_events = Vec::new();
        let used_native = if self.gameplay_tick.combat.game_over {
            self.gameplay_tick.hostile_ai.blood_splash_ms = self
                .gameplay_tick
                .hostile_ai
                .blood_splash_ms
                .saturating_sub(dt_ms);
            true
        } else {
            let now_ms = self.gameplay_tick.elapsed_ms as u32;
            let active_spec = crate::combat_gameplay::weapon_spec_for_item_id(
                self.gameplay_tick.weapons.active_item_id(),
            );
            let native_input = native_ai::NativeAiTickInput {
                dt_ms,
                now_ms,
                player_pos,
                player_yaw: self.gameplay_tick.player_yaw,
                player_crouching,
                player_aiming: !self.gameplay_tick.weapons.holstered
                    && !in_car_now
                    && self.gameplay_tick.in_tram.is_none(),
                player_weapon_range_m: active_spec.range_m,
                player_weapon_spread: active_spec.spread_rad,
                player_alive: true,
                cutscene_active,
            };
            let segments = &self.ai_manager.segments;
            let collision = &self.collision;
            let gt = &mut self.gameplay_tick;
            gt.native_ai
                .nav_cache
                .ensure_initialized(self.navigation.web_path(), segments);
            gt.native_ai
                .nav_cache
                .apply_blocked_web_nodes(&gt.mission_scripts.blocked_web_nodes);
            gt.native_ai.step_hostiles_native_ai_with_collision(
                &native_input,
                self.navigation.web_path(),
                segments,
                collision,
                &mut gt.hostile_ai,
                &mut hostile_events,
                |shooter_id| script_controlled_ids.contains(&shooter_id),
                |shooter_id| !pursuit::is_patrol_officer(shooter_id),
                |shooter_id| !blocked_police_ids.contains(&shooter_id),
                |cur_pos, desired_pos| {
                    let res = super::super::collision_response::resolve_on_foot_move(
                        collision,
                        cur_pos,
                        desired_pos,
                        super::super::collision_response::PLAYER_COLLISION_RADIUS_M,
                    );
                    if collision.loaded_level() {
                        match on_foot::query_ground_hit_y_and_material(
                            collision,
                            [res.pos[0], cur_pos[1], res.pos[2]],
                        ) {
                            Some((_, Some(mat)))
                                if i32::from(mat) == crate::car_actor_methods::MAT_WATER_DEATH =>
                            {
                                cur_pos
                            }
                            Some((ground_y, _)) if (cur_pos[1] - ground_y) > 1.0 => cur_pos,
                            None => cur_pos,
                            _ => res.pos,
                        }
                    } else {
                        res.pos
                    }
                },
            )
        };

        if !used_native {
            if cutscene_active {
                self.gameplay_tick.hostile_ai.blood_splash_ms = self
                    .gameplay_tick
                    .hostile_ai
                    .blood_splash_ms
                    .saturating_sub(dt_ms);
            } else {
                // Snapshot VM-scripted combatants so the fallback tactical loop
                // never fires, strafes, or mutates cover/alert state on them.
                let saved_script_controlled: Vec<crate::combat_gameplay::HostileCombatant> =
                    if script_controlled_ids.is_empty() {
                        Vec::new()
                    } else {
                        self.gameplay_tick
                            .hostile_ai
                            .shooters()
                            .iter()
                            .copied()
                            .filter(|s| script_controlled_ids.contains(&s.id))
                            .collect()
                    };
                let collision = &self.collision;
                hostile_events = self.gameplay_tick.hostile_ai.step_hostiles_tactical_by_id(
                    dt_ms,
                    player_pos,
                    player_crouching,
                    |shooter_id, muzzle, target| {
                        if blocked_police_ids.contains(&shooter_id)
                            || script_controlled_ids.contains(&shooter_id)
                        {
                            return false;
                        }
                        raycast_static_fraction_in_collision(
                            collision,
                            muzzle,
                            target,
                            crate::collision_queries::COLF2_SEE_THROUGH,
                        )
                        .is_none_or(|f| f >= 0.99)
                    },
                );
                for saved in saved_script_controlled {
                    if let Some(shooter) = self
                        .gameplay_tick
                        .hostile_ai
                        .shooters_mut()
                        .iter_mut()
                        .find(|s| s.id == saved.id)
                    {
                        *shooter = saved;
                    }
                }
                // Collision-clamp lateral strafing offsets produced by `step_hostiles_tactical_by_id`
                // via `resolve_session_npc_move` + steep drop-off check so hostiles never strafe
                // through walls or walk off rooftops/ledges, flipping strafe direction when blocked.
                // Police-managed dismounted patrol officers are pinned here because `update_police_response`
                // owns their single movement step per tick.
                if !pre_strafe_positions.is_empty() {
                    let mut clamped_moves: Vec<(u32, [f32; 3], bool)> = Vec::new();
                    for shooter in self.gameplay_tick.hostile_ai.shooters() {
                        if script_controlled_ids.contains(&shooter.id) {
                            continue;
                        }
                        let Some(&(_, old_pos)) = pre_strafe_positions
                            .iter()
                            .find(|&&(id, _)| id == shooter.id)
                        else {
                            continue;
                        };
                        if pursuit::is_patrol_officer(shooter.id) {
                            if shooter.pos != old_pos {
                                clamped_moves.push((shooter.id, old_pos, false));
                            }
                            continue;
                        }
                        let desired = shooter.pos;
                        let step_xz = (desired[0] - old_pos[0]).hypot(desired[2] - old_pos[2]);
                        if !step_xz.is_finite() || step_xz < 1e-5 {
                            continue;
                        }
                        let res = self.resolve_session_npc_move(old_pos, desired);
                        let drop_blocked = if self.collision.loaded_level() {
                            match on_foot::query_ground_hit_y_and_material(
                                &self.collision,
                                [res.pos[0], old_pos[1], res.pos[2]],
                            ) {
                                Some((_, Some(mat)))
                                    if i32::from(mat)
                                        == crate::car_actor_methods::MAT_WATER_DEATH =>
                                {
                                    true
                                }
                                Some((ground_y, _)) => (old_pos[1] - ground_y) > 1.0,
                                None => true,
                            }
                        } else {
                            false
                        };
                        let (final_pos, blocked) = if drop_blocked {
                            (old_pos, true)
                        } else {
                            let moved_xz = (res.pos[0] - old_pos[0]).hypot(res.pos[2] - old_pos[2]);
                            let blocked = res.hit_wall || res.hit_step || moved_xz < step_xz * 0.5;
                            (res.pos, blocked)
                        };
                        clamped_moves.push((shooter.id, final_pos, blocked));
                    }
                    for (sid, final_pos, blocked) in clamped_moves {
                        if let Some(shooter) = self
                            .gameplay_tick
                            .hostile_ai
                            .shooters_mut()
                            .iter_mut()
                            .find(|s| s.id == sid)
                        {
                            shooter.pos = final_pos;
                            if blocked {
                                shooter.tactical_strafe_dir = if shooter.tactical_strafe_dir >= 0.0
                                {
                                    -1.0
                                } else {
                                    1.0
                                };
                            }
                        }
                    }
                }
            }
        }
        let mut cover_cars = None;
        let mut player_hit = false;
        for ev in hostile_events {
            // `step_hostiles_tactical` already supplies real muzzle and crouch-adjusted aim Y.
            let shooter_muzzle = flush_vec3(ev.shooter_pos);
            let target_torso = flush_vec3(ev.target_pos);
            self.gameplay_tick
                .city_tick
                .trigger_pedestrian_panic(shooter_muzzle, 28.0);
            let cars = cover_cars.get_or_insert_with(|| self.live_vehicle_frames());
            let cover = self.checked_shot_obstruction(cars, shooter_muzzle, target_torso)?;
            let end = cover.map_or(target_torso, |hit| hit.point);
            self.gameplay_tick
                .ballistics_fx
                .spawn_enemy_tracer(shooter_muzzle, end);
            if ev.hit_player && ev.damage.is_finite() && ev.damage > 0.0 {
                if let Some(hit) = cover {
                    if let Some(impact) = hit.dynamic {
                        self.deliver_dynamic_impact(
                            impact,
                            human_target::Attack::Bullet,
                            crate::native_transform::vector_sub(target_torso, shooter_muzzle),
                            end,
                            ev.damage,
                        )?;
                    } else if let Some(frame) = hit.vehicle {
                        self.damage_vehicle_on_shot(frame, shooter_muzzle, end, ev.damage)?;
                    }
                    continue;
                }
                let dmg = ev.damage.round().max(1.0) as i32;
                if !self.damage_host_player(dmg)? {
                    continue;
                }
                player_hit = true;
                self.gameplay_tick.combat.blood_splash_ms =
                    self.gameplay_tick.combat.blood_splash_ms.max(360);
                self.gameplay_tick.combat.damage_flash_ms =
                    self.gameplay_tick.combat.damage_flash_ms.max(220);
                let blood_y = self.query_ground_height(player_pos);
                self.gameplay_tick.push_world_decal(
                    crate::session_world_fx::PersistentWorldDecal {
                        pos: [player_pos[0], blood_y, player_pos[2]],
                        yaw: self.gameplay_tick.player_yaw,
                        width: 0.48,
                        length: 0.56,
                        color: [0.42, 0.03, 0.03, 0.80],
                        age_ms: 0,
                        max_age_ms: 20_000,
                    },
                );
                if self.gameplay_tick.combat.game_over {
                    let facing = direction_from_yaw(self.gameplay_tick.player_yaw);
                    let to_shooter = [
                        shooter_muzzle[0] - player_pos[0],
                        0.0,
                        shooter_muzzle[2] - player_pos[2],
                    ];
                    let from_front = facing[0] * to_shooter[0] + facing[2] * to_shooter[2] >= 0.0;
                    self.gameplay_tick.player_death_anim_code =
                        Some(crate::human_anim_blender::death_anim_id_for_hit(
                            crate::combat_gameplay::HitZone::Body,
                            self.gameplay_tick.crouching,
                            from_front,
                        ));
                }
                if self.gameplay_tick.lockpick.is_some() {
                    self.cancel_lockpick();
                }
            }
        }

        if !player_hit {
            let ai = &mut self.gameplay_tick.hostile_ai;
            (ai.blood_splash_ms, ai.blood_splash_screen_xy) = previous_splash;
        }

        // Cancel active lockpick whenever any combat/hostile source damaged Tommy this tick.
        if self.gameplay_tick.lockpick.is_some()
            && self.gameplay_tick.combat.player_health < health_before_tick
        {
            self.cancel_lockpick();
        }

        // Contact from an occupied cruiser affects evasion. Witnessed speeding tickets,
        // hit-and-run escalation, cash-guarded `$20` fine deductions, and officer-only
        // Tier 2 arrest proximity all route cleanly through `tick_with_witness_and_patrol`
        // (so unoccupied parked police cruisers never advance arrest bars).
        let killed_officer =
            self.gameplay_tick.police_officer_count() < police_officers_alive_before;
        let nearest_officer_dist_m = self.nearest_police_officer(player_pos);
        let patrol_distance_m = self.nearest_patrol_car(player_pos);
        let ambient_cruiser_dist_m = self.nearest_ambient_police_cruiser(player_pos);
        let nearest_witness_dist_m = nearest_officer_dist_m
            .into_iter()
            .chain(patrol_distance_m)
            .chain(ambient_cruiser_dist_m)
            .reduce(f32::min);
        let effective_police_speed_kmh = if in_car_now {
            speed_kmh
        } else {
            self.game_inline.player_speed().abs() * 3.6
        };
        let police_input = crate::police_pursuit::PolicePursuitInput {
            dt_ms,
            enabled: !self.gameplay_tick.combat.game_over,
            in_car: in_car_now,
            speed_kmh: effective_police_speed_kmh,
            player_pos,
            fired_weapon: shot_fired,
            explosion_near,
            rammed_police,
            killed_officer,
            nearest_officer_dist_m,
            cash_usd: self.gameplay_tick.freeride_economy.cash_usd,
        };
        let police_ev = if police_response == pursuit::PoliceResponse::Automatic {
            self.gameplay_tick.police.tick_with_witness_and_patrol(
                police_input,
                patrol_distance_m,
                nearest_witness_dist_m,
                hit_pedestrian_this_tick,
            )
        } else {
            police_response.tick(
                &mut self.gameplay_tick.police,
                police_input,
                patrol_distance_m,
            )
        };
        if police_ev.fine_paid {
            self.gameplay_tick
                .freeride_economy
                .record_police_fine(police_ev.fine_deducted_usd, police_ev.toast);
        } else if let Some(toast) = police_ev.toast {
            // Suppress redundant status_toast when `police_prompt` already displays
            // the active police escalation banner; evasion/clear messages still surface.
            if police_ev.escalated_to.is_none() && self.gameplay_tick.police.prompt() != Some(toast)
            {
                self.gameplay_tick.freeride_economy.set_toast(toast, 2800);
            }
        }
        if police_ev.busted {
            self.gameplay_tick.combat.game_over = true;
            self.gameplay_tick
                .combat
                .set_toast("ZATČEN! Stiskni R pro opakování.", 4000);
        }
        if police_ev.spawn_roadblock_requested {
            self.spawn_police_roadblock(primary_sector, player_pos);
        }
        // Unified single-move-per-tick patrol controller (handles both direct pursuit
        // and cached `WebPath` corner routing for obstructed dismounted officers).
        self.update_police_response(player_pos, dt_ms);
        self.gameplay_tick.police_alert = self.gameplay_tick.police.alert_kind();
        self.gameplay_tick.police_progress = self.gameplay_tick.police.progress();

        // Sync and animate real 3D skinned hostile NPCs & spawn dropped weapons on defeat.
        self.sync_and_tick_hostile_visuals(
            primary_sector,
            player_actor,
            player_frame,
            player_pos,
            dt_ms,
        )?;

        // Rotate and auto-collect dropped 3D weapon pickups on walk-over.
        self.tick_dropped_weapons(player_pos, dt_sec);
        Ok(())
    }

    /// Stage 5: gas station pumpers and refueling, Lucas Bertone workshop, city
    /// service prompts, wall medkits, sniper scope FOV, equipped weapon mesh,
    /// and engine damage smoke telemetry.
    pub(super) fn tick_stage_world_fx_and_services(
        &mut self,
        ctx: &TickContext,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
        player_pos: [f32; 3],
        vw: &VehicleWorldStageOutput,
        combat: &PlayerCombatStageOutput,
        player_anim_ticked: &mut bool,
    ) -> Result<(), String> {
        let active_camera = ctx.active_camera;
        let player_frame = ctx.player_frame;
        let in_car_now = vw.in_car_now;
        let in_vehicle = in_car_now || self.gameplay_tick.in_tram.is_some();
        let speed_kmh = vw.speed_kmh;
        let melee_swung = combat.melee_swung;
        let active_slot = combat.active_slot;
        // Tick nearby `C_pumper` gas station attendants so they orient toward Tommy's car.
        self.tick_pumper_attendants(player_pos);

        // Gas station refueling (`C_pumper` + retail Lost Heaven gas stations).
        if in_car_now && speed_kmh < 6.0 && !self.gameplay_tick.combat.game_over {
            let extra_pumps = self.collect_live_pumper_positions();
            if let Some(prox) = crate::city_services::nearest_gas_station(player_pos, &extra_pumps)
            {
                if self.gameplay_tick.combat.car_fuel < 0.99 {
                    if input.use_medkit_pressed {
                        let outcome = crate::city_services::try_refuel_vehicle(
                            &mut self.gameplay_tick.combat.car_fuel,
                            &mut self.gameplay_tick.freeride_economy.cash_usd,
                            self.gameplay_tick.freeride_economy.active,
                        );
                        self.gameplay_tick
                            .freeride_economy
                            .set_toast(outcome.toast, 2800);
                        if outcome.refueled {
                            if let (Some(actor), Some(loader)) =
                                (self.gameplay_tick.in_car, self.loader.as_mut())
                            {
                                if let Ok((car, _)) =
                                    loader.content.actors.world.car_and_services_mut(actor)
                                {
                                    if car.game_init_entered() {
                                        let _ = car
                                            .publish_host_fuel(self.gameplay_tick.combat.car_fuel);
                                    }
                                }
                            }
                        } else {
                            let price_tag = if self.gameplay_tick.freeride_economy.active {
                                format!("${}", crate::city_services::GAS_REFUEL_COST_USD)
                            } else {
                                "ZDARMA".to_string()
                            };
                            self.gameplay_tick.city_service_prompt = Some(format!(
                                "[G] Natankovat plnou nádrž ({price_tag}) — {}",
                                prox.name
                            ));
                        }
                    } else {
                        let price_tag = if self.gameplay_tick.freeride_economy.active {
                            format!("${}", crate::city_services::GAS_REFUEL_COST_USD)
                        } else {
                            "ZDARMA".to_string()
                        };
                        self.gameplay_tick.city_service_prompt = Some(format!(
                            "[G] Natankovat plnou nádrž ({price_tag}) — {}",
                            prox.name
                        ));
                    }
                } else if !extra_pumps.is_empty() {
                    self.gameplay_tick.city_service_prompt = Some(format!(
                        "Obsluha čerpací stanice: Nádrž je plná ({})",
                        prox.name
                    ));
                }
            }
        }
        // Lucas Bertone's Workshop interaction (`G`) under Giuliano Bridge.
        if !self.gameplay_tick.combat.game_over
            && crate::city_services::is_near_lucas_bertone(player_pos)
            && input.use_medkit_pressed
        {
            let hint = crate::city_services::lucas_bertone_service_hint(
                self.gameplay_tick.salieri_garage.stored_cars.len(),
            );
            self.gameplay_tick.combat.set_toast(hint, 3600);
        }
        if self.gameplay_tick.city_service_prompt.is_none() && !self.gameplay_tick.combat.game_over
        {
            if let Some(prox) = crate::city_services::nearest_city_service_prompt(player_pos) {
                self.gameplay_tick.city_service_prompt = Some(prox.prompt_text.to_string());
            }
        }

        // Handle wall Medkit heal (`G`). Only consume a one-use Medkit when Tommy
        // actually needs healing (`player_health < player_max_health`).
        if !in_car_now
            && input.use_medkit_pressed
            && !self.gameplay_tick.combat.game_over
            && self.gameplay_tick.combat.player_health < self.gameplay_tick.combat.player_max_health
            && self
                .gameplay_tick
                .campaign_chapter
                .try_use_medkit(player_pos)
        {
            let healed = self.heal_host_player(50)?;
            if healed > 0 {
                self.gameplay_tick.hostile_ai.blood_splash_ms = 0;
                self.gameplay_tick
                    .combat
                    .set_toast(format!("LÉKÁRNIČKA (+{healed} HP)"), 2200);
            }
        }

        // Optical sniper scope (`ITEMF_SCOPE` / Mosin-Nagant `id=14`):
        // Toggle with `Z` while on foot with a scoped rifle drawn; auto-disable
        // when entering a vehicle, holstering, switching away, during cutscenes,
        // when controls are locked, or on game over.
        let controls_locked = self.player_controls_locked().unwrap_or(false);
        let scope_eligible = !in_vehicle
            && !self.gameplay_tick.weapons.holstered
            && self.gameplay_tick.weapons.active_has_scope()
            && !self.gameplay_tick.combat.game_over
            && !self.gameplay_tick.cutscene_host.is_playing()
            && !self.gameplay_tick.mission_scripts.cutscene_playing_flag
            && !controls_locked;
        if input.toggle_sniper_scope_pressed && scope_eligible {
            self.gameplay_tick.sniper_scope_active = !self.gameplay_tick.sniper_scope_active;
        }
        if !scope_eligible {
            self.gameplay_tick.sniper_scope_active = false;
        }
        if self.gameplay_tick.sniper_scope_active {
            if let Some(cam) = active_camera {
                if let Some((saved_cam, saved_fov)) = self.gameplay_tick.sniper_saved_fov {
                    if saved_cam != cam {
                        let _ = self.arena.camera_set_fov(saved_cam, saved_fov);
                        self.gameplay_tick.sniper_saved_fov = None;
                    }
                }
                if self.gameplay_tick.sniper_saved_fov.is_none() {
                    let prev_fov = self
                        .arena
                        .camera_fov(cam)
                        .ok()
                        .flatten()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .unwrap_or(60.0_f32.to_radians());
                    self.gameplay_tick.sniper_saved_fov = Some((cam, prev_fov));
                }
                let _ = self
                    .arena
                    .camera_set_fov(cam, crate::player_actor::SNIPER_CAMERA_FOV);
            } else if let Some((saved_cam, saved_fov)) = self.gameplay_tick.sniper_saved_fov.take()
            {
                let _ = self.arena.camera_set_fov(saved_cam, saved_fov);
            }
        } else if let Some((saved_cam, saved_fov)) = self.gameplay_tick.sniper_saved_fov.take() {
            let _ = self.arena.camera_set_fov(saved_cam, saved_fov);
        }
        if melee_swung && !in_vehicle {
            if let Some(pframe) = player_frame {
                let swing_key =
                    HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::MeleeSwing);
                if self.apply_player_blended_animation(pframe, swing_key, 0, 0.0, false)? {
                    *player_anim_ticked = true;
                }
            }
        } else if !in_vehicle
            && !self.gameplay_tick.combat.game_over
            && !self.gameplay_tick.airborne
            && self.gameplay_tick.lockpick.is_none()
            && self.player_carry_action().is_none()
            && !self.gameplay_tick.weapons.holstered
        {
            let stance = crate::human_anim_blender::weapon_stance_for_item(
                self.gameplay_tick.weapons.active_item_id(),
                false,
            );
            if stance != HumanWeaponStance::Unarmed {
                let crouched = self.gameplay_tick.crouching;
                let combat_anim = if self.gameplay_tick.reload_started_this_tick
                    && self.gameplay_tick.combat.is_reloading()
                {
                    // Reuse Stage 2's locomotion key so `effective_player_anim_key`
                    // maps it to the weapon's reload clip without key-churn on tick 2.
                    Some(self.desired_player_anim_key(
                        input,
                        false,
                        self.gameplay_tick.player_moving,
                    ))
                } else if combat.shot_fired && !self.gameplay_tick.player_moving {
                    Some(HumanAnimKey::new_crouched(
                        stance,
                        HumanLocomotionKind::Firing,
                        crouched,
                    ))
                } else {
                    None
                };
                if let (Some(anim_key), Some(pframe)) = (combat_anim, player_frame) {
                    let anim_dt = if *player_anim_ticked { 0 } else { dt_ms };
                    if self.apply_player_blended_animation(pframe, anim_key, anim_dt, 0.0, false)? {
                        *player_anim_ticked = true;
                    }
                }
            }
        }
        let colt_shot_fired =
            combat.shot_fired && active_slot == crate::combat_gameplay::SLOT_COLT_1911;
        self.sync_equipped_weapon_mesh(player_frame, dt_ms, colt_shot_fired)?;
        self.drain_pending_human_model_swaps();

        // Smoothly update engine damage smoke telemetry when vehicle hull drops below 45%.
        let target_smoke = if in_car_now
            && !self.gameplay_tick.player_vehicle_disabled()
            && self.gameplay_tick.combat.car_health.is_finite()
            && self.gameplay_tick.combat.car_health < 45.0
        {
            ((45.0 - self.gameplay_tick.combat.car_health) / 45.0).clamp(0.20, 0.85)
        } else {
            0.0
        };
        let cur_smoke = clamp01(self.gameplay_tick.engine_smoke_alpha);
        let smoke_blend = (1.0 - (-6.0 * dt_sec).exp()).clamp(0.0, 1.0);
        let next_smoke = cur_smoke + (target_smoke - cur_smoke) * smoke_blend;
        self.gameplay_tick.engine_smoke_alpha = if next_smoke.is_finite() && next_smoke >= 1e-4 {
            next_smoke.clamp(0.0, 0.85)
        } else {
            0.0
        };
        Ok(())
    }

    /// Drain queued `HUMAN_CHANGEMODEL` (`128`) requests from `pending_m59`
    /// and load the requested `.4ds` / `.i3d` model onto the actor's model
    /// frame via `self.caches.open_static_model`. Missing assets in synthetic
    /// fixtures are ignored cleanly without interrupting the model cache or
    /// leaking arena resources.
    fn drain_pending_human_model_swaps(&mut self) {
        let swaps = std::mem::take(
            &mut self
                .gameplay_tick
                .mission_scripts
                .pending_m59
                .pending_human_model_swaps,
        );
        if swaps.is_empty()
            || self
                .caches
                .is_interrupted(crate::mission_resources::MissionCacheKind::Model)
        {
            return;
        }
        let model_dirs = self
            .caches
            .directory_bytes(crate::mission_resources::MissionCacheKind::Model)
            .unwrap_or_default();
        for (actor_identity, raw_name) in swaps {
            let trimmed = raw_name.trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
            if trimmed.is_empty() || !trimmed.is_ascii() {
                continue;
            }
            let actor = self.loader.as_ref().and_then(|loader| {
                let world = &loader.content.actors.world;
                world.owned_actor_references().find(|a| {
                    a.identity() == actor_identity && world.phase(*a) == Ok(ActorPhase::Ready)
                })
            });
            let Some(actor) = actor else {
                continue;
            };
            let Some(frame_key) = self.resolve_live_actor_frame(actor) else {
                continue;
            };
            let model_key = ModelKey(frame_key);
            if self.arena.model(model_key).is_err() {
                continue;
            }
            let open_name = weapon_open_input_name(trimmed);
            let disk_name = if open_name.len() >= 4
                && open_name[open_name.len() - 4..].eq_ignore_ascii_case(".i3d")
            {
                format!("{}.4ds", &open_name[..open_name.len() - 4])
            } else {
                open_name.clone()
            };
            let asset_exists_in_dirs = model_dirs.iter().any(|dir| {
                let Ok(dir_str) = std::str::from_utf8(dir) else {
                    return false;
                };
                let normalized_dir = dir_str.replace('\\', "/");
                let candidate = format!("{normalized_dir}{disk_name}");
                self.installation
                    .read_optional(&candidate)
                    .ok()
                    .flatten()
                    .is_some()
            });
            let cached_entries = self
                .caches
                .len(crate::mission_resources::MissionCacheKind::Model);
            if !asset_exists_in_dirs && cached_entries == 0 {
                continue;
            }
            match self.caches.open_static_model(
                &mut self.arena,
                &self.installation,
                model_key,
                open_name.as_bytes(),
                &mut self.cache_memory,
            ) {
                Ok(0) => {
                    let _ = self.arena.update_frame(frame_key);
                }
                Ok(_) | Err(_) => {
                    if self
                        .caches
                        .is_interrupted(crate::mission_resources::MissionCacheKind::Model)
                    {
                        break;
                    }
                }
            }
        }
    }

    /// Stage 6: chase/orbit camera placement, cutscene host, glass shards,
    /// lip-sync morphs, rmorf/debris ticks, and live HUD synchronization.
    pub(super) fn tick_stage_camera_and_sync(
        &mut self,
        ctx: &TickContext,
        dt_ms: u32,
        dt_sec: f32,
        interact: &InteractStageOutput,
        loco: LocomotionStageOutput,
        combat: PlayerCombatStageOutput,
    ) -> Result<CoreTickOutput, String> {
        let scene = ctx.scene;
        let active_camera = ctx.active_camera;
        let primary_sector = ctx.primary_sector;
        let is_first_tick = ctx.is_first_tick;
        let car_transitioned = interact.car_transitioned;
        let camera_cycled = interact.camera_cycled;
        let orbit_moved = interact.orbit_moved;
        let player_pos = loco.player_pos;
        let player_anim_ticked = loco.player_anim_ticked;
        let drive_step = loco.drive_step;
        let trigger_view = combat.trigger_view;
        let shot_fired = combat.shot_fired;
        let pending_shot = combat.pending_shot;
        // Live chase / orbit camera placement.
        let snap_camera = is_first_tick
            || self.gameplay_tick.last_view.is_none()
            || self.gameplay_tick.tick_count == 1
            || car_transitioned
            || camera_cycled;
        let (camera_pos, camera_target) = match trigger_view {
            Some((mut pos, mut target)) => {
                if let Some(offset) =
                    camera_swing_offset(self.gameplay_tick.mission_scripts.m62.camera_swing)
                {
                    pos = [
                        flush_pc24(pos[0] + offset[0]),
                        flush_pc24(pos[1] + offset[1]),
                        flush_pc24(pos[2] + offset[2]),
                    ];
                    target = [
                        flush_pc24(target[0] + offset[0] * 0.5),
                        flush_pc24(target[1] - offset[1] * 0.5),
                        flush_pc24(target[2] + offset[2] * 0.5),
                    ];
                    if let Some(cam) = active_camera {
                        let look_dir = sanitize_direction([
                            target[0] - pos[0],
                            target[1] - pos[1],
                            target[2] - pos[2],
                        ]);
                        let _ = self.arena.set_frame_position(cam.frame(), pos);
                        let _ = self.arena.set_frame_direction(cam.frame(), look_dir, 0.0);
                        let _ = self.arena.update_frame(cam.frame());
                    }
                }
                (pos, target)
            }
            None => self.tick_chase_camera(
                active_camera,
                primary_sector,
                player_pos,
                dt_sec,
                snap_camera,
                orbit_moved,
            )?,
        };

        // Drain script-queued cutscene/dialog commands and advance active .rep playback.
        self.drain_and_tick_cutscene_host(dt_ms)?;

        // Advance 3D tumbling glass shards (zero-alloc) and facial/jaw lip-sync morphs.
        self.tick_glass_shards(dt_ms, dt_sec, player_pos[1]);
        self.tick_lip_sync(dt_ms);

        // Subsystem ticks: rmorf and debris.
        let rmorf_entries = self.rmorf.len();
        if !self.rmorf.is_empty() {
            let mut rng = self.game_inline.random_source();
            let mut backend = GameplayRmorfBackend {
                arena: &mut self.arena,
                scene,
            };
            self.rmorf.tick(dt_ms as i32, &mut rng, &mut backend);
        }

        let _ = self.debris.tick_in_arena(&mut self.arena, dt_ms);
        let debris_active = self.debris.debris().len() + self.debris.flashes().len();

        // Update live HUD telemetry.
        self.update_gameplay_hud();

        Ok(CoreTickOutput {
            player_pos,
            camera_pos,
            camera_target,
            player_anim_ticked,
            rmorf_entries,
            debris_active,
            drive_step,
            shot_fired,
            pending_shot,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use super::*;
    use crate::ai_entity_core::{ESCRIPTF_ANIM, ESCRIPTF_JOB_RUNNING};
    use crate::ai_sensors_wayfind::{
        CheckSegClusters, Vec3 as WayVec3, WebNode, WebPath, WEBF_PEDESTRIAN,
    };
    use crate::combat_gameplay::{HitZone, HostileCombatant};
    use crate::entity_actor::game_init::{
        EntityGameInitTailInput, ScriptActionJob, ESCRIPTF_STOPPED, HUMAN_TYPE_MAFIA,
    };
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::original_program::ScriptEntityAction;

    fn bind_entity_hostile(
        session: &mut MissionLoadSession,
        hostile_id: u32,
        actor: ActorReferenceId,
        frame: FrameKey,
        pos: [f32; 3],
    ) {
        let mut shooter = HostileCombatant::new(hostile_id, pos, 100);
        shooter.fire_timer_ms = 0;
        assert!(session.gameplay_tick.hostile_ai.register_shooter(shooter));
        session
            .gameplay_tick
            .hostile_visuals
            .push(HostileVisualBinding {
                hostile_id,
                actor: Some(actor),
                frame,
                owned_model: None,
                blender: HumanAnimBlender::new(),
                saved_frame: None,
                saved_orig_pos_dir: None,
                hit_anim_ms: 0,
                fire_anim_ms: 0,
                defeated: false,
                last_health: 100,
                last_shots_fired: 0,
                last_pos: pos,
                weapon_drop_spawned: false,
                weapon_item_id: None,
                death_anim_code: None,
                last_hit_zone: HitZone::Body,
                last_hit_from_front: true,
                last_crouching: false,
            });
    }

    #[test]
    fn vm_script_guard_allows_default_stopped_entity_and_guards_active_script_states() {
        let fixture = TestFixture::new("vm-script-guard-predicate");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        session.game_inline.set_player(Some(player));

        // Spawn 5 live `C_entity` actors (kind 27) and initialize every one with
        // authentic `C_entity::GameInit` (`process_flags = ESCRIPTF_STOPPED`).
        let spawns: [(u32, [f32; 3]); 5] = [
            (101, [20.0, 0.0, 0.0]),  // default ESCRIPTF_STOPPED -> MUST be steered by AI
            (102, [20.0, 0.0, 2.0]),  // ESCRIPTF_JOB_RUNNING -> MUST be guarded
            (103, [20.0, 0.0, -2.0]), // ESCRIPTF_ANIM -> MUST be guarded
            (104, [20.0, 0.0, 4.0]),  // script_walking != 0 -> MUST be guarded
            (105, [20.0, 0.0, -4.0]), // active script_job -> MUST be guarded
        ];
        let mut actors = Vec::new();
        for (idx, &(hid, pos)) in spawns.iter().enumerate() {
            let (actor, frame) = spawn_dummy_actor(&mut session, scene, 27, pos, [-1.0, 0.0, 0.0]);
            {
                let world = &mut session.loader.as_mut().unwrap().content.actors.world;
                let entity = world.entity_mut(actor).unwrap();
                let mut rnd = |n: u32| n / 2;
                entity.apply_game_init_tail(
                    EntityGameInitTailInput {
                        actor,
                        human_type: HUMAN_TYPE_MAFIA,
                        frame_dir: [-1.0, 0.0, 0.0],
                        game_time: 1000,
                        use_ab_param: None,
                        has_hit_from_player: false,
                        neck_frame: None,
                    },
                    &mut rnd,
                );
                assert_eq!(entity.script_flags(), ESCRIPTF_STOPPED);
                match idx {
                    0 => {} // leave default ESCRIPTF_STOPPED untouched
                    1 => {
                        let mut proc = entity.process_state();
                        proc.process_flags = ESCRIPTF_JOB_RUNNING;
                        entity.store_process_state(&proc);
                    }
                    2 => {
                        let mut proc = entity.process_state();
                        proc.process_flags = ESCRIPTF_ANIM;
                        entity.store_process_state(&proc);
                    }
                    3 => {
                        entity.game_init_state_mut().script_walking = 1;
                    }
                    4 => {
                        entity.game_init_state_mut().action_manager.script_job =
                            Some(ScriptActionJob {
                                uid: 1,
                                program_counter: 0,
                                action: ScriptEntityAction::Move {
                                    node_id: 1,
                                    run: false,
                                },
                                restore_crouch: false,
                                approach_run: None,
                                cooldown_ms: 0,
                                reload_weapon: None,
                            });
                    }
                    _ => unreachable!(),
                }
            }
            bind_entity_hostile(&mut session, hid, actor, frame, pos);
            actors.push((hid, actor, pos));
        }

        // Verify the predicate directly against all 5 live `C_entity` actors.
        let script_controlled_ids: BTreeSet<u32> = {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            assert!(!entity_is_vm_script_controlled(
                world.entity(actors[0].1).unwrap()
            ));
            for &(_, actor, _) in &actors[1..] {
                assert!(entity_is_vm_script_controlled(world.entity(actor).unwrap()));
            }
            session
                .gameplay_tick
                .hostile_visuals
                .iter()
                .filter_map(|binding| {
                    let entity = world.entity(binding.actor?).ok()?;
                    entity_is_vm_script_controlled(entity).then_some(binding.hostile_id)
                })
                .collect()
        };
        assert!(!script_controlled_ids.contains(&101));
        for guarded_id in [102, 103, 104, 105] {
            assert!(script_controlled_ids.contains(&guarded_id));
        }

        // Part A: Native AI path with `WebPath` loaded steers `101` (`ESCRIPTF_STOPPED`)
        // toward Tommy while strictly guarding `102..=105`.
        let make_node = |x: f32, z: f32, id: u16| WebNode {
            pos: WayVec3::new(x, 0.0, z),
            flags: WEBF_PEDESTRIAN,
            id,
            width: 100,
            packed_desc: 0,
            conns: Vec::new(),
        };
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, 0));
        web.add_node(make_node(10.0, 0.0, 1));
        web.add_node(make_node(20.0, 0.0, 2));
        web.connect_both(0, 1, WEBF_PEDESTRIAN);
        web.connect_both(1, 2, WEBF_PEDESTRIAN);
        session.gameplay_tick.native_ai.nav_cache =
            native_ai::SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default());

        {
            let mut world = native_ai::SessionWayfindWorld::new(&session.collision, 1000, 1);
            let mut events = Vec::new();
            let input = native_ai::NativeAiTickInput {
                dt_ms: 200,
                now_ms: 1000,
                player_pos: [0.0, 0.0, 0.0],
                ..Default::default()
            };
            let gt = &mut session.gameplay_tick;
            assert!(gt.native_ai.step_hostiles_native_ai(
                &input,
                &mut gt.hostile_ai,
                &mut events,
                &mut world,
                |id| script_controlled_ids.contains(&id),
                |_| true,
                |_, desired| desired,
            ));
        }
        assert!(
            !session.gameplay_tick.native_ai.brains[&101].script_guarded_last_tick,
            "default ESCRIPTF_STOPPED entity must NOT be script-guarded"
        );
        let shooter_101 = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 101)
            .unwrap();
        assert!(
            shooter_101.pos[0] < 20.0,
            "default ESCRIPTF_STOPPED entity must be steered by native AI (pos={:?})",
            shooter_101.pos
        );
        for &(guarded_id, _, start_pos) in &actors[1..] {
            assert!(
                session.gameplay_tick.native_ai.brains[&guarded_id].script_guarded_last_tick,
                "entity {guarded_id} must be script-guarded in native AI"
            );
            let s = session
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .find(|s| s.id == guarded_id)
                .unwrap();
            assert_eq!(s.pos, start_pos);
        }

        // Part B: `!used_native` fallback (`tick_gameplay` with no mission `WebPath`)
        // also steers `101` while keeping `102..=105` completely untouched.
        session.gameplay_tick.native_ai.nav_cache.clear();
        session.gameplay_tick.combat.player_health = 100;
        for shooter in session.gameplay_tick.hostile_ai.shooters_mut() {
            shooter.fire_timer_ms = 0;
        }
        let pre_fallback_101 = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 101)
            .unwrap()
            .pos;
        session
            .tick_gameplay(100, &GameplayInputState::default())
            .unwrap();
        let post_101 = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 101)
            .unwrap();
        assert!(
            post_101.alerted && (post_101.pos != pre_fallback_101 || post_101.shots_fired > 0),
            "default ESCRIPTF_STOPPED entity must remain active in !used_native fallback"
        );
        for &(guarded_id, _, start_pos) in &actors[1..] {
            let s = session
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .find(|s| s.id == guarded_id)
                .unwrap();
            assert_eq!(
                s.pos, start_pos,
                "guarded entity {guarded_id} must not move in !used_native fallback"
            );
            assert_eq!(
                s.shots_fired, 0,
                "guarded entity {guarded_id} must not fire in !used_native fallback"
            );
            assert!(
                !s.alerted,
                "guarded entity {guarded_id} must not be alerted in !used_native fallback"
            );
        }

        // Blocking AI also guards an otherwise default `ESCRIPTF_STOPPED` entity.
        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            let entity = world.entity_mut(actors[0].1).unwrap();
            entity.block_ai();
            assert!(entity_is_vm_script_controlled(entity));
        }

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn camera_swing_offset_is_bounded_and_nan_safe() {
        let disabled = mission_script_tick::CameraSwingState::default();
        assert_eq!(camera_swing_offset(disabled), None);

        let zero_amp = mission_script_tick::CameraSwingState {
            enabled: true,
            amplitude: 0.0,
            reference_frame: None,
            phase_rad: 1.0,
        };
        assert_eq!(camera_swing_offset(zero_amp), None);

        let nan_amp = mission_script_tick::CameraSwingState {
            enabled: true,
            amplitude: f32::NAN,
            reference_frame: None,
            phase_rad: 1.0,
        };
        assert_eq!(camera_swing_offset(nan_amp), None);

        let huge_amp = mission_script_tick::CameraSwingState {
            enabled: true,
            amplitude: 100.0,
            reference_frame: None,
            phase_rad: std::f32::consts::FRAC_PI_2,
        };
        let off = camera_swing_offset(huge_amp).expect("active swing offset");
        assert!(off.iter().all(|v| v.is_finite()));
        assert!(off[0].abs() <= 0.6 + 1e-5);
        assert!(off[1].abs() <= 0.3 + 1e-5);

        let nan_phase = mission_script_tick::CameraSwingState {
            enabled: true,
            amplitude: 1.0,
            reference_frame: None,
            phase_rad: f32::NAN,
        };
        let off_nan = camera_swing_offset(nan_phase).expect("sanitized phase offset");
        assert!(off_nan.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn on_foot_combat_animation_selects_two_handed_aim_and_reload_stances() {
        let fixture = TestFixture::new("on-foot-combat-anim-stance");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Select Thompson 1928 (slot 2) and hold aim while stationary -> two-handed SMG AlertAim.
        session.gameplay_tick.weapons.select_and_draw(2);
        session.gameplay_tick.current_input.aim_held = true;
        let smg_idle = HumanAnimKey::new(HumanWeaponStance::Smg, HumanLocomotionKind::Idle);
        assert_eq!(
            session.effective_player_anim_key(smg_idle),
            HumanAnimKey::new(HumanWeaponStance::Smg, HumanLocomotionKind::AlertAim)
        );

        // Select Pump Shotgun (slot 3) while aiming -> two-handed Rifle/Shotgun AlertAim.
        session.gameplay_tick.weapons.select_and_draw(3);
        let shotgun_idle = HumanAnimKey::new(HumanWeaponStance::Smg, HumanLocomotionKind::Idle);
        assert_eq!(
            session.effective_player_anim_key(shotgun_idle),
            HumanAnimKey::new(HumanWeaponStance::Rifle, HumanLocomotionKind::AlertAim)
        );

        // Select Colt 1911 (slot 1) while aiming -> Pistol AlertAim.
        session.gameplay_tick.weapons.select_and_draw(1);
        let pistol_idle = HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::Idle);
        assert_eq!(
            session.effective_player_anim_key(pistol_idle),
            HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::AlertAim)
        );

        // Active reload overrides into Reload locomotion in the weapon's stance (standing & crouched).
        session.gameplay_tick.weapons.select_and_draw(2);
        session.gameplay_tick.combat.reload_remaining_ms = 900;
        assert_eq!(
            session.effective_player_anim_key(HumanAnimKey::new_crouched(
                HumanWeaponStance::Smg,
                HumanLocomotionKind::Walk,
                true
            )),
            HumanAnimKey::new_crouched(HumanWeaponStance::Smg, HumanLocomotionKind::Reload, true)
        );

        // Holstered unarmed remains Idle even with aim_held.
        session.gameplay_tick.combat.reload_remaining_ms = 0;
        session.gameplay_tick.weapons.holstered = true;
        let unarmed_idle = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle);
        assert_eq!(
            session.effective_player_anim_key(unarmed_idle),
            unarmed_idle
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
