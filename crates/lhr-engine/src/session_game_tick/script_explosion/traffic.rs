//! Forward blast hits to live city and physical owners.
#![forbid(unsafe_code)]

use super::super::city_tick;
use super::{blocked, position, ActorReferenceId, ExplosionActorHit, FrameKey, LiveExplosion};
use crate::native_transform::{
    vector_add, vector_dot, vector_scale, vector_set_normalized, vector_sub,
};
use crate::traffic_generator::{self, TrafficExplosionBackend};

impl LiveExplosion<'_> {
    // mafia-re 2a0d9f5 game/vehicles/C_trf_c.cpp:3920-3940. The city
    // tick's live pool is v_elems_external. Mission cars have their own Hit.
    pub(super) fn hit_traffic_cars(
        &mut self,
        hit: ExplosionActorHit<ActorReferenceId>,
    ) -> Result<(), String> {
        for index in (0..self.session.traffic_car_statics.v_elems_external.len()).rev() {
            let element = &self.session.traffic_car_statics.v_elems_external[index];
            if !element.active {
                continue;
            }
            let Some(car) = element.car else {
                self.report_limit("C_traffic_car::Hit lacks a live car in an active pool slot");
                continue;
            };
            let frame = self.frame(car)?;
            if element.frame != Some(frame) {
                return Err("EXPLOSION traffic car model changed".into());
            }
            let pos = position(&mut self.session.arena, frame)?;
            let power = crate::grenade_explosions::radial_damage(hit.v2, hit.v3[0], hit.power, pos);
            if power > 0.0 {
                self.session
                    .damage_vehicle_from_explosion(frame, hit.v2, power)?;
            }
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/ai/C_person_traffic.cpp:1292-1331, GAME
    // RVA 0x50450 checked against REA. All direct children are eligible.
    pub(super) fn hit_pedestrians(
        &mut self,
        pos: [f32; 3],
        range: f32,
        power: f32,
    ) -> Result<(), String> {
        if !self.session.traffic_generator.tick().all_visible()
            || self.session.gameplay_tick.city_tick.pedestrians.is_empty()
        {
            return Ok(());
        }
        for index in (0..self.session.gameplay_tick.city_tick.pedestrians.len()).rev() {
            if self.failure.is_some() {
                break;
            }
            if self.active_element(index)?.is_none() {
                continue;
            }
            let ped = &self.session.gameplay_tick.city_tick.pedestrians[index];
            let frame = ped.frame;
            traffic_generator::traffic_explosion_hit(
                index,
                ped.pos,
                pos,
                range,
                power,
                self,
                |backend| backend.apply(|this| this.visible_pedestrian_child(frame, pos)),
            );
        }
        Ok(())
    }

    fn active_element(
        &self,
        index: usize,
    ) -> Result<Option<&crate::actor_world::TrafficElement>, String> {
        let ped = &self.session.gameplay_tick.city_tick.pedestrians[index];
        if ped.defeated {
            return Ok(None);
        }
        let world = &self
            .session
            .loader
            .as_ref()
            .ok_or("EXPLOSION lost mission")?
            .content
            .actors
            .world;
        let generator = world
            .traffic_generator(ped.generator)
            .map_err(|e| format!("EXPLOSION pedestrian generator: {e:?}"))?;
        let element = generator
            .elements
            .as_ref()
            .and_then(|v| v.get(ped.element_index))
            .ok_or("EXPLOSION missing pedestrian owner")?;
        if !element.active() {
            return Ok(None);
        }
        if element.frame().map(|model| model.root()) != Some(ped.frame) {
            return Err("EXPLOSION pedestrian model changed".into());
        }
        Ok(Some(element))
    }

    fn visible_pedestrian_child(&mut self, root: FrameKey, pos: [f32; 3]) -> Result<bool, String> {
        self.any_direct_child(root, |this, frame| {
            let delta = vector_sub(position(&mut this.session.arena, frame)?, pos);
            blocked(&this.session.collision, pos, delta).map(|obstructed| !obstructed)
        })
    }

    // mafia-re 2a0d9f5 game/ai/C_person_traffic.cpp:1418-1428,3876-3899.
    // CityTick owns cyclic waypoints, not the native timed panic state.
    pub(super) fn panic_pedestrians(&mut self, pos: [f32; 3]) -> Result<(), String> {
        for index in (0..self.session.gameplay_tick.city_tick.pedestrians.len()).rev() {
            let Some(element) = self.active_element(index)? else {
                continue;
            };
            let kind = element.model_type().read()[2];
            if traffic_generator::is_police_kind(kind)
                || kind == traffic_generator::TRAFFIC_KIND_MAFIOSO
            {
                continue;
            }
            self.random()?;
            self.report_limit("SetPanic uses city waypoints without a timed running state");
            let ped = &mut self.session.gameplay_tick.city_tick.pedestrians[index];
            let n = ped.waypoints.len();
            if n > 1 {
                let target = ped.waypoint_idx % n;
                let prev = (target + n - 1) % n;
                let direction = vector_sub(ped.waypoints[target], ped.waypoints[prev]);
                if vector_dot(vector_sub(ped.pos, pos), direction) < 0.0 {
                    ped.waypoints.reverse();
                    ped.waypoint_idx = n - 1 - prev;
                }
            }
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:910-961. GAME RVA
    // 0x5f760, explosion branch checked against REA through ExternalImpuls.
    pub(super) fn hit_physical_object(
        &mut self,
        hit: ExplosionActorHit<ActorReferenceId>,
    ) -> Result<(), String> {
        let world = &mut self
            .session
            .loader
            .as_mut()
            .ok_or("EXPLOSION lost mission")?
            .content
            .actors
            .world;
        let body = if let Ok(bx) = world.box_new(hit.target) {
            &bx.thing
        } else {
            world.public_physics(hit.target)?
        };
        let direction = vector_set_normalized(vector_sub(body.center, hit.v2));
        let impulse = vector_scale(direction, hit.power);
        let mut point = body.center;
        for (axis, offset) in [(body.dir_y, 0.025), (hit.v1, -0.06), (body.dir_x, -0.04)] {
            let sign = if vector_dot(axis, impulse) > 0.0 {
                offset
            } else {
                -offset
            };
            point = vector_add(point, vector_scale(axis, sign));
        }
        world.explosion_impulse(
            hit.target,
            impulse,
            point,
            self.session.game_inline.act_state_changed_mut(),
        )
    }
}

impl TrafficExplosionBackend for LiveExplosion<'_> {
    fn test_line_h_static(&mut self, origin: [f32; 3], delta: [f32; 3]) -> bool {
        self.apply(|this| blocked(&this.session.collision, origin, delta))
    }

    fn hit_element(
        &mut self,
        index: usize,
        _kind: i32,
        _dir: [f32; 3],
        _part: u32,
        _attacker: Option<traffic_generator::TrafficActorId>,
        damage: f32,
    ) {
        self.apply(|this| {
            let amount = damage.round() as i32;
            if amount <= 0 {
                return Ok(());
            }
            this.report_limit("Traffic Hit uses the city combat health and animation owners");
            let frame = this.session.gameplay_tick.city_tick.pedestrians[index].frame;
            let target = this
                .session
                .sync_pedestrian_combat_target(index)
                .ok_or("EXPLOSION missing pedestrian health")?;
            target.health = target.health.saturating_sub(amount).max(0);
            let defeated = target.health == 0;
            let mut city = std::mem::take(&mut this.session.gameplay_tick.city_tick);
            city_tick::trigger_pedestrian_combat_reaction(
                this.session,
                &mut city,
                frame.0,
                defeated,
            );
            this.session.gameplay_tick.city_tick = city;
            Ok(())
        });
    }
}
