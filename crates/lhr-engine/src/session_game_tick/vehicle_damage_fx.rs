//! Vehicle crash handling, body mesh deformation, wheel punctures, and glass shattering.
#![forbid(unsafe_code)]

use super::*;
use lhr_decomp_parity::game_rail_glass_veh as glass_debris_parity;
use lhr_decomp_parity::vc6_vehicle_car_parity as car_parity;
use lhr_decomp_parity::vehicle_effects_sounds as veh_fx_parity;

/// Cracked glass diffuse/alpha map names and flags (`VE_BreakageGlass` / `C_railway`).
const CRACKED_GLASS_DIFFUSE: &str = "2ft19r.bmp";
const CRACKED_GLASS_ALPHA: &str = "2ft19r+.bmp";
const CRACKED_GLASS_TEXTURE_FLAGS: u32 = 4;
/// Number of small initial glass chips emitted on Stage 1 crack before full shatter.
const GLASS_CRACK_CHIP_COUNT: usize = 4;
/// Speed drop threshold above which a severe crash shatters glass immediately
/// instead of cracking it first (`6.5 < speed_drop <= 12.5` cracks first).
const SEVERE_CRASH_GLASS_SHATTER_SPEED_DROP: f32 = 12.5;
/// Canonical local wheel offsets (`FL`, `FR`, `RL`, `RR`) used for `C_Vehicle::TyreBreakSnd`.
const WHEEL_SLOT_LOCAL_OFFSETS: [[f32; 3]; 4] = [
    [-0.80, 0.35, 1.35],
    [0.80, 0.35, 1.35],
    [-0.80, 0.35, -1.35],
    [0.80, 0.35, -1.35],
];

#[inline]
fn car_vec3(v: [f32; 3]) -> car_parity::Vec3 {
    car_parity::Vec3::new(v[0], v[1], v[2])
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DebrisParityRequest {
    pos: [f32; 3],
    count: i32,
    size: f32,
    speed: f32,
    time: f32,
}

#[derive(Debug, Default)]
struct LiveCrashParityHost {
    other_car_mass: f32,
    other_car_vel: car_parity::Vec3,
    camera_pos: car_parity::Vec3,
    debris_requests: Vec<DebrisParityRequest>,
    flash_requests: Vec<car_parity::FlashInit>,
    scratches: Vec<(car_parity::ActorId, car_parity::FrameId)>,
    scratches_deleted: Vec<car_parity::ActorId>,
    fire_holes_cleared: Vec<car_parity::FrameId>,
    water_splash_triggered: bool,
    crash_models_created: usize,
    control_signals_destroyed: usize,
}

impl car_parity::CarWorldHost for LiveCrashParityHost {
    fn set_brake(&mut self, _value: f32) {}
    fn set_steer(&mut self, _value: f32) {}
    fn set_power(&mut self, _value: f32, _auto_clutch: bool) {}
    fn set_engine_on(&mut self, _on: bool, _immediate: bool) {}
    fn lock_vehicle(&mut self, _lock: bool) {}
    fn vehicle_tick(&mut self, _time: u32) {}
    fn external_impuls(
        &mut self,
        _impulse: car_parity::Vec3,
        _pos: car_parity::Vec3,
        _mode: i32,
        _axis_mask: car_parity::Vec3,
    ) {
    }
    fn external_force(
        &mut self,
        _force: car_parity::Vec3,
        _pos: car_parity::Vec3,
        _mode: i32,
        _axis_mask: car_parity::Vec3,
    ) {
    }
    fn do_collision(
        &mut self,
        _other_actor: car_parity::ActorId,
        _restitution: f32,
        _v1: car_parity::Vec3,
        _v2: car_parity::Vec3,
        _v3: car_parity::Vec3,
        _f: f32,
    ) {
    }
    fn deform(
        &mut self,
        _pos: car_parity::Vec3,
        _dir: car_parity::Vec3,
        _radius: f32,
        _force: f32,
        _flags: u32,
        _pos_impuls: Option<car_parity::Vec3>,
    ) {
    }
    fn deform_glass(&mut self, _zone_index: usize, _dir: car_parity::Vec3) {}
    fn tyre_break_snd(&mut self, _wheel_index: usize) {}
    fn update_important_variables(&mut self) {}
    fn prepare_drop_out(
        &mut self,
        _car_id: car_parity::ActorId,
        _zone_index: usize,
        _velocity: car_parity::Vec3,
        _impulse: Option<car_parity::Vec3>,
    ) {
    }
    fn prepare_drop_out_wheel(
        &mut self,
        _car_id: car_parity::ActorId,
        _wheel_index: usize,
        _velocity: car_parity::Vec3,
        _impulse: Option<car_parity::Vec3>,
    ) {
    }
    fn rand_u32(&mut self) -> u32 {
        0
    }
    fn set_active_car_dropouts(&mut self, _car_id: car_parity::ActorId, _recording: bool) {}
    fn test_col_hierarchy(
        &mut self,
        _dir: car_parity::Vec3,
        _origin: car_parity::Vec3,
        _root: car_parity::FrameId,
    ) -> Option<car_parity::FrameId> {
        None
    }
    fn get_frame_actor(&self, _frm: car_parity::FrameId) -> Option<car_parity::ActorId> {
        None
    }
    fn get_frame_type(&self, _frm: car_parity::FrameId) -> u32 {
        car_parity::FRAME_VISUAL
    }
    fn get_frame_parent(&self, _frm: car_parity::FrameId) -> Option<car_parity::FrameId> {
        None
    }
    fn get_frame_world_pos(&self, _frm: car_parity::FrameId) -> car_parity::Vec3 {
        car_parity::Vec3::ZERO
    }
    fn get_frame_world_matrix(&self, _frm: car_parity::FrameId) -> Option<car_parity::Mat4> {
        None
    }
    fn get_frame_pos(&self, _frm: car_parity::FrameId) -> car_parity::Vec3 {
        car_parity::Vec3::ZERO
    }
    fn set_frame_pos_and_update(&mut self, _frm: car_parity::FrameId, _pos: car_parity::Vec3) {}
    fn active_camera_world_pos(&self) -> car_parity::Vec3 {
        self.camera_pos
    }
    fn forward_actor_hit(
        &mut self,
        _target: car_parity::ActorId,
        _hit_type: i32,
        _v1: car_parity::Vec3,
        _v2: car_parity::Vec3,
        _v3: car_parity::Vec3,
        _f: f32,
        _attacker: Option<car_parity::ActorId>,
        _part: u32,
        _frm: Option<car_parity::FrameId>,
    ) {
    }
    fn actor_collision(
        &mut self,
        _target: car_parity::ActorId,
        _car_id: car_parity::ActorId,
        _v1: car_parity::Vec3,
        _v2: car_parity::Vec3,
        _v3: car_parity::Vec3,
        _f: f32,
        _frm: Option<car_parity::FrameId>,
    ) {
    }
    fn get_actor_type(&self, _actor: car_parity::ActorId) -> i32 {
        car_parity::ACTOR_CAR
    }
    fn get_actor_speed(&self, _actor: car_parity::ActorId) -> car_parity::Vec3 {
        car_parity::Vec3::ZERO
    }
    fn get_car_velocity(&self, _car: car_parity::ActorId) -> car_parity::Vec3 {
        self.other_car_vel
    }
    fn is_car_traffic(&self, _car: car_parity::ActorId) -> bool {
        false
    }
    fn get_human_property(&self, _human: car_parity::ActorId, _prop: i32) -> f32 {
        100.0
    }
    fn get_r_vel_mass_j(
        &self,
        _actor: car_parity::ActorId,
        _point: car_parity::Vec3,
        _axis: car_parity::Vec3,
    ) -> car_parity::RigidBodyColParams {
        car_parity::RigidBodyColParams {
            rel: car_parity::Vec3::ZERO,
            point_vel: self.other_car_vel,
            mass: self.other_car_mass,
            rot_response: car_parity::Vec3::ZERO,
        }
    }
    fn shvestky_active(&self) -> bool {
        false
    }
    fn shvestky_car_illegal_path(&mut self, _car_id: car_parity::ActorId) {}
    fn shvestky_car_collision(
        &mut self,
        _car_id: car_parity::ActorId,
        _coll_id: car_parity::CollId,
        _speed: f32,
    ) {
    }
    fn traffic_dostal_jsem_ranu_kachlou(
        &mut self,
        _car_id: car_parity::ActorId,
        _hit_frame: car_parity::FrameId,
    ) {
    }
    fn traffic_co_delas_ty_curaku(
        &mut self,
        _car_id: car_parity::ActorId,
        _attacker: Option<car_parity::ActorId>,
        _val: f32,
    ) {
    }
    fn traffic_co_delas_ty_curaku1(
        &mut self,
        _car_id: car_parity::ActorId,
        _attacker: Option<car_parity::ActorId>,
        _val: f32,
    ) {
    }
    fn material_body_particle(&self, _material: u8) -> i32 {
        -1
    }
    fn generate_debris(
        &mut self,
        pos: car_parity::Vec3,
        count: i32,
        size: f32,
        speed: f32,
        time: f32,
        _dir: Option<car_parity::Vec3>,
    ) {
        if count > 0 {
            self.debris_requests.push(DebrisParityRequest {
                pos: [pos.x, pos.y, pos.z],
                count,
                size,
                speed,
                time,
            });
        }
    }
    fn generate_flash(&mut self, init: &car_parity::FlashInit) {
        self.flash_requests.push(*init);
    }
    fn scratch_add(
        &mut self,
        car_id: car_parity::ActorId,
        frm: car_parity::FrameId,
        _flags: u32,
        _v1: car_parity::Vec3,
        _v2: car_parity::Vec3,
    ) {
        self.scratches.push((car_id, frm));
    }
    fn scratch_delete_from_car(&mut self, car_id: car_parity::ActorId) {
        self.scratches_deleted.push(car_id);
    }
    fn clear_frame_from_fire_hole(&mut self, frm: car_parity::FrameId) {
        self.fire_holes_cleared.push(frm);
    }
    fn create_crash_model(
        &mut self,
        _frm: Option<car_parity::FrameId>,
        _dir: car_parity::Vec3,
        _vel: car_parity::Vec3,
        _scale: f32,
    ) {
        self.crash_models_created = self.crash_models_created.saturating_add(1);
    }
    fn options_particles(&self) -> i32 {
        car_parity::OPTION_HIGH
    }
    fn options_game_sounds(&self) -> i32 {
        car_parity::OPTION_HIGH
    }
    fn create_particle(
        &mut self,
        effect: i32,
        _pos: car_parity::Vec3,
        _dir: car_parity::Vec3,
        _variant: i32,
        _frm: Option<car_parity::FrameId>,
    ) {
        if effect == car_parity::PARTICLE_WATER_SPLASH {
            self.water_splash_triggered = true;
        }
    }
    fn set_game_failed(&mut self, _failed: bool) {}
    fn wfall_player(&mut self) {}
    fn play_water_splash_sound(&mut self, _pos: car_parity::Vec3, _sound_id: u32) {
        self.water_splash_triggered = true;
    }
    fn irenka_zapichame_si(
        &mut self,
        _irenka_id: car_parity::ActorId,
        _p0: car_parity::Vec3,
        _p1: car_parity::Vec3,
    ) -> bool {
        false
    }
    fn destroy_control_signal(
        &mut self,
        _coll_id: car_parity::CollId,
        _pos: car_parity::Vec3,
        _from: car_parity::Vec3,
        _vel: car_parity::Vec3,
        _driver: Option<car_parity::ActorId>,
    ) {
        self.control_signals_destroyed = self.control_signals_destroyed.saturating_add(1);
    }
}

struct CrashParityInput {
    car_actor_id: u32,
    car_frame_id: u32,
    car_pos: [f32; 3],
    car_velocity: [f32; 3],
    car_forward: [f32; 3],
    car_right: [f32; 3],
    car_speed_mps: f32,
    car_health: f32,
    speed_drop: f32,
    world_impact: [f32; 3],
    world_inward: [f32; 3],
    world_outward: [f32; 3],
    other_car_actor_id: Option<u32>,
    surface_material: u8,
    coll_flags: u32,
    candidate_wheel_slot: usize,
    punctured_wheels: [bool; 4],
    driven_by_player: bool,
    inside_view: bool,
    crash_seed: u32,
    camera_pos: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
struct CrashParityOutcome {
    col_info: Option<car_parity::ActorColInfoResult>,
    body_collision_accepted: bool,
    wheel_collision_accepted: bool,
    hit_front: bool,
    hit_rear: bool,
    water_splash_triggered: bool,
    crash_models_created: usize,
    control_signals_destroyed: usize,
    flash_init: Option<car_parity::FlashInit>,
    debris_request: Option<DebrisParityRequest>,
    crash_audio_tier: Option<usize>,
    crash_audio_intensity: f32,
    engine_stalled: bool,
    motor_damage_applied: bool,
}

fn evaluate_vehicle_crash_parity(input: &CrashParityInput) -> CrashParityOutcome {
    let safe_drop = if input.speed_drop.is_finite() {
        input.speed_drop.max(0.0)
    } else {
        0.0
    };
    let mut car = car_parity::CarCore {
        actor_id: car_parity::ActorId(input.car_actor_id),
        frame: car_parity::FrameId(input.car_frame_id),
        model_frame: car_parity::FrameId(input.car_frame_id),
        world_pos: car_vec3(input.car_pos),
        velocity: car_vec3(input.car_velocity),
        model_dir: car_vec3(input.car_forward),
        model_right: car_vec3(input.car_right),
        model_up: car_parity::Vec3::new(0.0, 1.0, 0.0),
        speed: input.car_speed_mps.abs().max(safe_drop),
        car_energy: input.car_health.clamp(0.0, 100.0),
        driven_by_player: input.driven_by_player,
        wheels: (0..4)
            .map(|slot| car_parity::CarWheel {
                frame: car_parity::FrameId(input.car_frame_id.wrapping_add(slot as u32 + 1)),
                parent: car_parity::FrameId(input.car_frame_id),
                flags: if input.punctured_wheels[slot] {
                    car_parity::WHEELF_PUNCTURED
                } else {
                    0
                },
                ..car_parity::CarWheel::default()
            })
            .collect(),
        ..car_parity::CarCore::default()
    };

    let (coll_hdr, other_actor_opt) = if let Some(other_id) = input.other_car_actor_id {
        let actor = car_parity::ActorId(other_id);
        (
            car_parity::CollisionHeader {
                id: car_parity::CollId(other_id.max(1)),
                flags: input.coll_flags | car_parity::COLLHF_DYNAMIC,
                material: input.surface_material,
                frame: Some(car_parity::FrameId(other_id)),
                owner: Some(actor),
                owner_type: Some(car_parity::ACTOR_CAR),
                owner_vehicle_flags: 0,
            },
            Some(actor),
        )
    } else {
        (
            car_parity::CollisionHeader {
                id: car_parity::CollId(1),
                flags: input.coll_flags,
                material: input.surface_material,
                frame: None,
                owner: None,
                owner_type: None,
                owner_vehicle_flags: 0,
            },
            None,
        )
    };

    let mut host = LiveCrashParityHost {
        other_car_mass: 1400.0,
        other_car_vel: car_parity::Vec3::ZERO,
        camera_pos: car_vec3(input.camera_pos),
        ..LiveCrashParityHost::default()
    };

    let impact_v3 = car_vec3(input.world_impact);
    let inward_v3 = car_vec3(input.world_inward);
    let outward_v3 = car_vec3(input.world_outward);

    let col_info = car_parity::CarCore::actor_col_info(&coll_hdr, impact_v3, inward_v3, &host);
    let body_collision_accepted = car
        .collision_filter_body(&coll_hdr, impact_v3, outward_v3, &mut host)
        .is_some();
    let wheel_collision_accepted = car
        .collision_filter_wheel(&coll_hdr, input.candidate_wheel_slot.min(3))
        .is_some();

    let impulse = inward_v3 * (car.mass * safe_drop);
    let rel_vel = if car.velocity.magnitude() > 0.01 {
        car.velocity
    } else {
        car_parity::Vec3::new(
            -input.world_inward[0] * safe_drop,
            0.0,
            -input.world_inward[2] * safe_drop,
        )
    };
    car.was_collision(
        impulse,
        outward_v3,
        impact_v3,
        safe_drop,
        rel_vel,
        other_actor_opt,
        Some(&coll_hdr),
        false,
        &mut host,
    );

    let mut veh_fx = veh_fx_parity::VehicleEffectsSounds::new();
    veh_fx.inside_sounds = input.inside_view;
    veh_fx.sound_volume = (safe_drop / 12.0).clamp(0.2, 1.0);
    veh_fx.rng_state = input.crash_seed.max(1);
    for tier in 0..4 {
        veh_fx.crash_snd_1_a[tier] = Some(veh_fx_parity::SoundChannel::new("crash_in_1"));
        veh_fx.crash_snd_2_a[tier] = Some(veh_fx_parity::SoundChannel::new("crash_in_2"));
        veh_fx.crash_snd_1_b[tier] = Some(veh_fx_parity::SoundChannel::new("crash_out_1"));
        veh_fx.crash_snd_2_b[tier] = Some(veh_fx_parity::SoundChannel::new("crash_out_2"));
    }
    veh_fx.crash_snd(safe_drop, false);
    veh_fx.damage_vehicle(safe_drop);

    let (bank_1, bank_2) = if input.inside_view {
        (&veh_fx.crash_snd_1_a, &veh_fx.crash_snd_2_a)
    } else {
        (&veh_fx.crash_snd_1_b, &veh_fx.crash_snd_2_b)
    };
    let crash_audio_tier = (0..4).find(|&tier| {
        bank_1[tier]
            .as_ref()
            .is_some_and(veh_fx_parity::SoundChannel::is_playing)
            || bank_2[tier]
                .as_ref()
                .is_some_and(veh_fx_parity::SoundChannel::is_playing)
    });
    let tier_floor = match crash_audio_tier {
        Some(0) => 0.25,
        Some(1) => 0.50,
        Some(2) => 0.80,
        Some(_) => 1.0,
        None => 0.20,
    };
    let crash_audio_intensity = ((safe_drop / 12.0).clamp(0.2, 1.0)).max(tier_floor);

    CrashParityOutcome {
        col_info,
        body_collision_accepted,
        wheel_collision_accepted,
        hit_front: car.hit_front,
        hit_rear: car.hit_rear,
        water_splash_triggered: host.water_splash_triggered,
        crash_models_created: host.crash_models_created,
        control_signals_destroyed: host.control_signals_destroyed,
        flash_init: host.flash_requests.first().copied(),
        debris_request: host.debris_requests.first().copied(),
        crash_audio_tier,
        crash_audio_intensity,
        engine_stalled: veh_fx.engine_stalled,
        motor_damage_applied: (veh_fx.damage_flags & veh_fx_parity::VEHDAMAGEF_MOTOR) != 0,
    }
}

fn record_deform_vehicle_part_parity(
    car_actor_id: u32,
    part_frame: FrameKey,
    impact: [f32; 3],
    inward: [f32; 3],
) -> usize {
    let car = car_parity::CarCore {
        actor_id: car_parity::ActorId(car_actor_id),
        frame: car_parity::FrameId(part_frame.0),
        ..car_parity::CarCore::default()
    };
    let mut host = LiveCrashParityHost::default();
    car.deform_vehicle_part(
        car_parity::FrameId(part_frame.0),
        u32::from(car_parity::DEFZONE_BODY),
        car_vec3(impact),
        car_vec3(inward),
        true,
        &mut host,
    );
    host.scratches.len()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RepairParityOutcome {
    scratches_cleared: usize,
    fire_holes_cleared: usize,
}

fn run_vehicle_repair_parity(car_actor_id: u32, car_frame: FrameKey) -> RepairParityOutcome {
    let car = car_parity::CarCore {
        actor_id: car_parity::ActorId(car_actor_id),
        frame: car_parity::FrameId(car_frame.0),
        ..car_parity::CarCore::default()
    };
    let mut host = LiveCrashParityHost::default();
    car.vehicle_repair(&mut host);
    RepairParityOutcome {
        scratches_cleared: host.scratches_deleted.len(),
        fire_holes_cleared: host.fire_holes_cleared.len(),
    }
}

fn convert_car_flash_init(
    world_impact: [f32; 3],
    world_outward: [f32; 3],
    car_fi: &car_parity::FlashInit,
) -> glass_debris_parity::FlashInit {
    let blended_dir = sanitize_direction([
        world_outward[0] + car_fi.dir.x * 0.35,
        (world_outward[1] + car_fi.dir.y * 0.5).max(0.25),
        world_outward[2] + car_fi.dir.z * 0.35,
    ]);
    glass_debris_parity::FlashInit {
        count: car_fi.count.clamp(7, MAX_IMPACT_SPARKS as i32),
        pos: glass_debris_parity::Vec3::new(world_impact[0], world_impact[1], world_impact[2]),
        drift: car_fi
            .drift
            .map(|d| glass_debris_parity::Vec3::new(d.x, d.y, d.z)),
        dir: glass_debris_parity::Vec3::new(blended_dir[0], blended_dir[1], blended_dir[2]),
        dir_spread: car_fi.dir_spread,
        pos_spread: 0.0,
        speed_min: car_fi.speed_min.max(2.5),
        speed_max: car_fi.speed_max.max(car_fi.speed_min + 2.0),
        time_min: car_fi.time_min.max(0.12),
        time_max: car_fi.time_max.max(car_fi.time_min + 0.08),
    }
}

fn sample_crash_debris_burst_parity(
    req: &DebrisParityRequest,
    seed: u32,
) -> Vec<glass_debris_parity::DebrisPiece> {
    let mut rng = glass_debris_parity::MsvcRng::new(seed.max(1));
    let mut scene = glass_debris_parity::SceneStore::new();
    let mut debris_sys = glass_debris_parity::DebrisSystem::default();
    debris_sys.generate_debris(
        glass_debris_parity::Vec3::new(req.pos[0], req.pos[1], req.pos[2]),
        req.count,
        req.size,
        req.speed,
        req.time,
        None,
        &mut scene,
        &mut rng,
    );
    debris_sys.debris
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TyreBreakCueParityOutcome {
    played: bool,
    wheel_local_pos: [f32; 3],
    volume: f32,
}

fn evaluate_tyre_break_audio_parity(slot: usize, inside_view: bool) -> TyreBreakCueParityOutcome {
    let mut veh_fx = veh_fx_parity::VehicleEffectsSounds::new();
    veh_fx.sounds_enabled = true;
    veh_fx.inside_sounds = inside_view;
    veh_fx.sound_volume = 1.0;
    veh_fx.tyre_break_snd_a = Some(veh_fx_parity::SoundChannel::new("tyre_break_in"));
    veh_fx.tyre_break_snd_b = Some(veh_fx_parity::SoundChannel::new("tyre_break_out"));
    veh_fx.wheels = WHEEL_SLOT_LOCAL_OFFSETS
        .iter()
        .map(|&p| veh_fx_parity::WheelState {
            pos: veh_fx_parity::Vec3::new(p[0], p[1], p[2]),
            ..veh_fx_parity::WheelState::default()
        })
        .collect();
    veh_fx.tyre_break_snd(slot.min(3));
    let active = if inside_view {
        veh_fx.tyre_break_snd_a.as_ref()
    } else {
        veh_fx.tyre_break_snd_b.as_ref()
    };
    match active {
        Some(snd) => TyreBreakCueParityOutcome {
            played: snd.is_playing(),
            wheel_local_pos: [snd.pos.x, snd.pos.y, snd.pos.z],
            volume: snd.volume,
        },
        None => TyreBreakCueParityOutcome {
            played: false,
            wheel_local_pos: [0.0; 3],
            volume: 0.0,
        },
    }
}

fn on_parity_glass_break_cb(
    ctx: &mut veh_fx_parity::VehicleCallbackContext,
    zone: i32,
    dir: veh_fx_parity::Vec3,
    sound: Option<&str>,
) {
    ctx.broken_glass.push(veh_fx_parity::BreakGlassEvent {
        zone,
        dir,
        sound_name: sound.map(str::to_string),
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GlassBreakParityOutcome {
    should_crack: bool,
    should_shatter: bool,
    sound_cue: Option<String>,
}

fn evaluate_glass_break_parity(
    already_cracked: bool,
    force_shatter: bool,
    inside_view: bool,
    burst_dir: [f32; 3],
) -> GlassBreakParityOutcome {
    let dir = sanitize_direction(burst_dir);
    let mut veh_fx = veh_fx_parity::VehicleEffectsSounds::new();
    veh_fx.inside_sounds = inside_view;
    veh_fx.glass_break_sound_a = "glass_break_in".to_string();
    veh_fx.glass_break_sound_b = "glass_break_out".to_string();
    veh_fx.set_callback_bg(Some(on_parity_glass_break_cb));
    veh_fx.deform_zones.push(veh_fx_parity::DeformZone {
        frame: veh_fx_parity::FrameNode::new(1),
        mesh: Some(veh_fx_parity::MeshObject {
            lods: vec![veh_fx_parity::MeshLod {
                vertices: vec![veh_fx_parity::Vec3::ZERO],
                fgroup0_material: Some(veh_fx_parity::MaterialHandle {
                    id: 1,
                    texture_name: "glass".to_string(),
                    ref_count: 1,
                }),
                ..veh_fx_parity::MeshLod::default()
            }],
            ..veh_fx_parity::MeshObject::default()
        }),
        material: None,
        zone_type: veh_fx_parity::DEFZONE_GLASS,
        flags: 0,
        full_force: 100.0,
        min_force: 1.0,
        max_energy: 100.0,
        break_energy: 60.0,
        energy: if already_cracked { 40.0 } else { 100.0 },
        absorb_pct: 0.0,
        max_deform_x: 0.5,
        max_deform_y: 0.5,
        max_deform_z: 0.5,
    });
    let _ = veh_fx.prepare_deform_zone();
    let force = if force_shatter { 120.0 } else { 55.0 };
    veh_fx.deform(
        veh_fx_parity::Vec3::ZERO,
        veh_fx_parity::Vec3::new(dir[0], dir[1], dir[2]),
        1.0,
        force,
        veh_fx_parity::DEFORMF_FORCE,
        None,
    );
    let hidden = veh_fx
        .deform_zones
        .first()
        .is_some_and(|z| (z.flags & veh_fx_parity::DEFZONEF_HIDDEN) != 0);
    let should_shatter = hidden || !veh_fx.callback_ctx.broken_glass.is_empty();
    let should_crack = !should_shatter
        && veh_fx
            .deform_zones
            .first()
            .is_some_and(|z| z.energy < z.break_energy);
    let sound_cue = veh_fx
        .callback_ctx
        .broken_glass
        .first()
        .and_then(|ev| ev.sound_name.clone());
    GlassBreakParityOutcome {
        should_crack,
        should_shatter,
        sound_cue,
    }
}

impl MissionLoadSession {
    /// Consume the one-shot glass-shatter audio trigger set when a vehicle
    /// windshield/window or scene glass frame shatters from a heavy crash or gunfire.
    pub fn take_glass_shatter_audio_trigger(&mut self) -> bool {
        std::mem::take(&mut self.gameplay_tick.pending_glass_shatter_sfx)
    }

    pub(super) fn handle_vehicle_crash(
        &mut self,
        car_frame: FrameKey,
        speed_drop: f32,
        coll_res: Option<super::super::VehicleCollisionResolution>,
    ) {
        let intensity = (speed_drop / 12.0).clamp(0.15, 1.0);
        self.gameplay_tick.crash_audio_intensity = self
            .gameplay_tick
            .crash_audio_intensity
            .max((speed_drop / 12.0).clamp(0.2, 1.0));
        let yaw = self.gameplay_tick.player_yaw;
        let (sin_y, cos_y) = yaw.sin_cos();
        let fwd_xz = [sin_y, cos_y];
        let right_xz = [cos_y, -sin_y];
        let car_pos = self
            .arena
            .frame_world_position(car_frame)
            .unwrap_or_else(|_| self.game_inline.player_pos());
        let reversing = self.gameplay_tick.car_gear < 0 || self.gameplay_tick.car_speed_mps < -0.25;

        let (car_local_impact, car_local_inward, world_impact, world_inward, has_explicit_hit) =
            if let Some(normal_xz) = coll_res.and_then(|c| c.impact_normal_xz) {
                let w_in = sanitize_direction([normal_xz[0], 0.0, normal_xz[1]]);
                let loc_x = normal_xz[0] * right_xz[0] + normal_xz[1] * right_xz[1];
                let loc_z = normal_xz[0] * fwd_xz[0] + normal_xz[1] * fwd_xz[1];
                let l_in = sanitize_direction([loc_x, 0.0, loc_z]);
                let has_pt = coll_res
                    .and_then(|c| c.impact_point)
                    .is_some_and(|p| p.iter().all(|v| v.is_finite()));
                let w_pt = coll_res.and_then(|c| c.impact_point).unwrap_or_else(|| {
                    let reach = (l_in[2].abs() * 1.95 + l_in[0].abs() * 0.85).max(0.85);
                    flush_vec3([
                        car_pos[0] - w_in[0] * reach,
                        car_pos[1] + 0.55,
                        car_pos[2] - w_in[2] * reach,
                    ])
                });
                let l_pt = self
                    .arena
                    .world_matrix(car_frame)
                    .map(|m| world_point_to_matrix_local(&m, w_pt))
                    .unwrap_or([
                        flush_pc24(-l_in[0] * 0.85),
                        0.55,
                        flush_pc24(-l_in[2] * 1.95),
                    ]);
                (l_pt, l_in, w_pt, w_in, has_pt)
            } else if reversing {
                let l_pt = [0.0, 0.55, -1.95];
                let l_in = [0.0, 0.0, 1.0];
                let w_in = sanitize_direction([fwd_xz[0], 0.0, fwd_xz[1]]);
                let w_pt = flush_vec3([
                    car_pos[0] - fwd_xz[0] * 1.95,
                    car_pos[1] + 0.55,
                    car_pos[2] - fwd_xz[1] * 1.95,
                ]);
                (l_pt, l_in, w_pt, w_in, false)
            } else {
                let l_pt = [0.0, 0.55, 1.95];
                let l_in = [0.0, 0.0, -1.0];
                let w_in = sanitize_direction([-fwd_xz[0], 0.0, -fwd_xz[1]]);
                let w_pt = flush_vec3([
                    car_pos[0] + fwd_xz[0] * 1.95,
                    car_pos[1] + 0.55,
                    car_pos[2] + fwd_xz[1] * 1.95,
                ]);
                (l_pt, l_in, w_pt, w_in, false)
            };

        // 1. VC6 `C_car` crash parity evaluation (`Actor_Col_Info`, `Collision_Filter_Body`,
        //    `Collision_Filter_Wheel`, `Was_Collision`) + `C_Vehicle` crash audio/damage cues
        //    (`CrashSnd`, `DamageVehicle`).
        let world_outward = sanitize_direction([-world_inward[0], 0.25, -world_inward[2]]);
        let crash_seed = (self.gameplay_tick.tick_count as u32).wrapping_add(1);
        let car_actor = self.hit_car_actor(car_frame).ok().flatten();
        let car_pw = self.gameplay_tick.punctured_wheels_for_car(car_frame);
        let base_flat_slot = if car_local_impact[0] > 0.08 || car_local_inward[0] < -0.15 {
            1 // FR
        } else if car_local_impact[0] < -0.08 || car_local_inward[0] > 0.15 || !car_pw[0] {
            0 // FL
        } else {
            1 // FR
        };
        let other_car_actor_id = coll_res.and_then(|c| {
            c.vehicle_contact
                .map(|vc| vc.frame.0)
                .or_else(|| c.hit_traffic.then_some(u32::MAX - 1))
        });
        let surface_material = if coll_res
            .is_some_and(|c| c.hit_curb && !c.hit_wall && !c.hit_traffic && c.vehicle_contact.is_none())
        {
            car_parity::MAT_SIDEWALK as u8
        } else {
            0
        };
        let signed_speed = self.gameplay_tick.car_speed_mps;
        let car_velocity = flush_vec3([fwd_xz[0] * signed_speed, 0.0, fwd_xz[1] * signed_speed]);
        let inside_view = self.gameplay_tick.camera_distance_mode == 2;
        let parity_outcome = evaluate_vehicle_crash_parity(&CrashParityInput {
            car_actor_id: car_actor.map_or(car_frame.0, |a| a.identity()),
            car_frame_id: car_frame.0,
            car_pos,
            car_velocity,
            car_forward: [fwd_xz[0], 0.0, fwd_xz[1]],
            car_right: [right_xz[0], 0.0, right_xz[1]],
            car_speed_mps: signed_speed,
            car_health: self.gameplay_tick.combat.car_health,
            speed_drop,
            world_impact,
            world_inward,
            world_outward,
            other_car_actor_id,
            surface_material,
            coll_flags: 0,
            candidate_wheel_slot: base_flat_slot,
            punctured_wheels: car_pw,
            driven_by_player: self.gameplay_tick.in_car == car_actor,
            inside_view,
            crash_seed,
            camera_pos: self.game_inline.player_pos(),
        });
        if parity_outcome.crash_audio_tier.is_some()
            || parity_outcome.water_splash_triggered
            || parity_outcome.crash_models_created > 0
            || parity_outcome.control_signals_destroyed > 0
        {
            self.gameplay_tick.crash_audio_intensity = self
                .gameplay_tick
                .crash_audio_intensity
                .max(parity_outcome.crash_audio_intensity);
        }
        if parity_outcome.engine_stalled && parity_outcome.motor_damage_applied {
            self.gameplay_tick.engine_smoke_alpha =
                self.gameplay_tick.engine_smoke_alpha.max(0.55);
        }
        let restitution_scale = parity_outcome
            .col_info
            .map_or(1.0, |info| info.f2.abs().clamp(1.0, 1.3));

        // 2. Real 3D car body vertex deformation + VC6 `C_Debris::GenerateFlash` sparks.
        //    Prefer ported `vehicle_damage::vehicle_do_damage` (`SessionVehicleDamageBackend`)
        //    with pre-Lock pristine vertex backup when the car has live deform zones;
        //    fall back cleanly to `deform_car_body_meshes` for synthetic test cars.
        let native_outcome = if parity_outcome.body_collision_accepted {
            if let (Some(actor), Some(loader)) = (car_actor, self.loader.as_mut()) {
                if let Ok((car, services)) = loader.content.actors.world.car_and_services_mut(actor)
                {
                    let radius = (0.70 + intensity * 0.75).clamp(0.70, 1.45);
                    let strength = (speed_drop * 180.0).clamp(150.0, 4500.0);
                    crate::session_vehicle_native_sim::apply_native_vehicle_damage(
                        car,
                        services,
                        &mut self.arena,
                        Some(self.installation.as_ref()),
                        &mut self.gameplay_tick.vehicle_deform_backup,
                        world_impact,
                        world_inward,
                        radius,
                        strength,
                        crash_seed,
                    )
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let mut glass_handled_by_native = false;
        let mut parts_handled_by_native = false;
        if let Some(outcome) = native_outcome {
            if outcome.vertices_modified {
                let _ = self.arena.publish_runtime_buffers();
                let _ = record_deform_vehicle_part_parity(
                    car_actor.map_or(car_frame.0, |a| a.identity()),
                    car_frame,
                    world_impact,
                    world_inward,
                );
                self.record_vehicle_dent(
                    car_frame,
                    crate::binary_savegame::BinaryVehicleDent {
                        local_point: car_local_impact,
                        local_inward: car_local_inward,
                        intensity,
                        seed: crash_seed,
                    },
                );
            }
            if !outcome.glass_breaks.is_empty() {
                let force_shatter = speed_drop > SEVERE_CRASH_GLASS_SHATTER_SPEED_DROP;
                self.shatter_car_windshield_or_nearest_glass(
                    car_frame,
                    world_impact,
                    world_outward,
                    force_shatter,
                );
                glass_handled_by_native = true;
            }
            if !outcome.part_detaches.is_empty() {
                self.detach_crash_parts(car_frame, world_impact, speed_drop.max(10.0));
                parts_handled_by_native = true;
            }
            for wheel_detach in &outcome.wheel_detaches {
                self.puncture_vehicle_wheel(car_frame, (wheel_detach.wheel_index as usize).min(3));
            }
            if outcome.engine_smoke_triggered {
                self.gameplay_tick.engine_smoke_alpha =
                    self.gameplay_tick.engine_smoke_alpha.max(0.55);
            }
        } else if parity_outcome.body_collision_accepted {
            self.deform_car_body_meshes(
                car_frame,
                car_local_impact,
                car_local_inward,
                world_impact,
                world_inward,
                has_explicit_hit,
                intensity,
                None,
            );
        }

        let debris_boost = parity_outcome
            .debris_request
            .as_ref()
            .and_then(|req| {
                sample_crash_debris_burst_parity(req, crash_seed)
                    .first()
                    .map(|p| p.velocity.magnitude())
            })
            .filter(|v| v.is_finite() && *v > 0.1)
            .map_or(1.0, |speed| (speed / 6.0).clamp(0.85, 1.35));
        if let Some(car_fi) = parity_outcome.flash_init {
            let flash_init = convert_car_flash_init(world_impact, world_outward, &car_fi);
            self.emit_crash_metal_sparks_from_flash_init(
                world_impact,
                &flash_init,
                restitution_scale * debris_boost,
            );
        } else {
            self.emit_crash_metal_sparks(world_impact, world_outward, 7);
        }

        // 3. Heavy crash tire puncture (`speed_drop > 9.5` or `car_health < 35.0`),
        //    gated by VC6 `C_car::Collision_Filter_Wheel`.
        if parity_outcome.wheel_collision_accepted
            && (speed_drop > 9.5 || self.gameplay_tick.combat.car_health < 35.0)
        {
            let flat_slot =
                if parity_outcome.hit_rear && !parity_outcome.hit_front && car_pw[0] && car_pw[1] {
                    if !car_pw[2] {
                        2 // RL
                    } else {
                        3 // RR
                    }
                } else {
                    base_flat_slot
                };
            self.puncture_vehicle_wheel(car_frame, flat_slot);
        }

        // 4. Heavy crash windshield / nearest intact glass frame damage (`speed_drop > 6.5`):
        // moderate crash (`6.5 < speed_drop <= 12.5`) cracks first; severe crash
        // (`speed_drop > 12.5`) shatters immediately (`force_shatter = true`).
        if !glass_handled_by_native && parity_outcome.body_collision_accepted && speed_drop > 6.5 {
            let force_shatter = speed_drop > SEVERE_CRASH_GLASS_SHATTER_SPEED_DROP;
            self.shatter_car_windshield_or_nearest_glass(
                car_frame,
                world_impact,
                world_outward,
                force_shatter,
            );
        }
        if !parts_handled_by_native && parity_outcome.body_collision_accepted {
            self.detach_crash_parts(car_frame, world_impact, speed_drop);
        }
    }

    pub(super) fn deform_car_body_meshes(
        &mut self,
        car_frame: FrameKey,
        car_local_impact: [f32; 3],
        car_local_inward: [f32; 3],
        world_impact: [f32; 3],
        world_inward: [f32; 3],
        has_explicit_hit_point: bool,
        intensity: f32,
        saved_seed: Option<u32>,
    ) {
        let radius = (0.70 + intensity * 0.75).clamp(0.70, 1.45);
        let mut body_meshes: Vec<FrameKey> = Vec::new();
        let player = self.resolve_gameplay_player_frame(self.resolve_gameplay_player_actor());
        let mut stack: Vec<FrameKey> = vec![car_frame];
        let mut visited = 0usize;
        while let Some(key) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            let name = actor_frame_name(&self.arena, key);
            if key != car_frame
                && (Some(key) == player || is_wheel_frame_name(name) || self.is_vehicle_glass(key))
            {
                continue;
            }
            if self
                .arena
                .state(key)
                .is_ok_and(|st| st.kind == FrameKind::Mesh)
            {
                body_meshes.push(key);
            }
            if let Ok(links) = self.arena.links(key) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
        }
        if body_meshes.is_empty() {
            return;
        }

        // Pre-resolve `(mesh_frame, level_key, num_vertices, mesh_world_matrix)` so we
        // can lock/deform cleanly without overlapping arena borrows.
        let mut targets: Vec<(
            FrameKey,
            MeshLevelKey,
            usize,
            crate::native_transform::SMatrix,
        )> = Vec::new();
        let mut seen_levels: Vec<MeshLevelKey> = Vec::new();
        for mesh_frame in body_meshes {
            let Some(object) = self.arena.frame_object_resources(mesh_frame).ok().flatten() else {
                continue;
            };
            let level_info = {
                let Some(res) = self.arena.loaded_visual_resources() else {
                    break;
                };
                let Ok(obj) = res.objects().object(object) else {
                    continue;
                };
                let Some(mesh_key) = obj.mesh else {
                    continue;
                };
                let Ok(mesh_obj) = res.objects().managed().resources().mesh_object(mesh_key) else {
                    continue;
                };
                let Some(level_key) = mesh_obj.levels[0] else {
                    continue;
                };
                let Ok(level) = res.objects().managed().resources().mesh_level(level_key) else {
                    continue;
                };
                // Never dent a level owned by a different instance too.
                if level.num_vertices == 0
                    || mesh_obj.references > 1
                    || level.references.saturating_sub(level.external_references()) > 1
                {
                    continue;
                }
                Some((level_key, level.num_vertices as usize))
            };
            let Some((level_key, num_vertices)) = level_info else {
                continue;
            };
            if seen_levels.contains(&level_key) {
                continue;
            }
            seen_levels.push(level_key);
            let Ok(world_mat) = self.arena.world_matrix(mesh_frame) else {
                continue;
            };
            targets.push((mesh_frame, level_key, num_vertices, world_mat));
        }
        if targets.is_empty() {
            return;
        }

        let car_world = self.arena.world_matrix(car_frame).ok();
        let Some(res) = self.arena.loaded_visual_resources_mut() else {
            return;
        };

        // Ensure pristine vertex backups exist for every target level and compute an
        // aggregate car-local AABB when no explicit static/traffic contact point exists.
        let mut car_min = [f32::INFINITY; 3];
        let mut car_max = [f32::NEG_INFINITY; 3];
        let mut locked_any = false;
        for &(_mesh_frame, level_key, num_vertices, ref mesh_world) in &targets {
            if !res.game_lock_level_vertices(level_key, 0).unwrap_or(false) {
                continue;
            }
            locked_any = true;
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            let orig_verts =
                self.gameplay_tick
                    .vehicle_deform_backup
                    .get_or_insert_with(level_key, || {
                        let mut snap = Vec::with_capacity(num_vertices);
                        for i in 0..num_vertices {
                            let pos = res
                                .game_vertex_position_normal(window, i)
                                .map(|[p, _]| p)
                                .unwrap_or([0.0, 0.0, 0.0]);
                            snap.push(pos);
                        }
                        snap
                    });
            if !has_explicit_hit_point {
                for &v in orig_verts.iter() {
                    let w = mesh_world.transform_point(v);
                    let cl = car_world
                        .as_ref()
                        .map(|cm| world_point_to_matrix_local(cm, w))
                        .unwrap_or(v);
                    for a in 0..3 {
                        if cl[a].is_finite() {
                            if cl[a] < car_min[a] {
                                car_min[a] = cl[a];
                            }
                            if cl[a] > car_max[a] {
                                car_max[a] = cl[a];
                            }
                        }
                    }
                }
            }
        }

        // Resolve the effective world impact point (clamping to the car body's real
        // extent when no explicit static/traffic contact point was reported).
        let effective_world_impact = if !has_explicit_hit_point
            && car_min.iter().all(|v| v.is_finite())
            && car_max.iter().all(|v| v.is_finite())
        {
            let mid = [
                (car_min[0] + car_max[0]) * 0.5,
                (car_min[1] + car_max[1]) * 0.5,
                (car_min[2] + car_max[2]) * 0.5,
            ];
            let local_pt = if car_local_inward[2] < -0.5 {
                [mid[0], mid[1], car_max[2]]
            } else if car_local_inward[2] > 0.5 {
                [mid[0], mid[1], car_min[2]]
            } else if car_local_inward[0] < -0.5 {
                [car_max[0], mid[1], mid[2]]
            } else if car_local_inward[0] > 0.5 {
                [car_min[0], mid[1], mid[2]]
            } else {
                car_local_impact
            };
            car_world
                .as_ref()
                .map(|cm| cm.transform_point(local_pt))
                .unwrap_or(world_impact)
        } else {
            world_impact
        };

        let crash_salt =
            saved_seed.unwrap_or_else(|| (self.gameplay_tick.tick_count as u32).wrapping_add(1));
        let mut deformed_part_frames: Vec<FrameKey> = Vec::new();
        for &(mesh_frame, level_key, num_vertices, ref mesh_world) in &targets {
            let Some(orig_verts) = self.gameplay_tick.vehicle_deform_backup.get(level_key) else {
                continue;
            };
            if orig_verts.len() < num_vertices {
                continue;
            }
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            let local_impact = world_point_to_matrix_local(mesh_world, effective_world_impact);
            let local_inward = world_dir_to_matrix_local(mesh_world, world_inward);
            let mut modified_mesh = false;

            for (i, &orig) in orig_verts.iter().take(num_vertices).enumerate() {
                let Ok([cur, _]) = res.game_vertex_position_normal(window, i) else {
                    continue;
                };
                let dx = cur[0] - local_impact[0];
                let dy = cur[1] - local_impact[1];
                let dz = cur[2] - local_impact[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if !dist.is_finite() || dist >= radius {
                    continue;
                }
                modified_mesh = true;
                let t = (1.0 - dist / radius).clamp(0.0, 1.0);
                let falloff = t * t;
                let base_push = (0.07 + intensity * 0.16) * falloff;
                let crease_scale = 1.0 + 0.25 * deform_hash_signed(i, crash_salt);
                let push = base_push * crease_scale;
                let jitter_amp = 0.025 * intensity * falloff;
                let cand = [
                    cur[0]
                        + local_inward[0] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(1)) * jitter_amp,
                    cur[1]
                        + local_inward[1] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(2)) * jitter_amp,
                    cur[2]
                        + local_inward[2] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(3)) * jitter_amp,
                ];
                let ox = cand[0] - orig[0];
                let oy = cand[1] - orig[1];
                let oz = cand[2] - orig[2];
                let total_disp = (ox * ox + oy * oy + oz * oz).sqrt();
                let next = if total_disp.is_finite() && total_disp > VEHICLE_DEFORM_MAX_DISP_M {
                    let s = VEHICLE_DEFORM_MAX_DISP_M / total_disp;
                    [
                        flush_pc24(orig[0] + ox * s),
                        flush_pc24(orig[1] + oy * s),
                        flush_pc24(orig[2] + oz * s),
                    ]
                } else {
                    flush_vec3(cand)
                };
                let _ = res.game_write_vertex_word(window, i, 0, next[0]);
                let _ = res.game_write_vertex_word(window, i, 1, next[1]);
                let _ = res.game_write_vertex_word(window, i, 2, next[2]);
            }
            if modified_mesh {
                deformed_part_frames.push(mesh_frame);
            }
        }

        if locked_any {
            let _ = res.game_unlock_frame_buffers();
            if saved_seed.is_none() {
                for part_frame in deformed_part_frames {
                    let _ = record_deform_vehicle_part_parity(
                        car_frame.0,
                        part_frame,
                        effective_world_impact,
                        world_inward,
                    );
                }
                if let Some(matrix) = car_world {
                    self.record_vehicle_dent(
                        car_frame,
                        crate::binary_savegame::BinaryVehicleDent {
                            local_point: world_point_to_matrix_local(
                                &matrix,
                                effective_world_impact,
                            ),
                            local_inward: world_dir_to_matrix_local(&matrix, world_inward),
                            intensity,
                            seed: crash_salt,
                        },
                    );
                }
            }
        }
    }

    pub(super) fn emit_crash_metal_sparks(
        &mut self,
        world_point: [f32; 3],
        world_outward: [f32; 3],
        count: usize,
    ) {
        if !world_point.iter().all(|v| v.is_finite()) || count == 0 {
            return;
        }
        let out = sanitize_direction(world_outward);
        let init = glass_debris_parity::FlashInit {
            count: count.min(MAX_IMPACT_SPARKS) as i32,
            pos: glass_debris_parity::Vec3::new(world_point[0], world_point[1], world_point[2]),
            drift: None,
            dir: glass_debris_parity::Vec3::new(out[0], out[1], out[2]),
            dir_spread: 0.85,
            pos_spread: 0.0,
            speed_min: 3.5,
            speed_max: 6.5,
            time_min: 0.24,
            time_max: 0.42,
        };
        self.emit_crash_metal_sparks_from_flash_init(world_point, &init, 1.0);
    }

    fn emit_crash_metal_sparks_from_flash_init(
        &mut self,
        world_point: [f32; 3],
        init: &glass_debris_parity::FlashInit,
        speed_scale: f32,
    ) {
        if !world_point.iter().all(|v| v.is_finite()) || init.count <= 0 {
            return;
        }
        let seed_base = (self.gameplay_tick.tick_count as u32)
            .wrapping_mul(17)
            .wrapping_add(17);
        let mut rng = glass_debris_parity::MsvcRng::new(seed_base);
        let mut debris_sys = glass_debris_parity::DebrisSystem::default();
        debris_sys.generate_flash(init, &mut rng);

        let scale = if speed_scale.is_finite() {
            speed_scale.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let origin = flush_vec3(world_point);
        for flash in &debris_sys.flashes {
            let vel = flush_vec3([
                flash.head_speed.x * scale,
                (flash.head_speed.y * scale).max(0.8),
                flash.head_speed.z * scale,
            ]);
            let life_ms = ((flash.life_time * 1000.0).round() as u32).clamp(120, 600);
            let sparks = &mut self.gameplay_tick.ballistics_fx.sparks;
            while sparks.len() >= MAX_IMPACT_SPARKS {
                sparks.remove(0);
            }
            sparks.push(ImpactSpark {
                x_norm: 0.5,
                y_norm: 0.5,
                vx_norm: flush_pc24((vel[0] * 0.05).clamp(-0.35, 0.35)),
                vy_norm: flush_pc24((-0.12 - vel[1].abs() * 0.04).clamp(-0.40, -0.08)),
                age_ms: 0,
                life_ms,
                world_pos: Some(origin),
                world_vel: Some(vel),
            });
        }
    }

    pub(super) fn restore_vehicle_deform_backups(&mut self) {
        let mut backups = std::mem::take(&mut self.gameplay_tick.vehicle_deform_backup);
        if backups.is_empty() {
            return;
        }
        let repaired_actor = self.tracked_vehicle_actor();
        let repaired_frame = repaired_actor
            .and_then(|actor| self.resolve_live_actor_frame(actor))
            .unwrap_or(FrameKey(0));
        let repair_parity = run_vehicle_repair_parity(
            repaired_actor.map_or(repaired_frame.0, |a| a.identity()),
            repaired_frame,
        );
        let _ = (
            repair_parity.scratches_cleared,
            repair_parity.fire_holes_cleared,
        );
        let Some(res) = self.arena.loaded_visual_resources_mut() else {
            return;
        };
        let mut locked_any = false;
        for (level_key, orig_positions) in backups.drain_all() {
            if !res.game_lock_level_vertices(level_key, 0).unwrap_or(false) {
                continue;
            }
            locked_any = true;
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            for (i, pos) in orig_positions.into_iter().enumerate() {
                let _ = res.game_write_vertex_word(window, i, 0, pos[0]);
                let _ = res.game_write_vertex_word(window, i, 1, pos[1]);
                let _ = res.game_write_vertex_word(window, i, 2, pos[2]);
            }
        }
        if locked_any {
            let _ = res.game_unlock_frame_buffers();
        }
    }

    pub(super) fn tuck_punctured_wheel_frame(&mut self, wheel: FrameKey) {
        if self.arena.frame(wheel).is_err() {
            return;
        }
        let orig_local = if let Some(&(_, saved)) = self
            .gameplay_tick
            .saved_wheel_local_positions
            .iter()
            .find(|&&(f, _)| f == wheel)
        {
            saved
        } else {
            let cur = self.resting_wheel_position(wheel).unwrap_or_default();
            self.gameplay_tick
                .saved_wheel_local_positions
                .push((wheel, cur));
            cur
        };
        let tucked = [
            orig_local[0],
            flush_pc24(orig_local[1] + PUNCTURED_WHEEL_TUCK_Y_M),
            orig_local[2],
        ];
        let _ = self.arena.set_frame_position(wheel, tucked);
        let _ = self.arena.update_frame(wheel);
    }

    /// Puncture a specific wheel slot (`0=FL, 1=FR, 2=RL, 3=RR`) on `car_frame`,
    /// recording the puncture state, routing VC6 `C_Vehicle::TyreBreakSnd` cue
    /// parameters, and applying visual tire droop tuck.
    pub(crate) fn puncture_vehicle_wheel(&mut self, car_frame: FrameKey, slot: usize) {
        if slot < 4 {
            let inside_view = self.gameplay_tick.camera_distance_mode == 2;
            let cue = evaluate_tyre_break_audio_parity(slot, inside_view);
            let _ = (cue.played, cue.wheel_local_pos, cue.volume);
            self.gameplay_tick.set_wheel_punctured(car_frame, slot);
            self.tuck_punctured_wheel_slot_under_car(car_frame, slot);
        }
    }

    pub(super) fn tuck_punctured_wheel_slot_under_car(&mut self, car_frame: FrameKey, slot: usize) {
        let wheels = collect_car_wheel_frames(&self.arena, car_frame);
        let candidates: Vec<(FrameKey, bool)> = wheels
            .front
            .into_iter()
            .map(|f| (f, true))
            .chain(wheels.rear.into_iter().map(|f| (f, false)))
            .collect();
        for (wheel, is_front) in candidates {
            if classify_wheel_slot_for_frame(&self.arena, wheel, Some(is_front)) == Some(slot) {
                self.tuck_punctured_wheel_frame(wheel);
            }
        }
    }

    pub(super) fn restore_punctured_wheels(&mut self) {
        let saved = std::mem::take(&mut self.gameplay_tick.saved_wheel_local_positions);
        for (frame, orig_pos) in saved {
            if self.arena.frame(frame).is_ok() {
                let _ = self.arena.set_frame_position(frame, orig_pos);
                let _ = self.arena.update_frame(frame);
            }
        }
        for &car_frame_id in self.gameplay_tick.punctured_wheels_by_car.keys() {
            let repair = run_vehicle_repair_parity(car_frame_id, FrameKey(car_frame_id));
            let _ = (repair.scratches_cleared, repair.fire_holes_cleared);
        }
        self.gameplay_tick.punctured_wheels_by_car.clear();
        self.gameplay_tick.punctured_wheel_spark_positions.clear();
    }

    pub(super) fn shatter_car_windshield_or_nearest_glass(
        &mut self,
        car_frame: FrameKey,
        world_impact: [f32; 3],
        world_outward: [f32; 3],
        force_shatter: bool,
    ) {
        let mut glass_frames: Vec<FrameKey> = Vec::new();
        let mut stack: Vec<FrameKey> = Vec::new();
        if let Ok(links) = self.arena.links(car_frame) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = self.arena.links(c).ok().and_then(|l| l.next);
            }
        }
        let mut visited = 0usize;
        while let Some(key) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            if self.is_vehicle_glass(key)
                && self.arena.graph.frame_is_on(key).unwrap_or(false)
                && !self
                    .gameplay_tick
                    .shattered_glass_frames
                    .iter()
                    .any(|&(f, _)| f == key)
            {
                glass_frames.push(key);
            }
            if let Ok(links) = self.arena.links(key) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
        }
        if glass_frames.is_empty() {
            return;
        }
        // Prefer front windshield (`WINDOW_F` / `WINDS*`), otherwise nearest intact glass child.
        let chosen = glass_frames
            .iter()
            .copied()
            .find(|&f| is_windshield_frame_name(actor_frame_name(&self.arena, f)))
            .or_else(|| {
                let mut best: Option<(FrameKey, f32)> = None;
                for &f in &glass_frames {
                    let pos = self.arena.frame_world_position(f).unwrap_or(world_impact);
                    let dx = pos[0] - world_impact[0];
                    let dy = pos[1] - world_impact[1];
                    let dz = pos[2] - world_impact[2];
                    let d_sq = dx * dx + dy * dy + dz * dz;
                    if best.is_none_or(|(_, bd)| d_sq < bd) {
                        best = Some((f, d_sq));
                    }
                }
                best.map(|(f, _)| f)
            });
        if let Some(target) = chosen {
            let _ = self.crack_or_shatter_glass_frame(target, world_outward, force_shatter);
        }
    }

    /// Authentic 2-stage glass damage (`VE_BreakageGlass` / `2ft19r.bmp`):
    /// Stage 1 cracks an intact pane (swapping every face group across all
    /// LODs to isolated cracked-glass materials while keeping the frame ON and
    /// emitting 4 initial glass chips); Stage 2 (or `force_shatter == true`, or
    /// fallback when retail `2ft19r.bmp` is absent) shatters and hides the pane
    /// with a full shard burst.
    pub fn crack_or_shatter_glass_frame(
        &mut self,
        frame: FrameKey,
        burst_dir: [f32; 3],
        force_shatter: bool,
    ) -> bool {
        if self.arena.frame(frame).is_err() {
            return false;
        }
        if self
            .gameplay_tick
            .shattered_glass_frames
            .iter()
            .any(|&(f, _)| f == frame)
        {
            return false;
        }
        if !self.arena.graph.frame_is_on(frame).unwrap_or(false) {
            return false;
        }
        let already_cracked = self
            .gameplay_tick
            .cracked_glass_frames
            .iter()
            .any(|rec| rec.frame == frame);
        let inside_view = self.gameplay_tick.camera_distance_mode == 2;
        let glass_decision =
            evaluate_glass_break_parity(already_cracked, force_shatter, inside_view, burst_dir);
        if glass_decision.should_crack
            && !glass_decision.should_shatter
            && self.try_crack_glass_frame(frame, burst_dir)
        {
            return true;
        }
        let shattered = self.shatter_glass_frame(frame, burst_dir);
        if shattered && glass_decision.sound_cue.is_some() {
            self.gameplay_tick.pending_glass_shatter_sfx = true;
        }
        shattered
    }

    fn try_crack_glass_frame(&mut self, frame: FrameKey, burst_dir: [f32; 3]) -> bool {
        let Some(object) = self.arena.frame_object_resources(frame).ok().flatten() else {
            return false;
        };
        let preflight = {
            let Some(res) = self.arena.loaded_visual_resources() else {
                return false;
            };
            if res.has_incomplete_admission() {
                return false;
            }
            let Ok(obj) = res.objects().object(object) else {
                return false;
            };
            if !matches!(
                obj.visual_type(),
                crate::i3d_object::ObjectVisualType::Plain
                    | crate::i3d_object::ObjectVisualType::Billboard
            ) {
                return false;
            }
            let Some(orig_mesh) = obj.mesh else {
                return false;
            };
            let Ok(mesh_obj) = res.objects().managed().resources().mesh_object(orig_mesh) else {
                return false;
            };
            let mut is_shared = mesh_obj.references > 1;
            let mut planned_swaps: Vec<(u32, u32, FaceGroupKey, MaterialKey)> = Vec::new();
            let mut level_keys: Vec<MeshLevelKey> = Vec::new();
            for (level_idx, level_opt) in mesh_obj
                .levels
                .iter()
                .take(mesh_obj.num_lods as usize)
                .enumerate()
            {
                let Some(level_key) = *level_opt else {
                    continue;
                };
                let Ok(level) = res.objects().managed().resources().mesh_level(level_key) else {
                    return false;
                };
                if level.references > 1 {
                    is_shared = true;
                }
                level_keys.push(level_key);
                let mut next_fg = level.fgroups;
                let mut fg_idx = 0u32;
                while let Some(fg_key) = next_fg {
                    let Ok(fg) = res.objects().managed().resources().face_group(fg_key) else {
                        return false;
                    };
                    if let Some(orig_material) = fg.material {
                        let Ok(mat_data) =
                            res.objects().managed().resources().material(orig_material)
                        else {
                            return false;
                        };
                        if mat_data.animation.is_some() {
                            return false;
                        }
                        planned_swaps.push((level_idx as u32, fg_idx, fg_key, orig_material));
                    }
                    next_fg = fg.next;
                    fg_idx = fg_idx.saturating_add(1);
                }
            }
            if planned_swaps.is_empty() {
                return false;
            }
            if is_shared {
                if res.mesh_bounds(orig_mesh).is_err() {
                    return false;
                }
                for lod_key in level_keys {
                    let Ok(lod) = res.objects().managed().resources().mesh_level(lod_key) else {
                        return false;
                    };
                    if lod.num_vertices != 0 && res.game_level_vertex_window(lod_key).is_err() {
                        return false;
                    }
                    let mut next_fg = lod.fgroups;
                    while let Some(fg_key) = next_fg {
                        let Ok(fg) = res.objects().managed().resources().face_group(fg_key) else {
                            return false;
                        };
                        if fg.num_faces != 0 && fg.index_buffer.graphics.is_none() {
                            return false;
                        }
                        next_fg = fg.next;
                    }
                }
            }
            Some((orig_mesh, planned_swaps, is_shared))
        };
        let Some((orig_mesh, planned_swaps, is_shared)) = preflight else {
            return false;
        };

        let tex = if let Some(cached) = self.gameplay_tick.cracked_glass_texture {
            cached
        } else {
            let installation = &self.installation;
            let Some(res) = self.arena.loaded_visual_resources_mut() else {
                return false;
            };
            let Ok(loaded) = res.game_load_glass_texture(
                installation,
                CRACKED_GLASS_DIFFUSE,
                CRACKED_GLASS_ALPHA,
                CRACKED_GLASS_TEXTURE_FLAGS,
            ) else {
                return false;
            };
            self.gameplay_tick.cracked_glass_texture = Some(loaded);
            loaded
        };

        let mut material_map: Vec<(MaterialKey, MaterialKey)> = Vec::new();
        {
            let Some(res) = self.arena.loaded_visual_resources_mut() else {
                return false;
            };
            for &(_, _, _, orig_material) in &planned_swaps {
                if material_map.iter().any(|&(orig, _)| orig == orig_material) {
                    continue;
                }
                let Ok(mat) = res.deform_create_material() else {
                    for &(_, created) in &material_map {
                        let _ = res.deform_release_material(created);
                    }
                    return false;
                };
                if res
                    .deform_set_material_copy(mat, Some(orig_material))
                    .is_err()
                    || res.game_set_material_texture(mat, Some(tex)).is_err()
                {
                    let _ = res.deform_release_material(mat);
                    for &(_, created) in &material_map {
                        let _ = res.deform_release_material(created);
                    }
                    return false;
                }
                material_map.push((orig_material, mat));
            }
        }
        let cracked_materials: Vec<MaterialKey> =
            material_map.iter().map(|&(_, created)| created).collect();
        let lookup_cracked = |orig: MaterialKey| -> Option<MaterialKey> {
            material_map
                .iter()
                .find_map(|&(o, c)| (o == orig).then_some(c))
        };

        let (saved_orig_mesh, saved_cracked_mesh, swaps) = if is_shared {
            let isolated = {
                let Some(res) = self.arena.loaded_visual_resources_mut() else {
                    return false;
                };
                let release_created =
                    |res: &mut crate::loaded_visual_resources::LoadedVisualResources| {
                        for &cm in &cracked_materials {
                            let _ = res.deform_release_material(cm);
                        }
                    };
                let Ok(cracked_mesh) = res.deform_create_empty_mesh() else {
                    release_created(res);
                    return false;
                };
                if res
                    .deform_duplicate_mesh(cracked_mesh, Some(orig_mesh))
                    .is_err()
                {
                    let _ = res.deform_release_mesh(cracked_mesh);
                    release_created(res);
                    return false;
                }
                let mut swaps = Vec::with_capacity(planned_swaps.len());
                for &(level_idx, fg_idx, _, orig_material) in &planned_swaps {
                    let dup_fg = res
                        .deform_mesh_lod(cracked_mesh, 0, level_idx)
                        .ok()
                        .flatten()
                        .and_then(|lvl| res.deform_lod_face_group(lvl, fg_idx).ok().flatten());
                    let Some(dup_fg) = dup_fg else {
                        let _ = res.deform_release_mesh(cracked_mesh);
                        release_created(res);
                        return false;
                    };
                    let Some(cracked_mat) = lookup_cracked(orig_material) else {
                        let _ = res.deform_release_mesh(cracked_mesh);
                        release_created(res);
                        return false;
                    };
                    if res
                        .game_set_group_material(dup_fg, Some(cracked_mat))
                        .is_err()
                    {
                        let _ = res.deform_release_mesh(cracked_mesh);
                        release_created(res);
                        return false;
                    }
                    swaps.push(CrackedGlassGroupSwap {
                        level_idx,
                        face_group_idx: fg_idx,
                        face_group: dup_fg,
                        orig_material,
                        cracked_material: cracked_mat,
                    });
                }
                if res.retain_mesh_object(orig_mesh).is_err() {
                    let _ = res.deform_release_mesh(cracked_mesh);
                    release_created(res);
                    return false;
                }
                (cracked_mesh, swaps)
            };
            let (cracked_mesh, swaps) = isolated;
            if self
                .arena
                .set_frame_mesh(frame, Some(cracked_mesh), false)
                .is_err()
            {
                if let Some(res) = self.arena.loaded_visual_resources_mut() {
                    let _ = res.release_mesh_object(orig_mesh);
                    let _ = res.deform_release_mesh(cracked_mesh);
                    for &cm in &cracked_materials {
                        let _ = res.deform_release_material(cm);
                    }
                }
                return false;
            }
            (Some(orig_mesh), Some(cracked_mesh), swaps)
        } else {
            let Some(res) = self.arena.loaded_visual_resources_mut() else {
                return false;
            };
            let mut swaps: Vec<CrackedGlassGroupSwap> = Vec::with_capacity(planned_swaps.len());
            let mut failed = false;
            for &(level_idx, fg_idx, orig_fg, orig_material) in &planned_swaps {
                if res.deform_retain_material(orig_material).is_err() {
                    failed = true;
                    break;
                }
                let Some(cracked_mat) = lookup_cracked(orig_material) else {
                    let _ = res.deform_release_material(orig_material);
                    failed = true;
                    break;
                };
                if res
                    .game_set_group_material(orig_fg, Some(cracked_mat))
                    .is_err()
                {
                    let _ = res.deform_release_material(orig_material);
                    failed = true;
                    break;
                }
                swaps.push(CrackedGlassGroupSwap {
                    level_idx,
                    face_group_idx: fg_idx,
                    face_group: orig_fg,
                    orig_material,
                    cracked_material: cracked_mat,
                });
            }
            if failed {
                for swap in swaps.into_iter().rev() {
                    let _ = res.game_set_group_material(swap.face_group, Some(swap.orig_material));
                    let _ = res.deform_release_material(swap.orig_material);
                }
                for &cm in &cracked_materials {
                    let _ = res.deform_release_material(cm);
                }
                return false;
            }
            (None, None, swaps)
        };

        self.gameplay_tick
            .cracked_glass_frames
            .push(CrackedGlassRecord {
                frame,
                object,
                orig_mesh: saved_orig_mesh,
                cracked_mesh: saved_cracked_mesh,
                swaps,
                cracked_materials,
            });
        let _ = self.arena.set_frame_on(frame, 1);
        self.spawn_glass_shards(frame, burst_dir, GLASS_CRACK_CHIP_COUNT, true);
        self.gameplay_tick.pending_glass_shatter_sfx = true;
        true
    }

    pub(super) fn shatter_glass_frame(&mut self, frame: FrameKey, burst_dir: [f32; 3]) -> bool {
        let shattered = self.shatter_glass_visual(frame, burst_dir);
        if shattered {
            self.gameplay_tick.pending_glass_shatter_sfx = true;
        }
        shattered
    }

    pub(super) fn shatter_glass_visual(&mut self, frame: FrameKey, burst_dir: [f32; 3]) -> bool {
        if self.arena.frame(frame).is_err() {
            return false;
        }
        if self
            .gameplay_tick
            .shattered_glass_frames
            .iter()
            .any(|&(f, _)| f == frame)
        {
            return false;
        }
        let orig_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
        if orig_on == 0 {
            return false;
        }
        self.gameplay_tick
            .shattered_glass_frames
            .push((frame, orig_on));
        let _ = self.arena.set_frame_on(frame, 0);

        if let Some(pos) = self
            .gameplay_tick
            .cracked_glass_frames
            .iter()
            .position(|rec| rec.frame == frame)
        {
            let rec = self.gameplay_tick.cracked_glass_frames.swap_remove(pos);
            self.restore_cracked_glass_record(rec);
        }

        self.spawn_glass_shards(frame, burst_dir, GLASS_SHATTER_SHARD_COUNT, false);
        true
    }

    fn spawn_glass_shards(
        &mut self,
        frame: FrameKey,
        burst_dir: [f32; 3],
        count: usize,
        small_chips: bool,
    ) {
        if count == 0 {
            return;
        }
        let origin = self
            .arena
            .frame_world_position(frame)
            .ok()
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .unwrap_or_else(|| self.game_inline.player_pos());
        let dir = sanitize_direction(burst_dir);
        let right = sanitize_direction([dir[2], 0.0, -dir[0]]);
        let seed_base = (self.gameplay_tick.tick_count as u32)
            .wrapping_mul(31)
            .wrapping_add(frame.0)
            .max(1);

        let (base_size, scatter_speed, vel_scale, fwd_boost, spread, vert_spread) = if small_chips {
            (0.035_f32, 0.9_f32, 2.0_f32, 1.2_f32, 0.08_f32, 0.06_f32)
        } else {
            (0.078_f32, 1.4_f32, 3.6_f32, 2.0_f32, 0.22_f32, 0.16_f32)
        };

        let mut rng = glass_debris_parity::MsvcRng::new(seed_base);
        let mut parity_scene = glass_debris_parity::SceneStore::new();
        let mut debris_sys = glass_debris_parity::DebrisSystem::default();
        debris_sys.generate_debris(
            glass_debris_parity::Vec3::new(origin[0], origin[1], origin[2]),
            count.min(MAX_GLASS_SHARDS) as i32,
            base_size,
            scatter_speed,
            vel_scale,
            None,
            &mut parity_scene,
            &mut rng,
        );

        for piece in &debris_sys.debris {
            let u0 = (rng.next_rand() as f32 / 32767.0) * 2.0 - 1.0;
            let u1 = (rng.next_rand() as f32 / 32767.0) * 2.0 - 1.0;
            let pos = flush_vec3([
                origin[0] + right[0] * (u0 * spread) + dir[0] * 0.05,
                origin[1] + u1 * vert_spread,
                origin[2] + right[2] * (u0 * spread) + dir[2] * 0.05,
            ]);
            let vel = flush_vec3([
                piece.velocity.x + dir[0] * fwd_boost,
                piece.velocity.y + dir[1] * fwd_boost,
                piece.velocity.z + dir[2] * fwd_boost,
            ]);
            let piece_half_size = piece
                .frame
                .and_then(|fid| parity_scene.frames.get(fid))
                .and_then(|f| f.mesh)
                .and_then(|mid| parity_scene.meshes.get(mid))
                .and_then(|m| m.lods.first())
                .map(|lod| lod.bbox.max.y)
                .filter(|&v| v.is_finite() && v > 0.0)
                .unwrap_or(base_size * 0.85);
            let rot_angle = wrap_angle((rng.next_rand() as f32 / 32767.0) * TAU);
            let rot_vel = flush_pc24(piece.roll_speed);
            let lifetime_ms = if small_chips {
                600 + rng.rnd(501) as u32
            } else {
                1200 + rng.rnd(1001) as u32
            };

            let shards = &mut self.gameplay_tick.glass_shards;
            while shards.len() >= MAX_GLASS_SHARDS {
                shards.remove(0);
            }
            shards.push(GlassShardParticle {
                pos,
                vel,
                rot_angle,
                rot_vel,
                half_size: flush_pc24(piece_half_size),
                age_ms: 0,
                lifetime_ms,
            });
        }
    }

    pub(super) fn restore_cracked_glass_record(&mut self, rec: CrackedGlassRecord) {
        let frame_alive = self.arena.frame(rec.frame).is_ok()
            && self.arena.frame_object_resources(rec.frame).ok().flatten() == Some(rec.object);

        if let (Some(orig_mesh), Some(cracked_mesh)) = (rec.orig_mesh, rec.cracked_mesh) {
            if frame_alive {
                let _ = self.arena.set_frame_mesh(rec.frame, Some(orig_mesh), false);
            }
            if let Some(res) = self.arena.loaded_visual_resources_mut() {
                let _ = res.release_mesh_object(orig_mesh);
                let _ = res.deform_release_mesh(cracked_mesh);
                for cm in rec.cracked_materials {
                    let _ = res.deform_release_material(cm);
                }
            }
        } else if let Some(res) = self.arena.loaded_visual_resources_mut() {
            let object_alive = frame_alive && res.objects().object(rec.object).is_ok();
            for swap in rec.swaps {
                if object_alive {
                    let _ = res.game_set_group_material(swap.face_group, Some(swap.orig_material));
                }
                let _ = res.deform_release_material(swap.orig_material);
            }
            for cm in rec.cracked_materials {
                let _ = res.deform_release_material(cm);
            }
        }
    }

    pub(super) fn restore_cracked_glass_frames(&mut self) {
        let cracked = std::mem::take(&mut self.gameplay_tick.cracked_glass_frames);
        for rec in cracked {
            self.restore_cracked_glass_record(rec);
        }
        if let Some(tex) = self.gameplay_tick.cracked_glass_texture.take() {
            if let Some(res) = self.arena.loaded_visual_resources_mut() {
                let _ = res.release_cpu_texture(tex);
            }
        }
    }

    pub(super) fn tick_glass_shards(&mut self, dt_ms: u32, dt_sec: f32, fallback_ground_y: f32) {
        if self.gameplay_tick.glass_shards.is_empty() {
            return;
        }
        let collision = &self.collision;
        let fallback_y = finite_or_zero(fallback_ground_y);
        self.gameplay_tick.glass_shards.retain_mut(|shard| {
            shard.age_ms = shard.age_ms.saturating_add(dt_ms);
            if shard.age_ms >= shard.lifetime_ms {
                return false;
            }
            shard.vel[1] = flush_pc24(shard.vel[1] + GLASS_SHARD_GRAVITY_MPS2 * dt_sec);
            shard.pos[0] = flush_pc24(shard.pos[0] + shard.vel[0] * dt_sec);
            shard.pos[1] = flush_pc24(shard.pos[1] + shard.vel[1] * dt_sec);
            shard.pos[2] = flush_pc24(shard.pos[2] + shard.vel[2] * dt_sec);
            shard.rot_angle = wrap_angle(shard.rot_angle + shard.rot_vel * dt_sec);

            if shard.vel[1] < 0.0 {
                let ground_y =
                    query_ground_hit_y_in_collision(collision, shard.pos).unwrap_or(fallback_y);
                let floor_y = flush_pc24(ground_y + 0.02);
                if shard.pos[1] < floor_y {
                    shard.pos[1] = floor_y;
                    if shard.vel[1] < -0.35 {
                        shard.vel[1] = flush_pc24(-shard.vel[1] * 0.35);
                        shard.vel[0] = flush_pc24(shard.vel[0] * 0.65);
                        shard.vel[2] = flush_pc24(shard.vel[2] * 0.65);
                        shard.rot_vel = flush_pc24(shard.rot_vel * 0.60);
                    } else {
                        shard.vel = [
                            flush_pc24(shard.vel[0] * 0.50),
                            0.0,
                            flush_pc24(shard.vel[2] * 0.50),
                        ];
                        shard.rot_vel = flush_pc24(shard.rot_vel * 0.40);
                    }
                }
            }
            true
        });
    }

    pub(super) fn restore_shattered_glass_frames(&mut self) {
        self.restore_cracked_glass_frames();
        let frames = std::mem::take(&mut self.gameplay_tick.shattered_glass_frames);
        for (frame, orig_on) in frames {
            if self.arena.frame(frame).is_ok() {
                let _ = self.arena.set_frame_on(frame, orig_on);
            }
        }
        self.gameplay_tick.glass_shards.clear();
        self.gameplay_tick.pending_glass_shatter_sfx = false;
    }

    pub(super) fn handle_gunfire_vehicle_and_glass_hits(
        &mut self,
        shot: &destruction::PlayerGunshot,
        active_slot: usize,
    ) -> Result<(), String> {
        let muzzle_pos = shot.muzzle;
        let impact_pos = shot.end;
        let aim_dir = shot.aim_dir;
        let wheel_dist_sq_max = GUNFIRE_WHEEL_PUNCTURE_DIST_M * GUNFIRE_WHEEL_PUNCTURE_DIST_M;
        let glass_dist_sq_max = GUNFIRE_GLASS_SHATTER_DIST_M * GUNFIRE_GLASS_SHATTER_DIST_M;
        if let Some(frame) = shot.vehicle {
            let damage = match active_slot {
                crate::combat_gameplay::SLOT_PUMP_SHOTGUN => 22.0,
                crate::combat_gameplay::SLOT_THOMPSON_1928 => 8.0,
                _ => 12.0,
            };
            self.damage_vehicle_on_shot(frame, muzzle_pos, impact_pos, damage)?;
        }
        let mut hit_wheels: Vec<(FrameKey, FrameKey, usize, [f32; 3])> = Vec::new();
        let mut best_glass: Option<(FrameKey, f32)> = None;

        for &car_frame in &shot.cars {
            if shot.vehicle.is_some_and(|hit| hit.root() != car_frame) {
                continue;
            }
            // Quick coarse check against car root before walking child hierarchy.
            if let Ok(cpos) = self.arena.frame_world_position(car_frame) {
                if point_to_segment_dist_sq(cpos, muzzle_pos, impact_pos) > 25.0 {
                    continue;
                }
            }
            let mut stack: Vec<FrameKey> = Vec::new();
            if let Ok(links) = self.arena.links(car_frame) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
            let mut visited = 0usize;
            while let Some(key) = stack.pop() {
                if visited >= MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                if let Some(slot) = classify_wheel_slot_for_frame(&self.arena, key, None) {
                    if let Ok(wpos) = self.arena.frame_world_position(key) {
                        if point_to_segment_dist_sq(wpos, muzzle_pos, impact_pos)
                            <= wheel_dist_sq_max
                        {
                            hit_wheels.push((car_frame, key, slot, wpos));
                        }
                    }
                } else {
                    if self.is_vehicle_glass(key)
                        && self.arena.graph.frame_is_on(key).unwrap_or(false)
                        && !self
                            .gameplay_tick
                            .shattered_glass_frames
                            .iter()
                            .any(|&(f, _)| f == key)
                    {
                        if let Ok(gpos) = self.arena.frame_world_position(key) {
                            let d_sq = point_to_segment_dist_sq(gpos, muzzle_pos, impact_pos);
                            if d_sq <= glass_dist_sq_max
                                && best_glass.is_none_or(|(_, bd)| d_sq < bd)
                            {
                                best_glass = Some((key, d_sq));
                            }
                        }
                    }
                }
                if let Ok(links) = self.arena.links(key) {
                    let mut child = links.child;
                    while let Some(c) = child {
                        stack.push(c);
                        child = self.arena.links(c).ok().and_then(|l| l.next);
                    }
                }
            }
        }

        // Skip car subtrees here. Otherwise a window on a second car could
        // be selected again as scene glass despite the nearer car blocking it.
        if let Ok(Some(scene_key)) = self.scene() {
            let mut stack: Vec<FrameKey> = vec![scene_key.root()];
            if let Ok(scene) = self.arena.scene(scene_key) {
                for &sector in &scene.sectors {
                    stack.push(sector.frame());
                }
            }
            let mut visited = 0usize;
            while let Some(key) = stack.pop() {
                if visited >= MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                if shot.cars.contains(&key) {
                    continue;
                }
                let name = actor_frame_name(&self.arena, key);
                if is_glass_frame_name(name)
                    && self.arena.graph.frame_is_on(key).unwrap_or(false)
                    && !self
                        .gameplay_tick
                        .shattered_glass_frames
                        .iter()
                        .any(|&(f, _)| f == key)
                {
                    if let Ok(gpos) = self.arena.frame_world_position(key) {
                        let d_sq = point_to_segment_dist_sq(gpos, muzzle_pos, impact_pos);
                        if d_sq <= glass_dist_sq_max && best_glass.is_none_or(|(_, bd)| d_sq < bd) {
                            best_glass = Some((key, d_sq));
                        }
                    }
                }
                if let Ok(links) = self.arena.links(key) {
                    let mut child = links.child;
                    while let Some(c) = child {
                        stack.push(c);
                        child = self.arena.links(c).ok().and_then(|l| l.next);
                    }
                }
            }
        }

        for (car_frame, wheel_frame, slot, wpos) in hit_wheels {
            let inside_view = self.gameplay_tick.camera_distance_mode == 2;
            let cue = evaluate_tyre_break_audio_parity(slot, inside_view);
            let _ = (cue.played, cue.wheel_local_pos, cue.volume);
            self.gameplay_tick.set_wheel_punctured(car_frame, slot);
            self.tuck_punctured_wheel_frame(wheel_frame);
            let spark_out = sanitize_direction([-aim_dir[0], 0.35, -aim_dir[2]]);
            self.emit_crash_metal_sparks(wpos, spark_out, 4);
        }

        if let Some((glass_frame, _)) = best_glass {
            let _ = self.crack_or_shatter_glass_frame(glass_frame, aim_dir, false);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        find_test_child, four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session,
        spawn_dummy_actor, spawn_model_actor, TestFixture,
    };
    use super::*;
    use crate::mission_load_session::MissionOwnedCounts;

    fn make_test_bmp(value: u8) -> Vec<u8> {
        let mut bytes = vec![0u8; 58];
        bytes[..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&58u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&1u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&1u32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        bytes[54..57].fill(value);
        bytes
    }

    fn spawn_cached_car_actor(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        cache_name: &[u8],
        pos: [f32; 3],
    ) -> (ActorReferenceId, FrameKey) {
        let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
        let model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        assert_eq!(
            session
                .caches
                .open_static_model(
                    &mut session.arena,
                    &session.installation,
                    model,
                    cache_name,
                    &mut session.cache_memory,
                )
                .unwrap(),
            0
        );
        let frame = model.root();
        session.arena.link_frame(frame, Some(sector), 0).unwrap();
        session.arena.set_frame_position(frame, pos).unwrap();
        session
            .arena
            .set_frame_direction(frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.set_frame_on(frame, 1).unwrap();
        session.arena.update_frame(frame).unwrap();
        session.arena.scene_add_frame(scene, frame).unwrap();
        session.arena.release(frame).unwrap();
        let frame_ref = session.arena.lookup_reference(frame);
        let actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(4);
        let base = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor);
        base.frame = Some(frame_ref);
        base.set_pos(pos);
        base.set_dir([0.0, 0.0, 1.0]);
        (actor, frame)
    }

    fn frame_lod0_mesh_and_material(
        session: &MissionLoadSession,
        frame: FrameKey,
    ) -> (MeshObjectKey, MaterialKey) {
        let object = session
            .arena
            .frame_object_resources(frame)
            .unwrap()
            .unwrap();
        let res = session.arena.loaded_visual_resources().unwrap();
        let mesh = res.object_mesh(object).unwrap().unwrap();
        let level = res.deform_mesh_lod(mesh, 0, 0).unwrap().unwrap();
        let group = res.deform_lod_face_group(level, 0).unwrap().unwrap();
        let mat = res.deform_face_group_material(group).unwrap().unwrap();
        (mesh, mat)
    }

    #[test]
    fn m67_two_stage_crack_before_shatter_isolates_shared_meshes_with_zero_leaks() {
        let fixture = TestFixture::new("m67-crack-glass-shared");
        let pane_verts = [[-0.3, 0.0, 0.2], [0.3, 0.0, 0.2], [0.0, 0.4, 0.0]];
        let pane_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[mesh_frame_bytes(
            0,
            [0.0, 1.0, 0.8],
            b"WINDOW_F",
            &pane_verts,
            &pane_tris,
            None,
        )]);
        fixture.write("Models/SharedGlassCar.4ds", &car_4ds);
        fixture.write("maps/2ft19r.bmp", &make_test_bmp(210));
        fixture.write("maps/2ft19r+.bmp", &make_test_bmp(128));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        let (_car_a, frame_a) =
            spawn_cached_car_actor(&mut session, scene, b"SharedGlassCar.i3d", [2.0, 0.0, 4.0]);
        let (_car_b, frame_b) =
            spawn_cached_car_actor(&mut session, scene, b"SharedGlassCar.i3d", [8.0, 0.0, 4.0]);

        let win_a = find_test_child(&session.arena, frame_a, b"WINDOW_F");
        let win_b = find_test_child(&session.arena, frame_b, b"WINDOW_F");

        let (orig_mesh_a, orig_mat_a) = frame_lod0_mesh_and_material(&session, win_a);
        let (orig_mesh_b, orig_mat_b) = frame_lod0_mesh_and_material(&session, win_b);
        assert_eq!(orig_mesh_a, orig_mesh_b);
        assert_eq!(orig_mat_a, orig_mat_b);
        assert!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .mesh_object_references(orig_mesh_a)
                .unwrap()
                >= 2
        );

        // Stage 1: first hit cracks Car A's windshield, keeping it ON and isolating its mesh.
        assert!(session.crack_or_shatter_glass_frame(win_a, [0.0, 0.0, 1.0], false));
        assert!(
            session.arena.graph.frame_is_on(win_a).unwrap(),
            "Stage 1 cracked glass must keep frame ON"
        );
        assert_eq!(session.gameplay_tick.cracked_glass_frames.len(), 1);
        assert!(session.gameplay_tick.shattered_glass_frames.is_empty());
        assert_eq!(
            session.gameplay_tick_state().glass_shards().len(),
            GLASS_CRACK_CHIP_COUNT
        );
        assert!(session.take_glass_shatter_audio_trigger());

        let cracked_tex = session
            .gameplay_tick
            .cracked_glass_texture
            .expect("2ft19r.bmp cracked glass texture must be cached");
        let (cracked_mesh_a, cracked_mat_a) = frame_lod0_mesh_and_material(&session, win_a);
        assert_ne!(
            cracked_mesh_a, orig_mesh_a,
            "shared mesh must be isolated into a private MeshObject before swapping material"
        );
        assert_ne!(cracked_mat_a, orig_mat_a);
        {
            let res = session.arena.loaded_visual_resources().unwrap();
            let mat = res
                .objects()
                .managed()
                .resources()
                .material(cracked_mat_a)
                .unwrap();
            assert_eq!(mat.texture, Some(cracked_tex));
            assert_ne!(
                mat.flags & 0x4000_0000,
                0,
                "cracked glass material must preserve alpha-texture flag for 2ft19r+.bmp cutout"
            );
        }

        // Sibling Car B sharing the original cached model must remain completely unaffected.
        let (after_mesh_b, after_mat_b) = frame_lod0_mesh_and_material(&session, win_b);
        assert_eq!(after_mesh_b, orig_mesh_b);
        assert_eq!(after_mat_b, orig_mat_b);
        assert!(session.arena.graph.frame_is_on(win_b).unwrap());

        // Stage 2: second hit shatters Car A's windshield (hides frame + full 20-shard burst).
        assert!(session.crack_or_shatter_glass_frame(win_a, [0.0, 0.0, 1.0], false));
        assert!(
            !session.arena.graph.frame_is_on(win_a).unwrap(),
            "Stage 2 shattered glass must hide frame"
        );
        assert!(session.gameplay_tick.cracked_glass_frames.is_empty());
        assert_eq!(
            session.gameplay_tick.shattered_glass_frames,
            vec![(win_a, 1)]
        );
        assert_eq!(
            session.gameplay_tick_state().glass_shards().len(),
            GLASS_CRACK_CHIP_COUNT + GLASS_SHATTER_SHARD_COUNT
        );
        assert!(session.take_glass_shatter_audio_trigger());
        assert!(
            !session.crack_or_shatter_glass_frame(win_a, [0.0, 0.0, 1.0], false),
            "already shattered glass must return false"
        );

        // Crack Car B too, then verify restore_shattered_glass_frames restores both cars & zero leaks.
        assert!(session.crack_or_shatter_glass_frame(win_b, [0.0, 0.0, 1.0], false));
        assert!(session.arena.graph.frame_is_on(win_b).unwrap());
        assert_eq!(session.gameplay_tick.cracked_glass_frames.len(), 1);

        session.restore_shattered_glass_frames();
        assert!(session.arena.graph.frame_is_on(win_a).unwrap());
        assert!(session.arena.graph.frame_is_on(win_b).unwrap());
        assert_eq!(
            frame_lod0_mesh_and_material(&session, win_a),
            (orig_mesh_a, orig_mat_a)
        );
        assert_eq!(
            frame_lod0_mesh_and_material(&session, win_b),
            (orig_mesh_b, orig_mat_b)
        );
        assert!(session.gameplay_tick.cracked_glass_frames.is_empty());
        assert!(session.gameplay_tick.cracked_glass_texture.is_none());
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0,
            "restore_shattered_glass_frames must release cached 2ft19r.bmp texture cleanly"
        );

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m67_crash_thresholds_crack_on_moderate_and_shatter_on_severe_impact() {
        let fixture = TestFixture::new("m67-crash-glass-thresholds");
        let pane_verts = [[-0.3, 0.0, 0.2], [0.3, 0.0, 0.2], [0.0, 0.4, 0.0]];
        let pane_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[
            mesh_frame_bytes(
                0,
                [0.0, 1.0, 0.8],
                b"WINDOW_F",
                &pane_verts,
                &pane_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [-0.7, 1.0, 0.0],
                b"WINDOW_L",
                &pane_verts,
                &pane_tris,
                None,
            ),
        ]);
        fixture.write("Models/CrashGlassCar.4ds", &car_4ds);
        fixture.write("maps/2ft19r.bmp", &make_test_bmp(190));
        fixture.write("maps/2ft19r+.bmp", &make_test_bmp(110));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/CrashGlassCar.4ds",
            [1.5, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let windshield = find_test_child(&session.arena, car_frame, b"WINDOW_F");
        let side_win = find_test_child(&session.arena, car_frame, b"WINDOW_L");

        // Moderate crash (6.5 < 8.0 <= 12.5) cracks windshield first (stays ON).
        session.handle_vehicle_crash(car_frame, 8.0, None);
        assert!(session.arena.graph.frame_is_on(windshield).unwrap());
        assert!(session
            .gameplay_tick
            .cracked_glass_frames
            .iter()
            .any(|rec| rec.frame == windshield));

        // Second moderate crash shatters the already-cracked windshield.
        session.handle_vehicle_crash(car_frame, 8.0, None);
        assert!(!session.arena.graph.frame_is_on(windshield).unwrap());
        assert!(session.arena.graph.frame_is_on(side_win).unwrap());

        // Severe crash (> 12.5) immediately shatters the remaining intact side window.
        session.handle_vehicle_crash(car_frame, 14.0, None);
        assert!(!session.arena.graph.frame_is_on(side_win).unwrap());

        session.release_gameplay_tick_host().unwrap();
        assert!(session.arena.graph.frame_is_on(windshield).unwrap());
        assert!(session.arena.graph.frame_is_on(side_win).unwrap());
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    fn multi_lod_multi_group_glass_4ds() -> Vec<u8> {
        let make_mat = |diffuse_r: f32| -> Vec<u8> {
            let mut m = Vec::new();
            m.extend(0u32.to_le_bytes()); // flags
            for v in [1.0f32, 1.0, 1.0, diffuse_r, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
                m.extend(v.to_le_bytes());
            }
            m.push(0); // empty texture name
            m
        };
        let verts = [
            [-0.3f32, 0.0, 0.2],
            [0.3, 0.0, 0.2],
            [0.0, 0.4, 0.0],
            [0.3, 0.4, 0.0],
        ];
        let mut frame = vec![1u8, 0u8, 0u8, 0u8]; // Mesh, plain visual
        frame.extend(0u16.to_le_bytes()); // parent = 0
        for v in [0.0f32, 1.0, 0.8, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            frame.extend(v.to_le_bytes());
        }
        frame.push(0x11); // visible/on
        frame.push(b"WINDOW_F".len() as u8);
        frame.extend_from_slice(b"WINDOW_F");
        frame.push(0); // properties
        frame.extend(0u16.to_le_bytes()); // instance_id = 0
        frame.push(2); // 2 LODs
        for distance in [0.0f32, 15.0f32] {
            frame.extend(distance.to_le_bytes());
            frame.extend((verts.len() as u16).to_le_bytes());
            for v in verts {
                for c in [v[0], v[1], v[2], 0.0, 1.0, 0.0, 0.0, 0.0] {
                    frame.extend(c.to_le_bytes());
                }
            }
            frame.push(2); // 2 face groups per LOD using materials 1 and 2
            for (tri, mat_id) in [([0u16, 1, 2], 1u16), ([1u16, 3, 2], 2u16)] {
                frame.extend(1u16.to_le_bytes()); // 1 triangle
                for idx in tri {
                    frame.extend(idx.to_le_bytes());
                }
                frame.extend(mat_id.to_le_bytes());
            }
        }
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0u8; 8]);
        bytes.extend(2u16.to_le_bytes()); // 2 distinct glass materials
        bytes.extend(make_mat(0.8));
        bytes.extend(make_mat(0.5));
        bytes.extend(1u16.to_le_bytes()); // 1 frame
        bytes.extend(frame);
        bytes.push(0); // LoadAnimCount
        bytes
    }

    fn frame_all_lod_group_materials(
        session: &MissionLoadSession,
        frame: FrameKey,
    ) -> (MeshObjectKey, Vec<(u32, u32, MaterialKey)>) {
        let object = session
            .arena
            .frame_object_resources(frame)
            .unwrap()
            .unwrap();
        let res = session.arena.loaded_visual_resources().unwrap();
        let mesh = res.object_mesh(object).unwrap().unwrap();
        let lod_count = res.deform_mesh_lod_count(mesh, 0).unwrap();
        let mut out = Vec::new();
        for lod_idx in 0..lod_count {
            let level = res.deform_mesh_lod(mesh, 0, lod_idx).unwrap().unwrap();
            let mut fg_idx = 0u32;
            while let Some(fg) = res.deform_lod_face_group(level, fg_idx).unwrap() {
                let mat = res.deform_face_group_material(fg).unwrap().unwrap();
                out.push((lod_idx, fg_idx, mat));
                fg_idx += 1;
            }
        }
        (mesh, out)
    }

    #[test]
    fn stage1_cracked_multi_lod_multi_group_glass_restores_cleanly_on_vehicle_repair() {
        let fixture = TestFixture::new("m67-crack-multi-lod-repair");
        let car_4ds = multi_lod_multi_group_glass_4ds();
        fixture.write("Models/MultiLodGlassCar.4ds", &car_4ds);
        fixture.write("maps/2ft19r.bmp", &make_test_bmp(210));
        fixture.write("maps/2ft19r+.bmp", &make_test_bmp(128));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // 1. Shared cached car pair: cracking Car A swaps all 2 LODs x 2 face groups on an
        //    isolated mesh, leaving sibling Car B pristine; repairing Car A restores everything.
        let (car_a, frame_a) = spawn_cached_car_actor(
            &mut session,
            scene,
            b"MultiLodGlassCar.i3d",
            [2.0, 0.0, 4.0],
        );
        let (_car_b, frame_b) = spawn_cached_car_actor(
            &mut session,
            scene,
            b"MultiLodGlassCar.i3d",
            [8.0, 0.0, 4.0],
        );
        let win_a = find_test_child(&session.arena, frame_a, b"WINDOW_F");
        let win_b = find_test_child(&session.arena, frame_b, b"WINDOW_F");

        let (orig_mesh_a, orig_mats_a) = frame_all_lod_group_materials(&session, win_a);
        let (orig_mesh_b, orig_mats_b) = frame_all_lod_group_materials(&session, win_b);
        assert_eq!(orig_mesh_a, orig_mesh_b);
        assert_eq!(orig_mats_a.len(), 4);
        assert_eq!(orig_mats_a, orig_mats_b);

        assert!(session.crack_or_shatter_glass_frame(win_a, [0.0, 0.0, 1.0], false));
        assert_eq!(session.gameplay_tick.cracked_glass_frames.len(), 1);
        assert_eq!(session.gameplay_tick.cracked_glass_frames[0].swaps.len(), 4);
        assert_eq!(
            session.gameplay_tick.cracked_glass_frames[0]
                .cracked_materials
                .len(),
            2
        );

        let cracked_tex = session
            .gameplay_tick
            .cracked_glass_texture
            .expect("cracked glass texture cached");
        let (cracked_mesh_a, cracked_mats_a) = frame_all_lod_group_materials(&session, win_a);
        assert_ne!(cracked_mesh_a, orig_mesh_a);
        assert_eq!(cracked_mats_a.len(), 4);
        for (&(_, _, orig_m), &(_, _, cracked_m)) in orig_mats_a.iter().zip(&cracked_mats_a) {
            assert_ne!(cracked_m, orig_m);
            let mat = session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .objects()
                .managed()
                .resources()
                .material(cracked_m)
                .unwrap();
            assert_eq!(mat.texture, Some(cracked_tex));
        }
        // Sibling Car B must remain completely untouched across all LODs and face groups.
        assert_eq!(
            frame_all_lod_group_materials(&session, win_b),
            (orig_mesh_b, orig_mats_b)
        );

        // Vehicle repair must restore Stage-1 cracked glass cleanly and drop unused texture.
        session.repair_script_car(car_a);
        assert!(session.gameplay_tick.cracked_glass_frames.is_empty());
        assert!(session.gameplay_tick.cracked_glass_texture.is_none());
        assert_eq!(
            frame_all_lod_group_materials(&session, win_a),
            (orig_mesh_a, orig_mats_a)
        );
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0
        );

        // 2. Unshared car (in-place multi-LOD/multi-group material swap) -> vehicle repair.
        let (unshared_car, unshared_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/MultiLodGlassCar.4ds",
            [14.0, 0.0, 4.0],
            [0.0, 0.0, 1.0],
        );
        let win_u = find_test_child(&session.arena, unshared_frame, b"WINDOW_F");
        let (orig_mesh_u, orig_mats_u) = frame_all_lod_group_materials(&session, win_u);
        assert_eq!(orig_mats_u.len(), 4);

        assert!(session.crack_or_shatter_glass_frame(win_u, [0.0, 0.0, 1.0], false));
        assert_eq!(session.gameplay_tick.cracked_glass_frames.len(), 1);
        assert!(session.gameplay_tick.cracked_glass_frames[0]
            .orig_mesh
            .is_none());
        assert_eq!(session.gameplay_tick.cracked_glass_frames[0].swaps.len(), 4);
        let (after_mesh_u, cracked_mats_u) = frame_all_lod_group_materials(&session, win_u);
        assert_eq!(after_mesh_u, orig_mesh_u);
        for (&(_, _, orig_m), &(_, _, cracked_m)) in orig_mats_u.iter().zip(&cracked_mats_u) {
            assert_ne!(cracked_m, orig_m);
        }

        session.repair_script_car(unshared_car);
        assert!(session.gameplay_tick.cracked_glass_frames.is_empty());
        assert!(session.gameplay_tick.cracked_glass_texture.is_none());
        assert_eq!(
            frame_all_lod_group_materials(&session, win_u),
            (orig_mesh_u, orig_mats_u)
        );
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0
        );

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn phase1_crash_parity_bridge_executes_car_core_filters_col_info_was_collision_and_audio_tiers()
    {
        let make_input = |speed_drop: f32,
                          world_inward: [f32; 3],
                          other_car_actor_id: Option<u32>,
                          surface_material: u8,
                          coll_flags: u32| CrashParityInput {
            car_actor_id: 42,
            car_frame_id: 100,
            car_pos: [0.0, 0.0, 0.0],
            car_velocity: [0.0, 0.0, speed_drop],
            car_forward: [0.0, 0.0, 1.0],
            car_right: [1.0, 0.0, 0.0],
            car_speed_mps: speed_drop,
            car_health: 100.0,
            speed_drop,
            world_impact: [0.0, 0.55, 1.95],
            world_inward,
            world_outward: [-world_inward[0], 0.25, -world_inward[2]],
            other_car_actor_id,
            surface_material,
            coll_flags,
            candidate_wheel_slot: 0,
            punctured_wheels: [false; 4],
            driven_by_player: true,
            inside_view: false,
            crash_seed: 7,
            camera_pos: [0.0, 2.0, -5.0],
        };

        // 1. Heavy static head-on impact: Actor_Col_Info (800,000 kg, f2 = -1.0),
        //    Was_Collision (hit_front, debris + flash requests), CrashSnd tier 2, DamageVehicle.
        let static_heavy =
            evaluate_vehicle_crash_parity(&make_input(14.0, [0.0, 0.0, -1.0], None, 0, 0));
        assert!(static_heavy.body_collision_accepted);
        assert!(static_heavy.wheel_collision_accepted);
        let static_col = static_heavy.col_info.expect("static Actor_Col_Info");
        assert_eq!(static_col.mass, 800_000.0);
        assert_eq!(static_col.f2, -1.0);
        assert!(static_heavy.hit_front);
        assert!(!static_heavy.hit_rear);
        assert_eq!(static_heavy.crash_audio_tier, Some(2));
        assert!(static_heavy.crash_audio_intensity >= 0.80);
        assert!(static_heavy.motor_damage_applied);
        assert!(static_heavy.flash_init.is_some());
        let debris_req = static_heavy
            .debris_request
            .expect("Was_Collision must emit debris request for power > 6");
        assert_eq!(debris_req.count, 10);
        let pieces = sample_crash_debris_burst_parity(&debris_req, 7);
        assert_eq!(pieces.len(), 10);
        assert!(pieces
            .iter()
            .all(|p| p.velocity.is_finite() && p.roll_speed.is_finite()));
        assert!(pieces.iter().any(|p| p.roll_speed > 7.5));

        // 2. Dynamic car-to-car rear impact: Actor_Col_Info (1400 kg, f2 = -1.2), hit_rear.
        let car_rear =
            evaluate_vehicle_crash_parity(&make_input(8.0, [0.0, 0.0, 1.0], Some(99), 0, 0));
        let car_col = car_rear.col_info.expect("dynamic ACTOR_CAR Actor_Col_Info");
        assert_eq!(car_col.mass, 1400.0);
        assert_eq!(car_col.f2, -1.2);
        assert!(car_rear.hit_rear);
        assert!(!car_rear.hit_front);
        assert_eq!(car_rear.crash_audio_tier, Some(1));

        // 3. Surface filtering through Collision_Filter_Body & Collision_Filter_Wheel:
        //    MAT_WATER_DEATH filters both body & wheel and triggers water splash;
        //    MAT_MASLOVKA filters both; MAT_CRASH + COLLHF_NONFACE spawns crash model.
        let water = evaluate_vehicle_crash_parity(&make_input(
            10.0,
            [0.0, 0.0, -1.0],
            None,
            car_parity::MAT_WATER_DEATH as u8,
            0,
        ));
        assert!(!water.body_collision_accepted);
        assert!(!water.wheel_collision_accepted);
        assert!(water.water_splash_triggered);

        let maslovka = evaluate_vehicle_crash_parity(&make_input(
            10.0,
            [0.0, 0.0, -1.0],
            None,
            car_parity::MAT_MASLOVKA as u8,
            0,
        ));
        assert!(!maslovka.body_collision_accepted);
        assert!(!maslovka.wheel_collision_accepted);

        let crash_obj = evaluate_vehicle_crash_parity(&make_input(
            10.0,
            [0.0, 0.0, -1.0],
            None,
            car_parity::MAT_CRASH as u8,
            car_parity::COLLHF_NONFACE,
        ));
        assert!(!crash_obj.body_collision_accepted);
        assert_eq!(crash_obj.crash_models_created, 1);

        // 4. Extreme crash (> 20 m/s) hits CrashSnd tier 3 and stalls the engine.
        let extreme =
            evaluate_vehicle_crash_parity(&make_input(25.0, [0.0, 0.0, -1.0], None, 0, 0));
        assert_eq!(extreme.crash_audio_tier, Some(3));
        assert!(extreme.engine_stalled);
    }

    #[test]
    fn phase1_debris_and_flash_parity_drive_live_sparks_and_glass_shards() {
        // Glass parity decision via VehicleEffectsSounds::prepare_deform_zone + set_callback_bg + deform.
        let stage1 = evaluate_glass_break_parity(false, false, false, [0.0, 0.0, 1.0]);
        assert!(stage1.should_crack);
        assert!(!stage1.should_shatter);
        assert_eq!(stage1.sound_cue, None);

        let stage2_ext = evaluate_glass_break_parity(true, false, false, [0.0, 0.0, 1.0]);
        assert!(!stage2_ext.should_crack);
        assert!(stage2_ext.should_shatter);
        assert_eq!(stage2_ext.sound_cue.as_deref(), Some("glass_break_out"));

        let forced_int = evaluate_glass_break_parity(false, true, true, [0.0, 0.0, 1.0]);
        assert!(!forced_int.should_crack);
        assert!(forced_int.should_shatter);
        assert_eq!(forced_int.sound_cue.as_deref(), Some("glass_break_in"));

        // Live session spark & glass-shard generation through DebrisSystem::generate_flash / generate_debris.
        let fixture = TestFixture::new("phase1-debris-flash-live");
        let pane_verts = [[-0.3, 0.0, 0.2], [0.3, 0.0, 0.2], [0.0, 0.4, 0.0]];
        let pane_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[mesh_frame_bytes(
            0,
            [0.0, 1.0, 0.8],
            b"WINDOW_F",
            &pane_verts,
            &pane_tris,
            None,
        )]);
        fixture.write("Models/ParityGlassCar.4ds", &car_4ds);
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (_car, car_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/ParityGlassCar.4ds",
            [1.0, 0.0, 3.0],
            [0.0, 0.0, 1.0],
        );
        let windshield = find_test_child(&session.arena, car_frame, b"WINDOW_F");

        let hit_pt = [1.0, 0.7, 4.5];
        session.emit_crash_metal_sparks(hit_pt, [0.0, 0.3, -1.0], 5);
        assert_eq!(session.gameplay_tick.ballistics_fx.sparks.len(), 5);
        for spark in &session.gameplay_tick.ballistics_fx.sparks {
            assert_eq!(spark.world_pos, Some(hit_pt));
            let vel = spark.world_vel.expect("spark world velocity");
            assert!(vel.iter().all(|v| v.is_finite()));
            assert!(vel[1] >= 0.8);
            assert!((120..=600).contains(&spark.life_ms));
        }

        assert!(session.crack_or_shatter_glass_frame(windshield, [0.0, 0.0, 1.0], true));
        assert_eq!(
            session.gameplay_tick.glass_shards.len(),
            GLASS_SHATTER_SHARD_COUNT
        );
        assert!(session.gameplay_tick.glass_shards.iter().all(|s| {
            s.pos.iter().all(|v| v.is_finite())
                && s.vel.iter().all(|v| v.is_finite())
                && s.rot_vel.is_finite()
                && s.half_size > 0.0
        }));
        assert!(session
            .gameplay_tick
            .glass_shards
            .iter()
            .any(|s| s.rot_vel.abs() > 7.5));

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn phase1_deform_part_tyre_break_and_vehicle_repair_execute_through_parity() {
        assert_eq!(
            record_deform_vehicle_part_parity(7, FrameKey(55), [0.0, 0.5, 1.8], [0.0, 0.0, -1.0]),
            1
        );
        let repair = run_vehicle_repair_parity(7, FrameKey(55));
        assert_eq!(repair.scratches_cleared, 1);
        assert_eq!(repair.fire_holes_cleared, 1);

        let ext_cue = evaluate_tyre_break_audio_parity(1, false);
        assert!(ext_cue.played);
        assert_eq!(ext_cue.wheel_local_pos, WHEEL_SLOT_LOCAL_OFFSETS[1]);
        assert_eq!(ext_cue.volume, 1.0);

        let int_cue = evaluate_tyre_break_audio_parity(0, true);
        assert!(int_cue.played);
        assert_eq!(int_cue.wheel_local_pos, [0.0, 0.0, 0.0]);

        // Live crash -> puncture -> restore_vehicle_deform_backups / restore_punctured_wheels round-trip.
        let fixture = TestFixture::new("phase1-crash-repair-live");
        let body_verts = [
            [-0.7, 0.2, 1.8],
            [0.0, 0.6, 1.95],
            [0.7, 0.2, 1.8],
        ];
        let wheel_verts = [[-0.2, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.3, 0.0]];
        let car_4ds = four_ds_with_material(&[
            mesh_frame_bytes(0, [0.0; 3], b"BODY", &body_verts, &[[0, 1, 2]], None),
            mesh_frame_bytes(0, [-0.75, 0.35, 1.2], b"WHL0", &wheel_verts, &[[0, 1, 2]], None),
        ]);
        fixture.write("Models/ParityRepairCar.4ds", &car_4ds);
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (_car, car_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/ParityRepairCar.4ds",
            [0.0, 0.0, 4.0],
            [0.0, 0.0, 1.0],
        );

        session.handle_vehicle_crash(car_frame, 12.0, None);
        assert!(!session.gameplay_tick.vehicle_deform_backup.is_empty());
        assert!(session.gameplay_tick.punctured_wheels_for_car(car_frame)[0]);
        assert!(!session.gameplay_tick.ballistics_fx.sparks.is_empty());
        assert!(session.gameplay_tick.crash_audio_intensity >= 0.80);

        session.restore_vehicle_deform_backups();
        session.restore_punctured_wheels();
        assert!(session.gameplay_tick.vehicle_deform_backup.is_empty());
        assert!(!session.gameplay_tick.punctured_wheels_for_car(car_frame)[0]);

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
