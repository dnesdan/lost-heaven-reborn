//! Host vehicle damage for the live session. Health and fuel live in CombatState
//! while driving and move back to the parked vehicle on exit. Detached frames
//! retain their model owner. Only their scene links and transforms change.
//!
//! The 5 s escape window, thresholds and debris motion are gameplay choices.
//! Timers use integer simulation milliseconds, motion uses bounded f32 steps in
//! metres and seconds. No additional original-function credit is implied.
#![forbid(unsafe_code)]

use super::*;
use crate::binary_savegame::{
    BinarySaveSnapshot, BinaryVehicleDamage, BinaryVehicleDent, BinaryVehicleSlot, MAX_SAVED_DENTS,
};
use crate::combat_gameplay::{
    CombatVehicle, VehicleCondition, DEFAULT_CAR_FUEL, DEFAULT_CAR_HEALTH, VEHICLE_ESCAPE_MS,
};
use crate::frame_transform::I3DLINK_UPDMATRIX;
use crate::grenade_explosions::{
    ExplosionEvent, MAX_ACTIVE_EXPLOSIONS, MAX_EXPLOSION_SMOKE_TRAILS,
};
use crate::mission_load_session::collision_response::VehicleContact;
use crate::native_transform::SMatrix;
use crate::session_vehicle_audio_bridge::CarWheelFrames;
use glam::{Quat, Vec3};
use lhr_decomp_parity::ph_things_wagon_seats::{
    BBox as PhBBox, CollisionContact as PhCollisionContact, PhHitEvent, PhThing, ThingBoxParams,
    ThingWheelParams, Vec3 as PhVec3, HIT_EXPLOSION as PH_HIT_EXPLOSION, HIT_SHOT as PH_HIT_SHOT,
    HIT_STROKE as PH_HIT_STROKE,
};
use lhr_decomp_parity::vc6_airplane_physics_parity::{
    ActiveActorInfo as AirplaneActiveActorInfo, ActorWorld as ParityActorWorld,
    Airplane as ParityAirplane, AirplaneWorld as ParityAirplaneWorld, BBox as ParityBBox,
    CollisionEvent as ParityCollisionEvent, CrashActorsRequest, CrashObj as ParityCrashObj,
    CrashObjWorld, DebrisInit, DynamicCollObject as ParityDynCollObject, ExplosionSpawn, FireSpawn,
    FlashInit, HitEvent as ParityHitEvent, Mat4 as ParityMat4,
    ParticleSpawn as ParityParticleSpawn, PhysicsWorld as ParityPhysicsWorld, Quat as ParityQuat,
    SphereSweepHit, SphereSweepQuery, Vec3 as ParityVec3, WebConn as ParityWebConn, CRASHF_DEBRIS,
    CRASHF_DESTROY, CRASHF_EXPLODE, CRASHF_FIRE, CRASHF_HEALTH, CRASHF_SPARKS,
    HIT_EXPLOSION as PARITY_HIT_EXPLOSION, HIT_SHOT as PARITY_HIT_SHOT,
    OPTION_HIGH as PARITY_OPTION_HIGH,
};
use lhr_decomp_parity::vc6_world_fx_actors_parity::{
    ActorBase as FxActorBase, BBox as FxBBox, BottleWorldHost, BoxNewActor, BoxNewHost,
    CollisionEvent as FxCollisionEvent, DropOutActor, DropOutHost, DynCollObject as FxDynColl,
    HitEvent as FxHitEvent, LineHitResult as FxLineHitResult, Mat3 as FxMat3, MsvcrtRng,
    Quat as FxQuat, SmokeTrailActor, Vec3 as FxVec3, ACTSTATE_NONE as FX_ACTSTATE_NONE,
};

#[path = "player_sight.rs"]
mod player_sight;
pub(super) use player_sight::PlayerView;
use std::collections::{HashSet, VecDeque};

#[path = "transition_damage.rs"]
mod transition_damage;
#[path = "vehicle_contacts.rs"]
mod vehicle_contacts;
#[path = "vehicle_hits.rs"]
mod vehicle_hits;
pub(super) use transition_damage::CarriedDamage;
use vehicle_hits::VehicleImpact;

const DEBRIS_LIFETIME_MS: u32 = 12_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Vitals {
    health: f32,
    fuel: f32,
}

impl Default for Vitals {
    fn default() -> Self {
        Self {
            health: DEFAULT_CAR_HEALTH,
            fuel: DEFAULT_CAR_FUEL,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Vehicle {
    root: FrameReferenceId,
    /// None only while this car's live gauges own the values.
    parked: Option<Vitals>,
    condition: VehicleCondition,
    engine_pos: [f32; 3],
    dents: Vec<BinaryVehicleDent>,
    // Actor generations, never a second copy of the car's energy.
    hit_actor: Option<ActorReferenceId>,
    hit_pending: bool,
    wreck_actor: Option<ActorReferenceId>,
    /// VC6-matched `C_crash_obj` destructible state machine for this vehicle.
    crash_obj: ParityCrashObj,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WheelRest {
    frame: FrameReferenceId,
    local: SMatrix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartKind {
    Bumper,
    Hood,
    Wheel(usize),
    Door,
    Light,
    Mirror,
    Wing,
    LicensePlate,
}

#[derive(Clone, Debug, PartialEq)]
struct DetachedPart {
    root: FrameReferenceId,
    frame: FrameReferenceId,
    parent: FrameReferenceId,
    local: SMatrix,
    kind: PartKind,
    pos: Vec3,
    velocity: Vec3,
    rotation: Quat,
    spin: Vec3,
    ground_y: f32,
    age_ms: u32,
    /// VC6-matched `C_DropOut` lifecycle & fading state for this detached part.
    dropout: DropOutActor,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct VehicleDamageState {
    vehicles: Vec<Vehicle>,
    contacts: Vec<(FrameReferenceId, FrameReferenceId)>,
    driver: Option<FrameReferenceId>,
    last_driven: Option<ActorReferenceId>,
    /// Road orientation before the current driver's spring offsets.
    resting_direction: Option<[f32; 3]>,
    wheels: Vec<WheelRest>,
    detached: Vec<DetachedPart>,
    wreck_meshes: HashSet<FrameReferenceId>,
    explosion_audio: VecDeque<[f32; 3]>,
    /// One host police cue. Actor and world damage is already complete.
    script_blast_near: bool,
    /// Running count passed to `C_crash_obj::GameInit`.
    crash_obj_count: i32,
    /// Live VC6 `C_smoke_trail` debris actors launched by vehicle explosions.
    smoke_trails: Vec<SmokeTrailActor>,
    /// Live VC6 `C_box_new` prop hit/collision parity records.
    box_props: Vec<BoxNewActor>,
    /// Live VC6 `C_airplane` engine-damage & particle parity actors.
    airplanes: Vec<ParityAirplane>,
}

fn build_phthing_for_part(kind: PartKind, pos: Vec3, velocity: Vec3, spin: Vec3) -> PhThing {
    let mut ph = PhThing::new();
    let ph_vel = PhVec3::new(velocity.x, velocity.y, velocity.z);
    if matches!(kind, PartKind::Wheel(_)) {
        ph.init_wheel(ThingWheelParams {
            radius: 0.34,
            width: 0.22,
            weight: 14.0,
            velocity: ph_vel,
            friction: 0.45,
            rolling_friction: 0.04,
        });
    } else {
        let half = match kind {
            PartKind::Hood | PartKind::Door => 0.45,
            PartKind::Bumper | PartKind::Wing => 0.35,
            PartKind::Light | PartKind::Mirror | PartKind::LicensePlate => 0.16,
            PartKind::Wheel(_) => 0.34,
        };
        let weight = match kind {
            PartKind::Hood | PartKind::Door => 16.0,
            PartKind::Bumper | PartKind::Wing => 12.0,
            PartKind::Light | PartKind::Mirror | PartKind::LicensePlate => 6.0,
            PartKind::Wheel(_) => 14.0,
        };
        ph.init_box(
            ThingBoxParams {
                weight,
                velocity: ph_vel,
                friction: 0.45,
            },
            PhBBox {
                min: PhVec3::new(-half, -0.08, -half),
                max: PhVec3::new(half, 0.08, half),
            },
        );
    }
    ph.pos = PhVec3::new(pos.x, pos.y, pos.z);
    ph.center = ph.pos;
    ph.has_center_offset = false;
    ph.rot_velocity = PhVec3::new(spin.x, spin.y, spin.z);
    ph.bounce = 1.32;
    ph
}

struct DetachedDropOutHost {
    frame_id: u32,
    ph: PhThing,
    rot: FxQuat,
}

impl DetachedDropOutHost {
    fn new(
        frame_id: u32,
        kind: PartKind,
        pos: Vec3,
        velocity: Vec3,
        spin: Vec3,
        rotation: Quat,
    ) -> Self {
        let [x, y, z, w] = rotation.to_array();
        Self {
            frame_id,
            ph: build_phthing_for_part(kind, pos, velocity, spin),
            rot: FxQuat::new(w, x, y, z),
        }
    }

    fn glam_velocity(&self) -> Option<Vec3> {
        let v = Vec3::new(self.ph.velocity.x, self.ph.velocity.y, self.ph.velocity.z);
        v.is_finite().then_some(v)
    }

    fn glam_spin(&self) -> Option<Vec3> {
        let s = Vec3::new(
            self.ph.rot_velocity.x,
            self.ph.rot_velocity.y,
            self.ph.rot_velocity.z,
        );
        s.is_finite().then_some(s)
    }
}

impl DropOutHost for DetachedDropOutHost {
    fn create_visual(&mut self, _visual_type: u32) -> u32 {
        self.frame_id
    }

    fn duplicate_frame(&mut self, _dst: u32, _src: u32) {}

    fn set_frame_on(&mut self, _frame: u32, _on: bool) {}

    fn frame_world_pos(&self, _frame: u32) -> FxVec3 {
        FxVec3::new(self.ph.pos.x, self.ph.pos.y, self.ph.pos.z)
    }

    fn frame_world_rot(&self, _frame: u32) -> FxQuat {
        self.rot
    }

    fn frame_world_scale(&self, _frame: u32) -> FxVec3 {
        FxVec3::new(1.0, 1.0, 1.0)
    }

    fn frame_local_pos(&self, _frame: u32) -> FxVec3 {
        FxVec3::new(self.ph.pos.x, self.ph.pos.y, self.ph.pos.z)
    }

    fn frame_local_rot(&self, _frame: u32) -> FxQuat {
        self.rot
    }

    fn set_frame_pos(&mut self, _frame: u32, pos: FxVec3) {
        self.ph.pos = PhVec3::new(pos.x, pos.y, pos.z);
        self.ph.center = self.ph.pos;
    }

    fn set_frame_rot(&mut self, _frame: u32, rot: FxQuat) {
        self.rot = rot;
    }

    fn set_frame_scale(&mut self, _frame: u32, _scale: FxVec3) {}

    fn set_frame_sector(&mut self, _frame: u32) {}

    fn update_frame(&mut self, _frame: u32) {}

    fn link_frame_to(&mut self, _frame: u32, _parent: Option<u32>, _flags: u32) {}

    fn release_frame(&mut self, _frame: u32) {}

    fn phthing_init(&mut self, _frame: u32) -> bool {
        true
    }

    fn phthing_ai(&mut self, _time: u32) {}

    fn phthing_update(&mut self, _time: u32) {}

    fn phthing_collision(&mut self, event: &FxCollisionEvent) -> bool {
        let mut vel = self.ph.velocity;
        let mut rot_vel = self.ph.rot_velocity;
        let contact = PhCollisionContact {
            normal: PhVec3::new(event.v3.x, event.v3.y, event.v3.z),
            point: PhVec3::new(event.v1.x, event.v1.y, event.v1.z),
            time: event.force.max(0.001),
            index: 0,
            actor_id: None,
        };
        self.ph.collision_count(&mut vel, &mut rot_vel, contact);
        self.ph.velocity = vel;
        self.ph.rot_velocity = rot_vel;
        true
    }

    fn phthing_hit(&mut self, event: &FxHitEvent) -> bool {
        self.ph.hit(PhHitEvent {
            hit_type: event.hit_type,
            along: PhVec3::new(event.v1.x, event.v1.y, event.v1.z),
            point: PhVec3::new(event.v2.x, event.v2.y, event.v2.z),
            normal: PhVec3::new(event.v3.x, event.v3.y, event.v3.z),
            force: event.damage,
            actor_id: event.attacker,
            flags: event.part,
            frame_id: event.frame,
        })
    }

    fn cutscene_add_actor(&mut self, _actor: u32, _size1: usize, _size2: usize, _size3: usize) {}
}

struct BoxNewSessionHost {
    ph: PhThing,
}

impl BoxNewSessionHost {
    fn from_box_actor(actor: &BoxNewActor) -> Self {
        let mut ph = PhThing::new();
        let weight = if actor.weight.is_finite() && actor.weight > 0.01 {
            actor.weight
        } else {
            10.0
        };
        let friction = if actor.friction.is_finite() && actor.friction >= 0.0 {
            actor.friction
        } else {
            0.5
        };
        if actor.is_box {
            ph.init_box(
                ThingBoxParams {
                    weight,
                    velocity: PhVec3::ZERO,
                    friction,
                },
                PhBBox {
                    min: PhVec3::new(-0.35, -0.35, -0.35),
                    max: PhVec3::new(0.35, 0.35, 0.35),
                },
            );
        } else {
            ph.init_wheel(ThingWheelParams {
                radius: actor.radius.max(0.2),
                width: actor.width.max(0.15),
                weight,
                velocity: PhVec3::ZERO,
                friction,
                rolling_friction: actor.rolling_friction.max(0.01),
            });
        }
        ph.pos = PhVec3::new(actor.base.pos.x, actor.base.pos.y, actor.base.pos.z);
        ph.center = ph.pos;
        ph.has_center_offset = false;
        Self { ph }
    }
}

impl BoxNewHost for BoxNewSessionHost {
    fn phthing_game_done(&mut self, base: &mut FxActorBase) {
        base.set_act_state(FX_ACTSTATE_NONE);
    }

    fn phthing_duplicate_from(&mut self, _dst: u32, _src: u32) {}

    fn phthing_collision(&mut self, event: &FxCollisionEvent) -> bool {
        let mut vel = self.ph.velocity;
        let mut rot_vel = self.ph.rot_velocity;
        let contact = PhCollisionContact {
            normal: PhVec3::new(event.v3.x, event.v3.y, event.v3.z),
            point: PhVec3::new(event.v1.x, event.v1.y, event.v1.z),
            time: 0.016,
            index: 0,
            actor_id: Some(event.other_actor),
        };
        self.ph.collision_count(&mut vel, &mut rot_vel, contact);
        self.ph.velocity = vel;
        self.ph.rot_velocity = rot_vel;
        true
    }

    fn phthing_hit(&mut self, event: &FxHitEvent) -> bool {
        self.ph.hit(PhHitEvent {
            hit_type: event.hit_type,
            along: PhVec3::new(event.v1.x, event.v1.y, event.v1.z),
            point: PhVec3::new(event.v2.x, event.v2.y, event.v2.z),
            normal: PhVec3::new(event.v3.x, event.v3.y, event.v3.z),
            force: event.damage,
            actor_id: event.attacker,
            flags: event.part,
            frame_id: event.frame,
        })
    }
}

struct SmokeTrailSessionHost {
    ground_y: f32,
    removed: bool,
}

impl SmokeTrailSessionHost {
    fn new(ground_y: f32) -> Self {
        Self {
            ground_y,
            removed: false,
        }
    }
}

impl BottleWorldHost for SmokeTrailSessionHost {
    fn actor_init(&mut self, _actor: u32, _frame: u32) -> bool {
        true
    }

    fn actor_game_init(&mut self, base: &mut FxActorBase) {
        base.alive = true;
        base.dead = false;
    }

    fn actor_game_done(&mut self, base: &mut FxActorBase) {
        base.alive = false;
    }

    fn debustize_frame(&mut self, _frame: u32) {}

    fn frame_is_on(&self, _frame: u32) -> bool {
        !self.removed
    }

    fn set_frame_on(&mut self, _frame: u32, _on: bool) {}

    fn set_frame_pos(&mut self, _frame: u32, _pos: FxVec3) {}

    fn set_frame_dir(&mut self, _frame: u32, _dir: FxVec3, _roll: f32) {}

    fn set_frame_dir1(&mut self, _frame: u32, _dir: FxVec3, _up: FxVec3) {}

    fn update_frame(&mut self, _frame: u32) {}

    fn set_frame_sector(&mut self, _frame: u32) {}

    fn tick_frame(&mut self, _frame: u32, _time: u32) {}

    fn link_frame_to(&mut self, _frame: u32, _parent: Option<u32>, _flags: u32) {}

    fn release_frame(&mut self, _frame: u32) {}

    fn frame_hr_bbox(&self, _frame: u32) -> FxBBox {
        FxBBox {
            min: FxVec3::new(-0.1, -0.1, -0.1),
            max: FxVec3::new(0.1, 0.1, 0.1),
        }
    }

    fn frame_world_scale(&self, _frame: u32) -> FxVec3 {
        FxVec3::new(1.0, 1.0, 1.0)
    }

    fn frame_rot_matrix(&self, _frame: u32) -> FxMat3 {
        FxMat3::IDENTITY
    }

    fn test_line_v(
        &mut self,
        from: FxVec3,
        dir: FxVec3,
        _flags: u32,
        _flags2: u32,
        _ignore_coll: Option<&FxDynColl>,
    ) -> Option<FxLineHitResult> {
        if dir.y < -1e-6 && from.y + dir.y <= self.ground_y {
            let t = ((self.ground_y - from.y) / dir.y).clamp(0.0, 1.0);
            return Some(FxLineHitResult {
                hit_pos: from + dir * t,
                normal: FxVec3::UNIT_Y,
                flags: 0,
                material: 1,
                owner: None,
            });
        }
        None
    }

    fn dyn_insert(&mut self, _coll: &FxDynColl) {}

    fn dyn_update(&mut self, _coll: &FxDynColl) {}

    fn dyn_erase(&mut self, _coll: &FxDynColl) {}

    fn invalidate_actor(&mut self, _actor: u32, _flag: bool) {}

    fn remove_temporary_actor(&mut self, _actor: u32) {
        self.removed = true;
    }
}

struct CrashObjSessionWorld {
    pos: ParityVec3,
    dir: ParityVec3,
    particles_opt: i32,
    rng_state: u32,
    explosion: Option<ExplosionSpawn>,
    next_particle: i32,
}

impl CrashObjSessionWorld {
    fn new(pos: [f32; 3], particles_opt: i32, seed: u32) -> Self {
        Self {
            pos: ParityVec3::new(pos[0], pos[1], pos[2]),
            dir: ParityVec3::UNIT_Z,
            particles_opt,
            rng_state: seed.max(1),
            explosion: None,
            next_particle: 1,
        }
    }
}

impl ParityActorWorld for CrashObjSessionWorld {
    fn frame_is_on(&self, _frame: u32) -> bool {
        true
    }

    fn frame_set_on(&mut self, _frame: u32, _on: bool) {}

    fn frame_pos(&self, _frame: u32) -> ParityVec3 {
        self.pos
    }

    fn frame_set_pos(&mut self, _frame: u32, pos: ParityVec3) {
        self.pos = pos;
    }

    fn frame_rot(&self, _frame: u32) -> ParityQuat {
        ParityQuat::IDENTITY
    }

    fn frame_set_rot(&mut self, _frame: u32, _rot: ParityQuat) {}

    fn frame_dir(&self, _frame: u32) -> ParityVec3 {
        self.dir
    }

    fn frame_set_dir(&mut self, _frame: u32, dir: ParityVec3, _roll: f32) {
        self.dir = dir;
    }

    fn frame_world_pos(&self, _frame: u32) -> ParityVec3 {
        self.pos
    }

    fn frame_world_dir(&self, _frame: u32) -> ParityVec3 {
        self.dir
    }

    fn frame_world_scale(&self, _frame: u32) -> ParityVec3 {
        ParityVec3::new(1.0, 1.0, 1.0)
    }

    fn frame_matrix(&self, _frame: u32) -> ParityMat4 {
        ParityMat4::from_pos_rot(self.pos, ParityQuat::IDENTITY)
    }

    fn frame_local_matrix(&self, _frame: u32) -> ParityMat4 {
        ParityMat4::from_pos_rot(self.pos, ParityQuat::IDENTITY)
    }

    fn frame_update(&mut self, _frame: u32) {}

    fn frame_parent(&self, _frame: u32) -> Option<u32> {
        None
    }

    fn frame_link_to(&mut self, _frame: u32, _parent: Option<u32>, _flags: u32) {}

    fn frame_type(&self, _frame: u32) -> u32 {
        9
    }

    fn frame_find_child(&self, _parent: u32, _name: &str) -> Option<u32> {
        None
    }

    fn frame_bbox(&self, _frame: u32) -> ParityBBox {
        ParityBBox {
            min: ParityVec3::new(-0.8, 0.0, -1.8),
            max: ParityVec3::new(0.8, 1.5, 1.8),
        }
    }

    fn frame_add_ref(&mut self, _frame: u32) {}

    fn frame_release(&mut self, _frame: u32) {}

    fn debustize_frame(&mut self, _frame: u32) {}

    fn primary_sector(&self) -> Option<u32> {
        None
    }

    fn set_frame_sector(&mut self, _frame: u32) {}

    fn set_frame_sector_pos(&mut self, _frame: u32, _pos: ParityVec3) {}

    fn frame_actor(&self, _frame: u32) -> Option<u32> {
        None
    }

    fn set_frame_actor(&mut self, _frame: u32, _actor: Option<u32>) {}

    fn mark_act_state_changed(&mut self) {}
}

impl ParityPhysicsWorld for CrashObjSessionWorld {
    fn dyn_insert(&mut self, _obj: ParityDynCollObject) -> u32 {
        1
    }

    fn dyn_update(&mut self, _obj: &ParityDynCollObject) {}

    fn dyn_erase(&mut self, _coll_id: u32) {}

    fn create_sound(&mut self) -> Option<u32> {
        None
    }

    fn sound_release(&mut self, _sound: u32) {}

    fn sound_set_on(&mut self, _sound: u32, _on: bool) {}

    fn sound_is_playing(&self, _sound: u32) -> bool {
        false
    }

    fn sound_construct(&mut self, _sound: u32, _sound_id: i32) -> bool {
        false
    }

    fn sound_set_volume(&mut self, _sound: u32, _volume: f32) {}

    fn sound_set_pos(&mut self, _sound: u32, _pos: ParityVec3) {}

    fn sound_link_to_primary_sector(&mut self, _sound: u32) {}

    fn material_hit_sound(&self, _material_idx: usize, _hit_sound: i32) -> Option<i32> {
        None
    }

    fn num_materials(&self) -> usize {
        64
    }

    fn actor_world_pos(&self, _actor: u32) -> ParityVec3 {
        self.pos
    }
}

impl CrashObjWorld for CrashObjSessionWorld {
    fn invalidate_actor(&mut self, _actor: u32, _keep: bool) {}

    fn remove_temporary_actor(&mut self, _actor: u32) {}

    fn new_fire(&mut self, _req: &FireSpawn) {}

    fn new_explosion(&mut self, req: &ExplosionSpawn) {
        self.explosion = Some(*req);
    }

    fn break_glass(&mut self, _frame: u32, _dir: ParityVec3, _sound_name: &str, _flag: bool) {}

    fn rnd(&mut self, limit: u32) -> u32 {
        if limit == 0 {
            return 0;
        }
        self.rng_state = self.rng_state.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.rng_state >> 16) & 0x7fff) % limit
    }

    fn generate_flash(&mut self, _init: &FlashInit) {}

    fn generate_debris(&mut self, _init: &DebrisInit) {}

    fn create_crash_actors(&mut self, _req: &CrashActorsRequest) {}

    fn particles_option(&self) -> i32 {
        self.particles_opt
    }

    fn create_particle(&mut self, _spawn: &ParityParticleSpawn) -> i32 {
        let id = self.next_particle;
        self.next_particle = self.next_particle.saturating_add(1);
        id
    }
}

struct AirplaneSessionWorld {
    pos: ParityVec3,
    rot: ParityQuat,
    dir: ParityVec3,
    effects_opt: i32,
    rng_state: u32,
    next_coll: u32,
    next_particle: i32,
    flash_pos: Option<[f32; 3]>,
}

impl AirplaneSessionWorld {
    fn new(pos: [f32; 3], dir: [f32; 3], effects_opt: i32, seed: u32) -> Self {
        let dir_v = ParityVec3::new(dir[0], dir[1], dir[2]).normalized();
        Self {
            pos: ParityVec3::new(pos[0], pos[1], pos[2]),
            rot: ParityQuat::from_dir(dir_v, 0.0),
            dir: dir_v,
            effects_opt,
            rng_state: seed.max(1),
            next_coll: 1,
            next_particle: 1,
            flash_pos: None,
        }
    }
}

impl ParityActorWorld for AirplaneSessionWorld {
    fn frame_is_on(&self, _frame: u32) -> bool {
        true
    }

    fn frame_set_on(&mut self, _frame: u32, _on: bool) {}

    fn frame_pos(&self, _frame: u32) -> ParityVec3 {
        self.pos
    }

    fn frame_set_pos(&mut self, _frame: u32, pos: ParityVec3) {
        self.pos = pos;
    }

    fn frame_rot(&self, _frame: u32) -> ParityQuat {
        self.rot
    }

    fn frame_set_rot(&mut self, _frame: u32, rot: ParityQuat) {
        self.rot = rot;
    }

    fn frame_dir(&self, _frame: u32) -> ParityVec3 {
        self.dir
    }

    fn frame_set_dir(&mut self, _frame: u32, dir: ParityVec3, _roll: f32) {
        self.dir = dir;
    }

    fn frame_world_pos(&self, _frame: u32) -> ParityVec3 {
        self.pos
    }

    fn frame_world_dir(&self, _frame: u32) -> ParityVec3 {
        self.dir
    }

    fn frame_world_scale(&self, _frame: u32) -> ParityVec3 {
        ParityVec3::new(1.0, 1.0, 1.0)
    }

    fn frame_matrix(&self, _frame: u32) -> ParityMat4 {
        ParityMat4::from_pos_rot(self.pos, self.rot)
    }

    fn frame_local_matrix(&self, _frame: u32) -> ParityMat4 {
        ParityMat4::from_pos_rot(self.pos, self.rot)
    }

    fn frame_update(&mut self, _frame: u32) {}

    fn frame_parent(&self, _frame: u32) -> Option<u32> {
        None
    }

    fn frame_link_to(&mut self, _frame: u32, _parent: Option<u32>, _flags: u32) {}

    fn frame_type(&self, _frame: u32) -> u32 {
        9
    }

    fn frame_find_child(&self, _parent: u32, _name: &str) -> Option<u32> {
        None
    }

    fn frame_bbox(&self, _frame: u32) -> ParityBBox {
        ParityBBox {
            min: ParityVec3::new(-4.0, -1.5, -5.0),
            max: ParityVec3::new(4.0, 1.5, 5.0),
        }
    }

    fn frame_add_ref(&mut self, _frame: u32) {}

    fn frame_release(&mut self, _frame: u32) {}

    fn debustize_frame(&mut self, _frame: u32) {}

    fn primary_sector(&self) -> Option<u32> {
        None
    }

    fn set_frame_sector(&mut self, _frame: u32) {}

    fn set_frame_sector_pos(&mut self, _frame: u32, _pos: ParityVec3) {}

    fn frame_actor(&self, _frame: u32) -> Option<u32> {
        None
    }

    fn set_frame_actor(&mut self, _frame: u32, _actor: Option<u32>) {}

    fn mark_act_state_changed(&mut self) {}
}

impl ParityAirplaneWorld for AirplaneSessionWorld {
    fn dyn_insert(&mut self, _obj: ParityDynCollObject) -> u32 {
        let id = self.next_coll;
        self.next_coll = self.next_coll.saturating_add(1);
        id
    }

    fn dyn_update(&mut self, _obj: &ParityDynCollObject) {}

    fn dyn_erase(&mut self, _coll_id: u32) {}

    fn test_sphere_b(&mut self, _query: &SphereSweepQuery) -> Option<SphereSweepHit> {
        None
    }

    fn create_sound(&mut self) -> Option<u32> {
        None
    }

    fn sound_construct(&mut self, _sound: u32, _sound_id: i32) -> bool {
        false
    }

    fn sound_release(&mut self, _sound: u32) {}

    fn sound_set_on(&mut self, _sound: u32, _on: bool, _restart: bool) {}

    fn sound_is_on(&self, _sound: u32) -> bool {
        false
    }

    fn sound_set_loop(&mut self, _sound: u32, _looping: bool) {}

    fn sound_link_to(&mut self, _sound: u32, _frame: u32) {}

    fn sound_add_to_primary_sector(&mut self, _sound: u32) {}

    fn sound_delete_from_primary_sector(&mut self, _sound: u32) {}

    fn sound_set_volume(&mut self, _sound: u32, _volume: f32) {}

    fn sound_set_frequency(&mut self, _sound: u32, _freq: f32) {}

    fn sound_set_velocity(&mut self, _sound: u32, _vel: ParityVec3) {}

    fn create_particle(&mut self, _spawn: &ParityParticleSpawn) -> i32 {
        let id = self.next_particle;
        self.next_particle = self.next_particle.saturating_add(1);
        id
    }

    fn destroy_particle(&mut self, _handle: i32) {}

    fn game_effects_option(&self) -> i32 {
        self.effects_opt
    }

    fn rnd(&mut self, limit: u32) -> u32 {
        if limit == 0 {
            return 0;
        }
        self.rng_state = self.rng_state.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.rng_state >> 16) & 0x7fff) % limit
    }

    fn generate_flash(&mut self, init: &FlashInit) {
        self.flash_pos = Some([init.pos.x, init.pos.y, init.pos.z]);
    }

    fn set_refulling_indicator(&mut self, _value: f32) {}

    fn set_indicator_flag(&mut self, _flag: u32) {}

    fn clear_indicator_flag(&mut self, _flag: u32) {}

    fn web_num_nodes(&self) -> usize {
        0
    }

    fn web_node_id(&self, _idx: usize) -> Option<i32> {
        None
    }

    fn web_node_pos(&self, _idx: usize) -> Option<ParityVec3> {
        None
    }

    fn web_node_conns(&self, _idx: usize) -> Vec<ParityWebConn> {
        Vec::new()
    }

    fn active_actors(&self) -> Vec<AirplaneActiveActorInfo> {
        Vec::new()
    }

    fn notify_actor_collision(&mut self, _target: u32, _event: &ParityCollisionEvent) {}

    fn notify_actor_hit(&mut self, _target: u32, _event: &ParityHitEvent) {}
}

fn live_frame(arena: &ModelArena, id: FrameReferenceId) -> Option<FrameKey> {
    let key = FrameKey(id.identity());
    (arena.lookup_reference(key) == id && arena.frame(key).is_ok()).then_some(key)
}

impl VehicleDamageState {
    fn queue_explosion_audio(&mut self, pos: [f32; 3]) {
        if self.explosion_audio.len() == MAX_ACTIVE_EXPLOSIONS {
            self.explosion_audio.pop_front();
        }
        self.explosion_audio.push_back(pos);
    }

    fn vehicle(&self, key: FrameKey) -> Option<&Vehicle> {
        self.vehicles
            .iter()
            .find(|car| car.root.identity() == key.0)
    }

    fn register(&mut self, root: FrameReferenceId) -> &mut Vehicle {
        let index = self
            .vehicles
            .iter()
            .position(|v| v.root == root)
            .unwrap_or_else(|| {
                let mut crash_obj = ParityCrashObj::new(root.identity());
                crash_obj.flags =
                    CRASHF_HEALTH | CRASHF_FIRE | CRASHF_EXPLODE | CRASHF_SPARKS | CRASHF_DEBRIS;
                crash_obj.health = DEFAULT_CAR_HEALTH;
                crash_obj.has_physics = false;
                let mut crash_world =
                    CrashObjSessionWorld::new([0.0; 3], PARITY_OPTION_HIGH, root.identity());
                crash_obj.game_init(&mut self.crash_obj_count, &mut crash_world);
                self.vehicles.push(Vehicle {
                    root,
                    parked: Some(Vitals::default()),
                    condition: VehicleCondition::Running,
                    engine_pos: [0.0; 3],
                    dents: Vec::new(),
                    hit_actor: None,
                    hit_pending: false,
                    wreck_actor: None,
                    crash_obj,
                });
                self.vehicles.len() - 1
            });
        &mut self.vehicles[index]
    }
}

impl GameplaySessionState {
    fn gauges(&self) -> Vitals {
        Vitals {
            health: finite_or_zero(self.combat.car_health).clamp(0.0, DEFAULT_CAR_HEALTH),
            fuel: finite_or_zero(self.combat.car_fuel).clamp(0.0, 1.0),
        }
    }

    fn set_gauges(&mut self, vitals: Vitals) {
        self.combat.car_health = vitals.health;
        self.combat.car_fuel = vitals.fuel;
    }

    /// Untracked live vehicles have not yet taken damage.
    pub fn vehicle_health(&self, frame: FrameKey) -> f32 {
        self.vehicle_damage
            .vehicle(frame)
            .map_or(DEFAULT_CAR_HEALTH, |v| {
                v.parked.unwrap_or_else(|| self.gauges()).health
            })
    }

    pub fn vehicle_condition(&self, frame: FrameKey) -> VehicleCondition {
        self.vehicle_damage
            .vehicle(frame)
            .map_or(VehicleCondition::Running, |v| v.condition)
    }

    pub fn vehicle_disabled(&self, frame: FrameKey) -> bool {
        self.vehicle_condition(frame) != VehicleCondition::Running
    }

    pub(super) fn vehicle_missing_wheel(&self, frame: FrameKey) -> bool {
        self.vehicle_damage.detached.iter().any(|part| {
            FrameKey(part.root.identity()) == frame && matches!(part.kind, PartKind::Wheel(_))
        })
    }

    pub fn player_vehicle_disabled(&self) -> bool {
        self.in_car.is_some()
            && self
                .vehicle_damage
                .driver
                .is_some_and(|id| self.vehicle_disabled(FrameKey(id.identity())))
    }

    /// Time left to get out, including the frame that started the fire.
    pub fn vehicle_fire_warning_ms(&self) -> Option<u32> {
        self.in_car?;
        let id = self.vehicle_damage.driver?;
        match self.vehicle_condition(FrameKey(id.identity())) {
            VehicleCondition::Burning { remaining_ms } => Some(remaining_ms),
            _ => None,
        }
    }

    /// World-space hood positions and remaining lifetime for the renderer.
    pub fn vehicle_engine_fires(&self) -> impl Iterator<Item = ([f32; 3], u32)> + '_ {
        self.vehicle_damage.vehicles.iter().filter_map(|car| {
            if let VehicleCondition::Burning { remaining_ms } = car.condition {
                Some((car.engine_pos, remaining_ms))
            } else {
                None
            }
        })
    }

    pub fn detached_vehicle_part_count(&self) -> usize {
        self.vehicle_damage
            .detached
            .iter()
            .filter(|p| p.age_ms < DEBRIS_LIFETIME_MS)
            .count()
    }
}

impl MissionLoadSession {
    /// One position per blast, independent of the lifetime of its fireball.
    pub fn take_vehicle_explosion_audio_trigger(&mut self) -> Option<[f32; 3]> {
        self.gameplay_tick
            .vehicle_damage
            .explosion_audio
            .pop_front()
    }

    pub(super) fn tracked_vehicle_actor(&self) -> Option<ActorReferenceId> {
        let gt = &self.gameplay_tick;
        gt.in_car
            .or(gt.vehicle_damage.last_driven)
            .filter(|&id| self.resolve_live_actor_frame(id).is_some())
            .or_else(|| {
                gt.unlocked_cars
                    .iter()
                    .rev()
                    .copied()
                    .find(|&id| self.resolve_live_actor_frame(id).is_some())
            })
    }

    pub(in crate::mission_load_session) fn sync_driven_vehicle(&mut self) {
        let current = self
            .gameplay_tick
            .in_car
            .and_then(|actor| self.resolve_live_actor_frame(actor))
            .map(|frame| self.arena.lookup_reference(frame));
        Self::sync_vehicle_gauges(&mut self.gameplay_tick, &mut self.arena, current);
    }

    pub(in crate::mission_load_session) fn sync_vehicle_gauges(
        gt: &mut GameplaySessionState,
        arena: &mut ModelArena,
        current: Option<FrameReferenceId>,
    ) {
        if gt.vehicle_damage.driver == current {
            return;
        }
        Self::restore_wheels_in_arena(gt, arena);
        let gauges = gt.gauges();
        if let Some(old) = gt.vehicle_damage.driver {
            gt.vehicle_damage.register(old).parked = Some(gauges);
        }
        gt.vehicle_damage.driver = current;
        if let Some(root) = current {
            // A legacy profile can seed the very first vehicle's gauges.
            let first = gt.vehicle_damage.last_driven.is_none()
                && gt
                    .vehicle_damage
                    .vehicle(FrameKey(root.identity()))
                    .is_none();
            let parked = gt
                .vehicle_damage
                .register(root)
                .parked
                .take()
                .unwrap_or_default();
            gt.set_gauges(if first { gauges } else { parked });
            gt.vehicle_damage.last_driven = gt.in_car;
        }
    }

    pub(super) fn stop_disabled_vehicle(&mut self, actor: ActorReferenceId) {
        Self::stop_disabled_controls(&mut self.gameplay_tick, &mut self.arena);
        self.game_inline.set_player_speed(0.0);
        if let Some(loader) = &mut self.loader {
            if let Ok(car) = loader.content.actors.world.car_mut(actor) {
                let _ = car.set_gear(0);
                let _ = car.disable_drive();
            }
        }
    }

    pub(super) fn stop_disabled_controls(gt: &mut GameplaySessionState, arena: &mut ModelArena) {
        Self::restore_wheels_in_arena(gt, arena);
        gt.car_speed_mps = 0.0;
        gt.prev_car_speed_mps = 0.0;
        gt.car_rpm = 0.0;
        gt.car_gear = 0;
        gt.car_steer_rad = 0.0;
        gt.vehicle_drive = VehicleDriveState::default();
        gt.punctured_wheel_spark_positions.clear();
    }

    /// Apply damage to a live, visible car only. Disabled or `CAR_UNBREAKABLE`
    /// vehicles cannot take damage or start their fire fuse.
    fn damage_vehicle(&mut self, frame: FrameKey, amount: f32) {
        if !amount.is_finite()
            || amount <= 0.0
            || self.arena.frame(frame).is_err()
            || !self.arena.graph.frame_is_on(frame).unwrap_or(false)
            || self.gameplay_tick.vehicle_disabled(frame)
        {
            return;
        }
        if let Ok(Some(actor)) = self.hit_car_actor(frame) {
            if self.gameplay_tick.mission_scripts.is_car_unbreakable(actor) {
                return;
            }
        }
        if let Some(in_car) = self.gameplay_tick.in_car {
            if self.resolve_live_actor_frame(in_car) == Some(frame)
                && self
                    .gameplay_tick
                    .mission_scripts
                    .is_car_unbreakable(in_car)
            {
                return;
            }
        }
        let root = self.arena.lookup_reference(frame);
        let gt = &mut self.gameplay_tick;
        let car = gt.vehicle_damage.register(root);
        if let Some(parked) = &mut car.parked {
            parked.health = (parked.health - amount).max(0.0);
        } else {
            gt.combat.apply_car_damage(amount, CombatVehicle::Live);
        }
    }

    /// Full script-driven vehicle repair (`CAR_REPAIR`, opcode `376`): restores
    /// structural health to max, clears punctured tires and shattered glass on
    /// the target car, resets fuel-tank hit counter, and restores deformed body
    /// meshes when repairing the player's vehicle.
    pub(in crate::mission_load_session) fn repair_script_car(&mut self, car: ActorReferenceId) {
        let is_player_car = self.gameplay_tick.in_car == Some(car);
        if is_player_car {
            self.gameplay_tick.combat.car_health = DEFAULT_CAR_HEALTH;
            self.gameplay_tick.engine_smoke_alpha = 0.0;
        }
        if let Some(entry) = self
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get_mut(&car.identity())
        {
            entry.0 = entry.1;
        }
        let frame = self.resolve_live_actor_frame(car);
        if let Some(car_frame) = frame {
            let root = self.arena.lookup_reference(car_frame);
            let vehicle = self.gameplay_tick.vehicle_damage.register(root);
            vehicle.condition = VehicleCondition::Running;
            vehicle.dents.clear();
            vehicle.crash_obj.flags &= !CRASHF_DESTROY;
            vehicle.crash_obj.health = DEFAULT_CAR_HEALTH;
            if let Some(parked) = &mut vehicle.parked {
                parked.health = DEFAULT_CAR_HEALTH;
            } else {
                self.gameplay_tick.combat.car_health = DEFAULT_CAR_HEALTH;
            }
            vehicle.wreck_actor = None;

            // Clear punctured tires for this car and restore tucked wheel frames.
            self.gameplay_tick
                .punctured_wheels_by_car
                .remove(&car_frame.0);
            let mut wheel_frames = std::collections::HashSet::new();
            let mut glass_frames = std::collections::HashSet::new();
            let mut stack = vec![car_frame];
            let mut visited = 0usize;
            while let Some(key) = stack.pop() {
                if visited >= MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                wheel_frames.insert(key.0);
                glass_frames.insert(key.0);
                if let Ok(links) = self.arena.links(key) {
                    let mut child = links.child;
                    while let Some(c) = child {
                        stack.push(c);
                        child = self.arena.links(c).ok().and_then(|l| l.next);
                    }
                }
            }
            let saved_wheels = std::mem::take(&mut self.gameplay_tick.saved_wheel_local_positions);
            let mut kept_wheels = Vec::with_capacity(saved_wheels.len());
            for (wf, orig_pos) in saved_wheels {
                if wheel_frames.contains(&wf.0) {
                    if self.arena.frame(wf).is_ok() {
                        let _ = self.arena.set_frame_position(wf, orig_pos);
                        let _ = self.arena.update_frame(wf);
                    }
                } else {
                    kept_wheels.push((wf, orig_pos));
                }
            }
            self.gameplay_tick.saved_wheel_local_positions = kept_wheels;

            let shattered = std::mem::take(&mut self.gameplay_tick.shattered_glass_frames);
            let mut kept_glass = Vec::with_capacity(shattered.len());
            for (gf, orig_on) in shattered {
                if glass_frames.contains(&gf.0) {
                    if self.arena.frame(gf).is_ok() {
                        let _ = self.arena.set_frame_on(gf, orig_on);
                    }
                } else {
                    kept_glass.push((gf, orig_on));
                }
            }
            self.gameplay_tick.shattered_glass_frames = kept_glass;

            let cracked = std::mem::take(&mut self.gameplay_tick.cracked_glass_frames);
            let mut kept_cracked = Vec::with_capacity(cracked.len());
            for rec in cracked {
                if glass_frames.contains(&rec.frame.0) {
                    self.restore_cracked_glass_record(rec);
                } else {
                    kept_cracked.push(rec);
                }
            }
            self.gameplay_tick.cracked_glass_frames = kept_cracked;
            if self.gameplay_tick.cracked_glass_frames.is_empty() {
                if let Some(tex) = self.gameplay_tick.cracked_glass_texture.take() {
                    if let Some(res) = self.arena.loaded_visual_resources_mut() {
                        let _ = res.release_cpu_texture(tex);
                    }
                }
            }
        }
        if is_player_car {
            self.gameplay_tick.punctured_wheel_spark_positions.clear();
            self.restore_vehicle_deform_backups();
        }
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            if let Ok((car_state, services)) = world.car_and_services_mut(car) {
                if car_state.game_init_entered() {
                    let _ = car_state.repair_hit_energy(services);
                }
            }
            let _ = world.set_actor_dead(car, false);
        }
    }

    fn engine_position(&mut self, frame: FrameKey) -> Option<[f32; 3]> {
        let point = self
            .arena
            .world_matrix(frame)
            .ok()?
            .transform_point([0.0, 0.85, 1.25]);
        point.iter().all(|v| v.is_finite()).then_some(point)
    }

    pub(super) fn tick_vehicle_damage(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        events: &mut Vec<ExplosionEvent>,
    ) -> Result<(), String> {
        self.tick_detached_parts(dt_ms);
        self.tick_explosion_smoke_trails(dt_ms);
        self.gameplay_tick
            .vehicle_damage
            .vehicles
            .retain(|v| live_frame(&self.arena, v.root).is_some());

        // Expire only fires that existed on entry. A new fire, including one
        // caused by this tick's blast, always gets the full escape interval.
        for index in 0..self.gameplay_tick.vehicle_damage.vehicles.len() {
            let car = &mut self.gameplay_tick.vehicle_damage.vehicles[index];
            let VehicleCondition::Burning { remaining_ms } = &mut car.condition else {
                continue;
            };
            *remaining_ms = remaining_ms.saturating_sub(dt_ms);
            if *remaining_ms != 0 {
                continue;
            }
            car.condition = VehicleCondition::Wreck;
            let frame = FrameKey(car.root.identity());
            let center = self
                .arena
                .frame_world_position(frame)
                .ok()
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .unwrap_or(car.engine_pos);
            let mut crash_world = CrashObjSessionWorld::new(
                center,
                self.mission_options.particles,
                self.gameplay_tick.tick_count as u32,
            );
            let car = &mut self.gameplay_tick.vehicle_damage.vehicles[index];
            car.crash_obj.ph.actor.pos = ParityVec3::new(center[0], center[1], center[2]);
            car.crash_obj.health = -1.0;
            car.crash_obj.ai(dt_ms, &mut crash_world);
            self.mark_host_wreck(frame)?;
            let event = if let Some(spawn) = crash_world.explosion {
                self.gameplay_tick.grenade_explosions.trigger_explosion(
                    [spawn.pos.x, spawn.pos.y, spawn.pos.z],
                    spawn.radius,
                    spawn.power,
                )
            } else {
                self.gameplay_tick
                    .grenade_explosions
                    .trigger_car_explosion(center)
            };
            self.blast_vehicle(frame, event, player_pos)?;
            events.push(event);
        }
        if !events.is_empty() || !self.gameplay_tick.grenade_explosions.fire_zones.is_empty() {
            self.damage_vehicles_in_fire(events, dt_ms)?;
        }
        self.tick_parity_airplanes(dt_ms, events);
        let gauges = self.gameplay_tick.gauges();
        for index in 0..self.gameplay_tick.vehicle_damage.vehicles.len() {
            let car = &self.gameplay_tick.vehicle_damage.vehicles[index];
            if car.condition != VehicleCondition::Running
                || car.parked.unwrap_or(gauges).health > 0.0
            {
                continue;
            }
            let frame = FrameKey(car.root.identity());
            let Some(engine_pos) = self.engine_position(frame) else {
                continue;
            };
            let car = &mut self.gameplay_tick.vehicle_damage.vehicles[index];
            car.condition = VehicleCondition::Burning {
                remaining_ms: VEHICLE_ESCAPE_MS,
            };
            car.engine_pos = engine_pos;
            if car.parked.is_none() {
                if let Some(actor) = self.gameplay_tick.in_car {
                    self.stop_disabled_vehicle(actor);
                    self.sync_player_car_brake_lights(frame, false);
                }
            }
            if self
                .gameplay_tick
                .lockpick
                .is_some_and(|lock| lock.car_frame == frame)
            {
                self.cancel_lockpick();
            }
        }
        Ok(())
    }

    fn blast_vehicle(
        &mut self,
        frame: FrameKey,
        event: ExplosionEvent,
        player_pos: [f32; 3],
    ) -> Result<(), String> {
        self.detach_explosion_parts(frame);
        self.mark_wreck_meshes(frame);
        self.spawn_explosion_smoke_trails(event.pos, event.power);
        self.apply_explosion_impulses_to_detached_parts(event);
        self.apply_explosion_to_box_props(event);
        let gt = &mut self.gameplay_tick;
        let occupant = gt.vehicle_damage.driver == Some(self.arena.lookup_reference(frame));
        gt.vehicle_damage.queue_explosion_audio(event.pos);
        let damage = if occupant {
            gt.combat.player_health.max(1)
        } else {
            blast_damage(event, player_pos).round() as i32
        };
        Self::apply_unrepresented_vehicle_targets(gt, event);
        self.damage_host_player(damage)?;
        Ok(())
    }

    /// The script bypasses the host fuse. Claim the wreck before Hit can
    /// re-enter the same car and issue a second explosion. The original
    /// CarExplosion arguments are verified at Game.exe RVAs 0x21eba-0x21f02
    /// (mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1890).
    pub(super) fn begin_script_vehicle_blast(
        &mut self,
        root: FrameReferenceId,
        center: [f32; 3],
    ) -> Option<ExplosionEvent> {
        let particles_opt = self.mission_options.particles;
        let seed = self.gameplay_tick.tick_count as u32;
        let gt = &mut self.gameplay_tick;
        let vehicle = gt.vehicle_damage.register(root);
        if vehicle.condition == VehicleCondition::Wreck {
            return None;
        }
        vehicle.condition = VehicleCondition::Wreck;
        vehicle.crash_obj.ph.actor.pos = ParityVec3::new(center[0], center[1], center[2]);
        vehicle.crash_obj.health = -1.0;
        let mut crash_world = CrashObjSessionWorld::new(center, particles_opt, seed);
        vehicle.crash_obj.ai(16, &mut crash_world);
        if let Some(parked) = &mut vehicle.parked {
            parked.health = 0.0;
        } else {
            gt.combat.car_health = 0.0;
        }
        let event = gt.grenade_explosions.trigger_explosion(
            center,
            crate::vehicle_small_accessors::CAR_EXPLOSION_RANGE,
            crate::vehicle_small_accessors::CAR_EXPLOSION_POWER,
        );
        gt.vehicle_damage.queue_explosion_audio(event.pos);
        self.spawn_explosion_smoke_trails(event.pos, event.power);
        Some(event)
    }

    pub(super) fn finish_script_vehicle_parts(&mut self, frame: FrameKey, net_direct: bool) {
        // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1933-1964. Game.exe
        // RVA 0x22456 jumps past the wheel, glass and panel calls to 0x2287b.
        if !net_direct {
            self.detach_explosion_parts(frame);
        }
        self.mark_wreck_meshes(frame);
    }

    pub(super) fn apply_script_vehicle_host_reactions(
        &mut self,
        event: ExplosionEvent,
        player_pos: [f32; 3],
    ) {
        self.apply_explosion_impulses_to_detached_parts(event);
        self.apply_explosion_to_box_props(event);
        self.apply_explosion_to_parity_airplanes(event);
        Self::apply_unrepresented_vehicle_targets(&mut self.gameplay_tick, event);
        let near = self.apply_host_explosion_reactions(event, player_pos);
        self.gameplay_tick.vehicle_damage.script_blast_near |= near;
    }

    fn spawn_explosion_smoke_trails(&mut self, center: [f32; 3], power: f32) {
        if !center.iter().all(|v| v.is_finite()) {
            return;
        }
        let seed = (self.gameplay_tick.tick_count as u32)
            .wrapping_mul(2_654_435_761)
            .wrapping_add(center[0].to_bits() ^ center[2].to_bits());
        let mut rng = MsvcrtRng::new(seed.max(1));
        let base_speed = if power.is_finite() {
            (power * 0.12).clamp(4.0, 14.0)
        } else {
            6.0
        };
        let trails = &mut self.gameplay_tick.vehicle_damage.smoke_trails;
        for i in 0..4u32 {
            while trails.len() >= MAX_EXPLOSION_SMOKE_TRAILS {
                let mut oldest = trails.remove(0);
                let mut done_host = SmokeTrailSessionHost::new(center[1]);
                oldest.game_done(&mut done_host);
            }
            let id = seed.wrapping_add(i).max(1);
            let mut trail = SmokeTrailActor::new(id);
            let mut host = SmokeTrailSessionHost::new(center[1]);
            if trail.init(Some(id), &mut host) {
                trail.game_init(&mut host, &mut rng);
                trail.bottle.base.pos = FxVec3::new(center[0], center[1] + 0.35, center[2]);
                let angle = (i as f32) * std::f32::consts::FRAC_PI_2 + 0.35;
                let mut dir = FxVec3::new(angle.cos() * 0.55, 0.85, angle.sin() * 0.55);
                dir.normalize();
                trail.bottle.move_dir = dir;
                trail.bottle.speed = base_speed;
                trail.bottle.fall_speed = 0.0;
                trails.push(trail);
            }
        }
    }

    fn tick_explosion_smoke_trails(&mut self, dt_ms: u32) {
        if dt_ms == 0 || self.gameplay_tick.vehicle_damage.smoke_trails.is_empty() {
            return;
        }
        let trails = std::mem::take(&mut self.gameplay_tick.vehicle_damage.smoke_trails);
        let mut active = Vec::with_capacity(trails.len());
        for mut trail in trails {
            let pos = trail.bottle.base.pos;
            let ground = self.query_ground_height([pos.x, pos.y, pos.z]);
            let ground_y = if ground.is_finite() { ground } else { 0.0 };
            let mut host = SmokeTrailSessionHost::new(ground_y);
            trail.ai(dt_ms, &mut host);
            if host.removed {
                trail.game_done(&mut host);
            } else {
                trail.update(dt_ms, &mut host);
                active.push(trail);
            }
        }
        self.gameplay_tick.vehicle_damage.smoke_trails = active;
    }

    fn apply_explosion_impulses_to_detached_parts(&mut self, event: ExplosionEvent) {
        if !event.radius.is_finite() || event.radius <= 0.0 || !event.power.is_finite() {
            return;
        }
        for part in &mut self.gameplay_tick.vehicle_damage.detached {
            if part.age_ms >= DEBRIS_LIFETIME_MS || part.dropout.fading {
                continue;
            }
            let power = blast_damage(event, part.pos.to_array());
            if power <= 0.0 {
                continue;
            }
            let outward = (part.pos - Vec3::from_array(event.pos))
                .try_normalize()
                .unwrap_or(Vec3::Y);
            let mut host = DetachedDropOutHost::new(
                part.frame.identity(),
                part.kind,
                part.pos,
                part.velocity,
                part.spin,
                part.rotation,
            );
            let hit_event = FxHitEvent {
                hit_type: PH_HIT_EXPLOSION,
                v1: FxVec3::new(outward.x, outward.y, outward.z),
                v2: FxVec3::new(event.pos[0], event.pos[1], event.pos[2]),
                v3: FxVec3::new(outward.x, outward.y, outward.z),
                damage: (power * 0.4).min(25.0),
                attacker: None,
                part: 0,
                frame: Some(part.frame.identity()),
            };
            let _ = part.dropout.hit(&hit_event, &mut host);
            if let Some(vel) = host.glam_velocity() {
                part.velocity = vel;
            }
            if let Some(spin) = host.glam_spin() {
                part.spin = spin;
            }
        }
    }

    fn apply_shot_impulse_to_detached_parts(
        &mut self,
        start: [f32; 3],
        point: [f32; 3],
        damage: f32,
    ) {
        if !damage.is_finite() || damage <= 0.0 {
            return;
        }
        let shot_dir = (Vec3::from_array(point) - Vec3::from_array(start))
            .try_normalize()
            .unwrap_or(Vec3::Z);
        let impact = Vec3::from_array(point);
        for part in &mut self.gameplay_tick.vehicle_damage.detached {
            if part.age_ms >= DEBRIS_LIFETIME_MS
                || part.dropout.fading
                || part.pos.distance_squared(impact) > 1.44
            {
                continue;
            }
            let mut host = DetachedDropOutHost::new(
                part.frame.identity(),
                part.kind,
                part.pos,
                part.velocity,
                part.spin,
                part.rotation,
            );
            let hit_event = FxHitEvent {
                hit_type: PH_HIT_SHOT,
                v1: FxVec3::new(shot_dir.x, shot_dir.y, shot_dir.z),
                v2: FxVec3::new(point[0], point[1], point[2]),
                v3: FxVec3::new(-shot_dir.x, -shot_dir.y, -shot_dir.z),
                damage: damage.min(20.0),
                attacker: None,
                part: 0,
                frame: Some(part.frame.identity()),
            };
            let _ = part.dropout.hit(&hit_event, &mut host);
            if let Some(vel) = host.glam_velocity() {
                part.velocity = vel;
            }
            if let Some(spin) = host.glam_spin() {
                part.spin = spin;
            }
        }
    }

    fn sync_live_box_props(&mut self) {
        struct BoxPropCandidate {
            actor: ActorReferenceId,
            frame: Option<FrameKey>,
            pos: [f32; 3],
            is_box: bool,
            weight: f32,
            friction: f32,
            radius: f32,
            width: f32,
            rolling_friction: f32,
        }

        let mut candidates: Vec<BoxPropCandidate> = {
            let Some(loader) = self.loader.as_ref() else {
                return;
            };
            let world = &loader.content.actors.world;
            self.actor_lists
                .active_actors
                .iter()
                .chain(&self.actor_lists.inactive_actors)
                .copied()
                .filter_map(|actor| {
                    let base = world.state(actor).ok()?;
                    if base.vtable != ActorVtable::BoxNew {
                        return None;
                    }
                    let bx = world.box_new(actor).ok()?;
                    Some(BoxPropCandidate {
                        actor,
                        frame: self.resolve_live_actor_frame(actor),
                        pos: base.pos(),
                        is_box: bx.is_box != 0,
                        weight: bx.weight,
                        friction: bx.friction,
                        radius: bx.radius,
                        width: bx.width,
                        rolling_friction: bx.rolling_friction,
                    })
                })
                .collect()
        };
        for item in &mut candidates {
            if let Some(world_pos) = item
                .frame
                .and_then(|f| self.arena.frame_world_position(f).ok())
                .filter(|p| p.iter().all(|v| v.is_finite()))
            {
                item.pos = world_pos;
            }
        }
        let props = &mut self.gameplay_tick.vehicle_damage.box_props;
        for item in candidates {
            let id = item.actor.identity();
            if let Some(existing) = props.iter_mut().find(|p| p.base.id == id) {
                existing.base.pos = FxVec3::new(item.pos[0], item.pos[1], item.pos[2]);
            } else {
                let mut prop = BoxNewActor::new(id);
                prop.base.pos = FxVec3::new(item.pos[0], item.pos[1], item.pos[2]);
                prop.is_box = item.is_box;
                prop.weight = item.weight;
                prop.friction = item.friction;
                prop.radius = item.radius;
                prop.width = item.width;
                prop.rolling_friction = item.rolling_friction;
                props.push(prop);
            }
        }
    }

    fn apply_explosion_to_box_props(&mut self, event: ExplosionEvent) {
        self.sync_live_box_props();
        for prop in &mut self.gameplay_tick.vehicle_damage.box_props {
            let pos = [prop.base.pos.x, prop.base.pos.y, prop.base.pos.z];
            let power = blast_damage(event, pos);
            if power <= 0.0 {
                continue;
            }
            let dir = (Vec3::from_array(pos) - Vec3::from_array(event.pos))
                .try_normalize()
                .unwrap_or(Vec3::Y);
            let mut host = BoxNewSessionHost::from_box_actor(prop);
            let hit_event = FxHitEvent {
                hit_type: PH_HIT_EXPLOSION,
                v1: FxVec3::new(dir.x, dir.y, dir.z),
                v2: FxVec3::new(event.pos[0], event.pos[1], event.pos[2]),
                v3: FxVec3::new(dir.x, dir.y, dir.z),
                damage: power,
                attacker: None,
                part: 0,
                frame: prop.base.frame,
            };
            let _ = prop.hit(&hit_event, &mut host);
        }
    }

    fn apply_vehicle_contact_to_box_props(&mut self, impact_point: [f32; 3], speed_drop: f32) {
        if !speed_drop.is_finite() || speed_drop <= 0.0 {
            return;
        }
        self.sync_live_box_props();
        let impact = Vec3::from_array(impact_point);
        for prop in &mut self.gameplay_tick.vehicle_damage.box_props {
            let prop_pos = Vec3::new(prop.base.pos.x, prop.base.pos.y, prop.base.pos.z);
            if prop_pos.distance_squared(impact) > 9.0 {
                continue;
            }
            let normal = (prop_pos - impact).try_normalize().unwrap_or(Vec3::Y);
            let mut host = BoxNewSessionHost::from_box_actor(prop);
            host.ph.velocity = PhVec3::new(
                -normal.x * speed_drop,
                -normal.y * speed_drop,
                -normal.z * speed_drop,
            );
            let coll_event = FxCollisionEvent {
                other_actor: 0,
                other_actor_type: 4,
                v1: FxVec3::new(impact.x, impact.y, impact.z),
                v2: FxVec3::new(
                    normal.x * speed_drop,
                    normal.y * speed_drop,
                    normal.z * speed_drop,
                ),
                v3: FxVec3::new(normal.x, normal.y, normal.z),
                force: speed_drop,
                frame: prop.base.frame,
            };
            let _ = prop.collision(&coll_event, &mut host);
        }
    }

    fn sync_live_parity_airplanes(&mut self) -> Vec<(ActorReferenceId, u32)> {
        struct AirplaneSnapshot {
            actor: ActorReferenceId,
            frame: Option<FrameKey>,
            pos: [f32; 3],
            dir: [f32; 3],
            max_energy: f32,
            left: f32,
            right: f32,
        }

        let mut live_ids = Vec::new();
        let mut snapshots: Vec<AirplaneSnapshot> = {
            let Some(loader) = self.loader.as_ref() else {
                return live_ids;
            };
            let world = &loader.content.actors.world;
            self.actor_lists
                .active_actors
                .iter()
                .chain(&self.actor_lists.inactive_actors)
                .copied()
                .filter_map(|actor| {
                    let base = world.state(actor).ok()?;
                    if base.vtable != ActorVtable::Airplane {
                        return None;
                    }
                    let state = world.airplane(actor).ok()?;
                    Some(AirplaneSnapshot {
                        actor,
                        frame: self.resolve_live_actor_frame(actor),
                        pos: base.pos(),
                        dir: base.dir(),
                        max_energy: state.max_energy,
                        left: state.engine_energy_left,
                        right: state.engine_energy_right,
                    })
                })
                .collect()
        };
        for snap in &mut snapshots {
            if let Some(world_pos) = snap
                .frame
                .and_then(|f| self.arena.frame_world_position(f).ok())
                .filter(|p| p.iter().all(|v| v.is_finite()))
            {
                snap.pos = world_pos;
            }
            if let Some(world_dir) = snap
                .frame
                .and_then(|f| self.arena.frame_world_direction(f).ok())
                .filter(|d| d.iter().all(|v| v.is_finite()))
            {
                snap.dir = world_dir;
            }
        }
        let effects_opt = self.mission_options.game_effects;
        let seed = self.gameplay_tick.tick_count as u32;
        let planes = &mut self.gameplay_tick.vehicle_damage.airplanes;
        for snap in snapshots {
            let id = snap.actor.identity();
            live_ids.push((snap.actor, id));
            if let Some(existing) = planes.iter_mut().find(|p| p.actor.id == id) {
                existing.actor.pos = ParityVec3::new(snap.pos[0], snap.pos[1], snap.pos[2]);
                existing.actor.dir =
                    ParityVec3::new(snap.dir[0], snap.dir[1], snap.dir[2]).normalized();
                existing.rot = ParityQuat::from_dir(existing.actor.dir, 0.0);
                existing.engine_energy_left = snap.left;
                existing.engine_energy_right = snap.right;
            } else {
                let mut plane = ParityAirplane::new(id);
                plane.actor.frame = Some(id);
                plane.max_energy = snap.max_energy.max(1.0);
                let mut world_host =
                    AirplaneSessionWorld::new(snap.pos, snap.dir, effects_opt, seed);
                plane.game_init(&mut world_host);
                plane.actor.pos = ParityVec3::new(snap.pos[0], snap.pos[1], snap.pos[2]);
                plane.actor.dir =
                    ParityVec3::new(snap.dir[0], snap.dir[1], snap.dir[2]).normalized();
                plane.rot = ParityQuat::from_dir(plane.actor.dir, 0.0);
                plane.engine_energy_left = snap.left;
                plane.engine_energy_right = snap.right;
                planes.push(plane);
            }
        }
        live_ids
    }

    fn apply_explosion_to_parity_airplanes(&mut self, event: ExplosionEvent) {
        if !event.radius.is_finite() || event.radius <= 0.0 || !event.power.is_finite() {
            return;
        }
        let live_ids = self.sync_live_parity_airplanes();
        let effects_opt = self.mission_options.game_effects;
        let seed = self.gameplay_tick.tick_count as u32;
        let mut updates: Vec<(u32, f32, f32, i32, i32)> = Vec::new();
        let mut spark_points: Vec<[f32; 3]> = Vec::new();
        for plane in &mut self.gameplay_tick.vehicle_damage.airplanes {
            let pos = [plane.actor.pos.x, plane.actor.pos.y, plane.actor.pos.z];
            let power = blast_damage(event, pos);
            if power <= 0.0 {
                continue;
            }
            let dir = [plane.actor.dir.x, plane.actor.dir.y, plane.actor.dir.z];
            let mut world_host = AirplaneSessionWorld::new(pos, dir, effects_opt, seed);
            let to_plane = (Vec3::from_array(pos) - Vec3::from_array(event.pos))
                .try_normalize()
                .unwrap_or(Vec3::Y);
            let hit_event = ParityHitEvent {
                hit_type: PARITY_HIT_EXPLOSION,
                dir: ParityVec3::new(to_plane.x, to_plane.y, to_plane.z),
                pos: ParityVec3::new(event.pos[0], event.pos[1], event.pos[2]),
                normal: ParityVec3::new(to_plane.x, to_plane.y, to_plane.z),
                force: power,
                attacker: None,
                part: 0,
                frame: plane.actor.frame,
            };
            let _ = plane.hit(&hit_event, &mut world_host);
            if let Some(flash) = world_host.flash_pos {
                spark_points.push(flash);
            }
            updates.push((
                plane.actor.id,
                plane.engine_energy_left,
                plane.engine_energy_right,
                plane.smoke_state_left,
                plane.smoke_state_right,
            ));
        }
        for pt in spark_points {
            self.emit_crash_metal_sparks(pt, [0.0, 1.0, 0.0], 2);
        }
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            for (id, left, right, smoke_l, smoke_r) in updates {
                if let Some(&(actor, _)) = live_ids.iter().find(|&&(_, aid)| aid == id) {
                    let mut destroyed = false;
                    if let Ok(state) = world.airplane_mut(actor) {
                        state.engine_energy_left = left;
                        state.engine_energy_right = right;
                        state.smoke_state_left = smoke_l;
                        state.smoke_state_right = smoke_r;
                        destroyed = state.is_destroyed();
                    }
                    if destroyed {
                        let _ = world.set_actor_dead(actor, true);
                    }
                }
            }
        }
    }

    fn tick_parity_airplanes(&mut self, dt_ms: u32, events: &[ExplosionEvent]) {
        let _ = self.sync_live_parity_airplanes();
        if self.gameplay_tick.vehicle_damage.airplanes.is_empty() {
            return;
        }
        let effects_opt = self.mission_options.game_effects;
        let seed = self.gameplay_tick.tick_count as u32;
        for plane in &mut self.gameplay_tick.vehicle_damage.airplanes {
            let pos = [plane.actor.pos.x, plane.actor.pos.y, plane.actor.pos.z];
            let dir = [plane.actor.dir.x, plane.actor.dir.y, plane.actor.dir.z];
            let mut world_host = AirplaneSessionWorld::new(pos, dir, effects_opt, seed);
            plane.ai(dt_ms, &mut world_host);
            plane.update(dt_ms, &mut world_host);
        }
        for &event in events {
            if !event.is_fire {
                self.apply_explosion_to_parity_airplanes(event);
            }
        }
    }

    pub(super) fn take_script_blast_alert(&mut self) -> bool {
        std::mem::take(&mut self.gameplay_tick.vehicle_damage.script_blast_near)
    }

    fn apply_unrepresented_vehicle_targets(gt: &mut GameplaySessionState, event: ExplosionEvent) {
        // The shared grenade event pass handles police, campaign enemies,
        // the councilman, mission cars and ambient props. Damage independent
        // shooters and non-mirrored targets exactly once here.
        let chapter_count = if gt.campaign_chapter.active {
            gt.campaign_chapter.enemy_count as u32
        } else {
            0
        };
        let hits: Vec<_> = gt
            .hostile_ai
            .shooters()
            .iter()
            .filter_map(|s| {
                if s.health <= 0
                    || (1..=chapter_count).contains(&s.id)
                    || pursuit::is_police_officer(s.id)
                    || (s.id == PARNIK_GUARD_HOSTILE_ID && gt.mise14_parnik.active)
                {
                    return None;
                }
                let damage = blast_damage(event, s.pos).round() as i32;
                (damage > 0).then_some((s.id, s.pos, s.health.saturating_sub(damage)))
            })
            .collect();
        for (id, pos, hp) in hits {
            if hp <= 0 {
                gt.hostile_ai.remove_shooter(id);
                gt.combat.enemies_defeated = gt.combat.enemies_defeated.saturating_add(1);
            } else {
                gt.hostile_ai.update_shooter_pos(id, pos, hp);
            }
        }
        for target in &mut gt.combat_targets {
            if target.health <= 0
                || target.radius_m <= 0.0
                || (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&target.id)
            {
                continue;
            }
            // The common visibility-tested traffic pass owns these hits,
            // including the defeated latch and the pedestrian animation.
            if gt
                .city_tick
                .pedestrians
                .iter()
                .any(|ped| PEDESTRIAN_TARGET_ID_BASE.saturating_add(ped.frame.0) == target.id)
            {
                continue;
            }
            let pos = [target.pos_xz[0], event.pos[1], target.pos_xz[1]];
            let damage = blast_damage(event, pos).round() as i32;
            target.health = target.health.saturating_sub(damage).max(0);
        }
    }
}

fn blast_damage(event: ExplosionEvent, pos: [f32; 3]) -> f32 {
    let distance = Vec3::from_array(pos).distance(Vec3::from_array(event.pos));
    if distance.is_finite() && distance < event.radius {
        event.power * (1.0 - distance / event.radius)
    } else {
        0.0
    }
}

/// The first accepted contact between the muzzle and the intended endpoint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ShotObstruction {
    pub point: [f32; 3],
    pub vehicle: Option<VehicleMeshHit>,
    pub dynamic: Option<detector_hit::DynamicImpact>,
}

#[derive(Clone, Copy)]
pub(super) enum StrikeContact {
    Cover {
        hit: ShotObstruction,
        direction: [f32; 3],
    },
    Human(human_target::HumanContact),
}

/// Keep the winning mesh as well as the car. A projectile that hits a
/// window or a door must never spend the body zone's energy instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VehicleMeshHit {
    root: FrameReferenceId,
    mesh: FrameReferenceId,
}

/// Read-only selection before combat can change health, kill credit or
/// mission state. The target index refers to this tick's synchronized slice.
pub(super) struct PlayerGunshot {
    pub muzzle: [f32; 3],
    pub aim_dir: [f32; 3],
    pub end: [f32; 3],
    pub target_index: Option<usize>,
    pub chapter: Option<(usize, [f32; 2], f32)>,
    pub human: Option<human_target::HumanContact>,
    pub vehicle: Option<VehicleMeshHit>,
    pub pending: Option<PendingTrace>,
    pub cars: Vec<FrameKey>,
    /// Real 3D vertical hit zone (`Head` / `Body` / `Legs`) from `ray_hit_test_3d`.
    pub hit_zone: Option<crate::combat_gameplay::HitZone>,
    /// Outgoing 3D unit ray directions for every pellet fired (`1` for single-shot, `5..=6` for shotguns).
    #[cfg_attr(not(test), allow(dead_code))]
    pub pellet_dirs: Vec<[f32; 3]>,
    /// Per-target aggregated pellet hits `(target_id, pellets_hit, best_hit_zone)` across all fanned pellets.
    pub pellet_target_hits: Vec<(u32, u8, crate::combat_gameplay::HitZone)>,
    /// Total number of pellets fired by this discharge (`1` for non-shotguns, `5..=6` for shotguns).
    pub total_pellets: u8,
}

// A live grid can acquire its first contact during the actor pass. Keep
// the fired ray and penetration draw, never an index into a mutable list.
pub(super) struct PendingTrace {
    previous: Option<crate::actor_world::DetectorHit>,
    reject_mask: u32,
    intended: [f32; 3],
    range_end: [f32; 3],
    target_id: Option<u32>,
    chapter: Option<(usize, [f32; 2], f32)>,
    hit_zone: Option<crate::combat_gameplay::HitZone>,
    pellet_target_hits: Vec<(u32, u8, crate::combat_gameplay::HitZone)>,
}

// Host segment/box test. Transform the finite shot into each visual's local
// space. Its retail bounds can have a zero-width axis.
fn segment_box_fraction(a: [f32; 3], b: [f32; 3], bounds: [[f32; 3]; 2]) -> Option<f32> {
    let (mut near, mut far) = (0.0_f32, 1.0_f32);
    for axis in 0..3 {
        let start = a[axis];
        let delta = b[axis] - start;
        let lo = bounds[0][axis];
        let hi = bounds[1][axis];
        if ![start, delta, lo, hi].iter().all(|v| v.is_finite()) || hi < lo {
            return None;
        }
        if delta.abs() < 1e-6 {
            if !(lo..=hi).contains(&start) {
                return None;
            }
        } else {
            let t0 = (lo - start) / delta;
            let t1 = (hi - start) / delta;
            near = near.max(t0.min(t1));
            far = far.min(t0.max(t1));
            if near > far {
                return None;
            }
        }
    }
    Some(near)
}

impl MissionLoadSession {
    /// Walk live links, never the model ownership list (it also contains
    /// already detached parts). Ignore occupants and their attached weapons.
    fn vehicle_meshes(&self, root: FrameKey, visible_only: bool) -> Vec<FrameKey> {
        let player = self.resolve_gameplay_player_frame(self.resolve_gameplay_player_actor());
        let mut stack = vec![root];
        let mut meshes = Vec::new();
        let mut visited = 0;
        while let Some(frame) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            if Some(frame) == player
                || (visible_only && !self.arena.graph.frame_is_on(frame).unwrap_or(false))
            {
                continue;
            }
            let Ok(state) = self.arena.state(frame) else {
                continue;
            };
            if frame != root && state.kind == FrameKind::Model {
                continue;
            }
            if state.kind == FrameKind::Mesh {
                meshes.push(frame);
            }
            let mut child = self.arena.links(frame).ok().and_then(|l| l.child);
            while let Some(c) = child {
                if stack.len() + visited >= MAX_LOOKUP_VISITS {
                    break;
                }
                stack.push(c);
                child = self.arena.links(c).ok().and_then(|l| l.next);
            }
        }
        meshes
    }

    pub(super) fn plan_player_gunshot(
        &mut self,
        player_pos: [f32; 3],
        aim_yaw: f32,
        range: f32,
        cone_rad: f32,
    ) -> Result<PlayerGunshot, String> {
        use crate::combat_gameplay::{
            apply_spread_to_direction, cam_dir_from_yaw_pitch, classify_hit_zone_3d,
            compute_ballistic_spread_offsets, generate_pellet_directions, ray_hit_test_3d,
            weapon_spec_for_item_id, HitZone, DEFAULT_TARGET_HEIGHT_M,
        };

        let active_item_id = self.gameplay_tick.weapons.active_item_id();
        let spec = weapon_spec_for_item_id(active_item_id);
        let total_pellets = spec.pellets.max(1);
        let bloom = self.gameplay_tick.crosshair_spread();
        let shot_seq = self.gameplay_tick.combat.next_ballistic_shot_seq();

        let (sin_y, cos_y) = aim_yaw.sin_cos();
        let (sight, raw_sight_dir) = self.gameplay_tick.shooting_line(player_pos, aim_yaw);
        let (primary_yaw_off, primary_pitch_off) =
            compute_ballistic_spread_offsets(active_item_id, bloom, shot_seq, 0);
        let aim_dir = apply_spread_to_direction(raw_sight_dir, primary_yaw_off, primary_pitch_off);
        let right_xz = [cos_y, -sin_y];
        let mut eye_y = if self.gameplay_tick.free_camera_anchor_active {
            flush_pc24(self.gameplay_tick.free_camera_eye_height - 0.15)
        } else {
            1.45
        };
        if self.gameplay_tick.crouching {
            eye_y += CROUCH_CAMERA_Y_OFFSET_M;
        }
        let fallback_muzzle = [
            flush_pc24(player_pos[0] + aim_dir[0] * 0.45 + right_xz[0] * 0.18),
            flush_pc24(player_pos[1] + eye_y + aim_dir[1] * 0.45),
            flush_pc24(player_pos[2] + aim_dir[2] * 0.45 + right_xz[1] * 0.18),
        ];
        let muzzle_pos = self
            .gameplay_tick
            .weapon_visual
            .weapon_model_frame
            .and_then(|wf| self.arena.frame_world_position(wf).ok())
            .filter(|p| {
                p.iter().all(|v| v.is_finite()) && {
                    let dx = p[0] - player_pos[0];
                    let dy = p[1] - (player_pos[1] + 1.2);
                    let dz = p[2] - player_pos[2];
                    (dx * dx + dy * dy + dz * dz) <= 9.0
                }
            })
            .map(|p| {
                [
                    flush_pc24(p[0] + aim_dir[0] * 0.30),
                    flush_pc24(p[1] + aim_dir[1] * 0.30),
                    flush_pc24(p[2] + aim_dir[2] * 0.30),
                ]
            })
            .unwrap_or(fallback_muzzle);

        let cars = self.live_vehicle_frames();
        let limit = (Vec3::from_array(sight) + Vec3::from_array(aim_dir) * range).to_array();
        let surface = self.sight_contact(&cars, sight, limit)?.unwrap_or(limit);
        // A rendered barrel may penetrate thin cover. If the shoulder
        // cannot reach its tip, start on the shooter's side of the wall.
        let shoulder = [player_pos[0], player_pos[1] + eye_y, player_pos[2]];
        let muzzle_pos = if self.sight_contact(&cars, shoulder, muzzle_pos)?.is_some() {
            shoulder
        } else {
            muzzle_pos
        };

        // True 3D camera aim ray from `(aim_origin, cam_dir_from_yaw_pitch)` with
        // deterministic weapon + crosshair ballistic spread and independent multi-pellet
        // ray-vs-cylinder tests for shotguns.
        let aim_eye_y = if self.gameplay_tick.free_camera_anchor_active {
            flush_pc24(self.gameplay_tick.free_camera_eye_height - 0.15)
        } else {
            1.35
        } + if self.gameplay_tick.crouching {
            CROUCH_CAMERA_Y_OFFSET_M
        } else {
            0.0
        };
        let cam_origin = [
            flush_pc24(player_pos[0]),
            flush_pc24(player_pos[1] + aim_eye_y),
            flush_pc24(player_pos[2]),
        ];
        let aim_pitch = finite_or_zero(self.gameplay_tick.camera_pitch)
            .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
        let base_cam_dir = cam_dir_from_yaw_pitch(aim_yaw, aim_pitch);
        let pellet_dirs = generate_pellet_directions(active_item_id, base_cam_dir, bloom, shot_seq);

        let target_count = self.gameplay_tick.combat_targets.len();
        let mut target_feet: Vec<[f32; 3]> = Vec::with_capacity(target_count);
        for i in 0..target_count {
            let t = self.gameplay_tick.combat_targets[i];
            target_feet.push(self.combat_target_feet_pos(&t, player_pos[1]));
        }

        let zone_rank = |z: HitZone| -> u8 {
            match z {
                HitZone::Head => 3,
                HitZone::Body => 2,
                HitZone::Legs => 1,
            }
        };

        type PrimaryPelletPick = (usize, Option<(usize, [f32; 2], f32)>, HitZone, f32, f32);
        let mut pellet_target_hits: Vec<(u32, u8, HitZone)> = Vec::new();
        let mut primary_pick: Option<PrimaryPelletPick> = None;

        for (pellet_idx, &p_dir) in pellet_dirs.iter().enumerate() {
            let mut best: Option<(usize, f32, HitZone, f32)> = None;
            for (idx, target) in self.gameplay_tick.combat_targets.iter().enumerate() {
                if target.health <= 0 || target.radius_m <= 0.0 {
                    continue;
                }
                let feet = target_feet[idx];
                if let Some((dist, zone)) = ray_hit_test_3d(
                    cam_origin,
                    p_dir,
                    feet,
                    DEFAULT_TARGET_HEIGHT_M,
                    target.radius_m,
                    range,
                ) {
                    // Reject occluded campaign chapter enemies past close-quarters range.
                    if (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE)
                        .contains(&target.id)
                        && dist > 2.5
                        && !has_static_line_of_sight_in_collision(
                            &self.collision,
                            player_pos,
                            target.pos_xz,
                        )
                    {
                        continue;
                    }
                    let hit_y = (cam_origin[1] + p_dir[1] * dist)
                        .clamp(feet[1], feet[1] + DEFAULT_TARGET_HEIGHT_M);
                    if best.is_none_or(|(_, best_d, _, _)| dist < best_d) {
                        best = Some((idx, dist, zone, hit_y));
                    }
                }
            }

            let mut pellet_chapter: Option<(usize, [f32; 2], f32)> = None;
            if let Some((idx, dist, _, _)) = best {
                let tid = self.gameplay_tick.combat_targets[idx].id;
                if self.gameplay_tick.campaign_chapter.active
                    && (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE).contains(&tid)
                {
                    let enemy_idx = (tid - CHAPTER_ENEMY_TARGET_ID_BASE) as usize;
                    pellet_chapter = Some((
                        enemy_idx,
                        self.gameplay_tick.combat_targets[idx].pos_xz,
                        dist,
                    ));
                }
            } else if self.gameplay_tick.campaign_chapter.active && pellet_idx == 0 {
                // Allow horizontal cone assist for patrolling chapter enemies ONLY when the
                // true 3D ray elevation intersects the enemy's real vertical span `[feet_y, feet_y + height]`.
                if let Some((enemy_idx, enemy_xz, hit_dist)) =
                    self.aimed_chapter_enemy(player_pos, aim_yaw, cone_rad, range)
                {
                    let tid = CHAPTER_ENEMY_TARGET_ID_BASE + enemy_idx as u32;
                    if let Some(idx) = self
                        .gameplay_tick
                        .combat_targets
                        .iter()
                        .position(|t| t.id == tid && t.health > 0)
                    {
                        let feet = target_feet[idx];
                        let horiz = p_dir[0].hypot(p_dir[2]);
                        if horiz > 1e-4 {
                            let ray_y = cam_origin[1] + p_dir[1] * (hit_dist / horiz);
                            if let Some(zone) =
                                classify_hit_zone_3d(ray_y, feet[1], DEFAULT_TARGET_HEIGHT_M)
                            {
                                let clamped_y =
                                    ray_y.clamp(feet[1], feet[1] + DEFAULT_TARGET_HEIGHT_M);
                                best = Some((idx, hit_dist, zone, clamped_y));
                                pellet_chapter = Some((enemy_idx, enemy_xz, hit_dist));
                            }
                        }
                    }
                }
            }

            if let Some((idx, dist, zone, hit_y)) = best {
                // For secondary shotgun pellets, verify static wall geometry doesn't block this pellet.
                if pellet_idx > 0 {
                    let t_pos = self.gameplay_tick.combat_targets[idx].pos_xz;
                    let p_end = [t_pos[0], hit_y, t_pos[1]];
                    if self.raycast_static_fraction(muzzle_pos, p_end).is_some() {
                        continue;
                    }
                }
                let tid = self.gameplay_tick.combat_targets[idx].id;
                if let Some((_, count, best_z)) =
                    pellet_target_hits.iter_mut().find(|(id, _, _)| *id == tid)
                {
                    *count = count.saturating_add(1);
                    if zone_rank(zone) > zone_rank(*best_z) {
                        *best_z = zone;
                    }
                } else {
                    pellet_target_hits.push((tid, 1, zone));
                }
                if primary_pick.is_none()
                    || (pellet_idx > 0
                        && primary_pick.is_some_and(|(_, _, _, best_d, _)| dist < best_d))
                {
                    primary_pick = Some((idx, pellet_chapter, zone, dist, hit_y));
                }
            }
        }

        let (mut target_index, mut chapter, mut hit_zone, primary_hit_y) = match primary_pick {
            Some((idx, ch, zone, _, hit_y)) => (Some(idx), ch, Some(zone), hit_y),
            None => (None, None, None, 0.0),
        };

        let muzzle = Vec3::from_array(muzzle_pos);
        let mut intended = if let Some(i) = target_index {
            let [x, z] = self.gameplay_tick.combat_targets[i].pos_xz;
            flush_vec3([x, primary_hit_y, z])
        } else {
            surface
        };
        let visible_depth = Vec3::from_array(sight)
            .distance(Vec3::from_array(surface))
            .min(range);
        let mut human =
            self.aimed_mission_human(sight, aim_dir, visible_depth, human_target::Attack::Bullet);
        if let Some(contact) = human {
            let origin = Vec3::from_array(sight);
            if target_index.is_none()
                || Vec3::from_array(contact.point).distance_squared(origin)
                    < Vec3::from_array(intended).distance_squared(origin)
            {
                target_index = None;
                chapter = None;
                hit_zone = None;
                pellet_target_hits.clear();
                intended = contact.point;
            } else {
                human = None;
            }
        }
        // Converge on the selected screen point, then trace from the
        // hand. Extend a free shot past the contact to avoid losing a
        // zero-width pane or detector to rounding at the endpoint.
        let to_point = Vec3::from_array(intended) - muzzle;
        let aim_dir = to_point
            .try_normalize()
            .map_or(aim_dir, |dir| dir.to_array());
        let along_aim =
            |distance: f32| flush_vec3((muzzle + Vec3::from_array(aim_dir) * distance).to_array());
        if (target_index.is_none() && human.is_none()) || to_point.length_squared() > range * range
        {
            human = None;
            chapter = None;
            target_index = None;
            hit_zone = None;
            pellet_target_hits.clear();
            intended = along_aim(range);
        }
        let reject_mask = self.shot_reject_mask(muzzle_pos, intended);
        let obstruction = self.shot_cover(&cars, muzzle_pos, intended, reject_mask, None)?;
        let mut shot = PlayerGunshot {
            muzzle: muzzle_pos,
            aim_dir,
            end: along_aim(range.min(DEFAULT_PLAYER_TRACER_RANGE_M)),
            target_index: None,
            chapter: None,
            human: None,
            vehicle: None,
            pending: None,
            cars: Vec::new(),
            hit_zone: None,
            pellet_dirs,
            pellet_target_hits: Vec::new(),
            total_pellets,
        };
        // TickShoot runs after AI (mafia-re 2a0d9f5 game/mission/game.cpp:1987-2111,
        // GAME 0x5a5604, 0x5a5a47; REA
        // ev_4781bf42f258bc711157bba65859fd7e3717d52dbe5617683ae7f7659b410dd1).
        // An initially clear path, a human or even a wall can acquire closer
        // cover. The preliminary contact only guards against a reused wait.
        if self.collision.dynamic_grid().is_some() {
            self.gameplay_tick.last_shot_hit_zone = hit_zone;
            shot.pending = Some(PendingTrace {
                previous: obstruction.and_then(|hit| hit.dynamic?.detector()),
                reject_mask,
                intended,
                range_end: along_aim(range),
                target_id: target_index.map(|i| self.gameplay_tick.combat_targets[i].id),
                chapter,
                hit_zone,
                pellet_target_hits,
            });
        } else {
            shot.cars = cars;
            if let Some(hit) = obstruction {
                shot.end = hit.point;
                shot.vehicle = hit.vehicle;
                if let Some(blocked_idx) = target_index {
                    let blocked_id = self.gameplay_tick.combat_targets[blocked_idx].id;
                    pellet_target_hits.retain(|(id, _, _)| *id != blocked_id);
                }
                shot.pellet_target_hits = pellet_target_hits;
                self.gameplay_tick.last_shot_hit_zone = None;
            } else if target_index.is_some() || human.is_some() {
                shot.end = intended;
                shot.target_index = target_index;
                shot.chapter = chapter;
                shot.human = human;
                shot.hit_zone = hit_zone;
                shot.pellet_target_hits = pellet_target_hits;
                self.gameplay_tick.last_shot_hit_zone = hit_zone;
            } else {
                self.gameplay_tick.last_shot_hit_zone = None;
            }
        }
        Ok(shot)
    }

    #[allow(clippy::too_many_arguments)]
    fn prune_pending_pellet_hits(
        &mut self,
        cars: &[FrameKey],
        muzzle: [f32; 3],
        reject_mask: u32,
        previous: Option<crate::actor_world::DetectorHit>,
        blocked_id: Option<u32>,
        verified_clear_id: Option<u32>,
        pellet_hits: Vec<(u32, u8, crate::combat_gameplay::HitZone)>,
    ) -> Result<Vec<(u32, u8, crate::combat_gameplay::HitZone)>, String> {
        let mut surviving = Vec::with_capacity(pellet_hits.len());
        for (tid, pellets, zone) in pellet_hits {
            if Some(tid) == blocked_id {
                continue;
            }
            let Some(target) = self
                .gameplay_tick
                .combat_targets
                .iter()
                .find(|t| t.id == tid && t.health > 0)
                .copied()
            else {
                continue;
            };
            if Some(tid) != verified_clear_id {
                let feet = self.combat_target_feet_pos(&target, muzzle[1] - 1.35);
                let zone_frac = match zone {
                    crate::combat_gameplay::HitZone::Head => 0.85,
                    crate::combat_gameplay::HitZone::Body => 0.55,
                    crate::combat_gameplay::HitZone::Legs => 0.22,
                };
                let target_pt = [
                    feet[0],
                    flush_pc24(
                        feet[1] + crate::combat_gameplay::DEFAULT_TARGET_HEIGHT_M * zone_frac,
                    ),
                    feet[2],
                ];
                if self
                    .shot_cover(cars, muzzle, target_pt, reject_mask, previous)?
                    .is_some()
                {
                    continue;
                }
            }
            surviving.push((tid, pellets, zone));
        }
        Ok(surviving)
    }

    pub(super) fn refresh_player_gunshot(
        &mut self,
        shot: &mut PlayerGunshot,
    ) -> Result<Option<detector_hit::DynamicImpact>, String> {
        let trace = shot.pending.take().ok_or("shot already resolved")?;
        let target_index = trace.target_id.and_then(|id| {
            self.gameplay_tick
                .combat_targets
                .iter()
                .position(|t| t.id == id && t.health > 0)
        });
        let intended = if target_index.is_some() {
            trace.intended
        } else {
            trace.range_end
        };
        let origin = Vec3::from_array(shot.muzzle);
        let ray = Vec3::from_array(intended) - origin;
        let human = self.aimed_mission_human(
            shot.muzzle,
            ray.to_array(),
            ray.length(),
            human_target::Attack::Bullet,
        );
        // A body fallback can name an off-axis torso centre. It limits the
        // depth of the shot, but must never bend it around intervening cover.
        let limit = human.map_or(intended, |contact| {
            let depth = (Vec3::from_array(contact.point) - origin).dot(ray) / ray.length_squared();
            (origin + ray * depth.clamp(0.0, 1.0)).to_array()
        });
        let cars = self.live_vehicle_frames();
        if let Some(hit) =
            self.shot_cover(&cars, shot.muzzle, limit, trace.reject_mask, trace.previous)?
        {
            // Bullets hitting the exact vehicle a targeted human is seated in
            // penetrate the cabin glass/frame to strike the occupant while still
            // recording the vehicle/glass impact.
            let seated_in_hit_car = human.zip(hit.vehicle).and_then(|(contact, vhit)| {
                let hit_car = self.hit_car_actor(vhit.root()).ok().flatten()?;
                let rider_car = self
                    .loader
                    .as_ref()?
                    .content
                    .actors
                    .world
                    .human_car(contact.actor)
                    .ok()
                    .flatten()
                    .flatten()?;
                (hit_car == rider_car).then_some(contact)
            });
            shot.cars = cars;
            shot.vehicle = hit.vehicle;
            shot.hit_zone = None;
            self.gameplay_tick.last_shot_hit_zone = None;
            if let Some(contact) = seated_in_hit_car {
                shot.human = Some(contact);
                shot.end = contact.point;
                shot.pellet_target_hits.clear();
                return Ok(None);
            }
            shot.end = hit.point;
            if hit.dynamic.is_some() {
                shot.pellet_target_hits.clear();
                return Ok(hit.dynamic);
            }
            shot.pellet_target_hits = self.prune_pending_pellet_hits(
                &shot.cars,
                shot.muzzle,
                trace.reject_mask,
                trace.previous,
                trace.target_id,
                None,
                trace.pellet_target_hits,
            )?;
            return Ok(None);
        }
        shot.cars = cars;
        if let Some(contact) = human {
            shot.human = Some(contact);
            shot.end = contact.point;
            shot.hit_zone = None;
            shot.pellet_target_hits.clear();
            self.gameplay_tick.last_shot_hit_zone = None;
        } else {
            if target_index.is_some() {
                shot.target_index = target_index;
                shot.chapter = trace.chapter;
                shot.hit_zone = trace.hit_zone;
                shot.end = intended;
                self.gameplay_tick.last_shot_hit_zone = trace.hit_zone;
            }
            shot.pellet_target_hits = self.prune_pending_pellet_hits(
                &shot.cars,
                shot.muzzle,
                trace.reject_mask,
                trace.previous,
                None,
                target_index.and(trace.target_id),
                trace.pellet_target_hits,
            )?;
        }
        Ok(None)
    }

    #[cfg(test)]
    pub(super) fn first_shot_obstruction(
        &mut self,
        cars: &[FrameKey],
        start: [f32; 3],
        end: [f32; 3],
    ) -> Option<ShotObstruction> {
        self.checked_shot_obstruction(cars, start, end).unwrap()
    }

    pub(super) fn checked_shot_obstruction(
        &mut self,
        cars: &[FrameKey],
        start: [f32; 3],
        end: [f32; 3],
    ) -> Result<Option<ShotObstruction>, String> {
        let mask = self.shot_reject_mask(start, end);
        self.shot_cover(cars, start, end, mask, None)
    }

    fn shot_cover(
        &mut self,
        cars: &[FrameKey],
        start: [f32; 3],
        end: [f32; 3],
        reject_mask: u32,
        previous: Option<crate::actor_world::DetectorHit>,
    ) -> Result<Option<ShotObstruction>, String> {
        let obstruction = self.first_attack_obstruction(cars, start, end, reject_mask);
        let reachable = obstruction.map_or(end, |hit| hit.point);
        if let Some((impact, point)) =
            self.dynamic_attack_contact(start, reachable, human_target::Attack::Bullet, previous)?
        {
            return Ok(Some(ShotObstruction {
                point,
                vehicle: None,
                dynamic: Some(impact),
            }));
        }
        Ok(obstruction)
    }

    fn shot_reject_mask(&mut self, start: [f32; 3], end: [f32; 3]) -> u32 {
        // mafia-re 2a0d9f5 game/mission/game.cpp:2815-2837 and
        // game/collision/g_c_line.cpp:772-786. Vertical and unloaded
        // queries draw nothing. A horizontal bullet draws once for the
        // entire segment, even when it meets several permeable obstacles.
        // The host still uses TestLineV for static grid traversal.
        use crate::collision_queries::{COLF2_SHOT_PASS, COLF2_SHOT_PASS_HALF, MRG_ZERO};
        let horizontal = (end[0] - start[0]).abs() + (end[2] - start[2]).abs();
        let mut mask = COLF2_SHOT_PASS | COLF2_SHOT_PASS_HALF;
        if horizontal >= MRG_ZERO && self.collision.loaded_level() {
            let draw = self
                .game_inline
                .random_source()
                .next_raw()
                .expect("the session owns the game random stream");
            if draw & 8 != 0 {
                mask ^= COLF2_SHOT_PASS_HALF;
            }
        }
        mask
    }

    fn first_attack_obstruction(
        &mut self,
        cars: &[FrameKey],
        start: [f32; 3],
        end: [f32; 3],
        reject_mask: u32,
    ) -> Option<ShotObstruction> {
        let mut nearest =
            raycast_static_fraction_in_collision(&self.collision, start, end, reject_mask)
                .map(|t| (None, t.clamp(0.0, 1.0)));
        for &root in cars {
            if !self.arena.graph.frame_is_on(root).unwrap_or(false) {
                continue;
            }
            let Ok(center) = self.arena.frame_world_position(root) else {
                continue;
            };
            if point_to_segment_dist_sq(center, start, end) > 25.0 {
                continue;
            }
            for mesh in self.vehicle_meshes(root, true) {
                let Some(bounds) = self.arena.frame(mesh).ok().and_then(|f| f.visual_bounds) else {
                    continue;
                };
                let Ok(matrix) = self.arena.world_matrix(mesh) else {
                    continue;
                };
                if let Some(t) = segment_box_fraction(
                    world_point_to_matrix_local(&matrix, start),
                    world_point_to_matrix_local(&matrix, end),
                    bounds.bbox,
                ) {
                    if nearest.is_none_or(|(_, best)| t < best) {
                        let hit = VehicleMeshHit {
                            root: self.arena.lookup_reference(root),
                            mesh: self.arena.lookup_reference(mesh),
                        };
                        nearest = Some((Some(hit), t));
                    }
                }
            }
        }
        let (vehicle, fraction) = nearest?;
        Some(ShotObstruction {
            point: Vec3::from_array(start)
                .lerp(Vec3::from_array(end), fraction)
                .to_array(),
            vehicle,
            dynamic: None,
        })
    }

    pub(super) fn damage_vehicle_on_shot(
        &mut self,
        hit: VehicleMeshHit,
        start: [f32; 3],
        point: [f32; 3],
        damage: f32,
    ) -> Result<(), String> {
        let (root, mesh) = hit.resolve(&self.arena)?;
        let car_actor = self.hit_car_actor(root)?.or_else(|| {
            self.gameplay_tick
                .in_car
                .filter(|&car| self.resolve_live_actor_frame(car) == Some(root))
        });
        if car_actor.is_some_and(|a| self.gameplay_tick.mission_scripts.is_car_unbreakable(a)) {
            return Ok(());
        }
        if self.apply_live_vehicle_hit(
            root,
            VehicleImpact::Shot {
                mesh,
                power: damage,
            },
        )? {
            self.damage_vehicle(root, damage);
            let root_ref = self.arena.lookup_reference(root);
            let shot_dir = (Vec3::from_array(point) - Vec3::from_array(start))
                .try_normalize()
                .unwrap_or(Vec3::Z);
            let mut crash_world = CrashObjSessionWorld::new(
                point,
                self.mission_options.particles,
                self.gameplay_tick.tick_count as u32,
            );
            let vehicle = self.gameplay_tick.vehicle_damage.register(root_ref);
            let _material_id = vehicle.crash_obj.get_material_id(Some(mesh.0));
            let _ = vehicle.crash_obj.hit(
                &ParityHitEvent {
                    hit_type: PARITY_HIT_SHOT,
                    dir: ParityVec3::new(shot_dir.x, shot_dir.y, shot_dir.z),
                    pos: ParityVec3::new(point[0], point[1], point[2]),
                    normal: ParityVec3::new(-shot_dir.x, -shot_dir.y, -shot_dir.z),
                    force: damage,
                    attacker: None,
                    part: 0,
                    frame: Some(mesh.0),
                },
                &mut crash_world,
            );
            if let Some(actor) = car_actor {
                let tank_exploded = self
                    .gameplay_tick
                    .mission_scripts
                    .car_tank_hit_counts
                    .get_mut(&actor.identity())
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
                        .unwrap_or(point);
                    let root_ref = self.arena.lookup_reference(root);
                    let vehicle = self.gameplay_tick.vehicle_damage.register(root_ref);
                    vehicle.condition = VehicleCondition::Wreck;
                    if let Some(parked) = &mut vehicle.parked {
                        parked.health = 0.0;
                    } else {
                        self.gameplay_tick.combat.car_health = 0.0;
                    }
                    self.mark_host_wreck(root)?;
                    let event = self
                        .gameplay_tick
                        .grenade_explosions
                        .trigger_car_explosion(center);
                    self.blast_vehicle(root, event, start)?;
                }
            }
        }
        self.apply_shot_impulse_to_detached_parts(start, point, damage);
        self.emit_crash_metal_sparks(
            point,
            (Vec3::from_array(start) - Vec3::from_array(point)).to_array(),
            3,
        );
        Ok(())
    }

    #[cfg(test)]
    pub(in crate::mission_load_session) fn test_shoot_vehicle_frame(
        &mut self,
        car_frame: FrameKey,
        damage: f32,
    ) -> Result<(), String> {
        let reference = self.arena.lookup_reference(car_frame);
        let pos = self
            .arena
            .frame_world_position(car_frame)
            .unwrap_or([0.0, 0.0, 0.0]);
        self.damage_vehicle_on_shot(
            VehicleMeshHit {
                root: reference,
                mesh: reference,
            },
            [pos[0], pos[1] + 1.5, pos[2] - 4.0],
            pos,
            damage,
        )
    }

    /// NewExplosion already performed its 3D range and visibility checks.
    /// Apply exactly one accepted hit to the live vehicle and its host fuse.
    pub(super) fn damage_vehicle_from_explosion(
        &mut self,
        frame: FrameKey,
        origin: [f32; 3],
        power: f32,
    ) -> Result<(), String> {
        let pos = self
            .arena
            .frame_world_position(frame)
            .map_err(|error| format!("EXPLOSION car position: {error:?}"))?;
        let delta = std::array::from_fn(|i| pos[i] - origin[i]);
        if power.is_finite()
            && power > 0.0
            && self.apply_live_vehicle_hit(frame, VehicleImpact::Blast { delta, power })?
        {
            self.damage_vehicle(frame, power);
            let root_ref = self.arena.lookup_reference(frame);
            let blast_dir = Vec3::from_array(delta).try_normalize().unwrap_or(Vec3::Y);
            let mut crash_world = CrashObjSessionWorld::new(
                pos,
                self.mission_options.particles,
                self.gameplay_tick.tick_count as u32,
            );
            let vehicle = self.gameplay_tick.vehicle_damage.register(root_ref);
            let _ = vehicle.crash_obj.hit(
                &ParityHitEvent {
                    hit_type: PARITY_HIT_EXPLOSION,
                    dir: ParityVec3::new(blast_dir.x, blast_dir.y, blast_dir.z),
                    pos: ParityVec3::new(origin[0], origin[1], origin[2]),
                    normal: ParityVec3::new(blast_dir.x, blast_dir.y, blast_dir.z),
                    force: power,
                    attacker: None,
                    part: 0,
                    frame: Some(frame.0),
                },
                &mut crash_world,
            );
        }
        Ok(())
    }

    fn damage_vehicles_in_fire(
        &mut self,
        events: &[ExplosionEvent],
        dt_ms: u32,
    ) -> Result<(), String> {
        for frame in self.live_vehicle_frames() {
            if self.gameplay_tick.vehicle_disabled(frame) {
                continue;
            }
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            // M45 uses a total for its fuse. The live owner applies every
            // event in sequence, with its own gates and rounding.
            let mut blast = 0.0;
            for &event in events {
                let power = blast_damage(event, pos);
                if power > 0.0 && power.is_finite() {
                    let hit = if event.is_fire {
                        VehicleImpact::Fire { power }
                    } else {
                        let delta = std::array::from_fn(|i| pos[i] - event.pos[i]);
                        VehicleImpact::Blast { delta, power }
                    };
                    if self.apply_live_vehicle_hit(frame, hit)? {
                        blast += power;
                    }
                }
            }
            let mut fire = 0.0;
            for i in 0..self.gameplay_tick.grenade_explosions.fire_zones.len() {
                let zone = &self.gameplay_tick.grenade_explosions.fire_zones[i];
                if zone.remaining_ms > 0
                    && Vec3::from_array(zone.pos).distance(Vec3::from_array(pos)) < zone.radius_m
                {
                    let power = zone.damage_dps * dt_ms as f32 * 0.001;
                    if power > 0.0
                        && power.is_finite()
                        && self.apply_live_vehicle_hit(frame, VehicleImpact::Fire { power })?
                    {
                        fire += power;
                    }
                }
            }
            self.damage_vehicle(frame, blast + fire);
        }
        Ok(())
    }

    pub(super) fn damage_vehicles_on_contact(
        &mut self,
        speed_loss: f32,
        contact: Option<VehicleContact>,
    ) -> Result<(), String> {
        let Some(driver) = self
            .gameplay_tick
            .in_car
            .and_then(|car| self.resolve_live_actor_frame(car))
        else {
            return Ok(());
        };
        if let Some(car) = contact.filter(|c| c.frame != driver && c.speed_loss_mps > 0.0) {
            if !self.claim_vehicle_contact(driver, car.frame) {
                return Ok(());
            }
        }
        self.apply_live_vehicle_hit(driver, VehicleImpact::Collision { speed_loss })?;
        if let Some(contact) = contact.filter(|contact| contact.frame != driver) {
            self.damage_vehicle_at_impact(contact, speed_loss)?;
        }
        Ok(())
    }

    pub(super) fn damage_vehicle_at_impact(
        &mut self,
        contact: VehicleContact,
        speed_drop: f32,
    ) -> Result<(), String> {
        // Never forward a wall's speed loss to a car we only brushed.
        // A disabled car still blocks the player, but cannot take another
        // car's place as the recipient of a second crash or a fresh fuse.
        let frame = contact.frame;
        if !speed_drop.is_finite()
            || !contact.speed_loss_mps.is_finite()
            || self.arena.frame(frame).is_err()
            || !self.arena.graph.frame_is_on(frame).unwrap_or(false)
            || self.gameplay_tick.vehicle_disabled(frame)
        {
            return Ok(());
        }
        let loss = speed_drop.min(contact.speed_loss_mps);
        // The vehicle's own mass and minimum force gate the live loss.
        // The 3.5 m/s threshold belongs only to M45's fuse and debris.
        if loss <= 0.0
            || !self.apply_live_vehicle_hit(frame, VehicleImpact::Collision { speed_loss: loss })?
        {
            return Ok(());
        }
        if loss > 3.5 {
            self.damage_vehicle(frame, (loss * 3.2).clamp(4.0, 28.0));
            let root_ref = self.arena.lookup_reference(frame);
            let mut crash_world = CrashObjSessionWorld::new(
                contact.point,
                self.mission_options.particles,
                self.gameplay_tick.tick_count as u32,
            );
            let vehicle = self.gameplay_tick.vehicle_damage.register(root_ref);
            let _ = vehicle.crash_obj.collision(
                &ParityCollisionEvent {
                    other: None,
                    point: ParityVec3::new(contact.point[0], contact.point[1], contact.point[2]),
                    vel: ParityVec3::new(0.0, 0.0, loss),
                    normal: ParityVec3::UNIT_Z,
                    force: loss,
                    frame: Some(frame.0),
                },
                &mut crash_world,
            );
            self.apply_vehicle_contact_to_box_props(contact.point, loss);
            self.detach_crash_parts(frame, contact.point, loss);
        }
        Ok(())
    }

    pub(super) fn is_vehicle_glass(&self, key: FrameKey) -> bool {
        let prop = self.arena.frame_property_or_empty(key).unwrap_or_default();
        is_glass_frame_name(actor_frame_name(&self.arena, key))
            || bytes_contain_ascii_ci(prop, b"[DEFORM GLASS")
            || bytes_contain_ascii_ci(prop, b"[DEFORMGLASS")
    }

    fn part_kind(&self, key: FrameKey) -> Option<PartKind> {
        // The retail models often name bumpers "Rectangle" or "Object".
        // Classify those by metadata. Never split the main body to invent a hood.
        // Wheel, bumper, door, light, mirror, wing, and SPZ separation (`C_DropOut`):
        // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:3143,3168.
        let name = trim_nul_and_local_name(actor_frame_name(&self.arena, key));
        let prop = self.arena.frame_property_or_empty(key).unwrap_or_default();
        if bytes_contain_ascii_ci(prop, b"[DEFORM BUMPER")
            || bytes_contain_ascii_ci(name, b"BUMPER")
            || bytes_contain_ascii_ci(name, b"NARAZNIK")
        {
            Some(PartKind::Bumper)
        } else if [b"HOOD".as_slice(), b"BONNET", b"KAPOTA"]
            .iter()
            .any(|prefix| {
                name.get(..prefix.len())
                    .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
            })
        {
            Some(PartKind::Hood)
        } else if bytes_contain_ascii_ci(prop, b"[DEFORM DOOR")
            || bytes_contain_ascii_ci(name, b"DOOR")
            || bytes_contain_ascii_ci(name, b"DVERE")
        {
            Some(PartKind::Door)
        } else if bytes_contain_ascii_ci(prop, b"[DEFORM MIRROR")
            || bytes_contain_ascii_ci(name, b"MIRROR")
            || bytes_contain_ascii_ci(name, b"ZRCATKO")
            || bytes_contain_ascii_ci(name, b"ZRCADLO")
        {
            Some(PartKind::Mirror)
        } else if bytes_contain_ascii_ci(prop, b"[DEFORM WING")
            || bytes_contain_ascii_ci(name, b"WING")
            || bytes_contain_ascii_ci(name, b"FENDER")
            || bytes_contain_ascii_ci(name, b"BLATNIK")
        {
            Some(PartKind::Wing)
        } else if bytes_contain_ascii_ci(prop, b"[DEFORM SPZ")
            || bytes_contain_ascii_ci(name, b"SPZ")
            || bytes_contain_ascii_ci(name, b"LICENSE")
            || bytes_contain_ascii_ci(name, b"LICENCE")
            || bytes_contain_ascii_ci(name, b"PLATE")
        {
            Some(PartKind::LicensePlate)
        } else if !bytes_contain_ascii_ci(name, b"BILLBOARD")
            && (bytes_contain_ascii_ci(prop, b"[DEFORM LIGHT")
                || bytes_contain_ascii_ci(name, b"HEADLIGHT")
                || bytes_contain_ascii_ci(name, b"SVETLO")
                || bytes_contain_ascii_ci(name, b"LAMP")
                || bytes_contain_ascii_ci(name, b"LIGHT"))
        {
            Some(PartKind::Light)
        } else if name.len() == 4 && name[3].is_ascii_digit() {
            classify_wheel_slot_for_frame(&self.arena, key, None).map(PartKind::Wheel)
        } else {
            None
        }
    }

    pub(super) fn detach_crash_parts(&mut self, root: FrameKey, impact: [f32; 3], speed_drop: f32) {
        if speed_drop < 8.0 {
            return;
        }
        let mut bumper = None;
        let mut hood = None;
        let mut wheel = None;
        let mut door = None;
        let mut light = None;
        let mut mirror = None;
        let mut wing = None;
        let mut plate = None;
        let health = self.gameplay_tick.vehicle_health(root);
        for mesh in self.vehicle_meshes(root, true) {
            if mesh == root {
                continue;
            }
            let Some(kind) = self.part_kind(mesh) else {
                continue;
            };
            let Ok(pos) = self.arena.frame_world_position(mesh) else {
                continue;
            };
            let distance = Vec3::from_array(impact).distance(Vec3::from_array(pos));
            let (nearest, limit) = match kind {
                PartKind::Bumper => (&mut bumper, 2.0),
                PartKind::Light => (&mut light, 2.2),
                PartKind::Mirror => (&mut mirror, 2.2),
                PartKind::LicensePlate => (&mut plate, 2.2),
                PartKind::Wing if speed_drop >= 11.0 || health <= 55.0 => (&mut wing, 2.2),
                PartKind::Door if speed_drop >= 11.0 || health <= 55.0 => (&mut door, 2.2),
                PartKind::Hood if speed_drop >= 13.0 || health <= 45.0 => (&mut hood, 2.4),
                PartKind::Wheel(_) if speed_drop >= 16.0 || health <= 35.0 => (&mut wheel, 1.9),
                _ => continue,
            };
            if distance <= limit && nearest.is_none_or(|(_, _, best)| distance < best) {
                *nearest = Some((mesh, kind, distance));
            }
        }
        for (frame, kind, _) in [bumper, hood, wheel, door, light, mirror, wing, plate]
            .into_iter()
            .flatten()
        {
            self.detach_part(root, frame, kind, speed_drop.min(24.0));
        }
    }

    fn detach_explosion_parts(&mut self, root: FrameKey) {
        // Keep the remaining chassis recognizable. Throw one wheel and the
        // engine cover if present, plus any bumper still mounted at the front.
        let mut wheel_launched = false;
        let root_matrix = self.arena.world_matrix(root).ok();
        for mesh in self.vehicle_meshes(root, true) {
            if root == mesh {
                continue;
            }
            if self.is_vehicle_glass(mesh) {
                self.shatter_glass_frame(mesh, [0.0, 1.0, 0.0]);
                continue;
            }
            let Some(kind) = self.part_kind(mesh) else {
                continue;
            };
            match kind {
                PartKind::Wheel(_) if wheel_launched => continue,
                PartKind::Bumper => {
                    let Some(matrix) = root_matrix else { continue };
                    let Ok(pos) = self.arena.frame_world_position(mesh) else {
                        continue;
                    };
                    if world_point_to_matrix_local(&matrix, pos)[2] < 0.0 {
                        continue;
                    }
                }
                _ => {}
            }
            if self.detach_part(root, mesh, kind, 26.0) && matches!(kind, PartKind::Wheel(_)) {
                wheel_launched = true;
            }
        }
    }

    fn detach_part(
        &mut self,
        root: FrameKey,
        frame: FrameKey,
        kind: PartKind,
        impulse: f32,
    ) -> bool {
        let Some(sector) = self
            .scene()
            .ok()
            .flatten()
            .and_then(|scene| self.arena.scene_primary_sector(scene).ok())
        else {
            return false;
        };
        let Some(parent) = self.arena.links(frame).ok().and_then(|links| links.parent) else {
            return false;
        };
        if parent == sector.frame() || root == frame {
            return false;
        }
        let Ok(mut local) = self.arena.graph.local_matrix(frame) else {
            return false;
        };
        if let Some(rest) = self
            .gameplay_tick
            .vehicle_damage
            .wheels
            .iter()
            .find(|r| r.frame == self.arena.lookup_reference(frame))
        {
            local = rest.local;
        }
        let Ok(pos) = self.arena.frame_world_position(frame) else {
            return false;
        };
        let Ok(center) = self.arena.frame_world_position(root) else {
            return false;
        };
        let Ok(rot) = self.arena.graph.frame_world_rotation(frame) else {
            return false;
        };
        let pos = Vec3::from_array(pos);
        let center = Vec3::from_array(center);
        let [w, x, y, z] = rot.wxyz;
        let rotation = Quat::from_xyzw(x, y, z, w);
        if !pos.is_finite()
            || !center.is_finite()
            || !rotation.is_finite()
            || rotation.length_squared() < 1e-6
        {
            return false;
        }
        let part = self.arena.lookup_reference(frame);
        let root_id = self.arena.lookup_reference(root);
        let saved_parent = self.arena.lookup_reference(parent);
        // LinkTo changes no reference counts. A rejected world-preserving
        // link may have changed the parent before failing its matrix step.
        if self
            .arena
            .link_frame(frame, Some(sector.frame()), I3DLINK_UPDMATRIX)
            .is_err()
        {
            let _ = self.arena.link_frame(frame, Some(parent), 0);
            let _ = self.arena.graph.set_frame_local_matrix(frame, local);
            let _ = self.arena.update_frame(frame);
            return false;
        }
        let mut outward = pos - center;
        outward.y = 0.0;
        let outward = outward.try_normalize().unwrap_or(Vec3::Z);
        let lateral = Vec3::new(outward.z, 0.0, -outward.x);
        let scatter = deform_hash_signed(frame.0 as usize, self.gameplay_tick.tick_count as u32);
        let base_velocity = outward * (1.3 + impulse * 0.16)
            + lateral * (scatter * 2.0)
            + Vec3::Y * (1.4 + impulse * 0.19);
        let base_spin = lateral * (4.0 + impulse * 0.29) + Vec3::Y * (2.5 * scatter);
        let rotation = rotation.normalize();
        let mut dropout = DropOutActor::new(frame.0);
        let mut dropout_host =
            DetachedDropOutHost::new(frame.0, kind, pos, base_velocity, base_spin, rotation);
        let _ = dropout.init(frame.0, &mut dropout_host);
        if impulse > 0.0 {
            let (hit_type, along, hit_point, force) = if impulse >= 25.0 {
                (
                    PH_HIT_EXPLOSION,
                    outward,
                    center,
                    (impulse * 0.35).min(12.0),
                )
            } else {
                (
                    PH_HIT_STROKE,
                    (outward + Vec3::Y * 0.6).normalize_or_zero(),
                    pos - Vec3::Y * 0.08,
                    (impulse * 0.25).min(6.0),
                )
            };
            let hit_event = FxHitEvent {
                hit_type,
                v1: FxVec3::new(along.x, along.y, along.z),
                v2: FxVec3::new(hit_point.x, hit_point.y, hit_point.z),
                v3: FxVec3::new(outward.x, outward.y, outward.z),
                damage: force,
                attacker: None,
                part: 0,
                frame: Some(frame.0),
            };
            let _ = dropout.hit(&hit_event, &mut dropout_host);
        }
        let velocity = dropout_host.glam_velocity().unwrap_or(base_velocity);
        let spin = dropout_host.glam_spin().unwrap_or(base_spin);
        if let PartKind::Wheel(slot) = kind {
            self.gameplay_tick.set_wheel_punctured(root, slot);
        }
        self.gameplay_tick
            .vehicle_damage
            .detached
            .push(DetachedPart {
                root: root_id,
                frame: part,
                parent: saved_parent,
                local,
                kind,
                pos,
                velocity,
                rotation,
                spin,
                ground_y: center.y,
                age_ms: 0,
                dropout,
            });
        true
    }

    fn tick_detached_parts(&mut self, dt_ms: u32) {
        let dt = dt_ms as f32 * 0.001;
        let mut pieces = std::mem::take(&mut self.gameplay_tick.vehicle_damage.detached);
        for part in &mut pieces {
            if part.age_ms >= DEBRIS_LIFETIME_MS {
                continue;
            }
            let Some(key) = live_frame(&self.arena, part.frame) else {
                continue;
            };
            part.age_ms = part.age_ms.saturating_add(dt_ms);
            let mut dropout_host = DetachedDropOutHost::new(
                key.0,
                part.kind,
                part.pos,
                part.velocity,
                part.spin,
                part.rotation,
            );
            if part.age_ms >= DEBRIS_LIFETIME_MS {
                part.dropout.fading = true;
                part.dropout.ai(dt_ms, &mut dropout_host);
                part.dropout.update(dt_ms, &mut dropout_host);
                let _ = self.arena.set_frame_on(key, 0);
                let _ = self.arena.update_frame(key);
                continue;
            }
            part.dropout.ai(dt_ms, &mut dropout_host);
            if part.velocity == Vec3::ZERO {
                part.dropout.update(dt_ms, &mut dropout_host);
                continue;
            }
            part.velocity.y -= 9.81 * dt;
            part.pos += part.velocity * dt;
            part.rotation = (Quat::from_scaled_axis(part.spin * dt) * part.rotation).normalize();
            let ground = self.query_ground_height([part.pos.x, part.ground_y, part.pos.z]);
            if ground.is_finite() {
                part.ground_y = ground;
            }
            let half_h = if matches!(part.kind, PartKind::Wheel(_)) {
                0.20
            } else {
                0.08
            };
            let bottom = part.ground_y + half_h;
            if part.pos.y <= bottom && part.velocity.y <= 0.0 {
                part.pos.y = bottom;
                let mut coll_host = DetachedDropOutHost::new(
                    key.0,
                    part.kind,
                    part.pos,
                    part.velocity,
                    part.spin,
                    part.rotation,
                );
                let coll_event = FxCollisionEvent {
                    other_actor: 0,
                    other_actor_type: 1,
                    v1: FxVec3::new(part.pos.x, part.ground_y, part.pos.z),
                    v2: FxVec3::new(part.velocity.x, part.velocity.y, part.velocity.z),
                    v3: FxVec3::UNIT_Y,
                    force: dt.max(0.001),
                    frame: Some(key.0),
                };
                let _ = part.dropout.collision(&coll_event, &mut coll_host);
                let bounced_vel = coll_host
                    .glam_velocity()
                    .unwrap_or(part.velocity * Vec3::new(0.55, -0.32, 0.55));
                let bounced_spin = coll_host.glam_spin().unwrap_or(part.spin * 0.55);
                if bounced_vel.y < 0.7 {
                    part.velocity = Vec3::ZERO;
                    part.spin = bounced_spin * 0.55;
                } else {
                    part.velocity = bounced_vel;
                    part.spin = bounced_spin;
                }
            }
            part.dropout.update(dt_ms, &mut dropout_host);
            let local = self.world_pos_to_frame_local(key, part.pos.to_array());
            let [x, y, z, w] = part.rotation.to_array();
            let _ = self.arena.set_frame_position(key, local);
            let _ = self
                .arena
                .graph
                .assign_rotation(key, SQuat { wxyz: [w, x, y, z] });
            let _ = self.arena.update_frame(key);
        }
        self.gameplay_tick.vehicle_damage.detached = pieces;
    }

    fn mark_wreck_meshes(&mut self, root: FrameKey) {
        let meshes = self.vehicle_meshes(root, false);
        self.gameplay_tick.vehicle_damage.wreck_meshes.extend(
            meshes
                .into_iter()
                .map(|key| self.arena.lookup_reference(key)),
        );
    }

    /// DestroyCar can retire a parked model during play. Clear per-vehicle
    /// host references while its generation is still live. Already triggered
    /// blasts retain their independent effects.
    pub(in crate::mission_load_session) fn forget_removed_vehicle(
        &mut self,
        actor: ActorReferenceId,
        frame: FrameKey,
    ) {
        if self
            .gameplay_tick
            .lockpick
            .is_some_and(|pick| pick.car_actor == actor)
        {
            self.cancel_lockpick();
        }
        let root = self.arena.lookup_reference(frame);
        let gt = &mut self.gameplay_tick;
        if gt.vehicle_damage.driver == Some(root) {
            Self::sync_vehicle_gauges(gt, &mut self.arena, None);
        }
        if gt.vehicle_damage.last_driven == Some(actor) {
            gt.vehicle_damage.last_driven = None;
        }
        gt.unlocked_cars.retain(|&id| id != actor);
        gt.vehicle_damage
            .contacts
            .retain(|&(a, b)| a != root && b != root);
        self.release_roadblock_damage(ModelKey(frame));
    }

    /// Dedicated roadblocks can be dismissed while the city and the player's
    /// damage state stay live. Close owns all members, including loose parts
    /// linked to the sector. Drop only this model's references before Close.
    pub(super) fn release_roadblock_damage(&mut self, model: ModelKey) {
        let root = self.arena.lookup_reference(model.root());
        let gt = &mut self.gameplay_tick;
        gt.vehicle_damage.vehicles.retain(|v| v.root != root);
        gt.vehicle_damage.detached.retain(|part| part.root != root);
        gt.punctured_wheels_by_car.remove(&model.root().0);
        if let Ok(owned) = self.arena.model(model) {
            for &key in &owned.frames {
                gt.vehicle_damage
                    .wreck_meshes
                    .remove(&self.arena.lookup_reference(key));
            }
            gt.saved_wheel_local_positions
                .retain(|(key, _)| !owned.frames.contains(key));
            gt.shattered_glass_frames
                .retain(|(key, _)| !owned.frames.contains(key));
        }
    }

    /// Soot is a per-draw presentation override. Mesh/material instances and
    /// shared texture storage in the model arena remain untouched.
    pub(in crate::mission_load_session) fn shade_vehicle_wrecks(
        &self,
        snapshot: &mut crate::scene_render::CanonicalSceneSnapshot,
    ) {
        let wrecks = &self.gameplay_tick.vehicle_damage.wreck_meshes;
        if wrecks.is_empty() {
            return;
        }
        for (i, &frame) in snapshot.draw_frames.iter().enumerate() {
            if !wrecks.contains(&self.arena.lookup_reference(frame)) {
                continue;
            }
            let color = match &mut snapshot.scene.meshes[i].material {
                lhr_render::RenderMaterial::Original(m) => &mut m.color,
                lhr_render::RenderMaterial::OriginalNull { color, .. } => color,
                lhr_render::RenderMaterial::Legacy => continue,
            };
            color[0] *= 0.17;
            color[1] *= 0.15;
            color[2] *= 0.14;
            // Both saved-lighting shader paths replace the material RGB.
            snapshot.lighting[i] = None;
            snapshot.reflections[i].0 = 0.0;
        }
    }

    /// Resident-mesh counterpart of [`Self::shade_vehicle_wrecks`].
    pub fn shade_resident_vehicle_wrecks(
        &self,
        draws: &mut [crate::car_inspection::ResidentDrawItem],
    ) {
        shade_resident_vehicle_wrecks(self, draws);
    }

    /// Snapshot the loaded mission Scene into GPU-resident draw items with a
    /// user-configured draw-distance multiplier (`0.75`, `1.0`, or `1.5`),
    /// reusing the exact same camera, visibility, pass selection, and wreck
    /// soot shading as [`Self::snapshot_loaded_scene_with_draw_distance`].
    pub fn snapshot_loaded_resident_scene(
        &mut self,
        target: [u32; 2],
        sequence: &mut crate::scene_render::SceneSnapshotSequence,
        draw_distance_multiplier: f32,
        is_resident: &mut impl FnMut(crate::car_inspection::StaticMeshKey) -> bool,
    ) -> Result<crate::car_inspection::ResidentSceneSnapshot, String> {
        self.global_program_source_admission()?;
        if target.contains(&0) || target.iter().any(|&v| v > 8192) {
            return Err("mission snapshot viewport outside supported range".into());
        }
        let number = sequence.next_number()?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let scene = session
                    .scene()
                    .map_err(|error| format!("mission snapshot scene: {error:?}"))?
                    .ok_or("mission snapshot Scene unavailable")?;
                session
                    .resources
                    .set_viewport(
                        &session.arena,
                        scene,
                        [0, 0, target[0] as i32, target[1] as i32],
                    )
                    .map_err(|error| format!("mission snapshot viewport: {error:?}"))?;
                let camera = session
                    .arena
                    .scene_active_camera(scene)
                    .map_err(|error| format!("mission snapshot camera: {error:?}"))?
                    .ok_or("mission snapshot active camera unavailable")?;
                session
                    .arena
                    .camera_set_aspect_ratio(camera, target[0] as f32 / target[1] as f32)
                    .map_err(|error| format!("mission snapshot aspect: {error:?}"))?;
                let viewport = session
                    .resources
                    .construction(scene)
                    .and_then(|construction| construction.viewport_projection)
                    .ok_or("mission snapshot canonical viewport unavailable")?;
                let mut snapshot =
                    crate::car_inspection::ResidentSceneSnapshot::capture_scene_with_draw_distance(
                        &mut session.arena,
                        scene,
                        viewport,
                        target,
                        number,
                        draw_distance_multiplier,
                        is_resident,
                    )?;
                shade_resident_vehicle_wrecks(session, &mut snapshot.draws);
                Ok(snapshot)
            },
        )
    }
}

/// Soot override for GPU-resident draws. Darkens the per-instance material
/// tint, clears environment reflections, and sets `suppress_baked_lighting`
/// without re-uploading any vertex or lighting buffers.
pub fn shade_resident_vehicle_wrecks(
    session: &MissionLoadSession,
    draws: &mut [crate::car_inspection::ResidentDrawItem],
) {
    let wrecks = &session.gameplay_tick.vehicle_damage.wreck_meshes;
    if wrecks.is_empty() {
        return;
    }
    for draw in draws.iter_mut() {
        if !wrecks.contains(&session.arena.lookup_reference(draw.frame)) {
            continue;
        }
        let color = match &mut draw.material {
            lhr_render::RenderMaterial::Original(m) => &mut m.color,
            lhr_render::RenderMaterial::OriginalNull { color, .. } => color,
            lhr_render::RenderMaterial::Legacy => continue,
        };
        color[0] *= 0.17;
        color[1] *= 0.15;
        color[2] *= 0.14;
        draw.reflection.0 = 0.0;
        draw.suppress_baked_lighting = true;
    }
}

impl MissionLoadSession {
    pub(super) fn resting_wheel_position(&self, frame: FrameKey) -> Option<[f32; 3]> {
        self.gameplay_tick
            .vehicle_damage
            .wheels
            .iter()
            .find(|r| r.frame == self.arena.lookup_reference(frame))
            .map(|r| {
                [
                    r.local.elements[12],
                    r.local.elements[13],
                    r.local.elements[14],
                ]
            })
            .or_else(|| self.arena.frame_local_position(frame).ok())
    }

    /// The drive spring already pitches and rolls the root. Counter-travel
    /// keeps tire contact on the road below that sprung body, also for wheels
    /// nested under DWH* pivots. Always start from the rest matrix.
    pub(super) fn update_wheel_travel(
        &mut self,
        root: FrameKey,
        wheels: &CarWheelFrames,
        slope: f32,
        pitch: f32,
        roll: f32,
    ) {
        let Ok(chassis) = self.arena.world_matrix(root) else {
            return;
        };
        let (road_sin, road_cos) = slope.atan().sin_cos();
        self.gameplay_tick.vehicle_damage.resting_direction =
            Some(chassis_direction_and_roll(self.gameplay_tick.player_yaw, slope, 0.0, 0.0).0);
        let flats = self.gameplay_tick.punctured_wheels_for_car(root);
        for &key in wheels.front.iter().chain(&wheels.rear) {
            let frame = self.arena.lookup_reference(key);
            let Some(parent) = self.arena.links(key).ok().and_then(|l| l.parent) else {
                continue;
            };
            let Ok(parent_world) = self.arena.world_matrix(parent) else {
                continue;
            };
            let gt = &mut self.gameplay_tick;
            if !gt
                .vehicle_damage
                .wheels
                .iter()
                .any(|rest| rest.frame == frame)
            {
                let Ok(mut local) = self.arena.graph.local_matrix(key) else {
                    continue;
                };
                if let Some((_, original)) = gt
                    .saved_wheel_local_positions
                    .iter()
                    .find(|(f, _)| *f == key)
                {
                    local.elements[12..15].copy_from_slice(original);
                }
                gt.vehicle_damage.wheels.push(WheelRest { frame, local });
            }
            let Some(mut local) = self.resting_wheel_position(key) else {
                continue;
            };
            if classify_wheel_slot_for_frame(&self.arena, key, None).is_some_and(|i| flats[i]) {
                local[1] += PUNCTURED_WHEEL_TUCK_Y_M;
            }
            if pitch.abs() + roll.abs() > 0.0001 {
                let mut world = parent_world.transform_point(local);
                let base = world_point_to_matrix_local(&chassis, world);
                let road_y = chassis.elements[13] + base[1] * road_cos + base[2] * road_sin;
                let travel = (road_y - world[1]).clamp(-0.19, 0.19);
                world[1] += travel;
                local = world_point_to_matrix_local(&parent_world, world);
            }
            let _ = self.arena.set_frame_position(key, local);
        }
    }

    fn restore_wheel_travel(&mut self) {
        Self::restore_wheels_in_arena(&mut self.gameplay_tick, &mut self.arena);
    }

    fn restore_wheels_in_arena(gt: &mut GameplaySessionState, arena: &mut ModelArena) {
        if let Some(dir) = gt.vehicle_damage.resting_direction.take() {
            if let Some(root) = gt
                .vehicle_damage
                .driver
                .and_then(|id| live_frame(arena, id))
            {
                let _ = arena.set_frame_direction(root, dir, 0.0);
                let _ = arena.update_frame(root);
            }
        }
        for rest in gt.vehicle_damage.wheels.drain(..) {
            if gt
                .vehicle_damage
                .detached
                .iter()
                .any(|p| p.frame == rest.frame)
            {
                continue;
            }
            let Some(key) = live_frame(arena, rest.frame) else {
                continue;
            };
            let mut local = rest.local;
            if gt
                .saved_wheel_local_positions
                .iter()
                .any(|(f, _)| *f == key)
            {
                local.elements[13] += PUNCTURED_WHEEL_TUCK_Y_M;
            }
            let _ = arena.graph.set_frame_local_matrix(key, local);
            let _ = arena.update_frame(key);
        }
    }

    pub(super) fn apply_missing_wheel_penalty(
        &mut self,
        root: FrameKey,
        params: &mut VehicleDriveParams,
    ) {
        let id = self.arena.lookup_reference(root);
        let lost = self
            .gameplay_tick
            .vehicle_damage
            .detached
            .iter()
            .filter(|part| part.root == id && matches!(part.kind, PartKind::Wheel(_)))
            .count();
        if lost > 0 {
            let limit = if lost == 1 { 6.0 } else { 1.5 };
            params.max_forward_speed_mps = params.max_forward_speed_mps.min(limit);
            params.max_reverse_speed_mps = params.max_reverse_speed_mps.min(limit);
        }
        // A flat or a wheel loss can lower the top speed abruptly. Discount
        // only that clamp, preserving any subsequent actual collision drop.
        let incoming = self.gameplay_tick.vehicle_drive.speed_mps;
        let cap = if incoming < 0.0 {
            params.max_reverse_speed_mps
        } else {
            params.max_forward_speed_mps
        };
        if incoming.abs() > cap {
            let prev = &mut self.gameplay_tick.prev_car_speed_mps;
            *prev = (prev.abs() - (incoming.abs() - cap)).max(0.0);
        }
    }

    pub(super) fn restore_vehicle_damage(&mut self) -> Result<(), String> {
        self.restore_hit_owners()?;
        self.restore_wheel_travel();
        let state = std::mem::take(&mut self.gameplay_tick.vehicle_damage);
        for mut trail in state.smoke_trails {
            let mut host = SmokeTrailSessionHost::new(0.0);
            trail.game_done(&mut host);
        }
        for mut prop in state.box_props {
            let mut host = BoxNewSessionHost::from_box_actor(&prop);
            prop.game_done(&mut host);
        }
        for mut plane in state.airplanes {
            let pos = [plane.actor.pos.x, plane.actor.pos.y, plane.actor.pos.z];
            let dir = [plane.actor.dir.x, plane.actor.dir.y, plane.actor.dir.z];
            let mut host =
                AirplaneSessionWorld::new(pos, dir, self.mission_options.game_effects, 1);
            plane.game_done(&mut host);
        }
        for part in state.detached.into_iter().rev() {
            let Some(frame) = live_frame(&self.arena, part.frame) else {
                continue;
            };
            let Some(parent) = live_frame(&self.arena, part.parent) else {
                continue;
            };
            let _ = self.arena.link_frame(frame, Some(parent), 0);
            let _ = self.arena.graph.set_frame_local_matrix(frame, part.local);
            let _ = self.arena.set_frame_on(frame, 1);
            let _ = self.arena.update_frame(frame);
        }
        self.gameplay_tick.set_gauges(Vitals::default());
        self.gameplay_tick.engine_smoke_alpha = 0.0;
        Ok(())
    }
}

impl MissionLoadSession {
    pub(super) fn record_vehicle_dent(&mut self, frame: FrameKey, dent: BinaryVehicleDent) {
        if dent
            .local_point
            .iter()
            .any(|v| !v.is_finite() || v.abs() > 100.0)
        {
            return;
        }
        let root = self.arena.lookup_reference(frame);
        let dents = &mut self.gameplay_tick.vehicle_damage.register(root).dents;
        if dents.len() == MAX_SAVED_DENTS {
            dents.remove(0);
        }
        dents.push(dent);
    }

    pub(super) fn tracked_vehicle_gauges(&self, actor: Option<ActorReferenceId>) -> (f32, f32) {
        let vitals = actor
            .and_then(|id| self.resolve_live_actor_frame(id))
            .and_then(|frame| self.gameplay_tick.vehicle_damage.vehicle(frame))
            .and_then(|v| v.parked)
            .unwrap_or_else(|| self.gameplay_tick.gauges());
        (vitals.health, vitals.fuel)
    }

    fn vehicle_slot(
        &self,
        frame: FrameKey,
    ) -> Option<(BinaryVehicleSlot, Option<ActorReferenceId>)> {
        if let Some((i, elem)) = self
            .traffic_car_statics
            .v_elems_external
            .iter()
            .enumerate()
            .find(|(_, car)| car.frame == Some(frame))
        {
            return Some((BinaryVehicleSlot::Traffic(u32::try_from(i).ok()?), elem.car));
        }
        let world = &self.loader.as_ref()?.content.actors.world;
        for source in [
            ActorSource::Primary,
            ActorSource::Static,
            ActorSource::Active,
        ] {
            for (i, &actor) in world.source(source).iter().enumerate() {
                let Some(actor) = actor else { continue };
                if self.resolve_live_actor_frame(actor) != Some(frame) {
                    continue;
                }
                let index = u32::try_from(i).ok()?;
                let slot = match source {
                    ActorSource::Primary => BinaryVehicleSlot::Primary(index),
                    ActorSource::Static => BinaryVehicleSlot::Static(index),
                    ActorSource::Active => BinaryVehicleSlot::Active(index),
                };
                return Some((slot, Some(actor)));
            }
        }
        None
    }

    fn vehicle_model_name(&self, frame: FrameKey, actor: Option<ActorReferenceId>) -> &[u8] {
        let file = self
            .arena
            .model_file_name_or_empty(ModelKey(frame))
            .ok()
            .filter(|file| !file.is_empty())
            .or_else(|| {
                self.loader
                    .as_ref()?
                    .content
                    .actors
                    .world
                    .car(actor?)
                    .ok()?
                    .model_name()
            })
            .unwrap_or_default();
        // Keep local installation paths out of the save.
        file.rsplit(|c| matches!(c, b'/' | b'\\'))
            .next()
            .unwrap_or_default()
    }

    fn resolve_saved_vehicle(
        &self,
        saved: &BinaryVehicleDamage,
    ) -> Option<(Option<ActorReferenceId>, FrameKey)> {
        let world = &self.loader.as_ref()?.content.actors.world;
        let resolve = |source, index: u32| {
            let actor = (*world.source(source).get(index as usize)?)?;
            let state = world.state(actor).ok()?;
            if !matches!(
                state.vtable,
                ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar
            ) {
                return None;
            }
            Some((Some(actor), self.resolve_live_actor_frame(actor)?))
        };
        let (actor, frame) = match saved.slot {
            BinaryVehicleSlot::Primary(i) => resolve(ActorSource::Primary, i)?,
            BinaryVehicleSlot::Static(i) => resolve(ActorSource::Static, i)?,
            BinaryVehicleSlot::Active(i) => resolve(ActorSource::Active, i)?,
            BinaryVehicleSlot::Traffic(i) => {
                let elem = self.traffic_car_statics.v_elems_external.get(i as usize)?;
                if elem
                    .car
                    .is_some_and(|id| self.resolve_live_actor_frame(id) != elem.frame)
                {
                    return None;
                }
                (elem.car, elem.frame?)
            }
        };
        self.arena.frame(frame).ok()?;
        if actor_frame_name(&self.arena, frame) != saved.frame_name.as_slice()
            || !self
                .vehicle_model_name(frame, actor)
                .eq_ignore_ascii_case(&saved.model_name)
            || (matches!(saved.slot, BinaryVehicleSlot::Traffic(_)) && saved.model_name.is_empty())
        {
            return None;
        }
        Some((actor, frame))
    }

    pub(super) fn saved_vehicle_actor(
        &self,
        saved: &BinaryVehicleDamage,
    ) -> Option<(ActorReferenceId, FrameKey)> {
        let (actor, frame) = self.resolve_saved_vehicle(saved)?;
        Some((actor?, frame))
    }

    pub(super) fn save_vehicle_damage(
        &self,
        tracked: Option<ActorReferenceId>,
    ) -> Vec<BinaryVehicleDamage> {
        let gt = &self.gameplay_tick;
        let mut frames: Vec<_> = gt
            .vehicle_damage
            .vehicles
            .iter()
            .filter_map(|car| live_frame(&self.arena, car.root))
            .collect();
        for frame in tracked
            .into_iter()
            .chain(gt.unlocked_cars.iter().copied())
            .filter_map(|actor| self.resolve_live_actor_frame(actor))
            .chain(gt.punctured_wheels_by_car.keys().copied().map(FrameKey))
        {
            if !frames.contains(&frame) {
                frames.push(frame);
            }
        }
        let mut saved = Vec::new();
        for frame in frames {
            let Some((slot, actor)) = self.vehicle_slot(frame) else {
                continue;
            };
            let Some(pos) = self
                .frame_world_or_local_pos(frame)
                .filter(|p| p.iter().all(|v| v.is_finite()))
            else {
                continue;
            };
            let Ok(state) = self.arena.state(frame) else {
                continue;
            };
            let world = &state.world.elements;
            let yaw = yaw_from_direction([world[8], world[9], world[10]]);
            let root = self.arena.lookup_reference(frame);
            let car = gt.vehicle_damage.vehicle(frame);
            let vitals = match car {
                Some(car) => car.parked.unwrap_or_else(|| gt.gauges()),
                None if actor.is_some() && tracked == actor => gt.gauges(),
                None => Vitals::default(),
            };
            let mut condition = gt.vehicle_condition(frame);
            if vitals.health == 0.0 && condition == VehicleCondition::Running {
                condition = VehicleCondition::Burning {
                    remaining_ms: VEHICLE_ESCAPE_MS,
                };
            }
            let mut missing_parts: Vec<_> = gt
                .vehicle_damage
                .detached
                .iter()
                .filter(|part| part.root == root)
                .filter_map(|part| live_frame(&self.arena, part.frame))
                .map(|part| actor_frame_name(&self.arena, part))
                .filter(|name| !name.is_empty())
                .map(<[u8]>::to_vec)
                .collect();
            for mesh in self.vehicle_meshes(frame, false) {
                if gt
                    .shattered_glass_frames
                    .iter()
                    .any(|(key, _)| *key == mesh)
                {
                    let name = actor_frame_name(&self.arena, mesh);
                    if !name.is_empty() {
                        missing_parts.push(name.to_vec());
                    }
                }
            }
            saved.push(BinaryVehicleDamage {
                slot,
                frame_name: actor_frame_name(&self.arena, frame).to_vec(),
                model_name: self.vehicle_model_name(frame, actor).to_vec(),
                tracked: actor.is_some() && tracked == actor,
                // Forced boarding records a driven car too. It must not turn
                // an outstanding theft requirement into a completed theft.
                unlocked: actor.is_some_and(|id| {
                    gt.unlocked_cars.contains(&id)
                        && (!matches!(slot, BinaryVehicleSlot::Traffic(_))
                            || self
                                .loader
                                .as_ref()
                                .and_then(|loader| loader.content.actors.world.car(id).ok())
                                .and_then(|car| car.must_steal())
                                == Some(false))
                }),
                pos,
                yaw,
                health: vitals.health,
                fuel: vitals.fuel,
                condition,
                punctured: gt.punctured_wheels_for_car(frame),
                missing_parts,
                dents: car.map_or_else(Vec::new, |v| v.dents.clone()),
            });
        }
        saved
    }

    /// A disabled car can be a city pool element or an ordinary mission
    /// actor, including the original Freeride vehicle. Use its live generation
    /// and exclude shapes already supplied by active traffic or race owners.
    pub(crate) fn parked_collision_cars(
        &self,
    ) -> impl Iterator<Item = super::super::collision_response::MovingCar> + Clone + '_ {
        let gt = &self.gameplay_tick;
        gt.vehicle_damage.vehicles.iter().filter_map(|car| {
            if car.condition == VehicleCondition::Running {
                return None;
            }
            let frame = live_frame(&self.arena, car.root)?;
            let (_, actor) = self.vehicle_slot(frame)?;
            if (actor.is_some() && gt.in_car == actor)
                || !self.arena.graph.frame_is_on(frame).unwrap_or(false)
                || gt
                    .city_tick
                    .traffic_cars
                    .iter()
                    .any(|other| other.frame == frame)
                || gt.race_opponents().any(|other| other.frame == frame)
                || gt.police_roadblock_frames().any(|other| other == frame)
            {
                return None;
            }
            let m = &self.arena.state(frame).ok()?.world.elements;
            Some(super::super::collision_response::MovingCar {
                frame,
                car_actor: actor,
                pos: [m[12], m[13], m[14]],
                dir: [m[8], m[9], m[10]],
                speed_mps: 0.0,
            })
        })
    }

    /// Resolve by pool slot and model name before boarding. A freshly opened
    /// mission may not have activated this traffic slot yet. Preserve its
    /// original link/visibility for the normal city teardown.
    pub(super) fn prepare_saved_traffic(
        &mut self,
        saved_cars: &[BinaryVehicleDamage],
        sector: Option<FrameKey>,
    ) -> Result<(), String> {
        for saved in saved_cars {
            let BinaryVehicleSlot::Traffic(index) = saved.slot else {
                continue;
            };
            if !saved.tracked && !saved.unlocked && saved.condition == VehicleCondition::Running {
                continue;
            }
            let Some((actor, frame)) = self.resolve_saved_vehicle(saved) else {
                continue;
            };
            // A commandeered slot skips the city's first deployment. Apply
            // its one-shot entry transition after validating the saved model.
            let commandeered = actor.filter(|_| saved.tracked || saved.unlocked);
            if let Some(actor) = commandeered {
                self.materialize_pooled_car_entry(actor, saved.unlocked)?;
            }
            let city = &mut self.gameplay_tick.city_tick;
            city_tick::save_frame_state_once(&self.arena, &mut city.saved_frames, frame);
            if let Some(parent) = sector.filter(|_| {
                self.arena
                    .links(frame)
                    .is_ok_and(|links| links.parent.is_none())
            }) {
                let _ = self.arena.link_frame(frame, Some(parent), 0);
            }
            let _ = self.arena.set_frame_on(frame, 1);
            let _ = self.arena.update_frame(frame);
            if let Some(actor) = commandeered {
                city.traffic_cars.retain(|v| v.frame != frame);
                let entry = (index as usize, actor, frame);
                if !city.commandeered_traffic_cars.contains(&entry) {
                    city.commandeered_traffic_cars.push(entry);
                }
            } else if let Some(active) = city.traffic_cars.iter_mut().find(|v| v.frame == frame) {
                active.pos = saved.pos;
                active.dir = direction_from_yaw(wrap_angle(saved.yaw));
                active.speed_mps = 0.0;
            }
        }
        Ok(())
    }

    pub(super) fn apply_saved_vehicle_damage(
        &mut self,
        snapshot: &BinarySaveSnapshot,
    ) -> Result<(), String> {
        self.sync_driven_vehicle();
        if !snapshot.extensions.vehicles.is_empty() {
            self.gameplay_tick.unlocked_cars.clear();
        }
        for saved in &snapshot.extensions.vehicles {
            let Some((actor, frame)) = self.resolve_saved_vehicle(saved) else {
                continue;
            };
            let root = self.arena.lookup_reference(frame);
            let driven = self.gameplay_tick.vehicle_damage.driver == Some(root);
            let vitals = Vitals {
                health: finite_or_zero(saved.health).clamp(0.0, DEFAULT_CAR_HEALTH),
                fuel: finite_or_zero(saved.fuel).clamp(0.0, 1.0),
            };
            if saved.tracked {
                self.gameplay_tick.vehicle_damage.last_driven = actor;
            }
            if saved.tracked || driven {
                self.gameplay_tick.set_gauges(vitals);
            }
            if let Some(actor) = actor {
                let unlocked = &mut self.gameplay_tick.unlocked_cars;
                if saved.unlocked && !unlocked.contains(&actor) {
                    unlocked.push(actor);
                }
            }
            let autonomous = matches!(saved.slot, BinaryVehicleSlot::Traffic(_))
                && !saved.unlocked
                && !saved.tracked
                && saved.condition == VehicleCondition::Running;
            if !driven
                && !autonomous
                && saved.pos.iter().all(|v| v.is_finite())
                && saved.yaw.is_finite()
            {
                let dir = direction_from_yaw(wrap_angle(saved.yaw));
                let local = self.world_pos_to_frame_local(frame, saved.pos);
                let _ = self.arena.set_frame_position(frame, local);
                let _ = self.arena.set_frame_direction(frame, dir, 0.0);
                let _ = self.arena.update_frame(frame);
                if let (Some(actor), Some(loader)) = (actor, self.loader.as_mut()) {
                    if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                        base.set_pos(saved.pos);
                        base.set_dir(dir);
                    }
                }
            }
            let engine_pos = self.engine_position(frame).unwrap_or(saved.pos);
            let car = self.gameplay_tick.vehicle_damage.register(root);
            car.condition = saved.condition;
            car.engine_pos = engine_pos;
            car.parked = (!driven).then_some(vitals);
            car.dents.clone_from(&saved.dents);
            if let Ok(world) = self.arena.world_matrix(frame) {
                for dent in &saved.dents {
                    let inward = Vec3::from_array(world.transform_point(dent.local_inward))
                        - Vec3::from_array(world.transform_point([0.0; 3]));
                    self.deform_car_body_meshes(
                        frame,
                        dent.local_point,
                        dent.local_inward,
                        world.transform_point(dent.local_point),
                        sanitize_direction(inward.to_array()),
                        true,
                        dent.intensity,
                        Some(dent.seed),
                    );
                }
            }
            // Restore missing panels and glass silently. Do not replay an old
            // blast, spawn shards or reactivate transient airborne debris.
            for mesh in self.vehicle_meshes(frame, true) {
                if mesh == frame
                    || !saved
                        .missing_parts
                        .iter()
                        .any(|name| name.as_slice() == actor_frame_name(&self.arena, mesh))
                {
                    continue;
                }
                if let Some(kind) = self.part_kind(mesh) {
                    if !self.detach_part(frame, mesh, kind, 0.0) {
                        continue;
                    }
                    if let Some(part) = self.gameplay_tick.vehicle_damage.detached.last_mut() {
                        part.age_ms = DEBRIS_LIFETIME_MS;
                    }
                } else if self.is_vehicle_glass(mesh) {
                    self.gameplay_tick.shattered_glass_frames.push((mesh, 1));
                } else {
                    continue;
                }
                let _ = self.arena.set_frame_on(mesh, 0);
                let _ = self.arena.update_frame(mesh);
            }
            for (slot, &flat) in saved.punctured.iter().enumerate() {
                if flat {
                    self.gameplay_tick.set_wheel_punctured(frame, slot);
                    self.tuck_punctured_wheel_slot_under_car(frame, slot);
                }
            }
            if saved.condition == VehicleCondition::Wreck {
                self.mark_host_wreck(frame)?;
                self.mark_wreck_meshes(frame);
            }
            if driven && saved.condition != VehicleCondition::Running {
                if let Some(actor) = actor {
                    self.stop_disabled_vehicle(actor);
                }
            }
        }
        // Earlier saves only had one gauge pair. Do not turn a dead driver's
        // destroyed car into a new time bomb every time that save is loaded.
        if snapshot.extensions.vehicles.is_empty() {
            if let Some(actor) = self.tracked_vehicle_actor() {
                if let Some(frame) = self.resolve_live_actor_frame(actor) {
                    let root = self.arena.lookup_reference(frame);
                    let vitals = self.gameplay_tick.gauges();
                    let driven = self.gameplay_tick.vehicle_damage.driver == Some(root);
                    let engine_pos = self.engine_position(frame).unwrap_or(snapshot.player.pos);
                    let car = self.gameplay_tick.vehicle_damage.register(root);
                    car.parked = (!driven).then_some(vitals);
                    car.engine_pos = engine_pos;
                    if vitals.health <= 0.0 {
                        if snapshot.player.health <= 0 {
                            car.condition = VehicleCondition::Wreck;
                            self.mark_host_wreck(frame)?;
                            self.mark_wreck_meshes(frame);
                        } else {
                            car.condition = VehicleCondition::Burning {
                                remaining_ms: VEHICLE_ESCAPE_MS,
                            };
                        }
                        if driven {
                            self.stop_disabled_vehicle(actor);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        find_test_child, four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session,
        read_level_vertex_positions, spawn_dummy_actor, spawn_model_actor, TestFixture,
    };
    use super::*;
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::session_world_fx::{
        build_session_dynamic_lights, build_session_world_fx, GameplayTickSummary,
    };
    use lhr_render::WorldFxKind;

    struct Road {
        fixture: TestFixture,
        session: MissionLoadSession,
        player: ActorReferenceId,
        player_frame: FrameKey,
        a: ActorReferenceId,
        car_a: FrameKey,
        b: ActorReferenceId,
        car_b: FrameKey,
    }

    fn road(tag: &str) -> Road {
        let fixture = TestFixture::new(tag);
        let body = [
            [-0.75, 0.1, 1.8],
            [0.0, 0.6, 1.95],
            [0.75, 1.5, 1.8],
            [-0.75, 0.1, -1.8],
            [0.0, 0.6, -1.95],
            [0.75, 1.5, -1.8],
        ];
        let tri = [[-0.25, 0.0, -0.05], [0.25, 0.0, 0.05], [0.0, 0.25, 0.0]];
        let part =
            |name: &[u8], pos: [f32; 3]| mesh_frame_bytes(0, pos, name, &tri, &[[0, 1, 2]], None);
        fixture.write(
            "Models/CrashTest.4ds",
            &four_ds_with_material(&[
                mesh_frame_bytes(0, [0.0; 3], b"BODY", &body, &[[0, 1, 2], [3, 4, 5]], None),
                part(b"Rectangle", [0.0, 0.3, 1.98]),
                part(b"BUMPER_REAR", [0.0, 0.3, -1.98]),
                part(b"HOOD", [0.0, 0.9, 1.3]),
                part(b"Object4", [0.0, 1.15, 0.6]),
                part(b"WHL0", [-0.75, 0.35, 1.2]),
                part(b"WHR0", [0.75, 0.35, 1.2]),
                part(b"WHL1", [-0.75, 0.35, -1.2]),
                part(b"WHR1", [0.75, 0.35, -1.2]),
            ]),
        );
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0; 3], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        let mut spawn = |z| {
            let (id, car, _) = spawn_model_actor(
                &mut session,
                scene,
                4,
                "Models/CrashTest.4ds",
                [0.0, 0.0, z],
                [0.0, 0.0, 1.0],
            );
            let bumper = find_test_child(&session.arena, car, b"Rectangle");
            let glass = find_test_child(&session.arena, car, b"Object4");
            session
                .arena
                .set_frame_property(bumper, Some(b"[DEFORM BUMPER]"))
                .unwrap();
            session
                .arena
                .set_frame_property(glass, Some(b"[DEFORM GLASS]"))
                .unwrap();
            (id, car)
        };
        let (a, car_a) = spawn(3.0);
        let (b, car_b) = spawn(18.0);
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        Road {
            fixture,
            session,
            player,
            player_frame,
            a,
            car_a,
            b,
            car_b,
        }
    }

    impl Road {
        fn interact(&mut self) -> GameTickReport {
            self.session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap()
        }
        fn crash(&mut self, health: f32, drop: f32) -> GameTickReport {
            let state = &mut self.session.gameplay_tick;
            state.combat.car_health = health;
            state.prev_car_speed_mps = drop;
            self.session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap()
        }
        fn advance(&mut self, mut ms: u32) {
            while ms > 0 {
                let step = ms.min(GAME_TICK_MAX_MS);
                self.session
                    .tick_gameplay(step, &GameplayInputState::default())
                    .unwrap();
                ms -= step;
            }
        }
        fn round_trip(&self) -> BinarySaveSnapshot {
            let snapshot = self.session.capture_binary_save_snapshot("", &[]);
            crate::binary_savegame::save_binary_slot(&self.fixture.0, 0, "Test", 1, &snapshot)
                .unwrap();
            let saved = crate::binary_savegame::load_binary_slot(&self.fixture.0, 0, 1).unwrap();
            assert_eq!(saved, snapshot);
            saved
        }
        fn finish(mut self) {
            self.session.release_gameplay_tick_host().unwrap();
            let result = self.session.discard_terminal();
            assert_eq!(result, Ok(()), "{:?}", self.session.discard_failure());
            assert_eq!(
                self.session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    #[test]
    fn bullet_filters_are_distinct_from_sight_and_melee_and_draw_once() {
        use crate::collision_queries::{
            COLF2_PLAYER_ONLY, COLF2_SEE_THROUGH, COLF2_SHOT_PASS, COLF2_SHOT_PASS_HALF,
        };
        use crate::mission_load_session::collision_response::filtered_wall;
        let mut road = road("shot-pass");
        let s = &mut road.session;
        let start = [0.0, 1.0, 1.0];
        let end = [0.0, 1.0, 9.0];
        let mut expected = crate::game_housekeeping::GameRandom::default();
        expected.seed(1);
        s.game_inline.seed_random(1);
        s.collision = filtered_wall(COLF2_PLAYER_ONLY | COLF2_SEE_THROUGH | COLF2_SHOT_PASS);
        assert!(s.first_attack_obstruction(&[], start, end, 0).is_some());
        assert!(pursuit::visible(&s.collision, start, end));
        assert!(s
            .first_shot_obstruction(&[], start, [0.0, 3.0, 1.0])
            .is_none());
        assert_eq!(s.game_inline.random_state(), expected.state());
        assert!(s.first_shot_obstruction(&[], start, end).is_none());
        expected.source().next_raw().unwrap();
        assert_eq!(s.game_inline.random_state(), expected.state());
        s.collision = filtered_wall(COLF2_SHOT_PASS_HALF);
        assert!(!pursuit::visible(&s.collision, start, end));
        let mut blocked = 0;
        for _ in 0..16 {
            let hit = s.first_shot_obstruction(&[], start, end).is_some();
            assert_eq!(hit, expected.source().next_raw().unwrap() & 8 != 0);
            assert_eq!(s.game_inline.random_state(), expected.state());
            blocked += usize::from(hit);
        }
        assert!((1..16).contains(&blocked));
        road.finish();
    }

    #[test]
    fn script_vehicle_explosion_only_throws_parts_from_the_local_car() {
        let mut r = road("vehicle-blast-parts");
        let s = &mut r.session;
        let direct_hood = find_test_child(&s.arena, r.car_a, b"HOOD");
        let local_hood = find_test_child(&s.arena, r.car_b, b"HOOD");
        for (car, net_direct) in [(r.a, true), (r.b, false)] {
            s.loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .state_mut_inner(car)
                .unwrap()
                .set_net_direct(net_direct);
            s.with_human_hit_state(|session, state, report| {
                session.script_car_explosion(state, report, car)
            })
            .unwrap();
            assert_eq!(s.take_script_blast_alert(), !net_direct);
        }
        assert_eq!(s.arena.links(direct_hood).unwrap().parent, Some(r.car_a));
        assert_ne!(s.arena.links(local_hood).unwrap().parent, Some(r.car_b));
        let mut events = Vec::new();
        s.tick_vehicle_damage(16, s.game_inline.player_pos(), &mut events)
            .unwrap();
        assert!(events.is_empty());
        assert_eq!(
            s.gameplay_tick.grenade_explosions.explosions[1].pos,
            s.arena.frame_world_position(r.car_b).unwrap()
        );
        assert_eq!(s.arena.links(direct_hood).unwrap().parent, Some(r.car_a));
        assert_ne!(s.arena.links(local_hood).unwrap().parent, Some(r.car_b));
        assert_eq!(s.gameplay_tick.grenade_explosions.explosions.len(), 2);
        r.finish();
    }

    #[test]
    fn milestone45_audio_bridge_plays_one_spatial_blast_at_the_car_and_releases_it() {
        use crate::session_vehicle_audio_bridge::{tests::make_pcm16_wav, GameplayAudioSlot};
        let mut road = road("m45-sound");
        road.fixture.write(
            "sounds/cardeath.wav",
            &make_pcm16_wav(44_100, &[1200; 4410]),
        );
        let installation = lhr_assets::Installation::open(&road.fixture.0).unwrap();
        let mut bridge = GameplayAudioBridge::default();
        assert_eq!(
            bridge.attach_authentic_sounds_from_installation(road.session.audio(), &installation),
            1
        );
        assert!(bridge.has_slot(GameplayAudioSlot::VehicleExplosion));
        bridge.set_volume_levels(0.0, 0.6);
        let input = AudioCueInput {
            player_pos: [5.0, 0.0, 0.0],
            master_volume: 0.5,
            ..AudioCueInput::default()
        };
        road.session.damage_vehicle(road.car_a, 100.0);
        road.advance(16);
        let before = sync_gameplay_audio(&mut road.session, &mut bridge, &input).unwrap();
        assert_eq!(before.vehicle_explosion_pos, None);
        let center = road.session.arena.frame_world_position(road.car_a).unwrap();
        road.advance(VEHICLE_ESCAPE_MS);
        let blast = sync_gameplay_audio(&mut road.session, &mut bridge, &input).unwrap();
        assert_eq!(blast.vehicle_explosion_pos, Some(center));
        let audio = road.session.audio();
        let handles = audio.sound_handles().unwrap();
        let sound = handles
            .iter()
            .find_map(|&id| {
                let sound = audio.sound(id).ok()?;
                sound
                    .source
                    .as_ref()?
                    .name
                    .ends_with("cardeath.wav")
                    .then_some(sound)
            })
            .unwrap();
        assert!(!sound.looping);
        assert_eq!(sound.position, center);
        assert_eq!(sound.volume, 0.3);
        // RuntimeAudio::sound returns an inspector clone that holds the
        // decoded PCM alive. Release it before checking session ownership.
        drop(sound);
        let mut samples = [0.0; 1024];
        audio.mix_stereo(44_100, &mut samples).unwrap();
        assert!(samples.iter().any(|s| s.abs() > 0.0001));
        let after = sync_gameplay_audio(&mut road.session, &mut bridge, &input).unwrap();
        assert_eq!(after.vehicle_explosion_pos, None);
        release_gameplay_audio_bridge(&mut road.session, &mut bridge).unwrap();
        assert_eq!(bridge.owned_sound_count(), 0);
        road.finish();
    }

    #[test]
    fn milestone45_wreck_only_darkens_its_own_draws_and_preserves_materials_on_reload() {
        use crate::scene_render::SceneSnapshotSequence;
        use lhr_render::RenderMaterial;
        let mut road = road("m45-soot");
        let first = find_test_child(&road.session.arena, road.car_a, b"BODY");
        let second = find_test_child(&road.session.arena, road.car_b, b"BODY");
        let mut seq = SceneSnapshotSequence::default();
        let mut colors = |session: &mut MissionLoadSession| {
            let snapshot = session.snapshot_loaded_scene([800, 600], &mut seq).unwrap();
            [first, second].map(|key| {
                let i = snapshot.draw_frames.iter().position(|&f| f == key).unwrap();
                match &snapshot.scene.meshes[i].material {
                    RenderMaterial::Original(m) => m.color,
                    RenderMaterial::OriginalNull { color, .. } => *color,
                    RenderMaterial::Legacy => panic!("missing fixture material"),
                }
            })
        };
        let pristine = colors(&mut road.session);
        let save = road.round_trip();
        road.session.damage_vehicle(road.car_a, 100.0);
        road.advance(16);
        road.advance(VEHICLE_ESCAPE_MS);
        let dead = |s: &MissionLoadSession, actor| {
            s.loader
                .as_ref()
                .unwrap()
                .content
                .actors
                .world
                .actor_dead(actor)
                .unwrap()
        };
        assert!(dead(&road.session, road.a));
        assert!(!dead(&road.session, road.b));
        let soot = colors(&mut road.session);
        assert_eq!(soot[1], pristine[1]);
        for i in 0..3 {
            assert!(soot[0][i] < pristine[0][i] * 0.2);
        }
        assert_eq!(soot[0][3], pristine[0][3]);
        assert_eq!(colors(&mut road.session), soot);
        road.session.apply_binary_save_snapshot(&save).unwrap();
        assert!(!dead(&road.session, road.a));
        assert_eq!(colors(&mut road.session), pristine);
        road.finish();
    }

    #[test]
    fn milestone45_driver_gets_full_five_seconds_and_one_lethal_blast_after_restore() {
        let mut road = road("m45-fuse");
        assert!(road.interact().in_car);
        let crash = road.crash(5.0, 11.0);
        let summary = GameplayTickSummary::from_report(&crash);
        let gs = &road.session.gameplay_tick;
        assert_eq!(gs.vehicle_fire_warning_ms(), Some(5_000));
        assert_eq!(gs.combat.player_health, 100);
        assert!(!gs.combat.game_over);
        assert!(gs.grenade_explosions.explosions.is_empty());
        assert_eq!(gs.vehicle_condition(road.car_b), VehicleCondition::Running);
        let world_fx = build_session_world_fx(&road.session, &summary, 1.0);
        assert!(world_fx.quads.iter().any(|q| q.kind == WorldFxKind::Flame));
        assert!(world_fx.quads.iter().any(|q| q.kind == WorldFxKind::Smoke));
        assert!(!build_session_dynamic_lights(&road.session, &summary, 1.0).is_empty());
        let stopped = road
            .session
            .tick_gameplay(
                83,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(stopped.car_speed_kmh, 0.0);
        assert_eq!(stopped.player_pos, crash.player_pos);
        road.advance(4_999 - 83);
        assert_eq!(
            road.session.gameplay_tick.vehicle_fire_warning_ms(),
            Some(1)
        );
        assert!(!road.session.gameplay_tick.combat.game_over);
        let save = road.round_trip();
        road.session.apply_binary_save_snapshot(&save).unwrap();
        assert_eq!(
            road.session.gameplay_tick.vehicle_fire_warning_ms(),
            Some(1)
        );
        road.advance(1);
        let gs = &road.session.gameplay_tick;
        assert!(gs.combat.game_over);
        assert_eq!(gs.combat.player_health, 0);
        assert_eq!(gs.vehicle_condition(road.car_a), VehicleCondition::Wreck);
        assert_eq!(gs.vehicle_fire_warning_ms(), None);
        assert_eq!(gs.grenade_explosions.explosions.len(), 1);
        assert!(road
            .session
            .take_vehicle_explosion_audio_trigger()
            .is_some());
        assert_eq!(road.session.take_vehicle_explosion_audio_trigger(), None);
        let wreck = road.round_trip();
        road.session.apply_binary_save_snapshot(&wreck).unwrap();
        road.advance(600);
        assert_eq!(
            road.session.gameplay_tick.vehicle_condition(road.car_a),
            VehicleCondition::Wreck
        );
        assert!(road
            .session
            .gameplay_tick
            .grenade_explosions
            .explosions
            .is_empty());
        assert_eq!(road.session.take_vehicle_explosion_audio_trigger(), None);

        road.session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    retry_game_over: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            road.session.gameplay_tick.vehicle_condition(road.car_a),
            VehicleCondition::Running
        );
        assert_eq!(road.session.gameplay_tick.vehicle_health(road.car_a), 100.0);
        assert_eq!(road.session.gameplay_tick.detached_vehicle_part_count(), 0);
        assert!(road.interact().in_car);
        road.finish();
    }

    #[test]
    fn milestone45_escaping_car_keeps_burning_and_nearby_targets_take_damage_once() {
        let mut road = road("m45-escape");
        assert!(road.interact().in_car);
        road.crash(2.0, 11.0);
        let exit = road.interact();
        assert!(!exit.in_car);
        assert!(road
            .session
            .gameplay_tick
            .vehicle_fire_warning_ms()
            .is_none());
        assert_eq!(road.session.gameplay_tick.vehicle_engine_fires().count(), 1);
        assert!(road
            .session
            .find_nearest_boardable_car(exit.player_pos)
            .is_none());
        let center = road.session.arena.frame_world_position(road.car_a).unwrap();
        for (id, distance) in [(31, 2.0), (32, 12.0)] {
            road.session
                .gameplay_tick
                .combat_targets
                .push(crate::combat_gameplay::CombatTarget {
                    id,
                    pos_xz: [center[0] + distance, center[2]],
                    radius_m: 0.5,
                    health: 100,
                });
        }
        road.advance(5_000 - 16);
        let gs = &road.session.gameplay_tick;
        let hp = gs.combat.player_health;
        assert!(hp > 0 && hp < 100);
        let target_hp = |gt: &GameplaySessionState, id| {
            gt.combat_targets
                .iter()
                .find(|t| t.id == id)
                .unwrap()
                .health
        };
        assert_eq!(target_hp(gs, 31), 60);
        assert_eq!(target_hp(gs, 32), 100);
        road.advance(5_500);
        let gs = &road.session.gameplay_tick;
        assert_eq!(gs.combat.player_health, hp);
        assert_eq!(target_hp(gs, 31), 60);
        assert!(gs.grenade_explosions.explosions.is_empty());
        assert!(road
            .session
            .find_nearest_boardable_car(exit.player_pos)
            .is_none());
        road.finish();
    }

    #[test]
    fn milestone45_crash_detaches_real_meshes_and_restores_pose_and_vertices() {
        let mut road = road("m45-panels");
        let body = find_test_child(&road.session.arena, road.car_a, b"BODY");
        let bumper = find_test_child(&road.session.arena, road.car_a, b"Rectangle");
        let rear = find_test_child(&road.session.arena, road.car_a, b"BUMPER_REAR");
        let hood = find_test_child(&road.session.arena, road.car_a, b"HOOD");
        let glass = find_test_child(&road.session.arena, road.car_a, b"Object4");
        let second_body = find_test_child(&road.session.arena, road.car_b, b"BODY");
        let parent = road.session.arena.links(bumper).unwrap().parent;
        let base = road.session.arena.graph.local_matrix(bumper).unwrap();
        let body_vertices = read_level_vertex_positions(&mut road.session, body);
        let other_vertices = read_level_vertex_positions(&mut road.session, second_body);
        assert!(road.interact().in_car);
        road.crash(100.0, 18.0);
        assert_eq!(road.session.gameplay_tick.detached_vehicle_part_count(), 3);
        assert_ne!(road.session.arena.links(bumper).unwrap().parent, parent);
        assert_ne!(road.session.arena.links(hood).unwrap().parent, parent);
        assert_eq!(road.session.arena.links(rear).unwrap().parent, parent);
        assert!(!road.session.arena.graph.frame_is_on(glass).unwrap());
        let before = road.session.arena.frame_world_position(bumper).unwrap();
        road.advance(160);
        let after = road.session.arena.frame_world_position(bumper).unwrap();
        assert!(after[1] > before[1]);
        assert!(road.session.arena.graph.frame_is_on(bumper).unwrap());
        assert_eq!(
            read_level_vertex_positions(&mut road.session, second_body),
            other_vertices
        );
        let deformed = read_level_vertex_positions(&mut road.session, body);
        assert_ne!(deformed, body_vertices);
        let snapshot = road.round_trip();
        road.session.apply_binary_save_snapshot(&snapshot).unwrap();
        assert!(!road.session.arena.graph.frame_is_on(bumper).unwrap());
        assert!(!road.session.arena.graph.frame_is_on(glass).unwrap());
        assert!(!road.session.take_glass_shatter_audio_trigger());
        let reloaded = read_level_vertex_positions(&mut road.session, body);
        for (a, b) in reloaded.iter().flatten().zip(deformed.iter().flatten()) {
            assert!((a - b).abs() < 0.001, "dent changed: {a} versus {b}");
        }
        road.session.release_gameplay_tick_host().unwrap();
        assert_eq!(road.session.arena.links(bumper).unwrap().parent, parent);
        assert_eq!(road.session.arena.graph.local_matrix(bumper).unwrap(), base);
        assert!(road.session.arena.graph.frame_is_on(bumper).unwrap());
        assert!(road.session.arena.graph.frame_is_on(glass).unwrap());
        assert_eq!(
            read_level_vertex_positions(&mut road.session, body),
            body_vertices
        );
        road.finish();
    }

    #[test]
    fn disabled_mission_car_blocks_the_road_without_pool_membership() {
        let mut r = road("wreck-unpooled");
        let s = &mut r.session;
        let root = s.arena.lookup_reference(r.car_b);
        let car = s.gameplay_tick.vehicle_damage.register(root);
        car.parked = Some(Vitals {
            health: 0.0,
            fuel: 0.0,
        });
        car.condition = VehicleCondition::Wreck;
        let save = r.round_trip();
        assert!(!matches!(
            save.extensions.vehicles[0].slot,
            BinaryVehicleSlot::Traffic(_)
        ));
        for load in [false, true] {
            let s = &mut r.session;
            if load {
                s.apply_binary_save_snapshot(&save).unwrap();
            }
            let hit = s.resolve_session_vehicle_move(
                [0.0, 0.0, 12.0],
                [0.0, 0.0, 15.0],
                0.0,
                18.0,
                r.a,
                r.car_a,
            );
            assert_eq!(hit.vehicle_contact.unwrap().frame, r.car_b);
            s.arena.set_frame_on(r.car_b, 0).unwrap();
            assert_eq!(s.parked_collision_cars().count(), 0);
            s.arena.set_frame_on(r.car_b, 1).unwrap();
        }
        r.finish();
    }

    #[test]
    fn restored_traffic_wreck_is_solid_in_a_fresh_pool_and_requires_the_same_model() {
        use crate::traffic_car_actor::TrafficCarElement;
        fn pooled(tag: &str) -> Road {
            let mut r = road(tag);
            r.session
                .arena
                .set_frame_name(r.car_b, Some(b"traffic_element"))
                .unwrap();
            r.session
                .traffic_car_statics
                .v_elems_external
                .push(TrafficCarElement {
                    frame: Some(r.car_b),
                    car: Some(r.b),
                    ..Default::default()
                });
            r
        }
        fn assert_wreck_blocks_road(
            s: &mut MissionLoadSession,
            actor: ActorReferenceId,
            car: FrameKey,
            wreck: FrameKey,
        ) {
            let hit = s.resolve_session_vehicle_move(
                [0.0, 0.0, 12.0],
                [0.0, 0.0, 15.0],
                0.0,
                18.0,
                actor,
                car,
            );
            assert!(hit.hit_traffic);
            assert_eq!(hit.vehicle_contact.unwrap().frame, wreck);
            assert_eq!(s.parked_collision_cars().count(), 1);
        }
        let mut source = pooled("wreck-source");
        source
            .session
            .gameplay_tick
            .city_tick
            .commandeered_traffic_cars
            .push((0, source.b, source.car_b));
        let root = source.session.arena.lookup_reference(source.car_b);
        let car = source.session.gameplay_tick.vehicle_damage.register(root);
        car.parked = Some(Vitals {
            health: 0.0,
            fuel: 0.0,
        });
        car.condition = VehicleCondition::Wreck;
        assert_wreck_blocks_road(&mut source.session, source.a, source.car_a, source.car_b);
        let save = source.round_trip();
        assert_eq!(
            save.extensions.vehicles[0].slot,
            BinaryVehicleSlot::Traffic(0)
        );
        assert!(!save.extensions.vehicles[0].model_name.is_empty());
        source.session.traffic_car_statics.v_elems_external.clear();
        source.finish();

        let mut fresh = pooled("wreck-restored");
        let s = &mut fresh.session;
        let mut different = save.clone();
        different.extensions.vehicles[0].model_name = b"other-model.4ds".to_vec();
        s.apply_binary_save_snapshot(&different).unwrap();
        assert_eq!(
            s.gameplay_tick.vehicle_condition(fresh.car_b),
            VehicleCondition::Running
        );
        assert_eq!(s.parked_collision_cars().count(), 0);
        s.apply_binary_save_snapshot(&save).unwrap();
        assert_eq!(
            s.gameplay_tick.vehicle_condition(fresh.car_b),
            VehicleCondition::Wreck
        );
        let obstacles: Vec<_> = s.parked_collision_cars().collect();
        assert_eq!(obstacles.len(), 1);
        assert_eq!(obstacles[0].frame, fresh.car_b);
        assert_eq!(obstacles[0].pos, save.extensions.vehicles[0].pos);
        assert_eq!(obstacles[0].speed_mps, 0.0);
        assert!(s.gameplay_tick.city_tick.traffic_cars.is_empty());
        assert_wreck_blocks_road(s, fresh.a, fresh.car_a, fresh.car_b);
        s.apply_binary_save_snapshot(&save).unwrap();
        assert_eq!(s.parked_collision_cars().count(), 1);
        s.traffic_car_statics.v_elems_external.clear();
        fresh.finish();
    }

    #[test]
    fn milestone45_health_fuel_and_fuse_follow_the_car_across_switch_and_load() {
        let mut road = road("m45-cars");
        assert!(road.interact().in_car);
        road.session.gameplay_tick.combat.car_fuel = 0.27;
        road.crash(100.0, 10.0);
        assert!(!road.interact().in_car);
        road.session
            .board_car_immediately(road.b, road.car_b, Some(road.player), road.player_frame)
            .unwrap();
        assert_eq!(road.session.gameplay_tick.combat.car_health, 100.0);
        assert_eq!(road.session.gameplay_tick.combat.car_fuel, DEFAULT_CAR_FUEL);
        road.crash(2.0, 11.0);
        let save = road.round_trip();
        assert!(!road.interact().in_car);
        road.session
            .board_car_immediately(road.a, road.car_a, Some(road.player), road.player_frame)
            .unwrap();
        assert_eq!(road.session.gameplay_tick.combat.car_health, 72.0);
        assert!((road.session.gameplay_tick.combat.car_fuel - 0.27).abs() < 0.001);
        assert!(road
            .session
            .gameplay_tick
            .vehicle_fire_warning_ms()
            .is_none());
        road.session.apply_binary_save_snapshot(&save).unwrap();
        assert_eq!(road.session.gameplay_tick.in_car, Some(road.b));
        assert_eq!(
            road.session.gameplay_tick.vehicle_fire_warning_ms(),
            Some(5_000)
        );
        assert_eq!(road.session.gameplay_tick.vehicle_health(road.car_a), 72.0);
        assert!(!road.interact().in_car);
        road.session
            .board_car_immediately(road.a, road.car_a, Some(road.player), road.player_frame)
            .unwrap();
        road.advance(5_000);
        assert_eq!(
            road.session.gameplay_tick.vehicle_condition(road.car_b),
            VehicleCondition::Wreck
        );
        assert_eq!(road.session.gameplay_tick.combat.player_health, 100);
        assert_eq!(road.session.gameplay_tick.combat.car_health, 72.0);
        road.finish();
    }

    #[test]
    fn impact_damages_the_reported_nontraffic_frame_and_ignores_unloaded_frames() {
        let mut road = road("m45-rival-impact");
        let s = &mut road.session;
        assert!(s.gameplay_tick.city_tick.traffic_cars.is_empty());
        let hit = VehicleContact {
            frame: road.car_b,
            point: [0.0, 0.6, 16.0],
            speed_loss_mps: 5.0,
        };
        s.damage_vehicle_at_impact(hit, 14.0).unwrap();
        assert_eq!(s.gameplay_tick.vehicle_health(road.car_a), 100.0);
        assert_eq!(s.gameplay_tick.vehicle_health(road.car_b), 84.0);
        // A simultaneous wall strike must not turn a scrape into car damage.
        s.damage_vehicle_at_impact(
            VehicleContact {
                speed_loss_mps: 0.0,
                ..hit
            },
            12.0,
        )
        .unwrap();
        assert_eq!(s.gameplay_tick.vehicle_health(road.car_b), 84.0);
        let frame = s.arena.create_dummy_frame().unwrap();
        s.arena.set_frame_on(frame, 1).unwrap();
        s.arena.release(frame).unwrap();
        s.damage_vehicle_at_impact(VehicleContact { frame, ..hit }, 20.0)
            .unwrap();
        assert!(s.gameplay_tick.vehicle_damage.vehicle(frame).is_none());
        assert!(s
            .first_shot_obstruction(&[frame], [0.0; 3], [0.0, 0.0, 20.0])
            .is_none());
        road.finish();
    }

    #[test]
    fn live_gunfire_stops_at_the_first_car_before_committing_a_lethal_hostile_hit() {
        use crate::combat_gameplay::HostileCombatant;

        let mut road = road("m45-shot-cover");
        let s = &mut road.session;
        let officer = HostileCombatant::new(72, [0.0, 0.0, 8.0], 10);
        assert!(s.gameplay_tick.hostile_ai.register_shooter(officer));
        let fire = |session: &mut MissionLoadSession| {
            session.gameplay_tick.combat.fire_cooldown_ms = 0;
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(1),
                        fire_weapon: true,
                        ..Default::default()
                    },
                )
                .unwrap()
        };
        let report = fire(s);
        assert_eq!(
            (
                report.shots_fired,
                report.hits_landed,
                report.enemies_defeated
            ),
            (1, 0, 0)
        );
        let gt = &s.gameplay_tick;
        assert_eq!(gt.weapons.active().loaded, 6);
        assert_eq!(gt.crosshair_hit_flash_ms, 0);
        assert_eq!(gt.hostile_ai.shooters()[0].health, officer.health);
        assert!(gt.combat_targets.iter().any(|t| {
            t.id == HOSTILE_AI_TARGET_ID_BASE + officer.id && t.health == officer.health
        }));
        assert_eq!(gt.vehicle_health(road.car_a), 88.0);
        assert_eq!(gt.vehicle_health(road.car_b), 100.0);
        let end = gt.ballistics_fx.tracers.last().unwrap().world_end.unwrap();
        assert!((end[2] - 1.05).abs() < 0.01, "{end:?}");
        assert!(!gt.ballistics_fx.sparks.is_empty());
        assert!(gt
            .ballistics_fx
            .sparks
            .iter()
            .all(|spark| spark.world_pos == Some(end)));

        let root = s.arena.lookup_reference(road.car_a);
        let wreck = s.gameplay_tick.vehicle_damage.register(root);
        wreck.condition = VehicleCondition::Wreck;
        wreck.parked.as_mut().unwrap().health = 0.0;
        let blocked = fire(s);
        assert_eq!((blocked.hits_landed, blocked.enemies_defeated), (0, 0));
        assert_eq!(
            s.gameplay_tick.hostile_ai.shooters()[0].health,
            officer.health
        );
        assert_eq!(
            s.gameplay_tick.vehicle_condition(road.car_a),
            VehicleCondition::Wreck
        );
        assert_eq!(s.gameplay_tick.vehicle_health(road.car_b), 100.0);

        // The target is now nearer than the second car. Only it can be hit.
        s.arena.set_frame_on(road.car_a, 0).unwrap();
        let clear = fire(s);
        assert_eq!((clear.hits_landed, clear.enemies_defeated), (1, 1));
        assert!(s.gameplay_tick.hostile_ai.shooters().is_empty());
        assert_eq!(s.gameplay_tick.vehicle_health(road.car_b), 100.0);
        let clear_end = s
            .gameplay_tick
            .ballistics_fx
            .tracers
            .last()
            .unwrap()
            .world_end
            .expect("clear shot must record tracer world_end");
        // Tactical AI may strafe slightly laterally across the preceding ticks,
        // so verify X remains within tactical strafe bounds while Z lands on z=8.0.
        assert!(
            clear_end[0].abs() < 0.20
                && (clear_end[2] - 8.0).abs() < 1e-2
                && (0.0..=crate::combat_gameplay::DEFAULT_TARGET_HEIGHT_M).contains(&clear_end[1]),
            "clear shot tracer must terminate on the officer's 3D body at z=8.0: {clear_end:?}"
        );
        road.finish();
    }

    #[test]
    fn hostile_round_hits_the_same_cover_as_its_tracer_without_player_damage() {
        use crate::combat_gameplay::HostileCombatant;

        let mut road = road("m45-return-fire-cover");
        let s = &mut road.session;
        let mut shooter = HostileCombatant::new(72, [0.0, 0.0, 8.0], 100);
        shooter.fire_timer_ms = 1;
        shooter.base_accuracy = 1.0;
        let ai = &mut s.gameplay_tick.hostile_ai;
        assert!(ai.register_shooter(shooter));
        ai.blood_splash_ms = 100;
        ai.blood_splash_screen_xy = [0.25, 0.75];
        let uncovered = ai.clone();
        s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
        let gt = &s.gameplay_tick;
        let tracer = gt.ballistics_fx.tracers.last().unwrap();
        assert!(tracer.is_enemy);
        let end = tracer.world_end.unwrap();
        assert!((end[2] - 4.95).abs() < 0.01, "{end:?}");
        assert!(gt
            .ballistics_fx
            .sparks
            .iter()
            .any(|spark| spark.world_pos == Some(end)));
        assert_eq!(gt.combat.player_health, 100);
        assert_eq!(gt.combat.damage_flash_ms, 0);
        assert_eq!(gt.hostile_ai.blood_splash_ms, 84);
        assert_eq!(gt.hostile_ai.blood_splash_screen_xy, [0.25, 0.75]);
        assert_eq!(
            gt.vehicle_health(road.car_a),
            100.0 - f32::from(shooter.weapon_damage)
        );
        assert_eq!(gt.vehicle_health(road.car_b), 100.0);

        // Repeat the same hit roll without the car.
        s.gameplay_tick.hostile_ai = uncovered;
        s.arena.set_frame_on(road.car_a, 0).unwrap();
        s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
        assert_eq!(
            s.gameplay_tick.combat.player_health,
            100 - i32::from(shooter.weapon_damage)
        );
        road.finish();
    }

    #[test]
    fn chapter_aim_assist_cannot_bypass_a_vehicle_when_the_center_ray_misses() {
        use crate::campaign_missions::ChapterPhase;

        let mut road = road("m45-chapter-cover");
        let s = &mut road.session;
        s.enable_synthetic_chapter_fallback("TUTORIAL", [0.0; 3], 0.0);
        let chapter = &mut s.gameplay_tick.campaign_chapter;
        chapter.enemy_count = 1;
        chapter.phase = ChapterPhase::EliminateHostiles;
        let enemy = &mut chapter.enemies[0];
        enemy.anchor_xz = [1.5, 8.0];
        enemy.pos_xz = enemy.anchor_xz;
        enemy.hp = 5.0;
        enemy.alive = true;
        let report = s
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            (
                report.shots_fired,
                report.hits_landed,
                report.enemies_defeated
            ),
            (1, 0, 0)
        );
        let chapter = &s.gameplay_tick.campaign_chapter;
        assert_eq!(chapter.enemies[0].hp, 5.0);
        assert_eq!(chapter.phase, ChapterPhase::EliminateHostiles);
        assert_eq!(s.gameplay_tick.vehicle_health(road.car_a), 88.0);
        let end = s
            .gameplay_tick
            .ballistics_fx
            .tracers
            .last()
            .unwrap()
            .world_end
            .unwrap();
        assert!(end[0] > 0.2 && (end[2] - 1.05).abs() < 0.01, "{end:?}");
        road.finish();
    }

    #[test]
    fn milestone45_clipped_gunfire_hits_first_vehicle_and_blast_starts_a_new_fuse() {
        let mut road = road("m45-shot");
        let cars = [road.car_b, road.car_a];
        let shot = |session: &mut MissionLoadSession, end_z| {
            let start = [0.0, 0.65, 0.0];
            let hit = session.first_shot_obstruction(&cars, start, [0.0, 0.65, end_z])?;
            let frame = hit.vehicle?;
            session
                .damage_vehicle_on_shot(frame, start, hit.point, 12.0)
                .unwrap();
            Some(frame.root())
        };
        assert_eq!(shot(&mut road.session, 0.25), None);
        assert_eq!(shot(&mut road.session, 28.0), Some(road.car_a));
        assert!(road.session.gameplay_tick.vehicle_health(road.car_a) < 100.0);
        assert_eq!(road.session.gameplay_tick.vehicle_health(road.car_b), 100.0);
        let mut events = vec![ExplosionEvent {
            pos: [0.0, 0.0, 3.0],
            radius: 5.0,
            power: 150.0,
            is_fire: false,
        }];
        road.session
            .tick_vehicle_damage(83, [0.0; 3], &mut events)
            .unwrap();
        assert_eq!(
            road.session.gameplay_tick.vehicle_condition(road.car_a),
            VehicleCondition::Burning {
                remaining_ms: 5_000
            }
        );
        road.session
            .tick_vehicle_damage(83, [0.0; 3], &mut events)
            .unwrap();
        assert_eq!(
            road.session.gameplay_tick.vehicle_condition(road.car_a),
            VehicleCondition::Burning {
                remaining_ms: 4_917
            }
        );
        assert!(!road.session.gameplay_tick.vehicle_disabled(road.car_b));
        road.finish();
    }

    #[test]
    fn milestone45_braking_and_cornering_move_the_body_over_grounded_wheels() {
        let mut road = road("m45-springs");
        assert!(road.interact().in_car);
        let front = find_test_child(&road.session.arena, road.car_a, b"WHL0");
        let rear = find_test_child(&road.session.arena, road.car_a, b"WHR1");
        let rest = road.session.arena.frame_local_position(front).unwrap();
        road.session.gameplay_tick.car_speed_mps = 14.0;
        road.session.gameplay_tick.vehicle_drive.speed_mps = 14.0;
        for _ in 0..15 {
            road.session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        backward: 1.0,
                        right: 0.8,
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        let drive = &road.session.gameplay_tick.vehicle_drive;
        assert!(drive.body_pitch_rad < -0.01);
        assert!(drive.body_roll_rad > 0.01);
        let front_y = road.session.arena.frame_world_position(front).unwrap()[1];
        let rear_y = road.session.arena.frame_world_position(rear).unwrap()[1];
        assert!(
            (front_y - rear_y).abs() < 0.04,
            "front={front_y} rear={rear_y}"
        );
        assert_ne!(
            road.session.arena.frame_local_position(front).unwrap(),
            rest
        );
        assert_eq!(road.session.gameplay_tick.combat.car_health, 100.0);
        assert!(!road.interact().in_car);
        assert_eq!(
            road.session.arena.frame_local_position(front).unwrap(),
            rest
        );
        let chassis = road.session.arena.world_matrix(road.car_a).unwrap();
        assert!(chassis.elements[1].abs() < 0.001 && chassis.elements[9].abs() < 0.001);
        road.finish();
    }

    #[test]
    fn m61c_extended_dropout_parts_classify_door_light_mirror_wing_and_license_plate() {
        let road = road("m61c-dropout-parts");
        let mut s = road.session;
        let cases: &[(&[u8], Option<PartKind>)] = &[
            (b"door_lf", Some(PartKind::Door)),
            (b"dvere_p", Some(PartKind::Door)),
            (b"mirror_l", Some(PartKind::Mirror)),
            (b"zrcatko_r", Some(PartKind::Mirror)),
            (b"wing_lf", Some(PartKind::Wing)),
            (b"blatnik_p", Some(PartKind::Wing)),
            (b"spz_front", Some(PartKind::LicensePlate)),
            (b"plate_rear", Some(PartKind::LicensePlate)),
            (b"headlight_l", Some(PartKind::Light)),
            (b"svetlo_p", Some(PartKind::Light)),
            (b"headlight_billboard", None),
        ];
        for &(name, expected) in cases {
            let f = s.arena.create_dummy_frame().unwrap();
            s.arena.set_frame_name(f, Some(name)).unwrap();
            assert_eq!(
                s.part_kind(f),
                expected,
                "frame {:?} should classify as {expected:?}",
                std::str::from_utf8(name)
            );
            s.arena.release(f).unwrap();
        }
        s.release_gameplay_tick_host().unwrap();
        s.discard_terminal().unwrap();
        assert_eq!(s.owned_counts().unwrap(), MissionOwnedCounts::default());
    }

    #[test]
    fn phase1_live_wiring_dropout_phthing_hit_collision_and_fade_transition() {
        let mut road = road("p1-dropout-phthing");
        assert!(road.interact().in_car);
        road.crash(100.0, 18.0);
        assert_eq!(road.session.gameplay_tick.detached_vehicle_part_count(), 3);
        assert!(road
            .session
            .gameplay_tick
            .vehicle_damage
            .detached
            .iter()
            .all(
                |part| part.dropout.base.frame == Some(part.frame.identity())
                    && !part.dropout.fading
                    && part.dropout.base.act_state != FX_ACTSTATE_NONE
            ));

        // Drive an explosion impulse into the detached parts through DropOutActor::hit -> PhThing::hit.
        let sample_pos = road.session.gameplay_tick.vehicle_damage.detached[0]
            .pos
            .to_array();
        let vel_before = road.session.gameplay_tick.vehicle_damage.detached[0].velocity;
        road.session
            .apply_explosion_impulses_to_detached_parts(ExplosionEvent {
                pos: [sample_pos[0], sample_pos[1] - 0.5, sample_pos[2] - 1.0],
                radius: 10.0,
                power: 50.0,
                is_fire: false,
            });
        let vel_after = road.session.gameplay_tick.vehicle_damage.detached[0].velocity;
        assert_ne!(vel_after, vel_before);

        // Force ground contact and verify PhThing::collision_count bounces the part cleanly.
        {
            let part = &mut road.session.gameplay_tick.vehicle_damage.detached[0];
            part.pos.y = part.ground_y + 0.08;
            part.velocity = Vec3::new(3.0, -5.0, 0.0);
        }
        road.session.tick_detached_parts(16);
        let bounced = &road.session.gameplay_tick.vehicle_damage.detached[0];
        assert!(
            bounced.velocity.y > 0.7,
            "expected rebound: {:?}",
            bounced.velocity
        );

        // Advance past DEBRIS_LIFETIME_MS and verify DropOutActor transitions to fading + ACTSTATE_NONE.
        road.session.tick_detached_parts(DEBRIS_LIFETIME_MS);
        assert!(road
            .session
            .gameplay_tick
            .vehicle_damage
            .detached
            .iter()
            .all(|part| part.dropout.fading && part.dropout.base.act_state == FX_ACTSTATE_NONE));
        road.finish();
    }

    #[test]
    fn phase1_live_wiring_crash_obj_smoke_trail_box_new_and_airplane_bridges() {
        use lhr_decomp_parity::vc6_airplane_physics_parity::{
            AIRPLANE_SMOKE_DAMAGED, AIRPLANE_SMOKE_DESTROYED,
        };

        let mut road = road("p1-crash-smoke-box-plane");
        let car_center = road.session.arena.frame_world_position(road.car_a).unwrap();

        // Register a live BoxNewActor prop and a live ParityAirplane near car_a.
        let mut box_prop = BoxNewActor::new(9001);
        box_prop.base.pos = FxVec3::new(car_center[0] + 1.5, car_center[1], car_center[2]);
        assert!(!box_prop.hit);
        road.session
            .gameplay_tick
            .vehicle_damage
            .box_props
            .push(box_prop);

        let mut plane = ParityAirplane::new(9002);
        plane.actor.frame = Some(9002);
        plane.max_energy = 100.0;
        let mut plane_world = AirplaneSessionWorld::new(
            [car_center[0] + 2.0, car_center[1], car_center[2]],
            [0.0, 0.0, 1.0],
            PARITY_OPTION_HIGH,
            1,
        );
        plane.game_init(&mut plane_world);
        plane.actor.pos = ParityVec3::new(car_center[0] + 2.0, car_center[1], car_center[2]);
        plane.actor.dir = ParityVec3::UNIT_Z;
        plane.rot = ParityQuat::from_dir(ParityVec3::UNIT_Z, 0.0);
        road.session
            .gameplay_tick
            .vehicle_damage
            .airplanes
            .push(plane);

        // Burn car_a down to wreck so CrashObj::ai triggers the 10m/50 blast and spawns SmokeTrailActors.
        road.session.damage_vehicle(road.car_a, 100.0);
        road.advance(16);
        assert!(road.session.gameplay_tick.vehicle_damage.crash_obj_count >= 1);
        road.advance(VEHICLE_ESCAPE_MS);

        assert_eq!(
            road.session.gameplay_tick.vehicle_condition(road.car_a),
            VehicleCondition::Wreck
        );
        assert!(
            !road
                .session
                .gameplay_tick
                .vehicle_damage
                .smoke_trails
                .is_empty(),
            "vehicle blast should launch live SmokeTrailActor instances"
        );
        assert!(
            road.session.gameplay_tick.vehicle_damage.box_props[0].hit,
            "vehicle blast should invoke BoxNewActor::hit"
        );

        // Verify ParityAirplane::hit damaged the closer (left) engine via get_engines_pos + update_particles.
        let plane_after = &road.session.gameplay_tick.vehicle_damage.airplanes[0];
        assert!(
            plane_after.engine_energy_left < 100.0,
            "blast to the left of the airplane must damage the left engine"
        );
        assert_eq!(plane_after.engine_energy_right, 100.0);

        // A second strong blast near the left engine drives it to zero and AIRPLANE_SMOKE_DESTROYED.
        road.session
            .apply_explosion_to_parity_airplanes(ExplosionEvent {
                pos: [car_center[0] - 1.0, car_center[1], car_center[2] + 4.0],
                radius: 12.0,
                power: 200.0,
                is_fire: false,
            });
        let plane_destroyed = &road.session.gameplay_tick.vehicle_damage.airplanes[0];
        assert_eq!(plane_destroyed.engine_energy_left, 0.0);
        assert!(matches!(
            plane_destroyed.smoke_state_left,
            AIRPLANE_SMOKE_DAMAGED | AIRPLANE_SMOKE_DESTROYED
        ));
        assert_eq!(plane_destroyed.smoke_state_left, AIRPLANE_SMOKE_DESTROYED);

        // Verify SmokeTrailActor::ai settles and removes finished trails cleanly over time.
        road.advance(5_000);
        assert!(road
            .session
            .gameplay_tick
            .vehicle_damage
            .smoke_trails
            .is_empty());
        road.finish();
    }
}
