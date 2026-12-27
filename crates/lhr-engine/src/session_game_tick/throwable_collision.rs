//! Finite queries for the host's thrown objects. Only the flight is
//! resolved here. The existing blast and fire owners consume its events.
#![forbid(unsafe_code)]

use super::{flush_vec3, MissionLoadSession};
use crate::actor_world::ActorCollisionResolver;
use crate::collision_query::{
    prepare_line_query, CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState,
};
use crate::game_collision::{GameCollision, DYNCOLLF_UPPER};
use crate::grenade_explosions::{ExplosionEvent, FlightContact, FlightSegment};

fn query_error(error: impl std::fmt::Debug) -> String {
    format!("thrown object collision: {error:?}")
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
        Ok(events)
    }
}
