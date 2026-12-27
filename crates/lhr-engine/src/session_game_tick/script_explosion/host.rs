//! Bind host detonation events to the same live hit owners as EXPLOSION.
//! The projectile simulation and the vehicle pass already presented them.
#![forbid(unsafe_code)]

use super::super::{human_damage::MissionHumanHit, mission_script_tick};
use super::{
    game, position, ActorReferenceId, ActorVtable, AreaSource, LiveExplosion, MissionLoadSession,
    NewExplosionBackend,
};
use crate::game_tail_helpers::CFire;
use crate::grenade_explosions::ExplosionEvent;

impl MissionLoadSession {
    // The two slices are the freshly emitted events on either side of
    // tick_vehicle_damage. Script EXPLOSION never joins either slice.
    pub(in crate::mission_load_session::game_tick) fn apply_gameplay_explosions(
        &mut self,
        projectiles: &[ExplosionEvent],
        wrecks: &[ExplosionEvent],
        dt_ms: u32,
    ) -> Result<(), String> {
        // All victims and events in this pass share one dispatch budget.
        // dispatch_death_event still caps each individual program, so one
        // runaway DEATH handler cannot starve the next victim.
        let mut remaining = mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET;
        for (events, source) in [
            (projectiles, AreaSource::Grenade),
            (wrecks, AreaSource::Vehicle),
        ] {
            for event in events {
                // A Molotov's impact is only ignition. Its C_fire timer
                // deals damage independently of the cosmetic burst.
                if !event.is_fire {
                    self.apply_area_hit(
                        source,
                        event.pos,
                        event.radius,
                        event.power,
                        &mut remaining,
                    )?;
                }
            }
        }

        // mafia-re 2a0d9f5 game/tools.cpp:164-173,207-266. The main
        // ground fire is born with its full lifetime in the projectile
        // pass. Start the timer then and step it as the same zone ages.
        // Attached fires are not represented by the host trajectory.
        for index in 0..self.gameplay_tick.grenade_explosions.fire_zones.len() {
            let zone = &mut self.gameplay_tick.grenade_explosions.fire_zones[index];
            if zone.is_small_fire || zone.remaining_ms == 0 || zone.damage_dps <= 0.0 {
                continue;
            }
            let Some(timer) = &mut zone.human_hit_timer else {
                let draw = self
                    .game_inline
                    .random_source()
                    .next_raw()
                    .ok_or("fire lost game random source")?;
                zone.human_hit_timer = Some(CFire::damage_timer(game::rnd_mod(draw, 100) as u32));
                continue;
            };
            if timer.tick(dt_ms) {
                let life = i32::try_from(zone.remaining_ms).map_err(|_| "invalid fire lifetime")?;
                let power = CFire::damage_for_life(life, zone.damage_dps);
                let (pos, radius) = (zone.pos, zone.radius_m);
                self.apply_area_hit(AreaSource::MolotovFire, pos, radius, power, &mut remaining)?;
            }
        }
        Ok(())
    }

    fn apply_area_hit(
        &mut self,
        source: AreaSource,
        pos: [f32; 3],
        range: f32,
        power: f32,
        remaining: &mut usize,
    ) -> Result<(), String> {
        if range <= 0.0 || power <= 0.0 {
            return Ok(());
        }
        if !pos.iter().all(|v| v.is_finite()) || !range.is_finite() || !power.is_finite() {
            return Err("invalid gameplay area hit".into());
        }
        let result = self.with_human_hit_state(|session, state, report| {
            report.budget_remaining = *remaining;
            let mut backend = LiveExplosion::new(session, state, report, source, range, power);
            if source == AreaSource::MolotovFire {
                game::visit_area_actors([&[], &[]], &mut backend, |backend, actor| {
                    if backend.receives_explosion(actor) {
                        backend.apply(|this| this.fire_hit(actor, pos));
                    }
                });
            } else {
                // mafia-re 2a0d9f5 game/actors/C_grenade.cpp:77-104 and
                // game/mission/game.cpp:3267-3295. The grenade itself is
                // the exploder, never the thrower. There is no temporary
                // grenade actor in the host list. Ordinary hits use NULL.
                game::apply_explosion_damage([&[], &[]], None, pos, range, power, &mut backend);
            }
            *remaining = backend.report.budget_remaining;
            backend.finish()
        });
        // Like an ordinary gameplay shot, publish detector activations and
        // deaths before the upcoming script pass, after the reverse walk.
        mission_script_tick::synchronize_actor_lists(self);
        result
    }
}

impl LiveExplosion<'_> {
    fn fire_hit(&mut self, actor: ActorReferenceId, origin: [f32; 3]) -> Result<(), String> {
        let frame = self.frame(actor)?;
        let at = position(&mut self.session.arena, frame)?;
        // C_fire uses a strict sphere, no occlusion test or radial falloff.
        if game::area_distance_squared(at, origin) < self.range * self.range {
            if self.actor_vtable(actor)? == ActorVtable::Detector {
                self.hit_detector(actor)?;
            } else {
                self.session.apply_mission_human_hit(
                    self.state,
                    self.report,
                    None,
                    actor,
                    MissionHumanHit::Fire { power: self.power },
                )?;
            }
        }
        Ok(())
    }
}
