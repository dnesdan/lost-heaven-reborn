//! Synchronous CAR_EXPLOSION. The full session owns the victim walk, seat
//! callbacks and vehicle retirement. The host retains its existing spatial
//! audio and fireball in place of a second NewExplosion presentation.
#![forbid(unsafe_code)]

use super::{
    blocked, game, position, ActorReferenceId, AreaSource, LiveExplosion, MissionLoadSession,
    MissionScriptTickReport, MissionScriptTickState,
};
use crate::human_actor::{ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER, HUMAN_ACTION_DEAD};

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:5639-5646 and
    // game/vehicles/C_car.cpp:1890-1891,2009-2023. NewExplosion arguments
    // and the independent reverse seat walk verified at Game.exe RVAs
    // 0x21eba-0x21f02 and 0x22a3c-0x22ab5 respectively.
    pub(in crate::mission_load_session) fn script_car_explosion(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        car: ActorReferenceId,
    ) -> Result<(), String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("CAR_EXPLOSION lost mission")?
            .content
            .actors
            .world;
        if world.actor_type_word(car).map_err(car_error)? != ACTOR_CAR {
            return Ok(());
        }
        let frame = self
            .resolve_live_actor_frame(car)
            .ok_or("CAR_EXPLOSION missing car frame")?;
        let root = self.arena.lookup_reference(frame);
        let center = position(&mut self.arena, frame)?;
        let net_direct = world.state(car).map_err(car_error)?.is_net_direct();
        let Some(event) = self.begin_script_vehicle_blast(root, center) else {
            // A nested death callback can reach the same car again before
            // the outer call publishes its dead flag.
            return Ok(());
        };
        if !net_direct {
            let player_pos = self.game_inline.player_pos();
            let mut backend = LiveExplosion::new(
                self,
                state,
                report,
                AreaSource::Script,
                event.radius,
                event.power,
            );
            game::apply_explosion_damage(
                [&[], &[]],
                Some(car),
                center,
                event.radius,
                event.power,
                &mut backend,
            );
            backend.finish()?;
            // Only a standalone host without a player actor has no live
            // energy bank. Do not charge a seated or protected player here.
            if self.resolve_gameplay_player_actor().is_none() {
                let delta = crate::native_transform::vector_sub(player_pos, center);
                if !blocked(&self.collision, center, delta)? {
                    let damage = crate::grenade_explosions::radial_damage(
                        center,
                        event.radius,
                        event.power,
                        player_pos,
                    );
                    self.gameplay_tick
                        .combat
                        .apply_player_damage(damage.round() as i32);
                }
            }
            self.apply_script_vehicle_host_reactions(event, player_pos);
        }
        if self.resolve_live_actor_frame(car) != Some(frame) {
            return Err("CAR_EXPLOSION source changed during blast".into());
        }
        self.finish_script_vehicle_parts(frame, net_direct);
        self.kill_wreck_occupants(state, report, car)?;
        if self.gameplay_tick.in_car == Some(car) {
            Self::stop_disabled_controls(&mut self.gameplay_tick, &mut self.arena);
            Self::restore_brake_lights_in_arena(&mut self.gameplay_tick, &mut self.arena);
            self.game_inline.set_player_speed(0.0);
        }
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("CAR_EXPLOSION lost mission")?
            .content
            .actors
            .world;
        let vehicle = world.car_mut(car).map_err(car_error)?;
        vehicle.clear_exploded_motor_energy()?;
        vehicle.disable_drive()?;
        vehicle.set_gear(0)?;
        Self::set_car_entry_in_world(vehicle, car, &mut self.using_object, true)?;
        world.set_actor_dead(car, true).map_err(car_error)?;
        if self
            .gameplay_tick
            .lockpick
            .is_some_and(|pick| pick.car_actor == car)
        {
            self.cancel_lockpick();
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:8902-8959. A seated human
    // ignores ordinary radial damage. The wreck kills its own occupants
    // directly, even for net_direct. Keep the live car in the absence of
    // a replacement model. Do not claim the burnt model or final pose.
    fn kill_wreck_occupants(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        car: ActorReferenceId,
    ) -> Result<(), String> {
        let seats = self
            .loader
            .as_ref()
            .ok_or("CAR_EXPLOSION lost seats")?
            .content
            .actors
            .world
            .car(car)
            .map_err(car_error)?
            .num_seats();
        for index in (0..seats).rev() {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("CAR_EXPLOSION lost seats")?
                .content
                .actors
                .world;
            let Some(actor) = world.car(car).map_err(car_error)?.seat_owner(index) else {
                continue;
            };
            if !matches!(
                world.actor_type_word(actor).map_err(car_error)?,
                ACTOR_PLAYER | ACTOR_ENTITY
            ) {
                continue;
            }
            let human = world.human_mut(actor).map_err(car_error)?;
            if human.car() != Some(car) {
                continue;
            }
            if human.alive() {
                human.begin_forced_death();
                world
                    .state_mut_inner(actor)
                    .map_err(car_error)?
                    .set_alive(false);
                self.finish_human_death(state, report, actor)?;
            }
            let human = self
                .loader
                .as_mut()
                .ok_or("CAR_EXPLOSION lost occupant")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(car_error)?;
            let player = self.game_inline.get_player() == Some(actor);
            if let Some(hud) = &mut self.indicators {
                if human.wingman() >= 0 {
                    hud.player_set_wingman_lives(human.wingman() as u32, 0);
                }
                if player {
                    hud.player_set_lives(0);
                }
            }
            if player {
                let combat = &mut self.gameplay_tick.combat;
                combat.apply_player_damage(combat.player_health);
            }
            human.set_vehicle_action(HUMAN_ACTION_DEAD);
        }
        Ok(())
    }
}

fn car_error(error: crate::actor_world::ActorWorldError) -> String {
    format!("CAR_EXPLOSION actor: {error:?}")
}
