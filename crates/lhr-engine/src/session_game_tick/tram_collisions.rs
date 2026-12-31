//! Transfer the host player's live pedestrian spheres across a tram ride and
//! evaluate live tram/railway/wagon/turnout OBB bounds, broadphase proximity,
//! and collision velocity through VC6-matched parity kernels.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, FrameKey, GameplaySessionState, MissionLoadSession};
use crate::actor_world::{
    live_frame_key, ActorSource, ActorVtable, ActorWorld, ActorWorldError,
};
use crate::derived_scene_actors::{TurnoutActorState, WagonActorState};
use crate::game_collision::{DynamicCollisionKey, DYNCOLLF_LOWER, DYNCOLLF_UPPER};
use crate::human_actor::{DynCollUpdateSlot, ACTOR_RAILWAY};
use crate::mesh_bounds::MeshBoundVolume;
use crate::model_loading::ModelArena;
use crate::native_transform::SMatrix;
use crate::railway_actor::RailwayState;
use lhr_decomp_parity::car_actor_methods as vc6_car_actor;
use lhr_decomp_parity::vc6_railway_wagon_parity as vc6_rail;

#[cfg(test)]
#[path = "tram_collision_tests.rs"]
mod tests;

/// Live VC6-matched railway/wagon/turnout collision & kinematics snapshot
/// evaluated directly through `lhr_decomp_parity::vc6_railway_wagon_parity`
/// and `lhr_decomp_parity::car_actor_methods`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TramParityEvaluation {
    /// 2D XZ outline polygon from `RailwayCore::get_bound_points_2d`
    /// (`C_railway::GetBoundPoints2D`, `0x00498180`).
    pub(super) bound_points_2d: Vec<[f32; 2]>,
    /// World velocity vector from `RailwayCore::get_actor_speed`
    /// (`C_railway::GetActorSpeed`, `0x00498a80`).
    pub(super) actor_speed: [f32; 3],
    /// Broadphase moving-sphere proximity from `RailwayCore::is_possible_coll`
    /// (`C_railway::IsPossibleColl`, `0x0048d890`), storing `(dist, coll_actor)`.
    pub(super) possible_coll: Option<(f32, u32)>,
    /// Nearest active `C_turnout` collision-sphere proximity via
    /// `TurnoutCore::update` (`C_turnout::SetCollPos`) and
    /// `car_actor_methods::possible_coll_sphere`.
    pub(super) nearest_turnout_hit: Option<(f32, u32)>,
    /// Nearest active `C_wagon` broadphase proximity via `WagonCore::update`
    /// and `car_actor_methods::possible_coll_sphere`.
    pub(super) nearest_wagon_hit: Option<(f32, u32)>,
}

impl TramParityEvaluation {
    fn is_finite(&self) -> bool {
        self.bound_points_2d
            .iter()
            .all(|p| p[0].is_finite() && p[1].is_finite())
            && self.actor_speed.iter().all(|v| v.is_finite())
            && self.possible_coll.is_none_or(|(d, _)| d.is_finite())
            && self.nearest_turnout_hit.is_none_or(|(d, _)| d.is_finite())
            && self.nearest_wagon_hit.is_none_or(|(d, _)| d.is_finite())
    }
}

#[derive(Clone, Copy, Debug)]
struct LiveProbeInput {
    actor_id: u32,
    pos: [f32; 3],
    move_vec: [f32; 3],
    radius: f32,
}

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

fn vec3_from_array(v: [f32; 3]) -> vc6_rail::Vec3 {
    vc6_rail::Vec3::new(
        finite_or_zero(v[0]),
        finite_or_zero(v[1]),
        finite_or_zero(v[2]),
    )
}

fn array_from_vec3(v: vc6_rail::Vec3) -> [f32; 3] {
    [
        finite_or_zero(v.x),
        finite_or_zero(v.y),
        finite_or_zero(v.z),
    ]
}

fn mat4_from_smatrix(matrix: SMatrix) -> vc6_rail::Mat4 {
    vc6_rail::Mat4 {
        m: std::array::from_fn(|row| {
            std::array::from_fn(|col| finite_or_zero(matrix.elements[row * 4 + col]))
        }),
    }
}

fn sanitize_bvolume(raw: Option<MeshBoundVolume>, half_length: f32) -> vc6_rail::BVolume {
    if let Some(vol) = raw {
        let valid_bbox = (0..3).all(|axis| {
            vol.bbox[0][axis].is_finite()
                && vol.bbox[1][axis].is_finite()
                && vol.bbox[0][axis] <= vol.bbox[1][axis]
                && vol.bbox[0][axis].abs() < 1.0e6
                && vol.bbox[1][axis].abs() < 1.0e6
        });
        let non_empty =
            valid_bbox && (0..3).any(|axis| (vol.bbox[1][axis] - vol.bbox[0][axis]) > 1.0e-4);
        if non_empty {
            let min = vec3_from_array(vol.bbox[0]);
            let max = vec3_from_array(vol.bbox[1]);
            let center = if vol.center.iter().all(|v| v.is_finite()) {
                vec3_from_array(vol.center)
            } else {
                vc6_rail::Vec3::new(
                    (min.x + max.x) * 0.5,
                    (min.y + max.y) * 0.5,
                    (min.z + max.z) * 0.5,
                )
            };
            let radius = if vol.radius.is_finite() && vol.radius > 0.0 {
                vol.radius
            } else {
                ((max - min) * 0.5).magnitude()
            };
            return vc6_rail::BVolume {
                bbox: vc6_rail::BBox { min, max },
                bsphere: vc6_rail::BSphere {
                    pos: center,
                    radius,
                },
            };
        }
    }
    let half_z = if half_length.is_finite() && half_length > 0.25 {
        half_length
    } else {
        4.0
    };
    let min = vc6_rail::Vec3::new(-1.1, 0.0, -half_z);
    let max = vc6_rail::Vec3::new(1.1, 3.0, half_z);
    let half_ext = vc6_rail::Vec3::new(1.1, 1.5, half_z);
    vc6_rail::BVolume {
        bbox: vc6_rail::BBox { min, max },
        bsphere: vc6_rail::BSphere {
            pos: vc6_rail::Vec3::new(0.0, 1.5, 0.0),
            radius: half_ext.magnitude(),
        },
    }
}

fn populate_sim_frame_from_arena(
    rail_world: &mut vc6_rail::RailWorld,
    fid: vc6_rail::FrameId,
    frame: FrameKey,
    arena: &mut ModelArena,
    fallback_bound: Option<MeshBoundVolume>,
    half_length: f32,
) -> ([f32; 3], [f32; 3]) {
    let pos = arena
        .frame_world_position(frame)
        .unwrap_or([0.0, 0.0, 0.0]);
    let dir = arena
        .frame_world_direction(frame)
        .unwrap_or([0.0, 0.0, 1.0]);
    let world_mat = arena
        .world_matrix(frame)
        .map(mat4_from_smatrix)
        .unwrap_or(vc6_rail::Mat4::IDENTITY);
    let hr_bvol = sanitize_bvolume(
        arena.hr_bound_volume(frame).ok().or(fallback_bound),
        half_length,
    );
    if let Some(sf) = rail_world.frames.get_mut(&fid) {
        sf.pos = vec3_from_array(pos);
        let dir_v = vec3_from_array(dir);
        sf.set_dir(
            if dir_v.is_null() {
                vc6_rail::Vec3::UNIT_Z
            } else {
                dir_v.normalized()
            },
            0.0,
        );
        sf.local_matrix = world_mat;
        sf.world_matrix = world_mat;
        sf.hr_bvol = hr_bvol;
    }
    (pos, dir)
}

fn build_live_railway_core(
    railway_actor: ActorReferenceId,
    railway_state: &RailwayState,
    main_frame: FrameKey,
    arena: &mut ModelArena,
) -> (vc6_rail::RailWorld, vc6_rail::RailwayCore, Option<vc6_rail::FrameId>) {
    let mut rail_world = vc6_rail::RailWorld::default();
    let main_fid = rail_world.create_frame(vc6_rail::FRAME_MODEL, "live_railway_main");
    let mut core = vc6_rail::RailwayCore::new(railway_actor.identity());
    let _ = core.init(Some(main_fid), &mut rail_world);

    let rt = railway_state.runtime();
    let raw_vehicle_len = rt.map_or_else(|| railway_state.vehicle_length(), |r| r.vehicle_length);
    let raw_wagon_len = rt.map_or_else(|| railway_state.wagon_length(), |r| r.wagon_length);
    let vehicle_length = if raw_vehicle_len.is_finite() && raw_vehicle_len > 0.5 {
        raw_vehicle_len
    } else {
        8.0
    };
    let wagon_length = if raw_wagon_len.is_finite() && raw_wagon_len > 0.5 {
        raw_wagon_len
    } else {
        17.0
    };

    let (main_pos, main_dir) = populate_sim_frame_from_arena(
        &mut rail_world,
        main_fid,
        main_frame,
        arena,
        rt.map(|r| r.bound),
        vehicle_length * 0.5,
    );

    let main_dir_v = vec3_from_array(main_dir);
    core.base.pos = vec3_from_array(main_pos);
    core.base.dir = if main_dir_v.is_null() {
        vc6_rail::Vec3::UNIT_Z
    } else {
        main_dir_v.normalized()
    };
    core.vehicle_length = vehicle_length;
    core.wagon_length = wagon_length;
    core.max_speed = finite_or_zero(rt.map_or_else(|| railway_state.max_speed(), |r| r.max_speed));
    core.acceleration =
        finite_or_zero(rt.map_or_else(|| railway_state.acceleration(), |r| r.acceleration));
    core.vehicle_mass =
        finite_or_zero(rt.map_or_else(|| railway_state.vehicle_mass(), |r| r.vehicle_mass));
    core.drive_speed = finite_or_zero(rt.map_or(0.0, |r| r.drive_speed));
    core.safe_speed = finite_or_zero(rt.map_or(core.max_speed, |r| r.safe_speed));
    core.rlw_state = rt.map_or(vc6_rail::RLW_DRIVE, |r| r.rlw_state);
    core.metro = rt.is_some_and(|r| r.metro);

    core.wagon_frames.clear();
    core.wagon_pos.clear();
    core.wagon_dirs.clear();
    if let Some(rt) = rt {
        for (idx, wf_opt) in rt.wagon_frames.iter().enumerate() {
            if let Some(wf) = wf_opt.filter(|&f| arena.frame(f).is_ok()) {
                let wfid = rail_world.create_frame(vc6_rail::FRAME_MODEL, format!("live_wagon_{idx}"));
                let (wpos, wdir) = populate_sim_frame_from_arena(
                    &mut rail_world,
                    wfid,
                    wf,
                    arena,
                    None,
                    wagon_length * 0.5,
                );
                let wdir_v = vec3_from_array(wdir);
                core.wagon_frames.push(Some(wfid));
                core.wagon_pos.push(vec3_from_array(wpos));
                core.wagon_dirs.push(if wdir_v.is_null() {
                    vc6_rail::Vec3::UNIT_Z
                } else {
                    wdir_v.normalized()
                });
                continue;
            }
            if let Some(&wpos) = rt.wagon_pos.get(idx) {
                let wdir = rt.wagon_dirs.get(idx).copied().unwrap_or([0.0, 0.0, 1.0]);
                let wdir_v = vec3_from_array(wdir);
                core.wagon_frames.push(None);
                core.wagon_pos.push(vec3_from_array(wpos));
                core.wagon_dirs.push(if wdir_v.is_null() {
                    vc6_rail::Vec3::UNIT_Z
                } else {
                    wdir_v.normalized()
                });
            }
        }
    }
    core.num_wagons = core.wagon_pos.len();
    (rail_world, core, Some(main_fid))
}

fn evaluate_turnout_proximity(
    turnout_id: u32,
    turnout: &TurnoutActorState,
    pos: [f32; 3],
    dir: [f32; 3],
    probe: &LiveProbeInput,
) -> Option<(f32, u32)> {
    let mut rail_world = vc6_rail::RailWorld::default();
    let fid = rail_world.create_frame(vc6_rail::FRAME_MODEL, "live_turnout");
    let mut core = vc6_rail::TurnoutCore::new(turnout_id);
    if !core.init(Some(fid), &mut rail_world) {
        return None;
    }
    let dir_v = vec3_from_array(dir);
    let unit_dir = if dir_v.is_null() {
        vc6_rail::Vec3::UNIT_Z
    } else {
        dir_v.normalized()
    };
    let angle = finite_or_zero(turnout.angle);
    core.switched = turnout.switched;
    core.max_angle = finite_or_zero(turnout.max_angle);
    core.turn_speed = finite_or_zero(turnout.turn_speed);
    core.state = turnout.state as i32;
    core.angle = angle;
    core.base.pos = vec3_from_array(pos);
    core.base.dir = unit_dir;
    if let Some(sf) = rail_world.frames.get_mut(&fid) {
        sf.pos = core.base.pos;
        sf.set_dir(unit_dir, angle);
    }
    let cid = rail_world.dyn_insert(vc6_rail::DynCollObject {
        coll_type: vc6_rail::DYNCOLL_SPHERE,
        frame: Some(fid),
        owner_actor: Some(turnout_id),
        bsphere: vc6_rail::BSphere {
            pos: core.base.pos,
            radius: 0.2,
        },
        flags: 0,
        ..vc6_rail::DynCollObject::default()
    });
    core.coll_id = Some(cid);
    core.update(0, &mut rail_world);
    let center = core.coll_bsphere_pos;
    let t = vc6_car_actor::possible_coll_sphere(
        0.2,
        vc6_car_actor::Vec3::new(center.x, center.y, center.z),
        vc6_car_actor::Vec3::new(
            finite_or_zero(probe.pos[0]),
            finite_or_zero(probe.pos[1]),
            finite_or_zero(probe.pos[2]),
        ),
        vc6_car_actor::Vec3::new(
            finite_or_zero(probe.move_vec[0]),
            finite_or_zero(probe.move_vec[1]),
            finite_or_zero(probe.move_vec[2]),
        ),
        finite_or_zero(probe.radius).max(0.0),
    );
    if t.is_finite() && (0.0..=1.0).contains(&t) {
        Some((t, turnout_id))
    } else {
        None
    }
}

fn evaluate_wagon_proximity(
    wagon_id: u32,
    wagon: &WagonActorState,
    pos: [f32; 3],
    dir: [f32; 3],
    probe: &LiveProbeInput,
) -> Option<(f32, u32)> {
    let mut rail_world = vc6_rail::RailWorld::default();
    let fid = rail_world.create_frame(vc6_rail::FRAME_MODEL, "live_wagon");
    let mut core = vc6_rail::WagonCore::new(wagon_id);
    if !core.init(Some(fid), &mut rail_world) {
        return None;
    }
    let wagon_len = if wagon.wagon_length.is_finite() && wagon.wagon_length > 0.5 {
        wagon.wagon_length
    } else {
        9.4
    };
    let vehicle_len = if wagon.vehicle_length.is_finite() && wagon.vehicle_length > 0.5 {
        wagon.vehicle_length
    } else {
        5.2
    };
    let dir_v = vec3_from_array(dir);
    let unit_dir = if dir_v.is_null() {
        vc6_rail::Vec3::UNIT_Z
    } else {
        dir_v.normalized()
    };
    core.base.pos = vec3_from_array(pos);
    core.base.dir = unit_dir;
    core.vehicle_length = vehicle_len;
    core.wagon_length = wagon_len;
    core.max_speed = finite_or_zero(wagon.max_speed);
    core.acceleration = finite_or_zero(wagon.acceleration);
    core.drive_speed = finite_or_zero(wagon.drive_speed);
    core.safe_speed = finite_or_zero(wagon.safe_speed);
    core.stopped = wagon.stopped;
    core.deactivate_count = 0;
    core.inv_wheel_radius = if wagon.inv_wheel_radius.is_finite() && wagon.inv_wheel_radius > 0.0 {
        wagon.inv_wheel_radius
    } else {
        1.0
    };
    let bvol = sanitize_bvolume(None, wagon_len * 0.5);
    if let Some(sf) = rail_world.frames.get_mut(&fid) {
        sf.pos = core.base.pos;
        sf.set_dir(unit_dir, 0.0);
        sf.hr_bvol = bvol;
        sf.recompute_matrices();
    }
    let cid = rail_world.dyn_insert(vc6_rail::DynCollObject {
        coll_type: vc6_rail::DYNCOLL_OBB,
        frame: Some(fid),
        owner_actor: Some(wagon_id),
        bbox: bvol.bbox,
        bsphere: vc6_rail::BSphere {
            pos: core.base.pos,
            radius: wagon_len * 0.5,
        },
        flags: vc6_rail::DYNCOLLF_RAIL,
        ..vc6_rail::DynCollObject::default()
    });
    core.coll_id = Some(cid);
    core.update(0, &mut rail_world);
    let sphere = rail_world.colls.get(&cid).map_or(
        vc6_rail::BSphere {
            pos: core.base.pos,
            radius: wagon_len * 0.5,
        },
        |c| c.bsphere,
    );
    let wagon_vel = core.base.dir * core.drive_speed;
    let rel_move = vc6_car_actor::Vec3::new(
        finite_or_zero(probe.move_vec[0]) - finite_or_zero(wagon_vel.x),
        finite_or_zero(probe.move_vec[1]) - finite_or_zero(wagon_vel.y),
        finite_or_zero(probe.move_vec[2]) - finite_or_zero(wagon_vel.z),
    );
    let t = vc6_car_actor::possible_coll_sphere(
        finite_or_zero(sphere.radius).max(0.0),
        vc6_car_actor::Vec3::new(sphere.pos.x, sphere.pos.y, sphere.pos.z),
        vc6_car_actor::Vec3::new(
            finite_or_zero(probe.pos[0]),
            finite_or_zero(probe.pos[1]),
            finite_or_zero(probe.pos[2]),
        ),
        rel_move,
        finite_or_zero(probe.radius).max(0.0),
    );
    if t.is_finite() && (0.0..=1.0).contains(&t) {
        Some((t, wagon_id))
    } else {
        None
    }
}

fn evaluate_live_tram_parity(
    world: &ActorWorld,
    arena: &mut ModelArena,
    railway: ActorReferenceId,
    frame: FrameKey,
    probe: &LiveProbeInput,
) -> Result<TramParityEvaluation, String> {
    let railway_state = world.railway(railway).map_err(tram_error)?;
    let main_frame = world
        .state(railway)
        .ok()
        .and_then(|st| st.frame)
        .and_then(|fref| live_frame_key(arena, fref).ok())
        .unwrap_or(frame);
    let (rail_world, core, main_fid) =
        build_live_railway_core(railway, railway_state, main_frame, arena);

    let mut raw_bounds: Vec<vc6_rail::Vec2> = Vec::new();
    let _ = core.get_bound_points_2d(&mut raw_bounds, main_fid, &rail_world);
    let bound_points_2d = raw_bounds
        .into_iter()
        .map(|p| [finite_or_zero(p.x), finite_or_zero(p.y)])
        .collect();

    let actor_speed = array_from_vec3(core.get_actor_speed(&rail_world));

    let possible_coll = core
        .is_possible_coll(&vc6_rail::PossibleCollQuery {
            actor_id: probe.actor_id,
            act_pos: vec3_from_array(probe.pos),
            act_move: vec3_from_array(probe.move_vec),
            radius: finite_or_zero(probe.radius).max(0.0),
        })
        .filter(|hit| hit.dist.is_finite())
        .map(|hit| (hit.dist, hit.coll_actor));

    let mut seen: Vec<ActorReferenceId> = Vec::new();
    let mut nearest_turnout_hit: Option<(f32, u32)> = None;
    let mut nearest_wagon_hit: Option<(f32, u32)> = None;
    for source in [ActorSource::Primary, ActorSource::Static, ActorSource::Active] {
        for slot in world.source(source) {
            let Some(actor) = *slot else { continue };
            if seen.contains(&actor) {
                continue;
            }
            let Ok(st) = world.state(actor) else {
                continue;
            };
            match st.vtable {
                ActorVtable::Turnout => {
                    seen.push(actor);
                    let Ok(turnout) = world.turnout(actor) else {
                        continue;
                    };
                    let (pos, dir) = st
                        .frame
                        .and_then(|fref| live_frame_key(arena, fref).ok())
                        .map_or((st.pos(), st.dir()), |key| {
                            (
                                arena.frame_world_position(key).unwrap_or_else(|_| st.pos()),
                                arena
                                    .frame_world_direction(key)
                                    .unwrap_or_else(|_| st.dir()),
                            )
                        });
                    if let Some(hit) =
                        evaluate_turnout_proximity(actor.identity(), turnout, pos, dir, probe)
                            .filter(|hit| nearest_turnout_hit.is_none_or(|(best, _)| hit.0 < best))
                    {
                        nearest_turnout_hit = Some(hit);
                    }
                }
                ActorVtable::Wagon => {
                    seen.push(actor);
                    let Ok(wagon) = world.wagon(actor) else {
                        continue;
                    };
                    let (pos, dir) = st
                        .frame
                        .and_then(|fref| live_frame_key(arena, fref).ok())
                        .map_or((st.pos(), st.dir()), |key| {
                            (
                                arena.frame_world_position(key).unwrap_or_else(|_| st.pos()),
                                arena
                                    .frame_world_direction(key)
                                    .unwrap_or_else(|_| st.dir()),
                            )
                        });
                    if let Some(hit) =
                        evaluate_wagon_proximity(actor.identity(), wagon, pos, dir, probe)
                            .filter(|hit| nearest_wagon_hit.is_none_or(|(best, _)| hit.0 < best))
                    {
                        nearest_wagon_hit = Some(hit);
                    }
                }
                _ => {}
            }
        }
    }

    Ok(TramParityEvaluation {
        bound_points_2d,
        actor_speed,
        possible_coll,
        nearest_turnout_hit,
        nearest_wagon_hit,
    })
}

/// Keep the transferred keys even if the wagon disappears. Host railways
/// without GameInit have no vehicle list. Neither case may revive slots
/// that were already absent from the pedestrian grid when boarding.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TramRider {
    actor: ActorReferenceId,
    railway: ActorReferenceId,
    wagon: usize,
    keys: Vec<DynamicCollisionKey>,
    parity: TramParityEvaluation,
}

impl TramRider {
    fn wagon_list<'a>(
        &self,
        world: &'a mut ActorWorld,
    ) -> Option<&'a mut Vec<DynamicCollisionKey>> {
        world
            .railway_mut(self.railway)
            .ok()?
            .runtime_mut()?
            .dyn_colls
            .get_mut(self.wagon)
    }

    fn unlink(&self, world: &mut ActorWorld) {
        if let Some(list) = self.wagon_list(world) {
            list.retain(|key| !self.keys.contains(key));
        }
        if let Ok(human) = world.human_mut(self.actor) {
            if human.car() == Some(self.railway) {
                human.set_car(None);
                human.set_using_car(None);
            }
        }
    }
}

impl GameplaySessionState {
    /// Forced transfer to a car and terminal release have no on-foot step.
    pub(super) fn discard_tram_rider(&mut self, world: &mut ActorWorld) {
        if let Some(rider) = self.tram_rider.take() {
            rider.unlink(world);
        }
    }
}

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:2184-2205,
    // game/collision/g_c_glob.cpp:523-528. Transfer after LinkTo and Update.
    pub(super) fn board_tram_collisions(
        &mut self,
        player: Option<ActorReferenceId>,
        railway: ActorReferenceId,
        frame: FrameKey,
    ) -> Result<(), String> {
        let Some(actor) = player else { return Ok(()) };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing tram world")?
            .content
            .actors
            .world;
        let wagon = world
            .railway(railway)
            .map_err(tram_error)?
            .runtime()
            .and_then(|rt| rt.wagon_frames.iter().position(|&f| f == Some(frame)))
            .map_or(0, |i| i + 1);
        let (fallback_pos, sphere_radius, keys) = {
            let human = match world.human_mut(actor) {
                Ok(human) => human,
                Err(ActorWorldError::NotHuman) => return Ok(()),
                Err(error) => return Err(tram_error(error)),
            };
            let objects = &mut human.runtime.coll_objects;
            if objects.iter().all(Option::is_none) {
                return Ok(());
            }
            let mut sphere_radius = 0.45_f32;
            for (index, object) in objects.iter().enumerate() {
                let Some(object) = object else { continue };
                let expected = DynamicCollisionKey::Actor {
                    actor,
                    slot: index as u32,
                };
                if object.owner != Some(actor)
                    || object.key() != expected
                    || (object.in_cell() && self.collision.dynamic_cell(object).is_none())
                {
                    return Err("foreign tram passenger collision".into());
                }
                if object.sphere_radius.is_finite() && object.sphere_radius > 0.0 {
                    sphere_radius = sphere_radius.max(object.sphere_radius);
                }
            }
            let mut keys = Vec::new();
            for object in objects.iter_mut().rev().flatten().filter(|o| o.in_cell()) {
                self.collision
                    .dyn_get_in(object, &mut keys)
                    .map_err(tram_error)?;
            }
            human.set_car(Some(railway));
            human.set_using_car(None);
            human.set_wagon(wagon as i32);
            (human.runtime.pos, sphere_radius, keys)
        };
        let player_pos = world
            .state(actor)
            .ok()
            .and_then(|st| st.frame)
            .and_then(|fref| live_frame_key(&self.arena, fref).ok())
            .and_then(|key| self.arena.frame_world_position(key).ok())
            .unwrap_or(fallback_pos);
        let probe = LiveProbeInput {
            actor_id: actor.identity(),
            pos: player_pos,
            move_vec: [0.0; 3],
            radius: sphere_radius,
        };
        let parity = evaluate_live_tram_parity(world, &mut self.arena, railway, frame, &probe)?;
        if !parity.is_finite() {
            return Err("non-finite tram collision parity evaluation".into());
        }
        let rider = TramRider {
            actor,
            railway,
            wagon,
            keys,
            parity,
        };
        if let Some(list) = rider.wagon_list(world) {
            list.extend_from_slice(&rider.keys);
        }
        self.gameplay_tick.tram_rider = Some(rider);
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:3708-3721. The wagon
    // owns local spheres. No DynUpdate may put them back at the stop.
    pub(super) fn update_tram_collisions(&mut self, frame: FrameKey) -> Result<(), String> {
        let Some(rider) = &mut self.gameplay_tick.tram_rider else {
            return Ok(());
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing tram world")?
            .content
            .actors
            .world;
        let (player_pos, sphere_radius) = {
            let (base, human) = world
                .human_animation_owners(rider.actor)
                .map_err(tram_error)?;
            if human.car() != Some(rider.railway) {
                return Err("tram passenger owner changed".into());
            }
            human.runtime.pos = base.pos();
            human.set_dir(base.dir());
            let mut slots = [None; 2];
            let mut sphere_radius = 0.45_f32;
            for (index, slot) in slots.iter_mut().enumerate() {
                let Some(object) = &human.runtime.coll_objects[index] else {
                    continue;
                };
                if !rider.keys.contains(&object.key()) {
                    continue;
                }
                if object.sphere_radius.is_finite() && object.sphere_radius > 0.0 {
                    sphere_radius = sphere_radius.max(object.sphere_radius);
                }
                let bone =
                    human.runtime.coll_frames[index].ok_or("missing tram passenger frame")?;
                *slot = Some(DynCollUpdateSlot {
                    flags: object.flags,
                    frame_world_pos: self
                        .arena
                        .frame_world_position(bone)
                        .map_err(tram_error)?,
                    sphere_pos: object.sphere_pos,
                });
            }
            let elements = self.arena.world_matrix(frame).map_err(tram_error)?.elements;
            let matrix = std::array::from_fn(|r| std::array::from_fn(|c| elements[r * 4 + c]));
            human.update_dyn_coll(
                &mut slots,
                Some(ACTOR_RAILWAY),
                Some(matrix),
                &mut |_, _| {},
            );
            for (object, slot) in human.runtime.coll_objects.iter_mut().zip(slots) {
                if let (Some(object), Some(slot)) = (object, slot) {
                    object.sphere_pos = slot.sphere_pos;
                }
            }
            (human.runtime.pos, sphere_radius)
        };
        let probe = LiveProbeInput {
            actor_id: rider.actor.identity(),
            pos: player_pos,
            move_vec: rider.parity.actor_speed,
            radius: sphere_radius,
        };
        let parity =
            evaluate_live_tram_parity(world, &mut self.arena, rider.railway, frame, &probe)?;
        if !parity.is_finite() {
            return Err("non-finite tram collision parity evaluation".into());
        }
        rider.parity = parity;
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:2217-2239,
    // game/collision/g_c_glob.cpp:532-543. Use the actual host exit pose
    // before insertion, including the two different bone height offsets.
    pub(super) fn restore_tram_collisions(&mut self) -> Result<(), String> {
        let Some(rider) = &mut self.gameplay_tick.tram_rider else {
            return Ok(());
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing tram world")?
            .content
            .actors
            .world;
        rider.unlink(world);
        let (base, human) = world
            .human_animation_owners(rider.actor)
            .map_err(tram_error)?;
        human.runtime.pos = base.pos();
        human.set_dir(base.dir());
        world.sync_on_foot_collisions(&mut self.arena, &mut self.collision, rider.actor)?;
        let human = world.human_mut(rider.actor).map_err(tram_error)?;
        let active = human.runtime.colls_active && human.colls_active();
        for object in human.runtime.coll_objects.iter_mut().rev().flatten() {
            if !rider.keys.contains(&object.key())
                || (human.runtime.lower_coll_off && object.flags & DYNCOLLF_LOWER != 0)
                || (!active && !(human.runtime.dead && object.flags & DYNCOLLF_UPPER != 0))
            {
                continue;
            }
            self.collision
                .dyn_get_out(object, &mut rider.keys)
                .map_err(tram_error)?;
        }
        self.gameplay_tick.tram_rider = None;
        Ok(())
    }
}

fn tram_error(error: impl std::fmt::Debug) -> String {
    format!("tram passenger collision: {error:?}")
}

#[cfg(test)]
mod vc6_railway_wagon_bridge_tests {
    use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use super::super::{GameplayInputState, ACTOR_PLAYER};
    use super::*;
    use crate::game_collision::DynamicCollisionGrid;
    use crate::host_message_pump::HostMessagePumpMode;
    use crate::mission_load_session::{
        human_player_game_init::tests::attach_human_rig, MissionOwnedCounts,
    };

    fn install_test_grid(session: &mut MissionLoadSession) {
        session
            .collision
            .install_dynamic_grid_for_test(DynamicCollisionGrid {
                min_x: -20.0,
                min_z: -20.0,
                cell_size_x: 5.0,
                cell_size_z: 5.0,
                width: 16,
                height: 16,
            });
    }

    #[test]
    fn live_tram_ride_populates_vc6_bounds_speed_and_broadphase() {
        let fixture = TestFixture::new("tram-vc6-live-ride");
        let (mut s, scene, _) = open_gameplay_test_session(&fixture);
        install_test_grid(&mut s);
        s.select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();
        let player = s
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(ACTOR_PLAYER);
        attach_human_rig(&mut s, scene, player);
        s.player_game_init_in_session(scene, player).unwrap();
        s.game_inline.set_player(Some(player));

        let (tram, frame) =
            spawn_dummy_actor(&mut s, scene, ACTOR_RAILWAY, [4.0, 0.0, 3.0], [0.0, 0.0, 1.0]);
        let _ = s
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        s.railway_game_init_in_session(scene, tram).unwrap();
        s.loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .railway_mut(tram)
            .unwrap()
            .runtime_mut()
            .unwrap()
            .drive_speed = 9.5;

        let _ = s
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(s.gameplay_tick.in_tram, Some(tram));

        let parity = &s.gameplay_tick.tram_rider.as_ref().unwrap().parity;
        assert!(parity.bound_points_2d.len() >= 4);
        assert!(parity.bound_points_2d.iter().any(|p| p[0] < 4.0));
        assert!(parity.bound_points_2d.iter().any(|p| p[0] > 4.0));
        assert!(parity.bound_points_2d.iter().any(|p| p[1] < 3.0));
        assert!(parity.bound_points_2d.iter().any(|p| p[1] > 3.0));
        assert!(parity.actor_speed[0].abs() < 1e-4);
        assert!(parity.actor_speed[1].abs() < 1e-4);
        assert!((parity.actor_speed[2] - 9.5).abs() < 1e-4);
        let (dist, coll_actor) = parity.possible_coll.expect("rider inside tram broadphase");
        assert_eq!(coll_actor, tram.identity());
        assert!((0.0..1.0).contains(&dist));

        s.arena.set_frame_position(frame, [4.0, 0.0, 35.0]).unwrap();
        s.arena.update_frame(frame).unwrap();
        let _ = s
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();

        let moved = &s.gameplay_tick.tram_rider.as_ref().unwrap().parity;
        assert!(moved.bound_points_2d.iter().any(|p| p[1] < 35.0));
        assert!(moved.bound_points_2d.iter().any(|p| p[1] > 35.0));
        assert!((moved.actor_speed[2] - 9.5).abs() < 1e-4);
        assert_eq!(
            moved.possible_coll.map(|(_, actor)| actor),
            Some(tram.identity())
        );

        s.release_gameplay_tick_host().unwrap();
        s.discard_terminal().unwrap();
        assert_eq!(s.owned_counts().unwrap(), MissionOwnedCounts::default());
    }

    #[test]
    fn vc6_railway_broadphase_rejects_distant_probe_and_detects_oncoming_sweep() {
        let fixture = TestFixture::new("tram-vc6-broadphase");
        let (mut s, scene, _) = open_gameplay_test_session(&fixture);
        install_test_grid(&mut s);
        s.select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();
        let (tram, frame) =
            spawn_dummy_actor(&mut s, scene, ACTOR_RAILWAY, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        s.railway_game_init_in_session(scene, tram).unwrap();
        s.loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .railway_mut(tram)
            .unwrap()
            .runtime_mut()
            .unwrap()
            .drive_speed = 5.0;

        let world = &s.loader.as_ref().unwrap().content.actors.world;
        let distant = evaluate_live_tram_parity(
            world,
            &mut s.arena,
            tram,
            frame,
            &LiveProbeInput {
                actor_id: 99,
                pos: [100.0, 0.0, 100.0],
                move_vec: [0.0, 0.0, 0.0],
                radius: 0.5,
            },
        )
        .unwrap();
        assert!(distant.bound_points_2d.len() >= 4);
        assert!((distant.actor_speed[2] - 5.0).abs() < 1e-4);
        assert_eq!(distant.possible_coll, None);

        let oncoming = evaluate_live_tram_parity(
            world,
            &mut s.arena,
            tram,
            frame,
            &LiveProbeInput {
                actor_id: 99,
                pos: [0.0, 0.0, 15.0],
                move_vec: [0.0, 0.0, -2.0],
                radius: 0.5,
            },
        )
        .unwrap();
        let (toi, coll_actor) = oncoming
            .possible_coll
            .expect("oncoming probe hits moving railway sweep");
        assert_eq!(coll_actor, tram.identity());
        assert!(toi > 0.0 && toi < 1.0);

        s.release_gameplay_tick_host().unwrap();
        s.discard_terminal().unwrap();
        assert_eq!(s.owned_counts().unwrap(), MissionOwnedCounts::default());
    }

    #[test]
    fn vc6_turnout_and_wagon_proximity_bridge_evaluates_switch_sphere_and_wagon_sweep() {
        let turnout = TurnoutActorState::new();
        let near_turnout = evaluate_turnout_proximity(
            77,
            &turnout,
            [10.0, 0.0, 5.0],
            [0.0, 0.0, 1.0],
            &LiveProbeInput {
                actor_id: 1,
                pos: [9.62, 0.70, 5.0],
                move_vec: [0.0, 0.0, 0.0],
                radius: 0.5,
            },
        );
        assert_eq!(near_turnout, Some((0.0, 77)));

        let far_turnout = evaluate_turnout_proximity(
            77,
            &turnout,
            [10.0, 0.0, 5.0],
            [0.0, 0.0, 1.0],
            &LiveProbeInput {
                actor_id: 1,
                pos: [50.0, 0.0, 50.0],
                move_vec: [0.0, 0.0, 0.0],
                radius: 0.5,
            },
        );
        assert_eq!(far_turnout, None);

        let mut wagon = WagonActorState::new();
        wagon.drive_speed = 4.0;
        wagon.stopped = false;
        let oncoming_wagon = evaluate_wagon_proximity(
            88,
            &wagon,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            &LiveProbeInput {
                actor_id: 2,
                pos: [0.0, 1.5, 8.0],
                move_vec: [0.0, 0.0, -2.0],
                radius: 0.5,
            },
        );
        let (toi, hit_id) = oncoming_wagon.expect("oncoming probe hits moving wagon sphere");
        assert_eq!(hit_id, 88);
        assert!(toi > 0.0 && toi < 1.0);

        let far_wagon = evaluate_wagon_proximity(
            88,
            &wagon,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            &LiveProbeInput {
                actor_id: 2,
                pos: [80.0, 0.0, 80.0],
                move_vec: [0.0, 0.0, 0.0],
                radius: 0.5,
            },
        );
        assert_eq!(far_wagon, None);
    }
}
