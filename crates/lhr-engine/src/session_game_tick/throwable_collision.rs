//! Finite queries for the host's thrown objects. Only the flight is
//! resolved here. The existing blast and fire owners consume its events.
#![forbid(unsafe_code)]

use super::{flush_vec3, MissionLoadSession};
use crate::actor_world::ActorCollisionResolver;
use crate::collision_query::{
    prepare_line_query, CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState,
};
use crate::game_collision::{GameCollision, DYNCOLLF_UPPER};
use crate::grenade_explosions::{
    ExplosionEvent, FlightContact, FlightSegment, ThrowableKind, ThrownProjectile,
    PROJECTILE_RADIUS_M,
};
use lhr_decomp_parity::vc6_player_grenade_bridge_parity::{
    CollisionParams as GrenadeCollisionParams, ExplosionRequest, FireRequest, GrenadeActor,
    GrenadeHost, HitParams as GrenadeHitParams, Mat4 as GrenadeMat4, SaveBuffer,
    Vec3 as GrenadeVec3, GRENADE_FALL_SPEED_LIMIT, GRENADE_SOUND_DIST_SQ,
    HIT_EXPLOSION as GRENADE_HIT_EXPLOSION,
};
use lhr_decomp_parity::vc6_world_fx_actors_parity::{
    BottleActor, CollisionEvent as BottleCollisionEvent, MsvcrtRng, Vec3 as BottleVec3,
    ACTOR_BOTTLE, BOTTLE_DEFAULT_BOUNCE, BOTTLE_FALL_SPEED_LIMIT, BOTTLE_IMPULSE_OFFSET,
    BOTTLE_REST_FLOOR_ANGLE, BOTTLE_REST_SPEED_LIMIT,
};

fn query_error(error: impl std::fmt::Debug) -> String {
    format!("thrown object collision: {error:?}")
}

fn projectile_to_bottle(id: u32, p: &ThrownProjectile) -> BottleActor {
    let mut bottle = BottleActor::new(id);
    bottle.base.pos = BottleVec3::new(p.pos[0], p.pos[1], p.pos[2]);
    let vel = BottleVec3::new(p.vel[0], p.vel[1], p.vel[2]);
    let speed = vel.magnitude();
    bottle.speed = speed;
    if speed > 1e-6 {
        let mut dir = vel;
        dir.normalize();
        bottle.move_dir = dir;
    }
    bottle.fall_speed = (-p.vel[1]).max(0.0);
    bottle.bounce = BOTTLE_DEFAULT_BOUNCE;
    bottle.radius = PROJECTILE_RADIUS_M;
    bottle.bounces = p.bounces as i32;
    bottle.hit_normal = BottleVec3::UNIT_Y;
    bottle
}

fn projectile_to_grenade(
    id: u32,
    p: &ThrownProjectile,
    fuse_before_tick_ms: u32,
    bounced_this_tick: bool,
) -> GrenadeActor {
    let mut grenade = GrenadeActor::new(id);
    grenade.pos = GrenadeVec3::new(p.pos[0], p.pos[1], p.pos[2]);
    grenade.fall_speed = (-p.vel[1]).max(0.0);
    grenade.bounces = p.bounces as i32;
    grenade.hit = bounced_this_tick;
    grenade.hit_material = i32::from(bounced_this_tick);
    grenade.timer = p.timer_detonate;
    // C_grenade::AI detonates on `fuse_time < 0`, while ThrownProjectile detonates at 0 ms.
    grenade.fuse_time = (fuse_before_tick_ms as i32).saturating_sub(1);
    grenade.impact = p.impact_detonate;
    grenade.explode = p.kind == ThrowableKind::FragGrenade;
    grenade.explosion_radius = p.explosion_radius;
    grenade.explosion_power = p.explosion_power;
    grenade.fire = p.kind == ThrowableKind::Molotov;
    grenade.fire_time = p.fire_time_ms as i32;
    grenade.fire_range = p.fire_range_m;
    grenade.fire_damage = p.fire_damage_dps;
    grenade
}

struct LiveThrowableGrenadeHost {
    bottle: BottleActor,
    rng: MsvcrtRng,
    camera_pos: GrenadeVec3,
    sound_option: i32,
    particles_option: i32,
    explosions: Vec<ExplosionRequest>,
    fires: Vec<FireRequest>,
    removed: bool,
    bounce_sound_triggered: bool,
}

impl LiveThrowableGrenadeHost {
    fn new(
        bottle: BottleActor,
        camera_pos: [f32; 3],
        sound_option: i32,
        particles_option: i32,
        seed: u32,
    ) -> Self {
        Self {
            bottle,
            rng: MsvcrtRng::new(seed.max(1)),
            camera_pos: GrenadeVec3::new(camera_pos[0], camera_pos[1], camera_pos[2]),
            sound_option,
            particles_option,
            explosions: Vec::new(),
            fires: Vec::new(),
            removed: false,
            bounce_sound_triggered: false,
        }
    }
}

impl GrenadeHost for LiveThrowableGrenadeHost {
    fn bottle_ai(&mut self, _time: u32) {
        if self.bottle.fall_speed > BOTTLE_FALL_SPEED_LIMIT {
            self.bottle.moving = false;
            return;
        }
        let floor_angle = f64::from(self.bottle.hit_normal.angle_to(BottleVec3::UNIT_Y));
        if self.bottle.hit
            && self.bottle.speed < BOTTLE_REST_SPEED_LIMIT
            && floor_angle < BOTTLE_REST_FLOOR_ANGLE
        {
            self.bottle.speed = 0.0;
            self.bottle.fall_speed = 0.0;
            self.bottle.move_dir.zero();
        }
    }

    fn bottle_update(&mut self, _time: u32) {}

    fn bottle_game_done(&mut self) {}

    fn bottle_save_game_get_size(&self) -> i32 {
        0x60
    }

    fn actor_save_game_save(&mut self, _buf: &mut SaveBuffer) -> bool {
        true
    }

    fn actor_save_game_load(&mut self, _buf: &mut SaveBuffer) -> bool {
        true
    }

    fn bottle_collision(&mut self, params: &mut GrenadeCollisionParams) -> bool {
        let mut fx_event = BottleCollisionEvent {
            other_actor: params.actor_id.unwrap_or(0),
            other_actor_type: params.actor_type,
            v1: BottleVec3::new(params.v1.x, params.v1.y, params.v1.z),
            v2: BottleVec3::new(params.v2.x, params.v2.y, params.v2.z),
            v3: BottleVec3::new(params.v3.x, params.v3.y, params.v3.z),
            force: params.force,
            frame: params.frame,
        };
        let accepted = self.bottle.collision(&mut fx_event, &mut self.rng);
        params.v1 = GrenadeVec3::new(fx_event.v1.x, fx_event.v1.y, fx_event.v1.z);
        accepted
    }

    fn bottle_hit(&mut self, params: &mut GrenadeHitParams) -> bool {
        let mut dir = BottleVec3::new(params.v1.x, params.v1.y, params.v1.z);
        dir.normalize();
        let kick = dir * (params.force * BOTTLE_DEFAULT_BOUNCE);
        let combined = self.bottle.move_dir * self.bottle.speed + kick;
        self.bottle.speed = combined.magnitude();
        self.bottle.move_dir = combined;
        self.bottle.move_dir.normalize();
        self.bottle.base.pos += self.bottle.hit_normal * BOTTLE_IMPULSE_OFFSET;
        true
    }

    fn material_grenade_sound(&self, material_id: usize) -> Option<i32> {
        (material_id > 0).then_some(material_id as i32)
    }

    fn active_camera_world_pos(&self) -> GrenadeVec3 {
        self.camera_pos
    }

    fn options_game_sounds(&self) -> i32 {
        self.sound_option
    }

    fn options_particles(&self) -> i32 {
        self.particles_option
    }

    fn play_material_sound_at(&mut self, pos: GrenadeVec3, _sound_id: i32) {
        let delta = self.camera_pos - pos;
        if delta.magnitude2() < GRENADE_SOUND_DIST_SQ {
            self.bounce_sound_triggered = true;
        }
    }

    fn frame_world_pos(&self, _frm: u32) -> GrenadeVec3 {
        GrenadeVec3::new(
            self.bottle.base.pos.x,
            self.bottle.base.pos.y,
            self.bottle.base.pos.z,
        )
    }

    fn frame_world_matrix(&self, _frm: u32) -> GrenadeMat4 {
        GrenadeMat4::translation(self.frame_world_pos(0))
    }

    fn frame_unlink_and_release(&mut self, _frm: u32) {}

    fn actor_frame(&self, _actor_id: u32) -> Option<u32> {
        None
    }

    fn new_explosion(&mut self, req: ExplosionRequest) {
        self.explosions.push(req);
    }

    fn new_small_fires(&mut self, _pos: GrenadeVec3, _count: i32) {}

    fn create_particle(&mut self, _particle_id: i32, _pos: GrenadeVec3, _dir: GrenadeVec3, _variant: i32) {}

    fn new_fire(&mut self, req: FireRequest) {
        self.fires.push(req);
    }

    fn invalidate_actor(&mut self, _actor_id: u32, _flag: bool) {}

    fn remove_temporary_actor(&mut self, _actor_id: u32) {
        self.removed = true;
    }
}

/// Resolves mid-air collisions between active thrown bottles/grenades using
/// VC6 `C_grenade::Collision` chained into `C_bottle::Collision`.
fn resolve_throwable_pair_collisions(
    projectiles: &mut [ThrownProjectile],
    camera_pos: [f32; 3],
    sound_option: i32,
    particles_option: i32,
    seed_base: u32,
) {
    let min_dist = PROJECTILE_RADIUS_M * 2.0;
    let min_dist_sq = min_dist * min_dist;
    let count = projectiles.len();
    for i in 0..count {
        for j in (i + 1)..count {
            let p_i = projectiles[i];
            let p_j = projectiles[j];
            let dx = p_i.pos[0] - p_j.pos[0];
            let dy = p_i.pos[1] - p_j.pos[1];
            let dz = p_i.pos[2] - p_j.pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if !dist_sq.is_finite() || dist_sq <= 1e-6 || dist_sq > min_dist_sq {
                continue;
            }
            let rvx = p_i.vel[0] - p_j.vel[0];
            let rvy = p_i.vel[1] - p_j.vel[1];
            let rvz = p_i.vel[2] - p_j.vel[2];
            if dx * rvx + dy * rvy + dz * rvz >= 0.0 {
                continue;
            }
            let mut normal = BottleVec3::new(dx, dy, dz);
            normal.normalize();
            let mut bottle_i = projectile_to_bottle(i as u32 + 1, &p_i);
            bottle_i.hit_normal = normal;
            let mut grenade_i = projectile_to_grenade(i as u32 + 1, &p_i, p_i.fuse_remaining_ms, false);
            let mut host_i = LiveThrowableGrenadeHost::new(
                bottle_i,
                camera_pos,
                sound_option,
                particles_option,
                seed_base.wrapping_add(i as u32 + 1),
            );
            let mut params_i = GrenadeCollisionParams {
                actor_id: Some(j as u32 + 1),
                actor_type: ACTOR_BOTTLE,
                v1: GrenadeVec3::new(p_i.pos[0], p_i.pos[1], p_i.pos[2]),
                v2: GrenadeVec3::new(p_j.vel[0], p_j.vel[1], p_j.vel[2]),
                v3: GrenadeVec3::new(normal.x, normal.y, normal.z),
                force: 1.0,
                frame: None,
            };
            if grenade_i.collision(&mut params_i, &mut host_i) {
                let vel = host_i.bottle.move_dir * host_i.bottle.speed;
                if vel.x.is_finite() && vel.y.is_finite() && vel.z.is_finite() {
                    projectiles[i].vel = [vel.x, vel.y, vel.z];
                    projectiles[i].at_rest = false;
                }
                if params_i.v1.x.is_finite()
                    && params_i.v1.y.is_finite()
                    && params_i.v1.z.is_finite()
                {
                    projectiles[i].pos = [params_i.v1.x, params_i.v1.y, params_i.v1.z];
                }
                projectiles[i].bounces = grenade_i.bounces.max(0) as u32;
            }

            let neg_normal = -normal;
            let mut bottle_j = projectile_to_bottle(j as u32 + 1, &p_j);
            bottle_j.hit_normal = neg_normal;
            let mut grenade_j = projectile_to_grenade(j as u32 + 1, &p_j, p_j.fuse_remaining_ms, false);
            let mut host_j = LiveThrowableGrenadeHost::new(
                bottle_j,
                camera_pos,
                sound_option,
                particles_option,
                seed_base.wrapping_add(j as u32 + 17),
            );
            let mut params_j = GrenadeCollisionParams {
                actor_id: Some(i as u32 + 1),
                actor_type: ACTOR_BOTTLE,
                v1: GrenadeVec3::new(p_j.pos[0], p_j.pos[1], p_j.pos[2]),
                v2: GrenadeVec3::new(p_i.vel[0], p_i.vel[1], p_i.vel[2]),
                v3: GrenadeVec3::new(neg_normal.x, neg_normal.y, neg_normal.z),
                force: 1.0,
                frame: None,
            };
            if grenade_j.collision(&mut params_j, &mut host_j) {
                let vel = host_j.bottle.move_dir * host_j.bottle.speed;
                if vel.x.is_finite() && vel.y.is_finite() && vel.z.is_finite() {
                    projectiles[j].vel = [vel.x, vel.y, vel.z];
                    projectiles[j].at_rest = false;
                }
                if params_j.v1.x.is_finite()
                    && params_j.v1.y.is_finite()
                    && params_j.v1.z.is_finite()
                {
                    projectiles[j].pos = [params_j.v1.x, params_j.v1.y, params_j.v1.z];
                }
                projectiles[j].bounces = grenade_j.bounces.max(0) as u32;
            }
        }
    }
}

fn trace(
    collision: &GameCollision,
    resolver: &mut ActorCollisionResolver<'_>,
    segment: FlightSegment,
    fallback_y: f32,
) -> Result<Option<FlightContact>, String> {
    let (origin, delta) = segment.line();
    // C_bottle::GameInit leaves level_only clear. AI excludes the upper
    // dynamic class and the bottle's own collider. Host projectiles have
    // no registered collider, so leave the session exclusion list alone.
    // mafia-re 2a0d9f5 game/actors/C_bottle.cpp:78-96,162-193.
    let request = CollisionLineRequest {
        origin: flush_vec3(origin),
        delta: flush_vec3(delta),
        selector: DYNCOLLF_UPPER as i32,
        reject_mask: 0,
    };
    if collision.level().is_none() {
        // TestLineV itself requires a level. The host can have registered
        // objects and a ground plane before a static KLZ is available.
        let mut contact = None;
        if collision.dynamic_grid().is_some() {
            let (mut query, _) = prepare_line_query(&request).map_err(query_error)?;
            if collision
                .line_in_dynamics(DYNCOLLF_UPPER, &mut query, resolver)
                .map_err(query_error)?
                .is_some()
            {
                contact = Some(segment.hit(query.best_fraction, query.normal.map(|n| -n))?);
            }
        }
        return Ok(segment.with_floor(fallback_y, contact));
    }

    // A single query shares the nearest fraction across the dynamic grid
    // and all KLZ primitives. This also handles floors and ceilings at the
    // projectile's height, without a vertical ray from the player's floor.
    let mut outputs = CollisionLineOutputs {
        point: None,
        normal: Some([0.0; 3]),
    };
    let Some(hit) = collision
        .test_line_v(
            &request,
            &mut outputs,
            &mut CollisionTraversalState::default(),
            resolver,
        )
        .map_err(query_error)?
    else {
        return Ok(None);
    };
    let normal = outputs
        .normal
        .ok_or("missing thrown object contact normal")?;
    segment.hit(hit.fraction, normal).map(Some)
}

impl MissionLoadSession {
    pub(super) fn tick_throwables(
        &mut self,
        dt_ms: u32,
        fallback_y: f32,
    ) -> Result<Vec<ExplosionEvent>, String> {
        if dt_ms == 0 {
            return Ok(Vec::new());
        }
        let camera_pos = self.game_inline.player_pos();
        let sound_option = self.mission_options.game_sounds;
        let particles_option = self.mission_options.particles;
        let seed_base = (self.gameplay_tick.tick_count as u32).max(1);

        resolve_throwable_pair_collisions(
            &mut self.gameplay_tick.grenade_explosions.projectiles,
            camera_pos,
            sound_option,
            particles_option,
            seed_base,
        );

        let pre_snapshot: Vec<(ThrowableKind, u32, u32)> = self
            .gameplay_tick
            .grenade_explosions
            .projectiles
            .iter()
            .map(|p| (p.kind, p.bounces, p.fuse_remaining_ms))
            .collect();

        let mut events = Vec::new();
        let world = self.loader.as_ref().map(|l| &l.content.actors.world);
        let collision = &self.collision;
        let arena = &mut self.arena;
        self.gameplay_tick.grenade_explosions.tick_contacts_into(
            dt_ms,
            |segment| {
                let mut resolver = ActorCollisionResolver {
                    world: world.ok_or("missing thrown object collision world")?,
                    arena,
                };
                trace(collision, &mut resolver, segment, fallback_y)
            },
            &mut events,
        )?;

        // Run VC6 `C_grenade::AI` / `Update` / `Hit` / `GameDone` parity resolution
        // over surviving throwables and any detonation blasts emitted this tick.
        let mut chain_events = Vec::new();
        let mut surviving = Vec::with_capacity(self.gameplay_tick.grenade_explosions.projectiles.len());
        let current = std::mem::take(&mut self.gameplay_tick.grenade_explosions.projectiles);
        for (idx, mut projectile) in current.into_iter().enumerate() {
            let (pre_bounces, pre_fuse_ms) = pre_snapshot
                .get(idx)
                .filter(|&&(kind, _, _)| kind == projectile.kind)
                .map_or((projectile.bounces, projectile.fuse_remaining_ms.saturating_add(dt_ms)), |&(_, b, f)| (b, f));
            let bounced_this_tick = projectile.bounces > pre_bounces;
            let bottle = projectile_to_bottle(idx as u32 + 1, &projectile);
            let mut grenade =
                projectile_to_grenade(idx as u32 + 1, &projectile, pre_fuse_ms, bounced_this_tick);
            let mut host = LiveThrowableGrenadeHost::new(
                bottle,
                camera_pos,
                sound_option,
                particles_option,
                seed_base.wrapping_add(idx as u32 + 31),
            );

            // Propagate chain-reaction blast hits from any detonation emitted on this tick.
            for &blast in &events {
                if blast.is_fire {
                    continue;
                }
                let power = crate::grenade_explosions::radial_damage(
                    blast.pos,
                    blast.radius,
                    blast.power,
                    projectile.pos,
                );
                if power > 0.0 {
                    let dx = projectile.pos[0] - blast.pos[0];
                    let dy = projectile.pos[1] - blast.pos[1];
                    let dz = projectile.pos[2] - blast.pos[2];
                    let mut hit_params = GrenadeHitParams {
                        hit_type: GRENADE_HIT_EXPLOSION,
                        v1: GrenadeVec3::new(dx, dy, dz),
                        v2: GrenadeVec3::new(blast.pos[0], blast.pos[1], blast.pos[2]),
                        v3: GrenadeVec3::UNIT_Y,
                        force: (power * 0.1).min(20.0),
                        attacker: None,
                        part: 0,
                        frame: None,
                    };
                    let _ = grenade.hit(&mut hit_params, &mut host);
                    let kicked = host.bottle.move_dir * host.bottle.speed;
                    if kicked.x.is_finite() && kicked.y.is_finite() && kicked.z.is_finite() {
                        projectile.vel = [kicked.x, kicked.y, kicked.z];
                        projectile.at_rest = false;
                    }
                    projectile.bounces = grenade.bounces.max(0) as u32;
                }
            }

            grenade.ai(dt_ms, &mut host);
            let _sound_checked = host.bounce_sound_triggered;
            if host.removed || grenade.fall_speed > GRENADE_FALL_SPEED_LIMIT {
                grenade.game_done(&mut host);
                if let Some(req) = host.explosions.first() {
                    let ev = self.gameplay_tick.grenade_explosions.trigger_explosion(
                        [req.pos.x, req.pos.y, req.pos.z],
                        req.radius,
                        req.power,
                    );
                    chain_events.push(ev);
                } else if let Some(req) = host.fires.first() {
                    let ev = self
                        .gameplay_tick
                        .grenade_explosions
                        .trigger_molotov_fire([req.pos.x, req.pos.y, req.pos.z]);
                    chain_events.push(ev);
                }
                continue;
            }
            grenade.update(dt_ms, &mut host);
            surviving.push(projectile);
        }
        self.gameplay_tick.grenade_explosions.projectiles = surviving;
        events.extend(chain_events);
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{open_gameplay_test_session, TestFixture};
    use super::*;
    use crate::mission_load_session::MissionOwnedCounts;

    #[test]
    fn phase1_live_wiring_bottle_collision_and_grenade_pair_impact_rules() {
        let fixture = TestFixture::new("p1-throwable-pair");
        let (mut session, _, _) = open_gameplay_test_session(&fixture);

        // Two throwables colliding mid-air: a Molotov (impact-detonated) and a frag grenade.
        assert!(session
            .gameplay_tick
            .grenade_explosions
            .throw_projectile_with_velocity(
                ThrowableKind::Molotov,
                [0.0, 2.0, 0.0],
                [5.0, 0.0, 0.0],
            ));
        assert!(session
            .gameplay_tick
            .grenade_explosions
            .throw_projectile_with_velocity(
                ThrowableKind::FragGrenade,
                [0.10, 2.0, 0.0],
                [-5.0, 0.0, 0.0],
            ));

        let events = session.tick_throwables(16, 0.0).unwrap();
        assert_eq!(
            events.len(),
            1,
            "Molotov colliding mid-air must detonate via GrenadeActor::collision"
        );
        assert!(events[0].is_fire);
        assert_eq!(
            session.gameplay_tick.grenade_explosions.projectiles.len(),
            1,
            "Frag grenade survives the mid-air bottle collision and deflects"
        );
        let surviving = session.gameplay_tick.grenade_explosions.projectiles[0];
        assert_eq!(surviving.kind, ThrowableKind::FragGrenade);
        assert!(surviving.vel[0] > -5.0, "BottleActor::collision must alter grenade velocity");

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(session.owned_counts().unwrap(), MissionOwnedCounts::default());
    }

    #[test]
    fn phase1_live_wiring_grenade_hit_chain_detonates_molotov_and_discards_terminal_fall() {
        let fixture = TestFixture::new("p1-throwable-chain");
        let (mut session, _, _) = open_gameplay_test_session(&fixture);

        // Frag grenade about to detonate on this tick right next to a flying Molotov.
        assert!(session
            .gameplay_tick
            .grenade_explosions
            .throw_projectile_with_velocity(
                ThrowableKind::FragGrenade,
                [2.0, 1.5, 0.0],
                [0.0, 0.0, 0.0],
            ));
        session.gameplay_tick.grenade_explosions.projectiles[0].fuse_remaining_ms = 10;

        assert!(session
            .gameplay_tick
            .grenade_explosions
            .throw_projectile_with_velocity(
                ThrowableKind::Molotov,
                [3.0, 1.8, 0.0],
                [0.0, 1.0, 0.0],
            ));

        let events = session.tick_throwables(16, 0.0).unwrap();
        assert_eq!(
            events.len(),
            2,
            "Frag detonation must chain-hit nearby Molotov via GrenadeActor::hit + ai"
        );
        assert!(!events[0].is_fire);
        assert!(events[1].is_fire);
        assert!(session.gameplay_tick.grenade_explosions.projectiles.is_empty());

        // Terminal fall speed beyond GRENADE_FALL_SPEED_LIMIT / BOTTLE_FALL_SPEED_LIMIT discards projectile.
        assert!(session
            .gameplay_tick
            .grenade_explosions
            .throw_projectile_with_velocity(
                ThrowableKind::FragGrenade,
                [0.0, 200.0, 0.0],
                [0.0, -(GRENADE_FALL_SPEED_LIMIT + 5.0), 0.0],
            ));
        let discard_events = session.tick_throwables(16, 0.0).unwrap();
        assert!(discard_events.is_empty());
        assert!(session.gameplay_tick.grenade_explosions.projectiles.is_empty());

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(session.owned_counts().unwrap(), MissionOwnedCounts::default());
    }
}
