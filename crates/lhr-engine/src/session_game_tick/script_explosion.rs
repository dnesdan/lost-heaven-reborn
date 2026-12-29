//! Synchronous mission binding for EXPLOSION. The actor traversal, visibility
//! fallback, radial power and effect order belong to game_housekeeping.
//! This adapter supplies the session's current owners, with no second damage
//! event for the projectile or vehicle passes.
#![forbid(unsafe_code)]

use super::{
    ActorReferenceId, ActorVtable, CollisionLineOutputs, CollisionLineRequest,
    CollisionTraversalState, FrameKey, FrameKind, MissionLoadSession, MissionScriptTickReport,
    MissionScriptTickState, ModelArena, NoDynamicCollisionResolver, MAX_LOOKUP_VISITS,
};
use crate::frame_sound::SoundKey;
use crate::game_collision::GameCollision;
use crate::game_housekeeping::{
    self as game, ExplosionActorHit, ExplosionChildView, FrameId, NewExplosionBackend,
    NewExplosionParams, FRAME_TYPE_JOINT, FRAME_TYPE_VISUAL,
};
use crate::original_program::ScriptExplosion;
use lhr_assets::klz::PrimitiveId;

#[path = "script_explosion/car.rs"]
mod car;
#[path = "script_explosion/host.rs"]
mod host;
#[path = "script_explosion/level.rs"]
mod level;
#[path = "script_explosion/traffic.rs"]
mod traffic;

// mafia-re 2a0d9f5 game/mission/game.h:126.
const SOUND_EXPLOSION: i32 = 0x12;

struct LiveExplosion<'a> {
    session: &'a mut MissionLoadSession,
    state: &'a mut MissionScriptTickState,
    report: &'a mut MissionScriptTickReport,
    source: AreaSource,
    range: f32,
    power: f32,
    sound: Option<SoundKey>,
    failure: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AreaSource {
    Script,
    Grenade,
    Vehicle,
    MolotovFire,
}

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3767-3775,
    // game/mission/game.cpp:3168-3296 (GAME RVAs 0x1aae10, 0x1ab680).
    pub(in crate::mission_load_session) fn script_explosion(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        command: ScriptExplosion,
    ) -> Result<(), String> {
        let frame = self
            .resolve_live_actor_frame(command.source)
            .ok_or("EXPLOSION source frame unavailable")?;
        let params = NewExplosionParams {
            actor: Some(command.source),
            pos: position(&mut self.arena, frame)?,
            range: f32::from_bits(command.range_bits),
            power: f32::from_bits(command.power_bits),
            damage: true,
            big: false,
            smoke: true,
            sound: SOUND_EXPLOSION,
        };
        if !params.range.is_finite() || !params.power.is_finite() {
            return Err("EXPLOSION non-finite parameters".into());
        }
        let mut backend = LiveExplosion::new(
            self,
            state,
            report,
            AreaSource::Script,
            params.range,
            params.power,
        );
        // Hit can re-enter another script. The backend supplies both
        // actor lists directly from their current owner on each access.
        game::new_explosion(&[], &[], params, &mut backend);
        backend.finish()
    }
}

impl<'a> LiveExplosion<'a> {
    fn new(
        session: &'a mut MissionLoadSession,
        state: &'a mut MissionScriptTickState,
        report: &'a mut MissionScriptTickReport,
        source: AreaSource,
        range: f32,
        power: f32,
    ) -> Self {
        Self {
            session,
            state,
            report,
            source,
            range,
            power,
            sound: None,
            failure: None,
        }
    }

    fn finish(self) -> Result<(), String> {
        self.failure.map_or(Ok(()), Err)
    }
}

fn position(arena: &mut ModelArena, frame: FrameKey) -> Result<[f32; 3], String> {
    let pos = arena
        .frame_world_position(frame)
        .map_err(|error| format!("EXPLOSION world position: {error:?}"))?;
    if pos.iter().all(|v| v.is_finite()) {
        Ok(pos)
    } else {
        Err("EXPLOSION invalid world position".into())
    }
}

impl LiveExplosion<'_> {
    fn any_direct_child(
        &mut self,
        root: FrameKey,
        mut visible: impl FnMut(&mut Self, FrameKey) -> Result<bool, String>,
    ) -> Result<bool, String> {
        let mut next = self
            .session
            .arena
            .links(root)
            .map_err(|e| format!("EXPLOSION root: {e:?}"))?
            .child;
        let mut remaining = MAX_LOOKUP_VISITS;
        while let Some(frame) = next {
            if remaining == 0 {
                return Err("EXPLOSION cyclic frame hierarchy".into());
            }
            remaining -= 1;
            if visible(self, frame)? {
                return Ok(true);
            }
            if self.failure.is_some() {
                break;
            }
            next = self
                .session
                .arena
                .links(frame)
                .map_err(|e| format!("EXPLOSION link: {e:?}"))?
                .next;
        }
        Ok(false)
    }
}

// The live KLZ owner exposes the static-only segment through TestLineV.
// It uses the same finite segment and excludes dynamic bodies. Its grid
// traversal is not a port of TestLineHStatic's horizontal cell order.
fn blocked(collision: &GameCollision, origin: [f32; 3], delta: [f32; 3]) -> Result<bool, String> {
    if delta == [0.0; 3] {
        return Ok(false);
    }
    let request = CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask: 0,
    };
    collision
        .test_line_v(
            &request,
            &mut CollisionLineOutputs::default(),
            &mut CollisionTraversalState::default(),
            &mut NoDynamicCollisionResolver,
        )
        .map(|hit| hit.is_some_and(|h| h.fraction < 1.0))
        .map_err(|error| format!("EXPLOSION static line: {error:?}"))
}

impl LiveExplosion<'_> {
    fn report_limit(&mut self, reason: &'static str) {
        if !self.state.explosion_limits.contains(&reason) {
            self.state.explosion_limits.push(reason);
        }
    }

    // NewExplosion's original callbacks do not return host errors. Once
    // interrupted, suppress every later callback, including random draws,
    // and leave the program on the failed command with its effects intact.
    fn apply<T: Default>(&mut self, step: impl FnOnce(&mut Self) -> Result<T, String>) -> T {
        if self.failure.is_some() {
            return T::default();
        }
        step(self).unwrap_or_else(|error| {
            self.failure = Some(error);
            T::default()
        })
    }

    fn frame(&self, actor: ActorReferenceId) -> Result<FrameKey, String> {
        self.session
            .resolve_live_actor_frame(actor)
            .ok_or_else(|| format!("EXPLOSION missing or stale frame for {actor:?}"))
    }

    fn random(&self) -> Result<u32, String> {
        self.session
            .game_inline
            .random_source()
            .next_raw()
            .ok_or_else(|| "EXPLOSION lost game random source".into())
    }

    fn sound_key(&self, frame: FrameId) -> Result<SoundKey, String> {
        self.sound
            .filter(|key| key.frame() == FrameKey(frame))
            .ok_or_else(|| "EXPLOSION sound identity changed".into())
    }

    fn hit_detector(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let world = &mut self
            .session
            .loader
            .as_mut()
            .ok_or("EXPLOSION lost mission")?
            .content
            .actors
            .world;
        let parked = world
            .state(actor)
            .map_err(|e| format!("EXPLOSION detector: {e:?}"))?
            .act_state()
            != crate::actor_world::ACTSTATE_ACTIVE;
        let accepted = world.detector_explosion_hit(
            &self.session.arena,
            &mut self.session.collision,
            actor,
            self.session.game_inline.act_state_changed_mut(),
        )?;
        // Hits inside a VM pass change the PC now, but publish activation
        // at the end of that pass. Gameplay hits precede the script pass.
        if self.source == AreaSource::Script
            && accepted
            && parked
            && !self.state.pending_detector_uses.contains(&actor)
        {
            self.state.pending_detector_uses.push(actor);
        }
        Ok(())
    }

    fn actor_vtable(&self, actor: ActorReferenceId) -> Result<ActorVtable, String> {
        self.session
            .loader
            .as_ref()
            .ok_or("EXPLOSION lost mission")?
            .content
            .actors
            .world
            .state(actor)
            .map(|base| base.vtable)
            .map_err(|e| format!("EXPLOSION target: {e:?}"))
    }

    fn hit(&mut self, hit: ExplosionActorHit<ActorReferenceId>) -> Result<(), String> {
        let actor = hit.target;
        match self.actor_vtable(actor)? {
            ActorVtable::Human | ActorVtable::Player | ActorVtable::Entity => {
                // _explosion passes NULL for ordinary hits. Do not invent
                // player credit or trigger a HIT_FROM_PLAYER event.
                self.session.damage_mission_human_explosion(
                    self.state,
                    self.report,
                    hit.attacker,
                    actor,
                    hit.power,
                )?;
            }
            ActorVtable::Detector => self.hit_detector(actor)?,
            ActorVtable::Car | ActorVtable::CarEx => {
                let frame = self.frame(actor)?;
                self.session
                    .damage_vehicle_from_explosion(frame, hit.v2, hit.power)?;
            }
            ActorVtable::TrafficCar => self.hit_traffic_cars(hit)?,
            ActorVtable::PublicPhysics | ActorVtable::BoxNew => {
                self.hit_physical_object(hit)?;
            }
            ActorVtable::DynObject => {
                let target_pos = self
                    .frame(actor)
                    .and_then(|f| position(&mut self.session.arena, f))
                    .unwrap_or(hit.v2);
                let delta = crate::native_transform::vector_sub(target_pos, hit.v2);
                let dir = crate::native_transform::vector_set_normalized(delta);
                let impulse = crate::native_transform::vector_scale(dir, hit.power.max(0.0));
                let world = &mut self
                    .session
                    .loader
                    .as_mut()
                    .ok_or("EXPLOSION lost mission")?
                    .content
                    .actors
                    .world;
                if let Ok(dyn_obj) = world.dyn_object_mut(actor) {
                    dyn_obj.apply_external_impulse(target_pos, impulse);
                }
                let _ = world.set_actor_act_state(
                    actor,
                    crate::actor_world::ACTSTATE_ACTIVE,
                    Some(self.session.game_inline.act_state_changed_mut()),
                );
            }
            ActorVtable::Bottle => {
                let target_pos = self
                    .frame(actor)
                    .and_then(|f| position(&mut self.session.arena, f))
                    .unwrap_or(hit.v2);
                let delta = crate::native_transform::vector_sub(target_pos, hit.v2);
                let dir = crate::native_transform::vector_set_normalized(delta);
                let impulse = crate::native_transform::vector_scale(dir, hit.power.max(0.0));
                let world = &mut self
                    .session
                    .loader
                    .as_mut()
                    .ok_or("EXPLOSION lost mission")?
                    .content
                    .actors
                    .world;
                if let Ok(bottle) = world.bottle_mut(actor) {
                    bottle.apply_absolute_impulse(impulse);
                }
                let _ = world.set_actor_act_state(
                    actor,
                    crate::actor_world::ACTSTATE_ACTIVE,
                    Some(self.session.game_inline.act_state_changed_mut()),
                );
            }
            ActorVtable::Dog => {
                let damage = if hit.power.is_finite() && hit.power > 0.0 {
                    hit.power
                } else {
                    0.0
                };
                let world = &mut self
                    .session
                    .loader
                    .as_mut()
                    .ok_or("EXPLOSION lost mission")?
                    .content
                    .actors
                    .world;
                let died = if let Ok(dog) = world.dog_mut(actor) {
                    dog.energy = (dog.energy - damage).max(0.0);
                    dog.energy <= 0.0
                } else {
                    false
                };
                if died {
                    let _ = world.set_actor_dead(actor, true);
                }
            }
            ActorVtable::Airplane => {
                let damage = if hit.power.is_finite() && hit.power > 0.0 {
                    hit.power
                } else {
                    0.0
                };
                let (plane_pos, plane_dir) = self
                    .frame(actor)
                    .ok()
                    .map(|f| {
                        let p = position(&mut self.session.arena, f).unwrap_or(hit.v2);
                        let d = self
                            .session
                            .arena
                            .frame_world_direction(f)
                            .unwrap_or([0.0, 0.0, 1.0]);
                        (p, d)
                    })
                    .unwrap_or((hit.v2, [0.0, 0.0, 1.0]));
                let to_blast = crate::native_transform::vector_sub(hit.v2, plane_pos);
                // Right axis in XZ plane: (dir.z, 0, -dir.x); positive dot => right engine.
                let right_dot = to_blast[0] * plane_dir[2] - to_blast[2] * plane_dir[0];
                let hit_right = right_dot >= 0.0;
                let world = &mut self
                    .session
                    .loader
                    .as_mut()
                    .ok_or("EXPLOSION lost mission")?
                    .content
                    .actors
                    .world;
                let mut synced = None;
                let mut destroyed = false;
                if let Ok(plane) = world.airplane_mut(actor) {
                    if hit_right && plane.engine_energy_right > 0.0 {
                        plane.engine_energy_right = (plane.engine_energy_right - damage).max(0.0);
                    } else if !hit_right && plane.engine_energy_left > 0.0 {
                        plane.engine_energy_left = (plane.engine_energy_left - damage).max(0.0);
                    } else if plane.engine_energy_right > 0.0 {
                        plane.engine_energy_right = (plane.engine_energy_right - damage).max(0.0);
                    } else {
                        plane.engine_energy_left = (plane.engine_energy_left - damage).max(0.0);
                    }
                    destroyed = plane.is_destroyed();
                    synced = Some((plane.engine_energy_left, plane.engine_energy_right));
                }
                if destroyed {
                    let _ = world.set_actor_dead(actor, true);
                }
                if let Some((left, right)) = synced {
                    if let Some(script_plane) = self.state.m62.airplanes.get_mut(&actor.identity())
                    {
                        script_plane.engine_energy_left = left;
                        script_plane.engine_energy_right = right;
                        script_plane.destroyed = destroyed;
                    }
                }
            }
            ActorVtable::Seagull
            | ActorVtable::Turnout
            | ActorVtable::Wagon
            | ActorVtable::Irenka
            | ActorVtable::Scatter => {}
            ActorVtable::Pumper => {
                // mafia-re 2a0d9f5 game/actors/C_pumper.cpp:447-457,
                // 1230-1263,1448-1465. Keep the original frame and its
                // collisions owned until AddFreePerson can take the copy.
                use crate::pumper_actor::{
                    PUMPER_STATE_AT_PUMP, PUMPER_STATE_PANIC, PUMPER_STATE_TURN, PUMPER_STATE_WALK,
                };
                let state = self
                    .session
                    .loader
                    .as_ref()
                    .ok_or("EXPLOSION lost mission")?
                    .content
                    .actors
                    .world
                    .pumper(actor)
                    .map_err(|e| format!("EXPLOSION pumper: {e:?}"))?
                    .state;
                if !matches!(
                    state,
                    PUMPER_STATE_PANIC | PUMPER_STATE_WALK | PUMPER_STATE_TURN
                        ..=PUMPER_STATE_AT_PUMP
                ) {
                    self.report_limit("PumperPanic lacks the live AddFreePerson handoff");
                }
            }
            ActorVtable::Railway => {
                self.report_limit("C_railway::Hit has no live explosion binding")
            }
            ActorVtable::Base
                if crate::actor_world::is_permissive_original_actor_kind(
                    self.actor_type(actor),
                ) =>
            {
                self.report_limit("A permissive base actor has no derived explosion hit owner");
            }
            ActorVtable::Opaque(_) => self.report_limit("Opaque actor has no explosion hit owner"),
            // mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.cpp:154-159
            // (folded false-return override, vtable GAME 0x623c28).
            // This subtype declines Hit despite having a live body.
            ActorVtable::DropInWeapon => {}
            // mafia-re 2a0d9f5 game/actors/C_door.cpp:72-83.
            // _explosion supplies no mesh for the property check.
            ActorVtable::Door => {}
            // C_actor::Hit declines the hit (mafia-re 2a0d9f5
            // game/actors/C_actor.cpp:1360-1364). Do not assign health
            // or spawn a substitute physics body for unrepresented types.
            _ => {}
        }
        Ok(())
    }
}

impl NewExplosionBackend<ActorReferenceId> for LiveExplosion<'_> {
    type LocalCollision = PrimitiveId;

    fn explosion_actors(&self) -> Option<[&[ActorReferenceId]; 2]> {
        let lists = &self.session.actor_lists;
        Some([&lists.active_actors, &lists.inactive_actors])
    }

    fn receives_explosion(&mut self, actor: ActorReferenceId) -> bool {
        self.apply(|this| {
            if this.source == AreaSource::Script {
                return Ok(true);
            }
            // Only the delayed host fuse has already charged its player.
            // Script cars enter through the full Script branch above.
            if this.source == AreaSource::Vehicle
                && this.session.resolve_gameplay_player_actor() == Some(actor)
            {
                return Ok(false);
            }
            let kind = this.actor_vtable(actor)?;
            if matches!(
                kind,
                ActorVtable::BoxNew
                    | ActorVtable::PublicPhysics
                    | ActorVtable::DynObject
                    | ActorVtable::Bottle
                    | ActorVtable::Dog
                    | ActorVtable::Airplane
            ) {
                return Ok(this.source != AreaSource::MolotovFire);
            }
            Ok(matches!(
                kind,
                ActorVtable::Human
                    | ActorVtable::Player
                    | ActorVtable::Entity
                    | ActorVtable::Detector
            ))
        })
    }

    fn actor_type(&mut self, actor: ActorReferenceId) -> u32 {
        self.apply(|this| {
            this.session
                .loader
                .as_ref()
                .ok_or("EXPLOSION lost mission")?
                .content
                .actors
                .world
                .actor_type_word(actor)
                .map_err(|error| format!("EXPLOSION actor: {error:?}"))
        })
    }

    fn actor_world_pos(&mut self, actor: ActorReferenceId) -> [f32; 3] {
        self.apply(|this| {
            let frame = this.frame(actor)?;
            position(&mut this.session.arena, frame)
        })
    }

    fn actor_children(&mut self, actor: ActorReferenceId) -> Vec<ExplosionChildView> {
        let mut views = Vec::new();
        self.any_actor_child(actor, |_, child| {
            views.push(child);
            false
        });
        views
    }

    fn any_actor_child(
        &mut self,
        actor: ActorReferenceId,
        mut visible: impl FnMut(&mut Self, ExplosionChildView) -> bool,
    ) -> bool {
        self.apply(|this| {
            let root = this.frame(actor)?;
            this.any_direct_child(root, |this, frame| {
                let arena = &mut this.session.arena;
                let frame_type = match arena
                    .state(frame)
                    .map_err(|e| format!("EXPLOSION child: {e:?}"))?
                    .kind
                {
                    FrameKind::Joint => FRAME_TYPE_JOINT,
                    FrameKind::Mesh
                    | FrameKind::Singlemesh
                    | FrameKind::Lensflare
                    | FrameKind::Projector => FRAME_TYPE_VISUAL,
                    _ => return Ok(false),
                };
                let world_pos = position(arena, frame)?;
                Ok(visible(
                    this,
                    ExplosionChildView {
                        frame_type,
                        world_pos,
                    },
                ))
            })
        })
    }

    fn test_line_h_static_blocked(&mut self, pos: [f32; 3], dir: [f32; 3]) -> bool {
        self.apply(|this| blocked(&this.session.collision, pos, dir))
    }

    fn actor_hit(&mut self, hit: ExplosionActorHit<ActorReferenceId>) {
        self.apply(|this| this.hit(hit));
    }

    fn traffic_explosion(&mut self, pos: [f32; 3], range: f32, power: f32) {
        self.apply(|this| this.hit_pedestrians(pos, range, power));
    }

    fn find_static_colls_in_locality(
        &mut self,
        pos: [f32; 3],
        radius: f32,
        mat_min: u8,
        mat_max: u8,
    ) -> Vec<PrimitiveId> {
        self.apply(|this| this.local_collisions(pos, radius, mat_min, mat_max))
    }

    fn local_collision_frame(&mut self, coll: PrimitiveId) -> Option<FrameId> {
        self.apply(|this| Ok(this.local_volume(coll)?.frame.map(|frame| frame.0)))
    }

    fn local_collision_flags(&mut self, coll: PrimitiveId) -> u32 {
        self.apply(|this| Ok(this.local_volume(coll)?.properties))
    }

    fn local_frame_position(&mut self, frame: FrameId) -> [f32; 3] {
        self.apply(|this| position(&mut this.session.arena, FrameKey(frame)))
    }

    fn disable_static_coll(&mut self, coll: PrimitiveId) {
        self.apply(|this| this.disable_volume(coll))
    }

    fn break_glass(&mut self, frame: FrameId, dir: [f32; 3], name: &str, flag: bool) {
        debug_assert!(flag);
        self.apply(|this| this.shatter_pane(FrameKey(frame), dir, name));
    }

    fn create_crash_model(&mut self, frame: FrameId, pos: [f32; 3], dir: [f32; 3], power: f32) {
        self.apply(|this| this.crash_frame(FrameKey(frame), pos, dir, power));
    }

    fn create_particle(&mut self, particle: i32, pos: [f32; 3], _dir: [f32; 3], _flags: u32) {
        self.apply(|this| {
            debug_assert_eq!(particle, game::PARTICLE_EXPLOSION);
            this.session
                .gameplay_tick
                .grenade_explosions
                .start_fireball(pos, this.range, this.power);
            Ok(())
        });
    }

    fn game_effects_option(&self) -> i32 {
        self.session.mission_options.get_game_effects()
    }

    fn game_sounds_option(&self) -> i32 {
        self.session.mission_options.get_game_sounds()
    }

    fn rnd_mod(&mut self, n: i32) -> i32 {
        self.apply(|this| Ok(game::rnd_mod(this.random()?, n)))
    }

    fn new_smoke_trail(&mut self, pos: [f32; 3], min_speed: f32, max_speed: f32) {
        self.apply(|this| {
            // mafia-re 2a0d9f5 game/mission/game.cpp:3302-3323. Test
            // the next preloaded slot, without searching for another one.
            // Missing and busy slots consume neither random draws nor a turn.
            let pool = &this.session.track_resources;
            let index = pool.num_smoke_trails as usize;
            let Some(slot) = pool
                .smoke_trails
                .get(index)
                .ok_or("EXPLOSION invalid smoke slot")?
            else {
                return Ok(());
            };
            let key = FrameKey(slot.frame.0);
            this.session
                .arena
                .frame(key)
                .map_err(|e| format!("EXPLOSION smoke frame: {e:?}"))?;
            let frame = this.session.arena.lookup_reference(key);
            let active = &this.session.gameplay_tick.grenade_explosions.smoke_trails;
            if active.iter().any(|trail| trail.source_frame == Some(frame)) {
                return Ok(());
            }
            // The PC constructs the three components right to left.
            let z = game::rnd_unit(this.random()?);
            let y = game::rnd_unit(this.random()?);
            let x = game::rnd_unit(this.random()?);
            let speed = game::rnd_unit(this.random()?);
            this.session
                .gameplay_tick
                .grenade_explosions
                .spawn_blast_trail(Some(frame), pos, min_speed, max_speed, [x, y, z, speed]);
            this.session.track_resources.num_smoke_trails =
                ((index + 1) % crate::game_track_resources::MAX_SMOKE_TRAILS) as i32;
            this.report_limit("NewSmokeTrail uses host motion and lifetime for the preloaded slot");
            Ok(())
        });
    }

    fn create_track_effect_grenade(&mut self, pos: [f32; 3]) {
        self.apply(|this| this.grenade_track(pos));
    }

    fn traffic_new_panic(&mut self, pos: [f32; 3]) {
        self.apply(|this| this.panic_pedestrians(pos));
    }

    fn create_sound_frame(&mut self) -> Option<FrameId> {
        self.apply(|this| {
            let sound = this.session.create_explosion_sound()?;
            this.sound = Some(sound);
            Ok(Some(sound.frame().0))
        })
    }

    fn sound_set_pos(&mut self, sound: FrameId, pos: [f32; 3]) {
        self.apply(|this| {
            let key = this.sound_key(sound)?;
            this.session
                .arena
                .set_frame_position(key.frame(), pos)
                .map_err(|e| format!("EXPLOSION SetPos: {e:?}"))
        });
    }

    fn sound_update(&mut self, sound: FrameId) {
        self.apply(|this| {
            let key = this.sound_key(sound)?;
            this.session
                .arena
                .update_frame(key.frame())
                .map_err(|e| format!("EXPLOSION Update: {e:?}"))?;
            Ok(())
        });
    }

    fn sound_table_construct(&mut self, sound: FrameId, id: i32) -> bool {
        self.apply(|this| {
            let key = this.sound_key(sound)?;
            this.session.construct_sound_in_session(key, id as u32)
        })
    }

    fn play_3d_sound(&mut self, sound: FrameId) {
        self.apply(|this| {
            let key = this.sound_key(sound)?;
            this.session.finish_explosion_sound(key, true)
        });
    }

    fn release_sound(&mut self, sound: FrameId) {
        self.apply(|this| {
            let key = this.sound_key(sound)?;
            this.session.finish_explosion_sound(key, false)
        });
    }

    fn add_shoot_light(&mut self, _pos: [f32; 3], range: f32, time: i32, _flags: u16) {
        self.apply(|this| {
            this.session
                .gameplay_tick
                .grenade_explosions
                .flash_fireball(range, time as u32);
            Ok(())
        });
    }
}
