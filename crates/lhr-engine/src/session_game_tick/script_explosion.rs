//! Synchronous mission binding for EXPLOSION. The actor traversal, visibility
//! fallback, radial power and effect order belong to game_housekeeping.
//! This adapter supplies the session's current owners, with no second damage
//! event for the projectile or vehicle passes.
#![forbid(unsafe_code)]

use super::{
    flush_vec3, on_foot::static_hit_material, ActorReferenceId, ActorVtable, CollisionLineOutputs,
    CollisionLineRequest, CollisionTraversalState, FrameKey, FrameKind, MissionLoadSession,
    MissionScriptTickReport, MissionScriptTickState, ModelArena, NoDynamicCollisionResolver,
    MAX_LOOKUP_VISITS,
};
use crate::frame_sound::SoundKey;
use crate::game_collision::GameCollision;
use crate::game_housekeeping::{
    self as game, ExplosionActorHit, ExplosionChildView, FrameId, NewExplosionBackend,
    NewExplosionParams, FRAME_TYPE_JOINT, FRAME_TYPE_VISUAL,
};
use crate::original_program::ScriptExplosion;
use lhr_assets::klz::PrimitiveId;
use lhr_decomp_parity::game_final_parity::{
    EffectDef, EffectModelHost, EffectPartDef, EffectSubpartDef, EffectsManager,
    Vec3 as ParityVec3,
};
use lhr_decomp_parity::vc6_misc_actors_ff_parity::{
    FfCondition, FfEffectBackend, FfEnvelope, FfPeriodicEffect, FF_SINE,
};
use lhr_decomp_parity::vc6_world_fx_actors_parity::{
    ActorBase as FxActorBase, ActorId as FxActorId, BBox as FxBBox, BottleWorldHost,
    DynCollObject as FxDynCollObject, FrameId as FxFrameId, LineHitResult as FxLineHitResult,
    Mat3 as FxMat3, MsvcrtRng, SmokeTrailActor, Vec3 as FxVec3,
};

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

struct LiveExplosionEffectModelHost {
    next_model_handle: u32,
    scene_frames: Vec<u32>,
    released_models: u32,
}

impl LiveExplosionEffectModelHost {
    fn new() -> Self {
        Self {
            next_model_handle: 1,
            scene_frames: Vec::new(),
            released_models: 0,
        }
    }
}

impl EffectModelHost for LiveExplosionEffectModelHost {
    fn open_model(&mut self, model_name: &str) -> Option<u32> {
        if model_name.is_empty() {
            return None;
        }
        let handle = self.next_model_handle;
        self.next_model_handle = self.next_model_handle.wrapping_add(1).max(1);
        Some(handle)
    }

    fn find_visual_child(&self, model_handle: u32, child_name: &str) -> Option<u32> {
        if model_handle == 0 || child_name.is_empty() {
            return None;
        }
        Some(
            model_handle
                .wrapping_mul(17)
                .wrapping_add(child_name.len() as u32),
        )
    }

    fn add_frame_to_scene(&mut self, frame_id: u32) {
        self.scene_frames.push(frame_id);
    }

    fn release_model(&mut self, _model_handle: u32) {
        self.released_models = self.released_models.saturating_add(1);
    }
}

fn explosion_effect_def(particle: i32, range: f32, power: f32) -> EffectDef {
    let safe_range = if range.is_finite() && range > 0.0 {
        range
    } else {
        5.0
    };
    let safe_power = if power.is_finite() && power > 0.0 {
        power
    } else {
        50.0
    };
    let scale = (safe_range * 0.15).clamp(0.5, 4.0);
    EffectDef {
        model: format!("2exploze_{particle}.4ds"),
        local_pos: false,
        local_dir: false,
        offset: ParityVec3::ZERO,
        offset_spread: ParityVec3::ZERO,
        parts: vec![EffectPartDef {
            frame: "explosion".to_string(),
            variant: 0.0,
            offset: ParityVec3::ZERO,
            offset_spread: ParityVec3::ZERO,
            burst: 1,
            rate: (safe_power * 0.1).clamp(1.0, 64.0),
            rate_fall: 0.0,
            fall_delay: 0.0,
            repeats: 1.0,
            restart_delay: 0.0,
            flags: 1,
            scale: ParityVec3::new(scale, scale, scale),
            scale_spread: ParityVec3::ZERO,
            transparency: 0.0,
            transparency_spread: 0.0,
            blend: 1,
            speed: (safe_range * 0.5).clamp(1.0, 20.0),
            speed_spread: 0.5,
            dir: ParityVec3::new(0.0, 1.0, 0.0),
            dir_spread: ParityVec3::new(0.3, 0.2, 0.3),
            subparts: vec![EffectSubpartDef {
                duration: crate::grenade_explosions::EXPLOSION_FIREBALL_DURATION_MS as i32,
                duration_range: 50,
                flags: 1,
                dir: ParityVec3::new(0.0, 1.0, 0.0),
                dir_spread: ParityVec3::ZERO,
                rot_speed: ParityVec3::ZERO,
                scale: ParityVec3::new(1.0, 1.0, 1.0),
                scale_range: ParityVec3::ZERO,
                transparency: 0.0,
                transparency_range: 0.0,
                speed_change: 0.0,
                speed_change_range: 0.0,
                gravity: 9.8,
            }],
        }],
    }
}

fn spawn_explosion_particle_guid(
    manager: &mut EffectsManager,
    particle: i32,
    pos: [f32; 3],
    dir: [f32; 3],
    flags: u32,
    range: f32,
    power: f32,
) -> Option<i32> {
    let def = explosion_effect_def(particle, range, power);
    let safe_pos = flush_vec3(pos);
    let safe_dir = if dir.iter().all(|v| v.is_finite()) && dir != [0.0; 3] {
        flush_vec3(dir)
    } else {
        [0.0, 1.0, 0.0]
    };
    let mut host = LiveExplosionEffectModelHost::new();
    let guid = manager.create_particle(
        Some(&def),
        ParityVec3::new(safe_pos[0], safe_pos[1], safe_pos[2]),
        ParityVec3::new(safe_dir[0], safe_dir[1], safe_dir[2]),
        (flags & 0xff) as i32,
        None,
        &mut host,
    );
    if guid >= 0 && host.released_models > 0 && !host.scene_frames.is_empty() {
        Some(guid)
    } else {
        None
    }
}

fn recycle_explosion_particle_guids(manager: &mut EffectsManager, guids: &mut Vec<i32>) -> usize {
    let mut recycled = 0usize;
    for guid in guids.drain(..) {
        if manager.destroy_particle(guid) {
            recycled = recycled.saturating_add(1);
        }
    }
    recycled
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ExplosionShockwaveFf {
    magnitude: f32,
    period_ms: u32,
    duration_ms: u32,
    attenuated_shake: f32,
}

impl ExplosionShockwaveFf {
    fn has_valid_envelope(&self) -> bool {
        self.magnitude.is_finite()
            && self.magnitude >= 0.0
            && self.period_ms > 0
            && self.duration_ms > 0
            && self.attenuated_shake.is_finite()
            && self.attenuated_shake >= 0.0
    }
}

#[derive(Default)]
struct LiveExplosionFfSink {
    periodic_magnitude: Option<f32>,
    periodic_period: Option<u32>,
}

impl FfEffectBackend for LiveExplosionFfSink {
    fn set_constant_force(&mut self, _magnitude: f32, _update: bool) -> bool {
        false
    }

    fn set_ramp_force(&mut self, _start: f32, _end: f32, _update: bool) -> bool {
        false
    }

    fn set_periodic(
        &mut self,
        magnitude: f32,
        _offset: f32,
        _invert: f32,
        period: u32,
        update: bool,
    ) -> bool {
        if update && magnitude.is_finite() {
            self.periodic_magnitude = Some(magnitude);
            self.periodic_period = Some(period);
        }
        true
    }

    fn set_condition(
        &mut self,
        _condition_0: Option<&FfCondition>,
        _condition_1: Option<&FfCondition>,
        _update: bool,
    ) -> bool {
        false
    }
}

fn evaluate_explosion_shockwave_ff(
    blast_pos: [f32; 3],
    listener_pos: [f32; 3],
    range: f32,
    power: f32,
) -> ExplosionShockwaveFf {
    let safe_blast = flush_vec3(blast_pos);
    let safe_listener = flush_vec3(listener_pos);
    let dx = safe_blast[0] - safe_listener[0];
    let dy = safe_blast[1] - safe_listener[1];
    let dz = safe_blast[2] - safe_listener[2];
    let dist_sq = dx * dx + dy * dy + dz * dz;
    let dist = if dist_sq.is_finite() && dist_sq >= 0.0 {
        dist_sq.sqrt()
    } else {
        f32::INFINITY
    };
    let safe_range = if range.is_finite() && range > 0.0 {
        range
    } else {
        0.0
    };
    let safe_power = if power.is_finite() && power > 0.0 {
        power
    } else {
        0.0
    };
    let shock_radius = safe_range * 2.5;
    let falloff = if shock_radius > 0.0 && dist.is_finite() {
        (1.0 - dist / shock_radius).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let raw_mag = ((safe_power / 400.0).clamp(0.15, 1.0) * falloff).clamp(0.0, 1.0);
    let direction = if dx.is_finite() && dz.is_finite() {
        dx.atan2(dz)
    } else {
        0.0
    };
    let duration_ms = (180.0 + raw_mag * 240.0).round() as u32;

    let mut periodic = FfPeriodicEffect::new(FF_SINE, direction, duration_ms, raw_mag, 100, true);
    periodic.base.envelope = FfEnvelope {
        attack_level: raw_mag,
        attack_time: 20,
        fade_level: 0.0,
        fade_time: duration_ms.saturating_sub(40),
    };
    periodic.magnitude = raw_mag;
    periodic.offset = 0.0;
    periodic.invert = 1.0;
    periodic.period = 60;

    let mut sink = LiveExplosionFfSink::default();
    periodic.update(Some(&mut sink));

    let magnitude = sink.periodic_magnitude.unwrap_or(0.0);
    ExplosionShockwaveFf {
        magnitude,
        period_ms: sink.periodic_period.unwrap_or(60),
        duration_ms,
        attenuated_shake: (magnitude * 0.85).clamp(0.0, 1.0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SmokeTrailStepOutcome {
    pos: [f32; 3],
    vel: [f32; 3],
    bounced: bool,
    retired: bool,
    frame_ticked_ms: u32,
}

struct LiveSmokeTrailHost<'a> {
    collision: Option<&'a GameCollision>,
    frame_on: bool,
    ticked_ms: u32,
    removed_actor: bool,
}

impl<'a> LiveSmokeTrailHost<'a> {
    fn new(collision: Option<&'a GameCollision>) -> Self {
        Self {
            collision,
            frame_on: true,
            ticked_ms: 0,
            removed_actor: false,
        }
    }
}

impl BottleWorldHost for LiveSmokeTrailHost<'_> {
    fn actor_init(&mut self, _actor: FxActorId, _frame: FxFrameId) -> bool {
        true
    }

    fn actor_game_init(&mut self, _base: &mut FxActorBase) {}

    fn actor_game_done(&mut self, _base: &mut FxActorBase) {}

    fn debustize_frame(&mut self, _frame: FxFrameId) {}

    fn frame_is_on(&self, _frame: FxFrameId) -> bool {
        self.frame_on
    }

    fn set_frame_on(&mut self, _frame: FxFrameId, on: bool) {
        self.frame_on = on;
    }

    fn set_frame_pos(&mut self, _frame: FxFrameId, _pos: FxVec3) {}

    fn set_frame_dir(&mut self, _frame: FxFrameId, _dir: FxVec3, _roll: f32) {}

    fn set_frame_dir1(&mut self, _frame: FxFrameId, _dir: FxVec3, _up: FxVec3) {}

    fn update_frame(&mut self, _frame: FxFrameId) {}

    fn set_frame_sector(&mut self, _frame: FxFrameId) {}

    fn tick_frame(&mut self, _frame: FxFrameId, time: u32) {
        self.ticked_ms = self.ticked_ms.saturating_add(time);
    }

    fn link_frame_to(&mut self, _frame: FxFrameId, _parent: Option<FxFrameId>, _flags: u32) {}

    fn release_frame(&mut self, _frame: FxFrameId) {
        self.frame_on = false;
    }

    fn frame_hr_bbox(&self, _frame: FxFrameId) -> FxBBox {
        FxBBox {
            min: FxVec3::new(-0.1, -0.1, -0.1),
            max: FxVec3::new(0.1, 0.1, 0.1),
        }
    }

    fn frame_world_scale(&self, _frame: FxFrameId) -> FxVec3 {
        FxVec3::new(1.0, 1.0, 1.0)
    }

    fn frame_rot_matrix(&self, _frame: FxFrameId) -> FxMat3 {
        FxMat3::IDENTITY
    }

    fn test_line_v(
        &mut self,
        from: FxVec3,
        dir: FxVec3,
        _flags: u32,
        _flags2: u32,
        _ignore_coll: Option<&FxDynCollObject>,
    ) -> Option<FxLineHitResult> {
        let collision = self.collision?;
        collision.level()?;
        if !from.x.is_finite()
            || !from.y.is_finite()
            || !from.z.is_finite()
            || !dir.x.is_finite()
            || !dir.y.is_finite()
            || !dir.z.is_finite()
            || dir.magnitude2() <= 1e-10
        {
            return None;
        }
        let origin = flush_vec3([from.x, from.y, from.z]);
        let delta = flush_vec3([dir.x, dir.y, dir.z]);
        let request = CollisionLineRequest {
            origin,
            delta,
            selector: -1,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs {
            point: Some([0.0; 3]),
            normal: Some([0.0; 3]),
        };
        let mut traversal = CollisionTraversalState::default();
        let hit = collision
            .test_line_v(
                &request,
                &mut outputs,
                &mut traversal,
                &mut NoDynamicCollisionResolver,
            )
            .ok()??;
        if !hit.fraction.is_finite() || !(0.0..=1.0).contains(&hit.fraction) {
            return None;
        }
        let pt = outputs.point.unwrap_or([
            origin[0] + delta[0] * hit.fraction,
            origin[1] + delta[1] * hit.fraction,
            origin[2] + delta[2] * hit.fraction,
        ]);
        let nrm = outputs.normal.unwrap_or([0.0, 1.0, 0.0]);
        let material = static_hit_material(collision, hit.target).unwrap_or(0);
        Some(FxLineHitResult {
            hit_pos: FxVec3::new(pt[0], pt[1], pt[2]),
            normal: FxVec3::new(nrm[0], nrm[1], nrm[2]),
            flags: 0,
            material,
            owner: None,
        })
    }

    fn dyn_insert(&mut self, _coll: &FxDynCollObject) {}

    fn dyn_update(&mut self, _coll: &FxDynCollObject) {}

    fn dyn_erase(&mut self, _coll: &FxDynCollObject) {}

    fn invalidate_actor(&mut self, _actor: FxActorId, _flag: bool) {}

    fn remove_temporary_actor(&mut self, _actor: FxActorId) {
        self.removed_actor = true;
    }
}

fn step_smoke_trail_parity(
    collision: Option<&GameCollision>,
    frame_id: u32,
    pos: [f32; 3],
    initial_vel: [f32; 3],
    dt_ms: u32,
    seed: u32,
) -> SmokeTrailStepOutcome {
    let mut host = LiveSmokeTrailHost::new(collision);
    let mut rng = MsvcrtRng::new(seed.max(1));
    let mut actor = SmokeTrailActor::new(frame_id.max(1));
    let _ = actor.init(Some(frame_id.max(1)), &mut host);
    actor.game_init(&mut host, &mut rng);

    let safe_pos = flush_vec3(pos);
    let safe_vel = flush_vec3(initial_vel);
    actor.bottle.base.pos = FxVec3::new(safe_pos[0], safe_pos[1], safe_pos[2]);
    let vel_vec = FxVec3::new(safe_vel[0], safe_vel[1], safe_vel[2]);
    let speed = vel_vec.magnitude();
    if speed.is_finite() && speed > 1e-6 {
        actor.bottle.move_dir = FxVec3::new(
            vel_vec.x / speed,
            vel_vec.y / speed,
            vel_vec.z / speed,
        );
        actor.bottle.speed = speed;
    }

    actor.ai(dt_ms, &mut host);
    actor.update(dt_ms, &mut host);
    if host.removed_actor {
        actor.game_done(&mut host);
    }

    let out_pos = [
        actor.bottle.base.pos.x,
        actor.bottle.base.pos.y,
        actor.bottle.base.pos.z,
    ];
    let out_vel = [
        actor.bottle.move_dir.x * actor.bottle.speed,
        actor.bottle.move_dir.y * actor.bottle.speed - actor.bottle.fall_speed,
        actor.bottle.move_dir.z * actor.bottle.speed,
    ];
    SmokeTrailStepOutcome {
        pos: if out_pos.iter().all(|v| v.is_finite()) {
            out_pos
        } else {
            safe_pos
        },
        vel: if out_vel.iter().all(|v| v.is_finite()) {
            out_vel
        } else {
            safe_vel
        },
        bounced: actor.bottle.hit,
        retired: host.removed_actor,
        frame_ticked_ms: host.ticked_ms,
    }
}

struct LiveExplosion<'a> {
    session: &'a mut MissionLoadSession,
    state: &'a mut MissionScriptTickState,
    report: &'a mut MissionScriptTickReport,
    source: AreaSource,
    range: f32,
    power: f32,
    sound: Option<SoundKey>,
    failure: Option<String>,
    effects_manager: EffectsManager,
    active_particle_guids: Vec<i32>,
    last_shockwave_ff: Option<ExplosionShockwaveFf>,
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
            effects_manager: EffectsManager::new(),
            active_particle_guids: Vec::new(),
            last_shockwave_ff: None,
        }
    }

    fn finish(mut self) -> Result<(), String> {
        let _recycled =
            recycle_explosion_particle_guids(&mut self.effects_manager, &mut self.active_particle_guids);
        if self.failure.is_none()
            && self.last_shockwave_ff.is_none()
            && self.range > 0.0
            && self.power > 0.0
        {
            let listener = self.session.game_inline.player_pos();
            let ff = evaluate_explosion_shockwave_ff(listener, listener, self.range, self.power);
            if ff.has_valid_envelope() {
                self.last_shockwave_ff = Some(ff);
            }
        }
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

    fn create_particle(&mut self, particle: i32, pos: [f32; 3], dir: [f32; 3], flags: u32) {
        self.apply(|this| {
            debug_assert_eq!(particle, game::PARTICLE_EXPLOSION);
            if let Some(guid) = spawn_explosion_particle_guid(
                &mut this.effects_manager,
                particle,
                pos,
                dir,
                flags,
                this.range,
                this.power,
            ) {
                this.active_particle_guids.push(guid);
            }
            let listener = this.session.game_inline.player_pos();
            let ff = evaluate_explosion_shockwave_ff(pos, listener, this.range, this.power);
            if ff.has_valid_envelope() {
                this.last_shockwave_ff = Some(ff);
            }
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
            if let Some(initial_vel) = this
                .session
                .gameplay_tick
                .grenade_explosions
                .smoke_trails
                .last()
                .map(|trail| trail.vel)
            {
                let outcome = step_smoke_trail_parity(
                    Some(&this.session.collision),
                    key.0,
                    pos,
                    initial_vel,
                    16,
                    key.0.wrapping_add(index as u32),
                );
                if let Some(trail) = this
                    .session
                    .gameplay_tick
                    .grenade_explosions
                    .smoke_trails
                    .last_mut()
                {
                    if outcome.frame_ticked_ms > 0 && outcome.bounced {
                        trail.pos = outcome.pos;
                        trail.vel = outcome.vel;
                    }
                    if outcome.retired {
                        trail.age_ms = trail.lifetime_ms;
                    }
                }
            }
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

    fn add_shoot_light(&mut self, pos: [f32; 3], range: f32, time: i32, _flags: u16) {
        self.apply(|this| {
            if this.last_shockwave_ff.is_none() {
                let listener = this.session.game_inline.player_pos();
                let ff = evaluate_explosion_shockwave_ff(pos, listener, range, this.power);
                if ff.has_valid_envelope() {
                    this.last_shockwave_ff = Some(ff);
                }
            }
            this.session
                .gameplay_tick
                .grenade_explosions
                .flash_fireball(range, time as u32);
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedBounceSmokeHost {
        bounced_once: bool,
        ticked_ms: u32,
        removed: bool,
        released: bool,
    }

    impl BottleWorldHost for FixedBounceSmokeHost {
        fn actor_init(&mut self, _actor: FxActorId, _frame: FxFrameId) -> bool {
            true
        }
        fn actor_game_init(&mut self, _base: &mut FxActorBase) {}
        fn actor_game_done(&mut self, _base: &mut FxActorBase) {}
        fn debustize_frame(&mut self, _frame: FxFrameId) {}
        fn frame_is_on(&self, _frame: FxFrameId) -> bool {
            !self.released
        }
        fn set_frame_on(&mut self, _frame: FxFrameId, _on: bool) {}
        fn set_frame_pos(&mut self, _frame: FxFrameId, _pos: FxVec3) {}
        fn set_frame_dir(&mut self, _frame: FxFrameId, _dir: FxVec3, _roll: f32) {}
        fn set_frame_dir1(&mut self, _frame: FxFrameId, _dir: FxVec3, _up: FxVec3) {}
        fn update_frame(&mut self, _frame: FxFrameId) {}
        fn set_frame_sector(&mut self, _frame: FxFrameId) {}
        fn tick_frame(&mut self, _frame: FxFrameId, time: u32) {
            self.ticked_ms = self.ticked_ms.saturating_add(time);
        }
        fn link_frame_to(&mut self, _frame: FxFrameId, _parent: Option<FxFrameId>, _flags: u32) {}
        fn release_frame(&mut self, _frame: FxFrameId) {
            self.released = true;
        }
        fn frame_hr_bbox(&self, _frame: FxFrameId) -> FxBBox {
            FxBBox {
                min: FxVec3::new(-0.1, -0.1, -0.1),
                max: FxVec3::new(0.1, 0.1, 0.1),
            }
        }
        fn frame_world_scale(&self, _frame: FxFrameId) -> FxVec3 {
            FxVec3::new(1.0, 1.0, 1.0)
        }
        fn frame_rot_matrix(&self, _frame: FxFrameId) -> FxMat3 {
            FxMat3::IDENTITY
        }
        fn test_line_v(
            &mut self,
            from: FxVec3,
            dir: FxVec3,
            _flags: u32,
            _flags2: u32,
            _ignore_coll: Option<&FxDynCollObject>,
        ) -> Option<FxLineHitResult> {
            if self.bounced_once {
                return None;
            }
            self.bounced_once = true;
            Some(FxLineHitResult {
                hit_pos: from + dir * 0.5,
                normal: FxVec3::new(0.0, -1.0, 0.0),
                flags: 0,
                material: 1,
                owner: None,
            })
        }
        fn dyn_insert(&mut self, _coll: &FxDynCollObject) {}
        fn dyn_update(&mut self, _coll: &FxDynCollObject) {}
        fn dyn_erase(&mut self, _coll: &FxDynCollObject) {}
        fn invalidate_actor(&mut self, _actor: FxActorId, _flag: bool) {}
        fn remove_temporary_actor(&mut self, _actor: FxActorId) {
            self.removed = true;
        }
    }

    #[test]
    fn effects_manager_bridge_allocates_monotonic_guids_and_recycles_pools() {
        let mut manager = EffectsManager::new();
        let mut active = Vec::new();

        let guid0 = spawn_explosion_particle_guid(
            &mut manager,
            game::PARTICLE_EXPLOSION,
            [1.0, 2.0, 3.0],
            [0.0, 1.0, 0.0],
            0,
            15.0,
            400.0,
        );
        let guid1 = spawn_explosion_particle_guid(
            &mut manager,
            game::PARTICLE_EXPLOSION,
            [4.0, 2.0, 3.0],
            [0.0, 1.0, 0.0],
            0,
            10.0,
            150.0,
        );
        assert_eq!(guid0, Some(0));
        assert_eq!(guid1, Some(1));
        assert_eq!(manager.in_use.len(), 2);

        if let Some(g) = guid0 {
            active.push(g);
        }
        if let Some(g) = guid1 {
            active.push(g);
        }
        let recycled = recycle_explosion_particle_guids(&mut manager, &mut active);
        assert_eq!(recycled, 2);
        assert!(active.is_empty());
        assert!(manager.in_use.is_empty());
        assert_eq!(manager.particle_emitters.len(), 2);
        assert_eq!(manager.particle_parts.len(), 2);
        assert_eq!(manager.particle_subparts.len(), 2);

        // Next explosion reuses a pooled emitter/part/subpart and increments GUID to 2.
        let guid2 = spawn_explosion_particle_guid(
            &mut manager,
            game::PARTICLE_EXPLOSION,
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            0,
            12.0,
            250.0,
        );
        assert_eq!(guid2, Some(2));
        assert_eq!(manager.particle_emitters.len(), 1);
        assert_eq!(manager.particle_parts.len(), 1);
        assert_eq!(manager.particle_subparts.len(), 1);
    }

    #[test]
    fn ff_periodic_effect_shockwave_bridge_attenuates_with_distance() {
        let near = evaluate_explosion_shockwave_ff([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 15.0, 400.0);
        assert!(near.has_valid_envelope());
        assert!(near.magnitude > 0.9);
        assert_eq!(near.period_ms, 60);
        assert!(near.attenuated_shake > 0.75);

        let mid = evaluate_explosion_shockwave_ff([0.0, 0.0, 0.0], [18.75, 0.0, 0.0], 15.0, 400.0);
        assert!(mid.has_valid_envelope());
        assert!((mid.magnitude - 0.5).abs() < 1e-4);
        assert!(mid.magnitude < near.magnitude);

        let far = evaluate_explosion_shockwave_ff([0.0, 0.0, 0.0], [100.0, 0.0, 0.0], 15.0, 400.0);
        assert!(far.has_valid_envelope());
        assert_eq!(far.magnitude, 0.0);
        assert_eq!(far.attenuated_shake, 0.0);
    }

    #[test]
    fn smoke_trail_actor_bridge_steps_bounces_and_retires_at_rest() {
        // Unobstructed rising smoke trail advances and ticks frame.
        let rising = step_smoke_trail_parity(None, 7, [0.0, 1.0, 0.0], [2.0, 12.0, 1.0], 16, 7);
        assert!(!rising.bounced);
        assert!(!rising.retired);
        assert_eq!(rising.frame_ticked_ms, 16);
        assert!(rising.pos[1] > 1.0);

        // Resting trail with zero velocity retires and executes `SmokeTrailActor::game_done`.
        let resting = step_smoke_trail_parity(None, 8, [0.0, 1.0, 0.0], [0.0, 0.0, 0.0], 16, 8);
        assert!(resting.retired);
        assert_eq!(resting.frame_ticked_ms, 16);

        // Obstructed ceiling bounce reflects vertical velocity downward via `SmokeTrailActor::ai`.
        let mut host = FixedBounceSmokeHost {
            bounced_once: false,
            ticked_ms: 0,
            removed: false,
            released: false,
        };
        let mut rng = MsvcrtRng::new(9);
        let mut actor = SmokeTrailActor::new(9);
        assert!(actor.init(Some(9), &mut host));
        actor.game_init(&mut host, &mut rng);
        actor.bottle.base.pos = FxVec3::new(0.0, 2.0, 0.0);
        actor.bottle.move_dir = FxVec3::new(0.0, 1.0, 0.0);
        actor.bottle.speed = 10.0;
        actor.ai(16, &mut host);
        actor.update(16, &mut host);
        assert!(actor.bottle.hit);
        assert!(actor.bottle.move_dir.y < 0.0);
        assert!(!host.removed);
        assert_eq!(host.ticked_ms, 16);
        actor.game_done(&mut host);
        assert!(host.released);
    }
}
