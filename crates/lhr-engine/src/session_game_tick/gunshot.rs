//! A fired round keeps its original weapon parameters through the actor pass.
#![forbid(unsafe_code)]

use super::{
    city_tick, destruction::PlayerGunshot, detector_hit::DynamicImpact, flush_vec3, human_damage,
    human_target::Attack, on_foot::static_hit_material, ActorReferenceId, ActorVtable,
    CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState, FrameKey,
    MissionLoadSession, NoDynamicCollisionResolver, CHAPTER_ENEMY_TARGET_ID_BASE,
    PEDESTRIAN_TARGET_ID_BASE,
};
use crate::combat_gameplay::CombatTickOutput;
use crate::derived_scene_actors::DynObjectActorState;
use crate::game_collision::GameCollision;
use crate::native_precision::Pc24PrecisionState;
use crate::native_transform::SMatrix;
use lhr_decomp_parity::game_final_parity::{
    DynObjectBox, LineVsBoxResult, Mat4 as ParityMat4, Vec3 as ParityVec3,
};
use lhr_decomp_parity::vc6_misc_actors_ff_parity::{
    ActorFrameHost, ActorId as ParityActorId, ActorShotCore, ActorShotHost, FfCondition,
    FfConstantEffect, FfEffectBackend, FfEnvelope, FfRampEffect, FireAction,
    FrameId as ParityFrameId, ParticleSpawnRequest, Quat as ParityQuat, ShootRequest, ShotItemDef,
    SoundId as ParitySoundId, Vec3 as FfVec3, FIRE_ACTION_CARTRIDGE, FIRE_ACTION_END,
    ITEMF_CLOSE_RANGE,
};
use lhr_decomp_parity::vc6_world_fx_actors_parity::{
    ActorBase as FxActorBase, ActorId as FxActorId, BBox as FxBBox, BottleWorldHost,
    CartridgeActor, CartridgeHost, CartridgeSoundPool, DynCollObject as FxDynCollObject,
    FrameId as FxFrameId, LineHitResult as FxLineHitResult, Mat3 as FxMat3, MaterialSoundEntry,
    MsvcrtRng, SoundId as FxSoundId, Vec3 as FxVec3,
};

const PARITY_CARTRIDGE_SOUND_ID: i32 = 0x20;
const PARITY_SHOTGUN_SHELL_SOUND_ID: i32 = 0x21;
const PARITY_MATERIAL_TABLE_LEN: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
struct GunshotDischargeSummary {
    shot_time_ms: i32,
    shoot_light_radius: f32,
    shoot_light_duration_ms: u32,
    pellets_requested: i32,
    ff_kick_magnitude: f32,
    ff_ramp_start: f32,
    ff_ramp_end: f32,
    ff_duration_ms: u32,
}

impl GunshotDischargeSummary {
    fn effective_muzzle_flash_ms(&self) -> u32 {
        let valid_envelope = self.shot_time_ms >= 0
            && self.shoot_light_radius > 0.0
            && self.pellets_requested > 0
            && self.ff_kick_magnitude > 0.0
            && self.ff_ramp_start >= self.ff_ramp_end
            && self.ff_duration_ms > 0;
        if valid_envelope {
            self.shoot_light_duration_ms
        } else {
            0
        }
    }
}

struct LiveActorShotHost {
    muzzle: FfVec3,
    aim_dir: FfVec3,
    weapon_id: i32,
    item_def: ShotItemDef,
    frame_actor: Option<ParityActorId>,
    next_actor_num: i32,
    sound_playing: bool,
    shoot_light: Option<(f32, u32)>,
    shoot_request: Option<ShootRequest>,
}

impl LiveActorShotHost {
    fn new(
        muzzle: [f32; 3],
        aim_dir: [f32; 3],
        weapon_id: i32,
        base_damage: f32,
        close_range: bool,
    ) -> Self {
        let safe_pos = flush_vec3(muzzle);
        let safe_dir = flush_vec3(aim_dir);
        let flags = if close_range { ITEMF_CLOSE_RANGE } else { 0 };
        let power = if base_damage.is_finite() && base_damage > 0.0 {
            base_damage
        } else {
            25.0
        };
        let mut fire = [FireAction {
            action: FIRE_ACTION_END,
            time: 0,
        }; 6];
        fire[0] = FireAction {
            action: FIRE_ACTION_CARTRIDGE,
            time: if close_range { 180 } else { 90 },
        };
        Self {
            muzzle: FfVec3::new(safe_pos[0], safe_pos[1], safe_pos[2]),
            aim_dir: FfVec3::new(safe_dir[0], safe_dir[1], safe_dir[2]),
            weapon_id,
            item_def: ShotItemDef {
                flags,
                sound: weapon_id.max(0) as u32,
                range: super::DEFAULT_PLAYER_TRACER_RANGE_M,
                power,
                fire,
            },
            frame_actor: None,
            next_actor_num: 0,
            sound_playing: false,
            shoot_light: None,
            shoot_request: None,
        }
    }
}

impl ActorFrameHost for LiveActorShotHost {
    fn frame_actor(&self, _frm: ParityFrameId) -> Option<ParityActorId> {
        self.frame_actor
    }

    fn set_frame_actor(&mut self, _frm: ParityFrameId, actor: Option<ParityActorId>) {
        self.frame_actor = actor;
    }

    fn clear_frame_user_data(&mut self, _frm: ParityFrameId) {
        self.frame_actor = None;
    }

    fn next_actor_number(&mut self) -> i32 {
        self.next_actor_num = self.next_actor_num.saturating_add(1);
        self.next_actor_num
    }

    fn find_child_frame(
        &self,
        _parent: ParityFrameId,
        _name: &str,
        _flags: u32,
    ) -> Option<ParityFrameId> {
        None
    }

    fn frame_type(&self, _frm: ParityFrameId) -> u32 {
        0
    }

    fn frame_is_on(&self, _frm: ParityFrameId) -> bool {
        true
    }

    fn frame_set_on(&mut self, _frm: ParityFrameId, _on: bool) {}

    fn frame_parent(&self, _frm: ParityFrameId) -> Option<ParityFrameId> {
        None
    }

    fn frame_link_to(&mut self, _frm: ParityFrameId, _parent: Option<ParityFrameId>, _flags: u32) {}

    fn frame_pos(&self, _frm: ParityFrameId) -> FfVec3 {
        self.muzzle
    }

    fn frame_set_pos(&mut self, _frm: ParityFrameId, pos: FfVec3) {
        self.muzzle = pos;
    }

    fn frame_rot(&self, _frm: ParityFrameId) -> ParityQuat {
        ParityQuat::IDENTITY
    }

    fn frame_set_rot(&mut self, _frm: ParityFrameId, _rot: ParityQuat) {}

    fn frame_dir(&self, _frm: ParityFrameId) -> FfVec3 {
        self.aim_dir
    }

    fn frame_world_pos(&self, _frm: ParityFrameId) -> FfVec3 {
        self.muzzle
    }

    fn frame_update(&mut self, _frm: ParityFrameId) {}

    fn primary_sector(&self) -> Option<ParityFrameId> {
        None
    }

    fn set_frame_sector_pos(&mut self, _frm: ParityFrameId, _pos: FfVec3) {}

    fn debustize_frame(&mut self, _frm: ParityFrameId) {}

    fn no_shadow_frame(&mut self, _frm: ParityFrameId) {}

    fn mark_act_state_changed(&mut self) {}
}

impl ActorShotHost for LiveActorShotHost {
    fn item_def(&self, weapon: i32) -> Option<ShotItemDef> {
        (weapon == self.weapon_id).then_some(self.item_def)
    }

    fn create_sound_frame(&mut self) -> Option<ParitySoundId> {
        Some(ParitySoundId(1))
    }

    fn sound_set_on(&mut self, _snd: ParitySoundId, on: bool, _restart: bool) {
        self.sound_playing = on;
    }

    fn sound_is_playing(&self, _snd: ParitySoundId, _check_paused: bool) -> bool {
        self.sound_playing
    }

    fn sound_set_curr_time(&mut self, _snd: ParitySoundId, _time: u32) {}

    fn sound_set_pos(&mut self, _snd: ParitySoundId, _pos: FfVec3) {}

    fn sound_link_to(&mut self, _snd: ParitySoundId, _parent: Option<ParityFrameId>, _flags: u32) {}

    fn sound_update(&mut self, _snd: ParitySoundId) {}

    fn sound_release(&mut self, _snd: ParitySoundId) {
        self.sound_playing = false;
    }

    fn sound_table_construct(&mut self, _snd: ParitySoundId, _sound_id: u32) -> bool {
        true
    }

    fn frame_world_dir(&self, _frm: ParityFrameId) -> FfVec3 {
        self.aim_dir
    }

    fn frame_property(&self, _frm: ParityFrameId) -> &str {
        "1"
    }

    fn is_night_mission(&self) -> bool {
        false
    }

    fn add_shoot_light(&mut self, _pos: FfVec3, radius: f32, duration: u32, _flags: u32) {
        self.shoot_light = Some((radius, duration));
    }

    fn new_shoot(&mut self, req: ShootRequest) {
        self.shoot_request = Some(req);
    }

    fn create_particle(&mut self, _req: ParticleSpawnRequest) -> i32 {
        -1
    }

    fn destroy_particle(&mut self, _particle_id: i32) {}
}

#[derive(Default)]
struct LiveGunshotFfSink {
    constant_magnitude: Option<f32>,
    ramp_start: Option<f32>,
    ramp_end: Option<f32>,
}

impl FfEffectBackend for LiveGunshotFfSink {
    fn set_constant_force(&mut self, magnitude: f32, update: bool) -> bool {
        if update && magnitude.is_finite() {
            self.constant_magnitude = Some(magnitude);
        }
        true
    }

    fn set_ramp_force(&mut self, start: f32, end: f32, update: bool) -> bool {
        if update && start.is_finite() && end.is_finite() {
            self.ramp_start = Some(start);
            self.ramp_end = Some(end);
        }
        true
    }

    fn set_periodic(
        &mut self,
        _magnitude: f32,
        _offset: f32,
        _invert: f32,
        _period: u32,
        _update: bool,
    ) -> bool {
        false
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

fn evaluate_gunshot_discharge_and_ff(
    actor_id: u32,
    active_item_id: u16,
    aim_yaw: f32,
    base_damage: f32,
    close_range: bool,
    muzzle: [f32; 3],
    aim_dir: [f32; 3],
) -> GunshotDischargeSummary {
    let weapon_id = i32::from(active_item_id);
    let mut host = LiveActorShotHost::new(muzzle, aim_dir, weapon_id, base_damage, close_range);
    let mut core = ActorShotCore::new(ParityActorId(actor_id));
    let frame_id = ParityFrameId(actor_id.max(1));
    let _ = core.init(Some(frame_id), &mut host);
    core.game_init(&mut host);
    core.set_weapon(weapon_id, &mut host);
    core.firing = true;
    core.shoots = true;
    core.update(0, &mut host);
    let shot_time_ms = core.shot_time;
    core.game_done(&mut host);

    let (shoot_light_radius, shoot_light_duration_ms) = host.shoot_light.unwrap_or((7.0, 50));
    let pellets_requested = host.shoot_request.map_or(1, |req| req.shots);

    let safe_yaw = if aim_yaw.is_finite() { aim_yaw } else { 0.0 };
    let raw_power = if base_damage.is_finite() && base_damage > 0.0 {
        base_damage
    } else {
        25.0
    };
    let kick_mag = ((raw_power / 100.0) * if close_range { 1.35 } else { 0.85 }).clamp(0.15, 1.0);
    let ff_duration_ms = if close_range { 110 } else { 65 };

    let mut constant = FfConstantEffect::new(safe_yaw, ff_duration_ms, kick_mag, 80, true);
    constant.base.envelope = FfEnvelope {
        attack_level: kick_mag,
        attack_time: 10,
        fade_level: kick_mag * 0.25,
        fade_time: 35,
    };
    constant.magnitude = kick_mag;

    let mut ramp = FfRampEffect::new(safe_yaw, ff_duration_ms + 30, kick_mag, 70, true);
    ramp.start = kick_mag;
    ramp.end = 0.0;

    let mut ff_sink = LiveGunshotFfSink::default();
    constant.update(Some(&mut ff_sink));
    ramp.update(Some(&mut ff_sink));

    GunshotDischargeSummary {
        shot_time_ms,
        shoot_light_radius,
        shoot_light_duration_ms,
        pellets_requested,
        ff_kick_magnitude: ff_sink.constant_magnitude.unwrap_or(0.0),
        ff_ramp_start: ff_sink.ramp_start.unwrap_or(0.0),
        ff_ramp_end: ff_sink.ramp_end.unwrap_or(0.0),
        ff_duration_ms,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CartridgeStepOutcome {
    world_pos: [f32; 3],
    world_vel: [f32; 3],
    bounced: bool,
    done: bool,
    sound_played_id: Option<i32>,
}

struct LiveCartridgeCollisionHost<'a> {
    collision: Option<&'a GameCollision>,
    camera_pos: FxVec3,
    playing_slots: [bool; 3],
    played_sound_id: Option<i32>,
    removed_actor: bool,
}

impl<'a> LiveCartridgeCollisionHost<'a> {
    fn new(collision: Option<&'a GameCollision>, camera_pos: [f32; 3]) -> Self {
        let cam = flush_vec3(camera_pos);
        Self {
            collision,
            camera_pos: FxVec3::new(cam[0], cam[1], cam[2]),
            playing_slots: [false; 3],
            played_sound_id: None,
            removed_actor: false,
        }
    }
}

impl BottleWorldHost for LiveCartridgeCollisionHost<'_> {
    fn actor_init(&mut self, _actor: FxActorId, _frame: FxFrameId) -> bool {
        true
    }

    fn actor_game_init(&mut self, _base: &mut FxActorBase) {}

    fn actor_game_done(&mut self, _base: &mut FxActorBase) {}

    fn debustize_frame(&mut self, _frame: FxFrameId) {}

    fn frame_is_on(&self, _frame: FxFrameId) -> bool {
        true
    }

    fn set_frame_on(&mut self, _frame: FxFrameId, _on: bool) {}

    fn set_frame_pos(&mut self, _frame: FxFrameId, _pos: FxVec3) {}

    fn set_frame_dir(&mut self, _frame: FxFrameId, _dir: FxVec3, _roll: f32) {}

    fn set_frame_dir1(&mut self, _frame: FxFrameId, _dir: FxVec3, _up: FxVec3) {}

    fn update_frame(&mut self, _frame: FxFrameId) {}

    fn set_frame_sector(&mut self, _frame: FxFrameId) {}

    fn tick_frame(&mut self, _frame: FxFrameId, _time: u32) {}

    fn link_frame_to(&mut self, _frame: FxFrameId, _parent: Option<FxFrameId>, _flags: u32) {}

    fn release_frame(&mut self, _frame: FxFrameId) {}

    fn frame_hr_bbox(&self, _frame: FxFrameId) -> FxBBox {
        FxBBox {
            min: FxVec3::new(-0.05, -0.05, -0.05),
            max: FxVec3::new(0.05, 0.05, 0.05),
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

impl CartridgeHost for LiveCartridgeCollisionHost<'_> {
    fn active_camera_world_pos(&self) -> FxVec3 {
        self.camera_pos
    }

    fn sound_is_playing(&self, sound: FxSoundId, _flag: bool) -> bool {
        self.playing_slots
            .get(sound as usize)
            .copied()
            .unwrap_or(false)
    }

    fn construct_sound(&mut self, _sound: FxSoundId, sound_id: i32) -> bool {
        if sound_id < 0 {
            return false;
        }
        self.played_sound_id = Some(sound_id);
        true
    }

    fn set_sound_pos(&mut self, _sound: FxSoundId, _pos: FxVec3) {}

    fn set_sound_sector(&mut self, _sound: FxSoundId) {}

    fn update_sound(&mut self, _sound: FxSoundId) {}

    fn set_sound_on(&mut self, sound: FxSoundId, on: bool) {
        if let Some(slot) = self.playing_slots.get_mut(sound as usize) {
            *slot = on;
        }
    }
}

fn default_cartridge_materials() -> [MaterialSoundEntry; PARITY_MATERIAL_TABLE_LEN] {
    [MaterialSoundEntry {
        cartridge_sound: PARITY_CARTRIDGE_SOUND_ID,
        shell_sound: PARITY_SHOTGUN_SHELL_SOUND_ID,
    }; PARITY_MATERIAL_TABLE_LEN]
}

fn step_ejected_cartridge_parity(
    collision: Option<&GameCollision>,
    camera_pos: [f32; 3],
    world_pos: [f32; 3],
    world_vel: [f32; 3],
    is_shotgun_shell: bool,
    dt_ms: u32,
    seed: u32,
) -> CartridgeStepOutcome {
    let mut host = LiveCartridgeCollisionHost::new(collision, camera_pos);
    let mut rng = MsvcrtRng::new(seed.max(1));
    let mut cartridge = CartridgeActor::new(seed.max(1));
    cartridge.shotgun_shell = is_shotgun_shell;
    cartridge.game_init(&mut host, &mut rng);
    cartridge.bottle.bounce = if is_shotgun_shell { 0.2 } else { 0.5 };
    cartridge.bottle.base.pos = FxVec3::new(world_pos[0], world_pos[1], world_pos[2]);

    let vel_vec = FxVec3::new(world_vel[0], world_vel[1], world_vel[2]);
    let speed = vel_vec.magnitude();
    if speed.is_finite() && speed > 1e-6 {
        cartridge.bottle.move_dir = FxVec3::new(
            vel_vec.x / speed,
            vel_vec.y / speed,
            vel_vec.z / speed,
        );
        cartridge.bottle.speed = speed;
    }

    let sound_pool = CartridgeSoundPool {
        sounds: [Some(0), Some(1), Some(2)],
    };
    let materials = default_cartridge_materials();
    cartridge.ai(dt_ms, &mut host, &sound_pool, &materials);

    let out_pos = [
        cartridge.bottle.base.pos.x,
        cartridge.bottle.base.pos.y,
        cartridge.bottle.base.pos.z,
    ];
    let out_vel = [
        cartridge.bottle.move_dir.x * cartridge.bottle.speed,
        cartridge.bottle.move_dir.y * cartridge.bottle.speed - cartridge.bottle.fall_speed,
        cartridge.bottle.move_dir.z * cartridge.bottle.speed,
    ];
    CartridgeStepOutcome {
        world_pos: if out_pos.iter().all(|v| v.is_finite()) {
            out_pos
        } else {
            world_pos
        },
        world_vel: if out_vel.iter().all(|v| v.is_finite()) {
            out_vel
        } else {
            world_vel
        },
        bounced: cartridge.bottle.hit,
        done: host.removed_actor,
        sound_played_id: host.played_sound_id,
    }
}

fn smatrix_to_parity_mat4(m: &SMatrix) -> ParityMat4 {
    let e = m.elements;
    ParityMat4 {
        m: [
            [e[0], e[1], e[2], e[3]],
            [e[4], e[5], e[6], e[7]],
            [e[8], e[9], e[10], e[11]],
            [e[12], e[13], e[14], e[15]],
        ],
    }
}

fn parity_matrix_scale(m: &ParityMat4) -> ParityVec3 {
    let row_len = |r: usize| {
        let len = m.row(r).magnitude();
        if len.is_finite() && len > 1e-6 {
            len
        } else {
            1.0
        }
    };
    ParityVec3::new(row_len(0), row_len(1), row_len(2))
}

fn dyn_object_box_from_state(
    dyn_obj: &DynObjectActorState,
    world_matrix: &SMatrix,
) -> DynObjectBox {
    let world_mat = smatrix_to_parity_mat4(world_matrix);
    let scale = parity_matrix_scale(&world_mat);
    let has_corners = dyn_obj.corners[0] != dyn_obj.corners[6]
        && dyn_obj.corners[0].iter().all(|v| v.is_finite())
        && dyn_obj.corners[6].iter().all(|v| v.is_finite());
    let mut corners = [ParityVec3::ZERO; 8];
    if has_corners {
        for (dst, src) in corners.iter_mut().zip(dyn_obj.corners.iter()) {
            *dst = ParityVec3::new(src[0], src[1], src[2]);
        }
    } else {
        let valid_bbox = (0..3).all(|a| {
            dyn_obj.bbox[0][a].is_finite()
                && dyn_obj.bbox[1][a].is_finite()
                && dyn_obj.bbox[1][a] > dyn_obj.bbox[0][a]
        });
        let (lo, hi) = if valid_bbox {
            (dyn_obj.bbox[0], dyn_obj.bbox[1])
        } else {
            ([-0.5; 3], [0.5; 3])
        };
        corners[0] = ParityVec3::new(lo[0], lo[1], lo[2]);
        corners[6] = ParityVec3::new(hi[0], hi[1], hi[2]);
    }
    DynObjectBox {
        is_cylinder: dyn_obj.is_cylinder,
        world_matrix: world_mat,
        scale,
        corners,
    }
}

fn test_gunshot_vs_dyn_object_box(
    dyn_box: &DynObjectBox,
    muzzle: [f32; 3],
    end: [f32; 3],
) -> LineVsBoxResult {
    let from = ParityVec3::new(muzzle[0], muzzle[1], muzzle[2]);
    let to = ParityVec3::new(end[0], end[1], end[2]);
    let res = dyn_box.line_vs_box(from, to);
    if !res.hit {
        return res;
    }
    let seg = to - from;
    let seg_sq = seg.dot(seg);
    let rel = res.hit_pos - from;
    let proj = rel.dot(seg);
    if !seg_sq.is_finite()
        || seg_sq <= 1e-8
        || !proj.is_finite()
        || proj < 0.0
        || proj > seg_sq * 1.001
    {
        return LineVsBoxResult {
            hit: false,
            hit_pos: to,
            normal: ParityVec3::ZERO,
        };
    }
    let lo = dyn_box.corners[0];
    let hi = dyn_box.corners[6];
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                let wy = ParityVec3::new(x, y, z).transform(&dyn_box.world_matrix).y;
                if wy.is_finite() {
                    min_y = min_y.min(wy);
                    max_y = max_y.max(wy);
                }
            }
        }
    }
    if min_y.is_finite()
        && max_y.is_finite()
        && (res.hit_pos.y < min_y - 0.01 || res.hit_pos.y > max_y + 0.01)
    {
        return LineVsBoxResult {
            hit: false,
            hit_pos: to,
            normal: ParityVec3::ZERO,
        };
    }
    res
}

pub(super) struct PlayerRound {
    pub shot: PlayerGunshot,
    pub player_actor: Option<ActorReferenceId>,
    pub player_pos: [f32; 3],
    pub aim_yaw: f32,
    pub active_slot: usize,
    pub weapon_slot: usize,
    pub active_item_id: u16,
    pub base_damage: f32,
    pub close_range: bool,
}

impl MissionLoadSession {
    // TickShoot delivers Hit after AI. GAME 0x5a5604, 0x5a5735, 0x5a5a47
    // and 0x5a6370 (mafia-re 2a0d9f5 game/mission/game.cpp:1987-2111, 82.37%,
    // REA ev_672ad5a2d74228021870afd4ef5057958d06edf96b7bced006648e57770d987e).
    // Ammo, recoil, cooldown and the penetration draw belong to the initial
    // firing step. Resolve the entire outstanding segment once, at live poses.
    pub(super) fn commit_pending_shot(&mut self, mut round: PlayerRound) -> Result<(), String> {
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let impact = session.refresh_player_gunshot(&mut round.shot)?;
                let mut out = CombatTickOutput {
                    shot_fired: true,
                    ..Default::default()
                };
                if !round.shot.pellet_target_hits.is_empty() {
                    session.apply_planned_gunshot_target_hits(
                        &round.shot,
                        round.active_item_id,
                        round.base_damage,
                        &mut out,
                    );
                } else if let Some(index) = round.shot.target_index {
                    let state = &mut session.gameplay_tick;
                    state.combat.resolve_weapon_hit(
                        [round.player_pos[0], round.player_pos[2]],
                        round.aim_yaw,
                        round.active_slot,
                        std::slice::from_mut(&mut state.combat_targets[index]),
                        &mut out,
                    );
                }
                session.finish_player_shot(round, impact, &mut out)?;
                session.present_combat_hit(&out);
                Ok(())
            },
        )
    }

    pub(super) fn finish_player_shot(
        &mut self,
        round: PlayerRound,
        impact: Option<DynamicImpact>,
        out: &mut CombatTickOutput,
    ) -> Result<(), String> {
        let shot = round.shot;
        let mut human_hit = false;
        if let Some(hit) = impact {
            self.deliver_dynamic_impact(
                hit,
                Attack::Bullet,
                shot.aim_dir,
                shot.end,
                round.base_damage,
            )?;
        } else if let Some(contact) = shot.human {
            human_hit = self.commit_player_hit(
                round.player_actor.ok_or("lost player during shot")?,
                contact,
                human_damage::MissionHumanHit::Shot {
                    power: round.base_damage,
                    part: contact.part,
                    close_range: round.close_range,
                },
            )?;
        } else {
            if shot.chapter.is_some() {
                let _ = self.apply_aimed_chapter_hit(
                    round.player_pos,
                    round.weapon_slot,
                    round.base_damage,
                    shot.chapter,
                    out,
                );
            }
            if !shot.pellet_target_hits.is_empty() {
                self.reconcile_gunshot_pellet_targets(round.player_pos, &shot, out);
            } else if shot.chapter.is_none() && shot.target_index.is_some() {
                let _ = self.reconcile_standalone_hostile_hit(round.player_pos, out);
            }
        }
        let discharge = evaluate_gunshot_discharge_and_ff(
            round.player_actor.map_or(1, |a| a.identity()),
            round.active_item_id,
            round.aim_yaw,
            round.base_damage,
            round.close_range,
            shot.muzzle,
            shot.aim_dir,
        );
        let hit_living = human_hit || out.hit_target_id.is_some();
        let fx = &mut self.gameplay_tick.ballistics_fx;
        fx.spawn_gunshot_world(
            round.active_slot,
            hit_living,
            Some(shot.muzzle),
            Some(shot.aim_dir),
            Some(shot.end),
        );
        fx.muzzle_star_ms = fx.muzzle_star_ms.max(discharge.effective_muzzle_flash_ms());
        // Pin only the primary bullet to its measured hit, leaving pellet spread.
        if let Some(primary) = fx.tracers.last_mut() {
            primary.world_end = Some(shot.end);
        }

        // Step the newly ejected shell casing through VC6 `CartridgeActor::AI`
        // bounce and 10 m sound-range rules against static level geometry.
        let camera_pos = self
            .scene()
            .ok()
            .flatten()
            .and_then(|scene| self.arena.scene_active_camera(scene).ok().flatten())
            .and_then(|cam| self.arena.frame_world_position(cam.frame()).ok())
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .unwrap_or(round.player_pos);
        let casing_seed = (self.gameplay_tick.tick_count as u32)
            .wrapping_mul(31)
            .wrapping_add(u32::from(round.active_item_id))
            .max(1);
        let casing_initial = self
            .gameplay_tick
            .ballistics_fx
            .casings
            .last()
            .and_then(|c| Some((c.world_pos?, c.world_vel?, c.is_shotgun_hull)));
        if let Some((wpos, wvel, is_shotgun)) = casing_initial {
            let outcome = step_ejected_cartridge_parity(
                Some(&self.collision),
                camera_pos,
                wpos,
                wvel,
                is_shotgun,
                16,
                casing_seed,
            );
            if let Some(casing) = self.gameplay_tick.ballistics_fx.casings.last_mut() {
                if outcome.bounced {
                    casing.world_pos = Some(outcome.world_pos);
                    casing.world_vel = Some(outcome.world_vel);
                    if outcome.sound_played_id.is_some() {
                        casing.life_ms = casing.life_ms.max(casing.age_ms.saturating_add(180));
                    }
                }
                if outcome.done {
                    casing.age_ms = casing.age_ms.max(casing.life_ms.saturating_sub(120));
                }
            }
        }

        let mut dyn_box_hit_pos: Option<[f32; 3]> = None;
        // A confirmed dynamic hit owns its response. Do not shatter a
        // different window, launch a nearby prop or puncture a tyre on
        // the other side of the measured surface by proximity.
        if impact.is_none() {
            let box_hit = if hit_living {
                None
            } else {
                self.apply_dyn_object_box_gunshot_hits(
                    shot.muzzle,
                    shot.end,
                    shot.aim_dir,
                    round.base_damage,
                )
            };
            if let Some((hit_pos, _hit_normal)) = box_hit {
                dyn_box_hit_pos = Some(hit_pos);
                if let Some(primary) = self.gameplay_tick.ballistics_fx.tracers.last_mut() {
                    primary.world_end = Some(hit_pos);
                }
            }
            self.handle_gunfire_vehicle_and_glass_hits(&shot, round.active_slot)?;
            if let Some(vehicle) = shot.vehicle {
                self.apply_tank_hit_count_name_fallback(vehicle, shot.end, round.player_pos)?;
            }
            let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
            city_tick::apply_ambient_impact(self, &mut city_state, shot.end, 1.8, 7.0);
            self.gameplay_tick.city_tick = city_state;
        }

        // Persistent 3D world decals: crimson ground blood pool on human/enemy hit,
        // or dark bullet impact hole on static wall/ground surface contact.
        if hit_living {
            let blood_y = self.query_ground_height(shot.end);
            let lethal = out.enemy_defeated;
            let size = if lethal { 0.85 } else { 0.55 };
            self.gameplay_tick
                .push_world_decal(crate::session_world_fx::PersistentWorldDecal {
                    pos: [shot.end[0], blood_y, shot.end[2]],
                    yaw: round.aim_yaw,
                    width: size,
                    length: size * 1.15,
                    color: [0.42, 0.03, 0.03, 0.84],
                    age_ms: 0,
                    max_age_ms: 25_000,
                });
        } else if shot.end.iter().all(|v| v.is_finite())
            && shot.muzzle.iter().all(|v| v.is_finite())
        {
            let impact_end = dyn_box_hit_pos.unwrap_or(shot.end);
            let dx = impact_end[0] - shot.muzzle[0];
            let dy = impact_end[1] - shot.muzzle[1];
            let dz = impact_end[2] - shot.muzzle[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            // Emit bullet-hole decal when the ray struck a surface within range.
            if impact.is_some()
                || dyn_box_hit_pos.is_some()
                || shot.vehicle.is_some()
                || (dist.is_finite()
                    && dist > 0.25
                    && dist < super::DEFAULT_PLAYER_TRACER_RANGE_M - 0.5)
            {
                self.gameplay_tick.push_world_decal(
                    crate::session_world_fx::PersistentWorldDecal {
                        pos: impact_end,
                        yaw: round.aim_yaw,
                        width: 0.14,
                        length: 0.14,
                        color: [0.08, 0.07, 0.06, 0.85],
                        age_ms: 0,
                        max_age_ms: 20_000,
                    },
                );
            }
        }
        Ok(())
    }

    /// Evaluate live `ActorVtable::DynObject` boxes against the shot segment
    /// using VC6 `C_dyn_object::LineVsBox`, applying bullet impulse and waking
    /// the closest struck box.
    fn apply_dyn_object_box_gunshot_hits(
        &mut self,
        muzzle: [f32; 3],
        end: [f32; 3],
        aim_dir: [f32; 3],
        base_damage: f32,
    ) -> Option<([f32; 3], [f32; 3])> {
        if !muzzle.iter().all(|v| v.is_finite()) || !end.iter().all(|v| v.is_finite()) {
            return None;
        }
        let candidates: Vec<(ActorReferenceId, FrameKey)> = {
            let world = &self.loader.as_ref()?.content.actors.world;
            self.actor_lists
                .active_actors
                .iter()
                .chain(self.actor_lists.inactive_actors.iter())
                .copied()
                .filter_map(|actor| {
                    let state = world.state(actor).ok()?;
                    if state.vtable != ActorVtable::DynObject {
                        return None;
                    }
                    let frame = self.resolve_live_actor_frame(actor)?;
                    if !self.arena.graph.frame_is_on(frame).unwrap_or(false) {
                        return None;
                    }
                    Some((actor, frame))
                })
                .collect()
        };
        if candidates.is_empty() {
            return None;
        }

        let mut best: Option<(ActorReferenceId, [f32; 3], [f32; 3], f32)> = None;
        for (actor, frame) in candidates {
            let Ok(world_matrix) = self.arena.world_matrix(frame) else {
                continue;
            };
            let Some(dyn_box) = self
                .loader
                .as_ref()
                .and_then(|l| l.content.actors.world.dyn_object(actor).ok())
                .map(|dyn_obj| dyn_object_box_from_state(dyn_obj, &world_matrix))
            else {
                continue;
            };
            let res = test_gunshot_vs_dyn_object_box(&dyn_box, muzzle, end);
            if !res.hit {
                continue;
            }
            let hit_pos = [res.hit_pos.x, res.hit_pos.y, res.hit_pos.z];
            let hit_normal = [res.normal.x, res.normal.y, res.normal.z];
            if !hit_pos.iter().all(|v| v.is_finite()) || !hit_normal.iter().all(|v| v.is_finite()) {
                continue;
            }
            let dx = hit_pos[0] - muzzle[0];
            let dy = hit_pos[1] - muzzle[1];
            let dz = hit_pos[2] - muzzle[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if dist_sq.is_finite() && best.is_none_or(|(_, _, _, best_sq)| dist_sq < best_sq) {
                best = Some((actor, hit_pos, hit_normal, dist_sq));
            }
        }

        let (actor, hit_pos, hit_normal, _) = best?;
        let dir = crate::native_transform::vector_set_normalized(aim_dir);
        let power = if base_damage.is_finite() && base_damage > 0.0 {
            (base_damage * 0.5).max(1.0)
        } else {
            12.5
        };
        let impulse = crate::native_transform::vector_scale(dir, power);
        let world = &mut self.loader.as_mut()?.content.actors.world;
        if let Ok(dyn_obj) = world.dyn_object_mut(actor) {
            dyn_obj.apply_external_impulse(hit_pos, impulse);
        }
        let _ = world.set_actor_act_state(
            actor,
            crate::actor_world::ACTSTATE_ACTIVE,
            Some(self.game_inline.act_state_changed_mut()),
        );
        Some((hit_pos, hit_normal))
    }

    /// Case-insensitive actor/frame-name fallback for `SETTANKHITCOUNT` (`191`)
    /// when a gunshot hits a vehicle frame whose actor handle was not directly
    /// resolved by `hit_car_actor` inside `damage_vehicle_on_shot`.
    fn apply_tank_hit_count_name_fallback(
        &mut self,
        vehicle: super::destruction::VehicleMeshHit,
        impact_pos: [f32; 3],
        player_pos: [f32; 3],
    ) -> Result<(), String> {
        if self
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .is_empty()
        {
            return Ok(());
        }
        let root = vehicle.root();
        if self.arena.frame(root).is_err() || self.gameplay_tick.vehicle_disabled(root) {
            return Ok(());
        }
        // `damage_vehicle_on_shot` already decremented `car_tank_hit_counts`
        // whenever `hit_car_actor(root)` or `in_car` resolved the car actor.
        if self.hit_car_actor(root)?.is_some()
            || self
                .gameplay_tick
                .in_car
                .is_some_and(|car| self.resolve_live_actor_frame(car) == Some(root))
        {
            return Ok(());
        }
        let root_name = super::helpers::trim_nul_bytes(
            self.arena.frame_name_or_empty(root).unwrap_or(&[]),
        );
        if root_name.is_empty() {
            return Ok(());
        }
        let matched_actor_id = self.loader.as_ref().and_then(|loader| {
            let world = &loader.content.actors.world;
            self.gameplay_tick
                .mission_scripts
                .car_tank_hit_counts
                .keys()
                .copied()
                .find(|&actor_id| {
                    if self
                        .gameplay_tick
                        .mission_scripts
                        .unbreakable_cars
                        .contains(&actor_id)
                    {
                        return false;
                    }
                    world.owned_actor_references().any(|actor| {
                        if actor.identity() != actor_id {
                            return false;
                        }
                        let Some(frame_ref) = world.state(actor).ok().and_then(|s| s.frame_id())
                        else {
                            return false;
                        };
                        let key = crate::frame_transform::FrameKey(frame_ref.identity());
                        if self.arena.lookup_reference(key) != frame_ref {
                            return false;
                        }
                        let name = super::helpers::trim_nul_bytes(
                            self.arena.frame_name_or_empty(key).unwrap_or(&[]),
                        );
                        !name.is_empty() && name.eq_ignore_ascii_case(root_name)
                    })
                })
        });
        let Some(actor_id) = matched_actor_id else {
            return Ok(());
        };
        let tank_exploded = self
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get_mut(&actor_id)
            .is_some_and(|(hits_left, _)| {
                if *hits_left > 0 {
                    *hits_left -= 1;
                    *hits_left == 0
                } else {
                    false
                }
            });
        if tank_exploded && !self.gameplay_tick.vehicle_disabled(root) {
            let center = self
                .arena
                .frame_world_position(root)
                .ok()
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .unwrap_or(impact_pos);
            let root_ref = self.arena.lookup_reference(root);
            if let Some(event) = self.begin_script_vehicle_blast(root_ref, center) {
                self.finish_script_vehicle_parts(root, false);
                self.apply_script_vehicle_host_reactions(event, player_pos);
            }
        }
        Ok(())
    }

    pub(super) fn present_combat_hit(&mut self, out: &CombatTickOutput) {
        if let Some(target_id) = out.hit_target_id {
            self.gameplay_tick.crosshair_hit_flash_ms = 220;
            if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE).contains(&target_id) {
                let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                city_tick::trigger_pedestrian_combat_reaction(
                    self,
                    &mut city_state,
                    target_id - PEDESTRIAN_TARGET_ID_BASE,
                    out.enemy_defeated,
                );
                self.gameplay_tick.city_tick = city_state;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lhr_decomp_parity::vc6_world_fx_actors_parity::{
        CARTRIDGE_MAX_BOUNCES, CARTRIDGE_SOUND_DIST_SQ,
    };

    struct FixedHitCartridgeHost {
        camera_pos: FxVec3,
        hit_material: u8,
        hit_normal: FxVec3,
        playing_slots: [bool; 3],
        played_sound_id: Option<i32>,
        removed_actor: bool,
    }

    impl BottleWorldHost for FixedHitCartridgeHost {
        fn actor_init(&mut self, _actor: FxActorId, _frame: FxFrameId) -> bool {
            true
        }
        fn actor_game_init(&mut self, _base: &mut FxActorBase) {}
        fn actor_game_done(&mut self, _base: &mut FxActorBase) {}
        fn debustize_frame(&mut self, _frame: FxFrameId) {}
        fn frame_is_on(&self, _frame: FxFrameId) -> bool {
            true
        }
        fn set_frame_on(&mut self, _frame: FxFrameId, _on: bool) {}
        fn set_frame_pos(&mut self, _frame: FxFrameId, _pos: FxVec3) {}
        fn set_frame_dir(&mut self, _frame: FxFrameId, _dir: FxVec3, _roll: f32) {}
        fn set_frame_dir1(&mut self, _frame: FxFrameId, _dir: FxVec3, _up: FxVec3) {}
        fn update_frame(&mut self, _frame: FxFrameId) {}
        fn set_frame_sector(&mut self, _frame: FxFrameId) {}
        fn tick_frame(&mut self, _frame: FxFrameId, _time: u32) {}
        fn link_frame_to(&mut self, _frame: FxFrameId, _parent: Option<FxFrameId>, _flags: u32) {}
        fn release_frame(&mut self, _frame: FxFrameId) {}
        fn frame_hr_bbox(&self, _frame: FxFrameId) -> FxBBox {
            FxBBox {
                min: FxVec3::new(-0.05, -0.05, -0.05),
                max: FxVec3::new(0.05, 0.05, 0.05),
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
            Some(FxLineHitResult {
                hit_pos: from + dir * 0.5,
                normal: self.hit_normal,
                flags: 0,
                material: self.hit_material,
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

    impl CartridgeHost for FixedHitCartridgeHost {
        fn active_camera_world_pos(&self) -> FxVec3 {
            self.camera_pos
        }
        fn sound_is_playing(&self, sound: FxSoundId, _flag: bool) -> bool {
            self.playing_slots
                .get(sound as usize)
                .copied()
                .unwrap_or(false)
        }
        fn construct_sound(&mut self, _sound: FxSoundId, sound_id: i32) -> bool {
            if sound_id < 0 {
                return false;
            }
            self.played_sound_id = Some(sound_id);
            true
        }
        fn set_sound_pos(&mut self, _sound: FxSoundId, _pos: FxVec3) {}
        fn set_sound_sector(&mut self, _sound: FxSoundId) {}
        fn update_sound(&mut self, _sound: FxSoundId) {}
        fn set_sound_on(&mut self, sound: FxSoundId, on: bool) {
            if let Some(slot) = self.playing_slots.get_mut(sound as usize) {
                *slot = on;
            }
        }
    }

    #[test]
    fn actor_shot_core_and_ff_envelope_bridge_discharges_pistol_and_shotgun() {
        let pistol = evaluate_gunshot_discharge_and_ff(
            10,
            4,
            0.25,
            30.0,
            false,
            [1.0, 1.5, 2.0],
            [0.0, 0.0, 1.0],
        );
        assert_eq!(pistol.shot_time_ms, 90);
        assert!((pistol.shoot_light_radius - 7.0).abs() < 1e-5);
        assert_eq!(pistol.shoot_light_duration_ms, 50);
        assert_eq!(pistol.pellets_requested, 1);
        assert!(pistol.ff_kick_magnitude > 0.15);
        assert!((pistol.ff_ramp_start - pistol.ff_kick_magnitude).abs() < 1e-6);
        assert_eq!(pistol.ff_ramp_end, 0.0);
        assert_eq!(pistol.effective_muzzle_flash_ms(), 50);

        let shotgun = evaluate_gunshot_discharge_and_ff(
            11,
            13,
            -0.5,
            70.0,
            true,
            [0.0, 1.5, 0.0],
            [0.0, 0.0, 1.0],
        );
        assert_eq!(shotgun.shot_time_ms, 180);
        assert_eq!(shotgun.pellets_requested, 10);
        assert!(shotgun.ff_kick_magnitude > pistol.ff_kick_magnitude);
        assert!(shotgun.ff_duration_ms > pistol.ff_duration_ms);
        assert_eq!(shotgun.effective_muzzle_flash_ms(), 50);
    }

    #[test]
    fn cartridge_actor_bridge_enforces_bounce_and_10m_sound_range() {
        // Without static collision, a moving ejected casing advances freely and stays active.
        let free_step = step_ejected_cartridge_parity(
            None,
            [0.0, 1.5, 0.0],
            [0.5, 1.4, 0.5],
            [2.0, 1.5, -0.3],
            false,
            16,
            7,
        );
        assert!(!free_step.bounced);
        assert!(!free_step.done);
        assert!(free_step.world_pos[0] > 0.5);
        assert_eq!(free_step.sound_played_id, None);

        // Resting casing within 10 m retires and plays brass cartridge sound.
        let resting_near = step_ejected_cartridge_parity(
            None,
            [0.0, 1.5, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            false,
            16,
            9,
        );
        assert!(resting_near.done);
        assert_eq!(resting_near.sound_played_id, Some(PARITY_CARTRIDGE_SOUND_ID));

        // Resting casing beyond 10 m (dist^2 > CARTRIDGE_SOUND_DIST_SQ) stays silent.
        let far_x = CARTRIDGE_SOUND_DIST_SQ.sqrt() + 10.0;
        let resting_far = step_ejected_cartridge_parity(
            None,
            [0.0, 1.5, 0.0],
            [far_x, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            true,
            16,
            11,
        );
        assert!(resting_far.done);
        assert_eq!(resting_far.sound_played_id, None);

        // Direct bounce & shotgun shell sound selection + max-bounces retirement.
        let materials = default_cartridge_materials();
        let pool = CartridgeSoundPool {
            sounds: [Some(0), Some(1), Some(2)],
        };
        let mut host = FixedHitCartridgeHost {
            camera_pos: FxVec3::new(0.0, 1.5, 0.0),
            hit_material: 3,
            hit_normal: FxVec3::new(0.0, 1.0, 0.0),
            playing_slots: [false; 3],
            played_sound_id: None,
            removed_actor: false,
        };
        let mut rng = MsvcrtRng::new(42);
        let mut shell = CartridgeActor::new(42);
        shell.shotgun_shell = true;
        shell.game_init(&mut host, &mut rng);
        shell.bottle.base.pos = FxVec3::new(2.0, 1.0, 0.0);
        shell.bottle.move_dir = FxVec3::new(0.0, -1.0, 0.0);
        shell.bottle.speed = 6.0;
        shell.bottle.bounces = CARTRIDGE_MAX_BOUNCES;
        shell.ai(16, &mut host, &pool, &materials);
        assert_eq!(host.played_sound_id, Some(PARITY_SHOTGUN_SHELL_SOUND_ID));
        assert!(host.removed_actor);
    }

    #[test]
    fn dyn_object_box_line_vs_box_bridge_hits_oriented_box_and_skips_cylinder() {
        let mut state = DynObjectActorState::new();
        state.init_mass_from_bounds([[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]], [1.0, 1.0, 1.0]);
        let mut mat = SMatrix::identity();
        mat.elements[12] = 0.0;
        mat.elements[13] = 1.0;
        mat.elements[14] = 5.0;

        let dyn_box = dyn_object_box_from_state(&state, &mat);
        let hit = test_gunshot_vs_dyn_object_box(&dyn_box, [0.0, 1.0, 0.0], [0.0, 1.0, 10.0]);
        assert!(hit.hit);
        assert!((hit.hit_pos.z - 4.5).abs() < 1e-4);
        assert!((hit.normal.z + 1.0).abs() < 1e-4);

        // Ray passing cleanly above the box top Y bound must not register a hit.
        let over_top = test_gunshot_vs_dyn_object_box(&dyn_box, [0.0, 2.5, 0.0], [0.0, 2.5, 10.0]);
        assert!(!over_top.hit);

        // Ray firing away from the box behind the muzzle must not register a hit.
        let behind = test_gunshot_vs_dyn_object_box(&dyn_box, [0.0, 1.0, 10.0], [0.0, 1.0, 20.0]);
        assert!(!behind.hit);

        // Cylinder dyn objects decline VC6 `LineVsBox`.
        state.is_cylinder = true;
        let cyl_box = dyn_object_box_from_state(&state, &mat);
        let cyl_res = test_gunshot_vs_dyn_object_box(&cyl_box, [0.0, 1.0, 0.0], [0.0, 1.0, 10.0]);
        assert!(!cyl_res.hit);
    }
}
