//! Host contacts feed the live car instead of a script-side damage counter.
//! The existing M45 gauges, fire fuse and part detachment remain host effects.
#![forbid(unsafe_code)]

use super::*;
use crate::actor_world::{ActorWorldError, ACTSTATE_ACTIVE};
use crate::human_actor::ACTOR_CAR;
use crate::indicators::INDF_CAR_DAMAGE;
use crate::native_precision::{add, mul, sub};

fn actor_error(error: ActorWorldError) -> String {
    format!("vehicle hit actor: {error:?}")
}

#[derive(Clone, Copy)]
pub(super) enum VehicleImpact {
    Shot { mesh: FrameKey, power: f32 },
    Stroke { point: [f32; 3], power: f32 },
    Collision { speed_loss: f32 },
    Blast { delta: [f32; 3], power: f32 },
    Fire { power: f32 },
}

impl VehicleMeshHit {
    pub(in crate::mission_load_session::game_tick) fn root(self) -> FrameKey {
        FrameKey(self.root.identity())
    }

    pub(super) fn resolve(self, arena: &ModelArena) -> Result<(FrameKey, FrameKey), String> {
        let root = live_frame(arena, self.root).ok_or("stale vehicle contact")?;
        let mesh = live_frame(arena, self.mesh).ok_or("stale vehicle mesh contact")?;
        Ok((root, mesh))
    }
}

impl MissionLoadSession {
    /// Roadblocks and some traffic visuals have no C_car. A resolved actor
    /// must still own this incarnation of the model, including after a retry.
    pub(crate) fn hit_car_actor(
        &self,
        frame: FrameKey,
    ) -> Result<Option<ActorReferenceId>, String> {
        let candidate = match self
            .arena
            .user_data(frame)
            .map_err(|e| format!("hit frame: {e:?}"))?
        {
            crate::actor_frames::FrameUserData::ActorRecord(record) => self
                .arena
                .actor_data_record(record)
                .map_err(|e| format!("hit frame actor: {e:?}"))?,
            _ => None,
        };
        let Some(actor) = candidate.or_else(|| self.vehicle_slot(frame).and_then(|(_, car)| car))
        else {
            return Ok(None);
        };
        if self.resolve_live_actor_frame(actor) != Some(frame) {
            return Err(format!("stale vehicle contact actor {actor:?}"));
        }
        let world = &self
            .loader
            .as_ref()
            .ok_or("vehicle hit world unavailable")?
            .content
            .actors
            .world;
        // C_car_ex inherits the car hit path (mafia-re 2a0d9f5
        // game/vehicles/C_car_ex.h:40-44). The traffic controller owns no
        // vehicle energy itself. Its separately placed car does.
        match world.state(actor).map_err(actor_error)?.vtable {
            ActorVtable::Car | ActorVtable::CarEx => Ok(Some(actor)),
            ActorVtable::TrafficCar => Ok(None),
            _ => Err(format!(
                "vehicle contact does not belong to a car {actor:?}"
            )),
        }
    }

    /// The host does not run C_vehicle::Update on every parked car. Reset the
    /// per-step latches only for the owners reached by the previous hit pass.
    pub(in crate::mission_load_session::game_tick) fn finish_vehicle_hit_step(
        &mut self,
    ) -> Result<(), String> {
        for vehicle in &mut self.gameplay_tick.vehicle_damage.vehicles {
            if !vehicle.hit_pending {
                continue;
            }
            let Some(actor) = vehicle.hit_actor else {
                continue;
            };
            let Some(loader) = &mut self.loader else {
                continue;
            };
            let world = &mut loader.content.actors.world;
            if live_frame(&self.arena, vehicle.root).is_some()
                && world
                    .state(actor)
                    .is_ok_and(|base| base.frame == Some(vehicle.root))
            {
                let (car, services) = world.car_and_services_mut(actor).map_err(actor_error)?;
                if car.game_init_entered() {
                    car.finish_hit_step(services)?;
                }
            }
            vehicle.hit_pending = false;
        }
        Ok(())
    }

    pub(in crate::mission_load_session::game_tick) fn tick_watched_car(
        &mut self,
        player: Option<ActorReferenceId>,
        dt_ms: u32,
    ) -> Result<(), String> {
        let (Some(player), Some(loader)) = (player, &self.loader) else {
            return Ok(());
        };
        let world = &loader.content.actors.world;
        let Some(actor) = world
            .player(player)
            .ok()
            .and_then(|state| state.watched_car())
        else {
            return Ok(());
        };
        let driving = self.gameplay_tick.in_car.is_some();
        let clear = driving
            || self.gameplay_tick.in_tram.is_some()
            || self.resolve_live_actor_frame(actor).is_none()
            || !world.car(actor).map_err(actor_error)?.game_init_entered();
        let world = &mut self.loader.as_mut().unwrap().content.actors.world;
        // mafia-re 2a0d9f5 game/actors/C_player.cpp:1014-1029,1737-1748.
        // SHOWCARDAMAGE controls *starting* the timer. A later mode change
        // does affect the next read, including the final frame before expiry.
        if clear {
            world
                .player_mut(player)
                .map_err(actor_error)?
                .clear_watched_car();
            if !driving || !self.player_statics.can_car_damage() {
                self.indicators
                    .as_mut()
                    .ok_or("car damage HUD unavailable")?
                    .remove_flags(INDF_CAR_DAMAGE);
            }
            return Ok(());
        }
        let dead = world.actor_dead(actor).map_err(actor_error)?;
        let (car, services) = world.car_and_services_mut(actor).map_err(actor_error)?;
        let damage = services.with_precision(|services| {
            car.show_car_energy(services, dead)
                .map(|energy| sub(1.0, energy))
        })?;
        let hud = self
            .indicators
            .as_mut()
            .ok_or("car damage HUD unavailable")?;
        hud.set_car_damage(damage);
        if world
            .player_mut(player)
            .map_err(actor_error)?
            .advance_car_damage_time(dt_ms)
        {
            hud.remove_flags(INDF_CAR_DAMAGE);
        }
        Ok(())
    }

    /// Host reach and aim assist currently supply the human's strike trace.
    /// Clip to the nearest human first, then test cover before the combat
    /// owner commits damage or kill credit.
    pub(in crate::mission_load_session::game_tick) fn plan_player_strike(
        &mut self,
        player_pos: [f32; 3],
        yaw: f32,
        cone: f32,
    ) -> Result<Option<StrikeContact>, String> {
        use crate::combat_gameplay::{CombatState, BAT_MELEE_RANGE_M, MELEE_FIST_RANGE_M};
        let gt = &self.gameplay_tick;
        let range = if gt.weapons.holstered {
            MELEE_FIST_RANGE_M
        } else {
            BAT_MELEE_RANGE_M
        };
        let [x, y, z] = player_pos;
        let target = CombatState::ray_hit_test_xz([x, z], yaw, range, &gt.combat_targets);
        let mut intended = target.map(|i| gt.combat_targets[i].pos_xz);
        if gt.campaign_chapter.active
            && target.is_none_or(|i| {
                (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE)
                    .contains(&gt.combat_targets[i].id)
            })
        {
            if let Some((_, point, _)) = self.aimed_chapter_enemy(player_pos, yaw, cone, range) {
                intended = Some(point);
            }
        }
        let (sin, cos) = yaw.sin_cos();
        let from = [x, y + 0.9, z];
        let human = self
            .aimed_mission_human(from, [sin, 0.0, cos], range, human_target::Attack::Strike)
            .filter(|human| {
                intended.is_none_or(|[other_x, other_z]| {
                    (human.point[0] - x).hypot(human.point[2] - z)
                        < (other_x - x).hypot(other_z - z)
                })
            });
        let [end_x, end_z] = intended.unwrap_or([x + sin * range, z + cos * range]);
        let end = human.map_or([end_x, y + 0.9, end_z], |contact| contact.point);
        // TestLineVInnerDyn visits the live grid first. Only a closer wall
        // or car can supersede the contact. The static mask is zero and
        // there is no bullet penetration draw. Host scenes can have a grid
        // without a loaded KLZ.
        // mafia-re 2a0d9f5 game/collision/g_c_line.cpp:700-755 and
        // game/actors/C_human.cpp:1904-1918, GAME 0x570cdc..0x570d2c
        // (85.14%, REA ev_b50ddb2c87f8763a874ea28663684a80bce325019dea30078ed54686911ac74c).
        let dynamic = self.dynamic_attack_contact(from, end, human_target::Attack::Strike, None)?;
        let limit = dynamic.map_or(end, |(_, point)| point);
        let cars = self.live_vehicle_frames();
        let cover = self
            .first_attack_obstruction(&cars, from, limit, 0)
            .or_else(|| {
                dynamic.map(|(impact, point)| ShotObstruction {
                    point,
                    vehicle: None,
                    dynamic: Some(impact),
                })
            });
        Ok(match cover {
            Some(hit) => Some(StrikeContact::Cover {
                hit,
                direction: crate::native_transform::vector_sub(end, from),
            }),
            None => human.map(StrikeContact::Human),
        })
    }

    pub(in crate::mission_load_session::game_tick) fn strike_vehicle(
        &mut self,
        player: Option<ActorReferenceId>,
        hit: VehicleMeshHit,
        point: [f32; 3],
        yaw: f32,
    ) -> Result<(), String> {
        let (root, _) = hit.resolve(&self.arena)?;
        let Some(player) = player else { return Ok(()) };
        let Some(actor) = self.hit_car_actor(root)? else {
            return Ok(());
        };
        let world = &mut self.loader.as_mut().unwrap().content.actors.world;
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:1919-1923,1954-1972,1996-2004
        // and game/actors/C_player.cpp:1725-1735. GAME 0x570d75, 0x570df5,
        // 0x57134c. The player's watch is installed before calling Hit.
        if self.game_inline.get_player() == Some(player)
            && world.actor_type_word(actor).map_err(actor_error)? == ACTOR_CAR
            && world.car(actor).map_err(actor_error)?.game_init_entered()
            && world.car(actor).map_err(actor_error)?.is_show_damage()?
        {
            world
                .player_mut(player)
                .map_err(actor_error)?
                .watch_struck_car(actor);
            self.indicators
                .as_mut()
                .ok_or("car damage HUD unavailable")?
                .add_flags(INDF_CAR_DAMAGE);
        }
        let power = self.player_strike_power(player)?;
        if !self.apply_live_vehicle_hit(root, VehicleImpact::Stroke { point, power })? {
            return Ok(());
        }
        // HIT_STROKE spends zone and car energy above. Its force is not a
        // second health loss for the M45 fire fuse (GAME 0x4245da-0x424648).
        // Keep the host dent renderer and its saved contact independently.
        let (sin, cos) = yaw.sin_cos();
        let direction = [sin, 0.0, cos];
        let matrix = self
            .arena
            .world_matrix(root)
            .map_err(|e| format!("strike car transform: {e:?}"))?;
        let intensity = (power / 10.0).clamp(0.0, 1.0);
        let strike_seed = (self.gameplay_tick.tick_count as u32).wrapping_add(1);
        let native_outcome = if let Some(loader) = self.loader.as_mut() {
            if let Ok((car, services)) = loader.content.actors.world.car_and_services_mut(actor) {
                crate::session_vehicle_native_sim::apply_native_vehicle_damage(
                    car,
                    services,
                    &mut self.arena,
                    Some(self.installation.as_ref()),
                    &mut self.gameplay_tick.vehicle_deform_backup,
                    point,
                    direction,
                    (0.55 + intensity * 0.45).clamp(0.55, 1.0),
                    (power * 25.0).clamp(120.0, 2000.0),
                    strike_seed,
                )
            } else {
                None
            }
        } else {
            None
        };
        if let Some(outcome) = native_outcome {
            if outcome.vertices_modified {
                let _ = self.arena.publish_runtime_buffers();
                self.record_vehicle_dent(
                    root,
                    crate::binary_savegame::BinaryVehicleDent {
                        local_point: world_point_to_matrix_local(&matrix, point),
                        local_inward: world_dir_to_matrix_local(&matrix, direction),
                        intensity,
                        seed: strike_seed,
                    },
                );
            }
            if !outcome.glass_breaks.is_empty() {
                let outward = sanitize_direction([-direction[0], 0.2, -direction[2]]);
                self.shatter_car_windshield_or_nearest_glass(root, point, outward, false);
            }
            if !outcome.part_detaches.is_empty() {
                self.detach_crash_parts(root, point, (power * 0.8).clamp(6.0, 14.0));
            }
            if outcome.engine_smoke_triggered {
                self.gameplay_tick.engine_smoke_alpha =
                    self.gameplay_tick.engine_smoke_alpha.max(0.55);
            }
        } else {
            self.deform_car_body_meshes(
                root,
                world_point_to_matrix_local(&matrix, point),
                world_dir_to_matrix_local(&matrix, direction),
                point,
                direction,
                true,
                intensity,
                None,
            );
        }
        Ok(())
    }

    /// Returns whether M45 should count this contact. Model-only roadblocks
    /// still use the host fuse. Dead cars and gated fire/shots must not
    /// acquire a second path to damage through that fuse.
    pub(super) fn apply_live_vehicle_hit(
        &mut self,
        frame: FrameKey,
        hit: VehicleImpact,
    ) -> Result<bool, String> {
        if self.gameplay_tick.vehicle_disabled(frame)
            || !self.arena.graph.frame_is_on(frame).unwrap_or(false)
        {
            return Ok(false);
        }
        let Some(actor) = self.hit_car_actor(frame)? else {
            return Ok(true);
        };
        if self.gameplay_tick.mission_scripts.is_car_unbreakable(actor) {
            return Ok(false);
        }
        let world = &mut self.loader.as_mut().unwrap().content.actors.world;
        if world.actor_dead(actor).map_err(actor_error)? {
            return Ok(false);
        }
        // A model-only actor can still become a wreck. It does not have
        // installed mass, absorption or deformation resources yet.
        if !world.car(actor).map_err(actor_error)?.game_init_entered() {
            return Ok(true);
        }
        let (car, services) = world.car_and_services_mut(actor).map_err(actor_error)?;
        let accepted = services.with_precision(|services| -> Result<bool, String> {
            match hit {
                VehicleImpact::Shot { mesh, power } => {
                    return car.hit_by_shot(services, &mut self.arena, mesh, power)
                }
                VehicleImpact::Stroke { point, power } => {
                    car.hit_by_stroke(services, &mut self.arena, power, |arena, mesh| {
                        stroke_touches_mesh(arena, mesh, point)
                    })?
                }
                VehicleImpact::Collision { speed_loss } => car.hit_by_collision(speed_loss)?,
                VehicleImpact::Blast { delta, power } => {
                    car.hit_by_blast(services, delta, power)?
                }
                VehicleImpact::Fire { power } => return car.hit_by_fire(power),
            }
            Ok(true)
        });
        if matches!(accepted, Ok(false)) {
            return Ok(false);
        }
        // A later failure can follow an already damaged zone. Include that
        // prefix in next-step cleanup without replaying the hit.
        let vehicle = self
            .gameplay_tick
            .vehicle_damage
            .register(self.arena.lookup_reference(frame));
        vehicle.hit_actor = Some(actor);
        vehicle.hit_pending = true;
        accepted?;
        if !matches!(hit, VehicleImpact::Collision { .. }) {
            world
                .set_actor_act_state(
                    actor,
                    ACTSTATE_ACTIVE,
                    Some(self.game_inline.act_state_changed_mut()),
                )
                .map_err(actor_error)?;
        }
        Ok(true)
    }

    /// The host fuse publishes a wreck to the same dead latch as a script
    /// explosion. Remember only deaths we own so a repair cannot revive a
    /// different actor, or clear a pre-existing scripted death.
    pub(super) fn mark_host_wreck(&mut self, frame: FrameKey) -> Result<(), String> {
        let Some(actor) = self.hit_car_actor(frame)? else {
            return Ok(());
        };
        let world = &mut self.loader.as_mut().unwrap().content.actors.world;
        if !world.actor_dead(actor).map_err(actor_error)? {
            world.set_actor_dead(actor, true).map_err(actor_error)?;
            self.gameplay_tick
                .vehicle_damage
                .register(self.arena.lookup_reference(frame))
                .wreck_actor = Some(actor);
        }
        Ok(())
    }

    pub(super) fn restore_hit_owners(&mut self) -> Result<(), String> {
        let Some(loader) = &mut self.loader else {
            return Ok(());
        };
        let world = &mut loader.content.actors.world;
        for vehicle in &self.gameplay_tick.vehicle_damage.vehicles {
            if live_frame(&self.arena, vehicle.root).is_none() {
                continue;
            }
            if let Some(actor) = vehicle.hit_actor.filter(|&actor| {
                world
                    .state(actor)
                    .is_ok_and(|base| base.frame == Some(vehicle.root))
            }) {
                let (car, services) = world.car_and_services_mut(actor).map_err(actor_error)?;
                if car.game_init_entered() {
                    car.repair_hit_energy(services)?;
                }
            }
            if let Some(actor) = vehicle.wreck_actor.filter(|&actor| {
                world
                    .state(actor)
                    .is_ok_and(|base| base.frame == Some(vehicle.root))
            }) {
                world.set_actor_dead(actor, false).map_err(actor_error)?;
            }
        }
        if let Some(player) = self
            .game_inline
            .get_player()
            .and_then(|id| world.player_mut(id).ok())
        {
            if player.watched_car().is_some() {
                player.clear_watched_car();
                if let Some(hud) = &mut self.indicators {
                    hud.remove_flags(INDF_CAR_DAMAGE);
                }
            }
        }
        Ok(())
    }
}

/// The M45 box chooses a candidate car, never a part's energy. Test the live
/// level vertices in mesh-local space. The two LOD loops associate the
/// squared distance differently (GAME 0x4d58a0-0x4d5fd6, also used by
/// vehicle_damage_mesh). This read-only test is safe even for shared meshes.
fn stroke_touches_mesh(
    arena: &mut ModelArena,
    mesh: FrameKey,
    point: [f32; 3],
) -> Result<bool, String> {
    let geometry = |error: &dyn std::fmt::Debug| format!("stroke geometry: {error:?}");
    let world = arena.world_matrix(mesh).map_err(|e| geometry(&e))?;
    let (inverse, _) = world.inverse().map_err(|e| geometry(&e))?;
    let point = inverse
        .try_transform_point(point)
        .map_err(|e| geometry(&e))?;
    let object = arena
        .frame_object_resources(mesh)
        .map_err(|e| geometry(&e))?
        .ok_or("stroke zone has no visual")?;
    let visuals = arena
        .loaded_visual_resources_mut()
        .ok_or("stroke zone resources unavailable")?;
    let mesh = visuals
        .objects()
        .object(object)
        .map_err(|e| geometry(&e))?
        .mesh
        .ok_or("stroke zone has no mesh")?;
    let levels = &visuals
        .objects()
        .managed()
        .resources()
        .mesh_object(mesh)
        .map_err(|e| geometry(&e))?
        .levels;
    let levels = [levels[0], levels[1]];
    if levels[0].is_none() {
        return Err("stroke zone has no level".into());
    }
    for (lod, level) in levels.into_iter().flatten().enumerate() {
        let count = visuals
            .objects()
            .managed()
            .resources()
            .mesh_level(level)
            .map_err(|e| geometry(&e))?
            .num_vertices as usize;
        if !visuals
            .game_lock_level_vertices(level, 0)
            .map_err(|e| geometry(&e))?
        {
            return Err("stroke zone vertices unavailable".into());
        }
        let contact = (|| -> Result<bool, String> {
            let window = visuals
                .game_level_vertex_window(level)
                .map_err(|e| geometry(&e))?;
            for i in (0..count).rev() {
                let [vertex, _] = visuals
                    .game_vertex_position_normal(window, i)
                    .map_err(|e| geometry(&e))?;
                let [x, y, z] = std::array::from_fn(|axis| sub(vertex[axis], point[axis]));
                let (a, b, c) = if lod == 0 { (x, z, y) } else { (z, y, x) };
                if add(add(mul(a, a), mul(b, b)), mul(c, c)) < mul(0.37, 0.37) {
                    return Ok(true);
                }
            }
            Ok(false)
        })();
        let unlock = visuals
            .game_unlock_level_vertices(level)
            .map_err(|e| geometry(&e));
        let touched = contact?;
        unlock?;
        if touched {
            return Ok(true);
        }
    }
    Ok(false)
}
