//! Dynamic contacts for finite shots and strikes. Camera and cover queries
//! are read-only with respect to the VM. The committed attack owns the hit.
#![forbid(unsafe_code)]

use super::{human_target::Attack, mission_script_tick, MissionLoadSession};
use crate::actor_world::{
    live_frame_key, ActorCollisionResolver, ActorPhase, ActorProgramKind, ActorSource, ActorVtable,
    ActorWorld, DetectorHit, ACTSTATE_ACTIVE, ACTSTATE_NONE,
};
use crate::billboard_state::{product_bill_matrix, BillboardMatrixInput};
use crate::collision_query::{prepare_line_query, CollisionLineRequest};
use crate::collision_scene::{
    line_intersects_box, line_intersects_sphere, test_collision_geo_point,
    test_collision_geo_setup, test_visual, RayState, VisualCollisionMesh, VisualFaceGroup,
};
use crate::derived_scene_actors::{DogActorState, DynObjectActorState};
use crate::dog_actor::DogState as EngineDogState;
use crate::door_actor::{DoorMotionState, DoorState as EngineDoorState};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{DynamicCollisionKey, DYNCOLLF_LOWER, DYNCOLL_OBB};
use crate::model_loading::ModelArena;
use crate::native_precision::{add, mul, sub};
use crate::native_transform::{
    vector_scale, vector_set_normalized, vector_square, vector_sub, SMatrix,
};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use lhr_decomp_parity::vc6_dog_dynobj_door_parity::{
    CollisionEvent as ParityCollisionEvent, DogActor as ParityDogActor, DogEnemySnapshot, DogEnv,
    DogState as ParityDogState, DoorActor as ParityDoorActor, DoorEnv,
    DoorState as ParityDoorState, DynEnv, DynObjectActor as ParityDynObjectActor,
    HitEvent as ParityHitEvent, Mat4 as ParityMat4, SimpleFrame as ParitySimpleFrame,
    Vec3 as ParityVec3, ACTOR_PLAYER as PARITY_ACTOR_PLAYER, HIT_SHOT as PARITY_HIT_SHOT,
    HIT_STROKE as PARITY_HIT_STROKE, OPTION_HIGH as PARITY_OPTION_HIGH,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DynamicImpact {
    Detector(DetectorHit),
    Door(Option<FrameReferenceId>),
    Physical(ActorReferenceId),
    Placement,
    RailBody {
        actor: ActorReferenceId,
        wagon: usize,
    },
}

impl DynamicImpact {
    pub(super) fn detector(self) -> Option<DetectorHit> {
        match self {
            Self::Detector(hit) => Some(hit),
            _ => None,
        }
    }
}

fn shot_error(error: impl std::fmt::Debug) -> String {
    format!("dynamic shot: {error:?}")
}

// The broad phase uses the registered object, including its owner generation,
// rather than the actor's current position or its script's open/closed flag.
fn candidate(
    world: &ActorWorld,
    scripts: &super::MissionScriptTickState,
    key: DynamicCollisionKey,
    previous: Option<DetectorHit>,
) -> Option<DynamicImpact> {
    let object = world.resolve_dynamic_collision_object(key)?;
    if object.kind != DYNCOLL_OBB || object.key() != key {
        return None;
    }
    let frame = object.frame?;
    let actor = match key {
        DynamicCollisionKey::BoxPlacement(placement) => {
            return (object.owner.is_none() && frame == placement.frame())
                .then_some(DynamicImpact::Placement);
        }
        DynamicCollisionKey::Actor { actor, .. } => actor,
    };
    if object.owner != Some(actor) || world.phase(actor).ok()? != ActorPhase::Ready {
        return None;
    }
    let base = world.state(actor).ok()?;
    // Each wagon has its own hierarchy. The railway's auxiliary dummies
    // and boarding passengers are not vehicle body meshes.
    if base.vtable == ActorVtable::Railway {
        let rail = world.railway(actor).ok()?.runtime()?;
        return rail
            .colls
            .iter()
            .position(|coll| coll.key() == key)
            .map(|wagon| DynamicImpact::RailBody { actor, wagon });
    }
    if base.frame != Some(frame) {
        return None;
    }
    match base.vtable {
        ActorVtable::Detector => {
            let hit = world.detector_hit_target(key)?;
            if scripts.is_actor_paused(actor, ActorProgramKind::Detector)
                || previous.is_some_and(|old| hit.replaces(old))
            {
                return None;
            }
            Some(DynamicImpact::Detector(hit))
        }
        ActorVtable::Door => Some(DynamicImpact::Door(Some(frame))),
        ActorVtable::BoxNew
        | ActorVtable::PublicPhysics
        | ActorVtable::Dog
        | ActorVtable::DynObject => Some(DynamicImpact::Physical(actor)),
        _ => None,
    }
}

impl MissionLoadSession {
    /// Camera pick only. No penetration draw, damage, or change to the VM.
    pub(in crate::mission_load_session) fn dynamic_shot_point(
        &mut self,
        start: [f32; 3],
        end: [f32; 3],
    ) -> Result<Option<[f32; 3]>, String> {
        Ok(self
            .dynamic_attack_contact(start, end, Attack::Bullet, None)?
            .map(|(_, p)| p))
    }

    #[cfg(test)]
    pub(in crate::mission_load_session) fn plan_detector_shot(
        &mut self,
        start: [f32; 3],
        end: [f32; 3],
        previous: Option<DetectorHit>,
    ) -> Result<Option<(DetectorHit, [f32; 3])>, String> {
        Ok(self
            .dynamic_attack_contact(start, end, Attack::Bullet, previous)?
            .and_then(|(impact, point)| impact.detector().map(|hit| (hit, point))))
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:2899-3012 (80.89%).
    // GAME 0x5a933d..57, 0x5a9427..2a, 0x5a97a4..0x5a9958, 0x5a9c1e..79
    // and 0x5a9fb5..da
    // checked in REA ev_2dcc2a1469e9f083e670cb7f2093d2a2e8154f353ac20159282318158ca33bd4.
    // TestLineHDynamic uses LineInDynamicsInnerDyn. These cases are OBBs,
    // whose traversal matches LineInDynamics (mafia-re 2a0d9f5
    // game/collision/g_c_line.cpp:108-122,225-242,1020-1038).
    pub(super) fn dynamic_attack_contact(
        &mut self,
        start: [f32; 3],
        end: [f32; 3],
        attack: Attack,
        previous: Option<DetectorHit>,
    ) -> Result<Option<(DynamicImpact, [f32; 3])>, String> {
        let Some(loader) = self.loader.as_ref() else {
            return Ok(None);
        };
        if self.collision.dynamic_grid().is_none() || start == end {
            return Ok(None);
        }
        let world = &loader.content.actors.world;
        let scripts = &self.gameplay_tick.mission_scripts;
        let request = CollisionLineRequest {
            origin: start,
            delta: std::array::from_fn(|i| sub(end[i], start[i])),
            selector: DYNCOLLF_LOWER as i32,
            reject_mask: 0,
        };
        let (query, _) = prepare_line_query(&request).map_err(shot_error)?;
        let mut rejected = std::collections::HashSet::new();
        loop {
            let mut work = query;
            let mut resolver = ActorCollisionResolver {
                world,
                arena: &mut self.arena,
            };
            let found = self
                .collision
                .line_in_dynamics_filtered(DYNCOLLF_LOWER, &mut work, &mut resolver, |key| {
                    !rejected.contains(&key) && candidate(world, scripts, key, previous).is_some()
                })
                .map_err(shot_error)?;
            let Some(key) = found else {
                return Ok(None);
            };
            let object = world
                .resolve_dynamic_collision_object(key)
                .ok_or("lost shot collision")?;
            if !self
                .collision
                .dynamic_cell(object)
                .is_some_and(|cell| cell.objects.contains(&key))
            {
                return Err("dynamic shot outside its registered grid".into());
            }
            let root = live_frame_key(&self.arena, object.frame.ok_or("missing shot frame")?)?;
            let impact = candidate(world, scripts, key, previous).ok_or("lost shot owner")?;
            let surface =
                std::array::from_fn(|i| add(start[i], mul(request.delta[i], work.best_fraction)));
            // C_human::AI sends HIT_STROKE with the registered frame and
            // box entry. Only gunfire refines these actors to visual hits.
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:1904-1918,1999-2005
            // (85.14%), GAME 0x570cdc..0x570d51 and 0x571347..77, REA
            // ev_b50ddb2c87f8763a874ea28663684a80bce325019dea30078ed54686911ac74c.
            if matches!(attack, Attack::Strike)
                || impact == DynamicImpact::Placement
                || (matches!(impact, DynamicImpact::Detector(_))
                    && self.arena.state(root).map_err(shot_error)?.kind == FrameKind::Dummy)
            {
                return Ok(Some((impact, surface)));
            }
            let visual = if let DynamicImpact::RailBody { actor, wagon } = impact {
                // C_railway::Hit, mafia-re 2a0d9f5 game/vehicles/C_railway.cpp:3196-3203,3236-3312
                // (63.27%). GAME 0x490e92..b5, 0x491077..0x49113a and 0x4912fb..0x49130a,
                // REA ev_86caea09469abb03a095134274b39e9543d9a19d389726a70bc3d68e81c340a9.
                // The wagon tests from the box entry, continuing through
                // registered windows. Keep this cover probe inside the shot.
                let rail = world
                    .railway(actor)
                    .map_err(shot_error)?
                    .runtime()
                    .ok_or("missing rail body")?;
                let mut delta = vector_sub(end, surface);
                if vector_square(delta) > 100.0 * 100.0 {
                    delta = vector_scale(vector_set_normalized(delta), 100.0);
                }
                let body_ray = CollisionLineRequest {
                    origin: surface,
                    delta,
                    ..request
                };
                hierarchy_hit(&mut self.arena, root, &body_ray, |frame| {
                    rail.glass.windows.iter().any(|window| {
                        window.wagon_num == wagon as i32
                            && window.state != 0
                            && window.frame == Some(frame)
                    })
                })?
            } else {
                hierarchy_hit(&mut self.arena, root, &request, |_| false)?
            };
            if let Some((frame, point)) = visual {
                let target = if matches!(impact, DynamicImpact::Door(_)) {
                    let struck = if self.arena.frame_name_or_empty(frame).map_err(shot_error)?
                        == b"dUra_fiRe"
                    {
                        self.arena.links(frame).map_err(shot_error)?.parent
                    } else {
                        Some(frame)
                    };
                    DynamicImpact::Door(struck.map(|key| self.arena.lookup_reference(key)))
                } else {
                    impact
                };
                return Ok(Some((target, point)));
            }
            // Reject only this object, then repeat the original segment.
            // Do not change the session's exclusion list or redraw a mask.
            rejected.insert(key);
        }
    }

    pub(super) fn deliver_dynamic_impact(
        &mut self,
        impact: DynamicImpact,
        attack: Attack,
        direction: [f32; 3],
        point: [f32; 3],
        power: f32,
    ) -> Result<(), String> {
        let direction = vector_set_normalized(direction);
        match impact {
            DynamicImpact::Detector(hit) => {
                let loader = self.loader.as_mut().ok_or("lost detector mission")?;
                if !loader.content.actors.world.detector_hit(
                    &self.arena,
                    &mut self.collision,
                    hit,
                    self.game_inline.act_state_changed_mut(),
                )? {
                    return Err("lost selected detector registration".into());
                }
            }
            DynamicImpact::Door(Some(frame_ref)) => {
                // mafia-re 2a0d9f5 game/actors/C_door.cpp:72-82, GAME 0x439480.
                let frame = live_frame_key(&self.arena, frame_ref)?;
                let property = self
                    .arena
                    .frame_property_or_empty(frame)
                    .map_err(shot_error)?
                    .to_vec();
                let frame_name = self
                    .arena
                    .frame_name_or_empty(frame)
                    .map_err(shot_error)?
                    .to_vec();
                let delivery = ImpactDelivery {
                    attack,
                    direction,
                    point,
                    power,
                };
                let outcome =
                    self.dispatch_live_door_impact(frame_ref, frame, &property, &frame_name, delivery);
                if outcome.shatter_glass {
                    self.shatter_glass_frame(frame, direction);
                }
                if outcome.act_state_changed {
                    *self.game_inline.act_state_changed_mut() = true;
                }
                return Ok(());
            }
            DynamicImpact::Physical(actor) => {
                let vtable = self
                    .loader
                    .as_ref()
                    .ok_or("lost physical hit owner")?
                    .content
                    .actors
                    .world
                    .state(actor)
                    .map_err(shot_error)?
                    .vtable;
                let delivery = ImpactDelivery {
                    attack,
                    direction,
                    point,
                    power,
                };
                match vtable {
                    ActorVtable::Dog => {
                        self.deliver_dog_dynamic_impact(actor, delivery)?;
                    }
                    ActorVtable::DynObject => {
                        self.deliver_dyn_object_dynamic_impact(actor, delivery)?;
                    }
                    _ => {
                        // mafia-re 2a0d9f5 game/actors/C_box_new.cpp:168-172,
                        // C_public_physics.cpp:102-105, C_PhThings.cpp:913-927,951-961 (58.47%).
                        // GAME 0x45f760..0x45f798, 0x45fba0..0x45fe7c, REA
                        // ev_6c68a6494523f70bc6a76686c17b63b73c8f46a9b30f6db8dafb4f328f084ca4.
                        let impulse = match attack {
                            Attack::Bullet => mul(power, 0.5),
                            Attack::Strike => add(power, power),
                        };
                        let loader = self.loader.as_mut().ok_or("lost physical hit owner")?;
                        loader.content.actors.world.explosion_impulse(
                            actor,
                            vector_scale(direction, impulse),
                            point,
                            self.game_inline.act_state_changed_mut(),
                        )?;
                    }
                }
            }
            DynamicImpact::Door(None)
            | DynamicImpact::Placement
            | DynamicImpact::RailBody { .. } => return Ok(()),
        }
        mission_script_tick::synchronize_actor_lists(self);
        Ok(())
    }
}

// TestColHierarchy/line testSubtree, flags=0, LOD=0, no excluded frame
// or callback (mafia-re 2a0d9f5 ls3df/I3D/i3d_collision.cpp:808-845,999-1052). Stay on
// live links, visiting children before the following sibling.
fn hierarchy_hit(
    arena: &mut ModelArena,
    root: FrameKey,
    request: &CollisionLineRequest,
    skip: impl Fn(FrameKey) -> bool,
) -> Result<Option<(FrameKey, [f32; 3])>, String> {
    let mut ray = test_collision_geo_setup(request.origin, request.delta, 0);
    let mut stack = vec![root];
    let mut visited = 0;
    while let Some(frame) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            return Err("dynamic shot visual traversal limit".into());
        }
        visited += 1;
        let links = arena.links(frame).map_err(shot_error)?;
        if frame != root {
            stack.extend(links.next);
        }
        let state = *arena.state(frame).map_err(shot_error)?;
        if state.flags & 1 == 0 || skip(frame) {
            continue;
        }
        let [min, max] = arena.hr_bound_volume_w(frame).map_err(shot_error)?.bbox;
        if min[0] <= max[0] {
            if !line_intersects_box(ray.base, ray.dir, min, max) {
                continue;
            }
        } else if state.kind != FrameKind::Sector {
            continue;
        }
        if matches!(state.kind, FrameKind::Mesh | FrameKind::Singlemesh)
            || arena.frame(frame).map_err(shot_error)?.mirror.is_some()
        {
            test_shot_visual(arena, frame, &mut ray)?;
        }
        stack.extend(links.child);
    }
    Ok(ray
        .nearest
        .map(|id| (FrameKey(id as u32), test_collision_geo_point(&ray))))
}

fn rows(matrix: SMatrix) -> [[f32; 4]; 4] {
    std::array::from_fn(|i| std::array::from_fn(|j| matrix.elements[4 * i + j]))
}

fn test_shot_visual(
    arena: &mut ModelArena,
    frame: FrameKey,
    ray: &mut RayState,
) -> Result<(), String> {
    let bounds = arena.visual_world_bounds(frame).map_err(shot_error)?;
    if !line_intersects_sphere(
        ray.base,
        ray.dir,
        bounds.center,
        bounds.radius,
        false,
        ray.len,
    ) {
        return Ok(());
    }
    let state = *arena.state(frame).map_err(shot_error)?;
    let world_space = state.visual_flags & 0x40 != 0;
    let (bbox, matrix, inverse) = if world_space {
        (bounds.bbox, SMatrix::identity(), SMatrix::identity())
    } else {
        let bbox = arena
            .frame(frame)
            .map_err(shot_error)?
            .visual_bounds
            .ok_or("missing shot visual bounds")?
            .bbox;
        let matrix = visual_matrix(arena, frame, ray)?;
        (bbox, matrix, matrix.inverse().map_err(shot_error)?.0)
    };
    let mut trace = |vertices: &[[f32; 3]], face_groups: &[VisualFaceGroup<'_>], is_mirror| {
        let mesh = VisualCollisionMesh {
            frame_id: frame.0 as usize,
            world_space,
            is_mirror,
            bbox,
            inv_matrix: rows(inverse),
            world_matrix: rows(matrix),
            vertices,
            uvs: None,
            face_groups,
        };
        test_visual(ray, &mesh, None, None)
            .map(|_| ())
            .map_err(shot_error)
    };
    // mafia-re 2a0d9f5 ls3df/I3D/i3d_collision.cpp:349-438. Mirrors
    // have a single one-sided face array independent of mesh resources.
    if let Some(mirror) = &arena.frame(frame).map_err(shot_error)?.mirror {
        if mirror.verts.is_empty() || mirror.faces.is_empty() {
            return Ok(());
        }
        let group = VisualFaceGroup {
            faces: &mirror.faces,
            two_sided: false,
            needs_texel_test: false,
        };
        return trace(&mirror.verts, &[group], true);
    }
    let Some(object) = arena.frame_object_resources(frame).map_err(shot_error)? else {
        return Ok(());
    };
    let skin = if state.kind == FrameKind::Singlemesh {
        arena
            .prepare_owned_selected_singlemesh_lod(frame, 0)
            .map_err(shot_error)?;
        Some(
            arena
                .owned_singlemesh_selected_vertices(frame, 0)
                .map_err(shot_error)?,
        )
    } else {
        None
    };
    let owner = arena
        .loaded_visual_resources()
        .ok_or("missing shot visual owner")?;
    let Some(lod) = owner.detector_lod0(object, skin)? else {
        return Ok(());
    };
    let groups: Vec<_> = lod
        .groups
        .iter()
        .map(|group| VisualFaceGroup {
            faces: &group.faces,
            two_sided: group.two_sided,
            needs_texel_test: false,
        })
        .collect();
    trace(&lod.vertices, &groups, false)
}

// Billboard collision faces the shot, independent of the render camera
// (mafia-re 2a0d9f5 ls3df/I3D/i3d_collision.cpp:265-312).
fn visual_matrix(
    arena: &mut ModelArena,
    frame: FrameKey,
    ray: &RayState,
) -> Result<SMatrix, String> {
    let world = arena.world_matrix(frame).map_err(shot_error)?;
    let Some(billboard) = arena.frame(frame).map_err(shot_error)?.billboard else {
        return Ok(world);
    };
    let orientation = billboard.orientation;
    if !matches!(orientation.axis_mode, 2 | 3) {
        return product_bill_matrix(
            orientation,
            &BillboardMatrixInput::Facing {
                camera_world_position: ray.base,
                inverse_matrix: &world.inverse().map_err(shot_error)?.0,
                render_matrix: &world,
            },
        )
        .map_err(shot_error);
    }
    let scale = if orientation.axis_mode == 3 {
        arena.state(frame).map_err(shot_error)?.scale
    } else {
        arena.graph.frame_world_scale(frame).map_err(shot_error)?
    };
    let mut matrix = SMatrix::identity();
    matrix
        .try_set_dir3(ray.dir.map(|v| -v), [0., 1., 0.])
        .map_err(shot_error)?;
    for axis in 0..3 {
        matrix.elements.swap(4 + axis, 8 + axis);
        for (row, factor) in scale.into_iter().enumerate() {
            let lane = &mut matrix.elements[row * 4 + axis];
            *lane = mul(*lane, factor);
        }
    }
    matrix.elements[12..15].copy_from_slice(&world.elements[12..15]);
    Ok(matrix)
}

#[derive(Clone, Copy)]
struct ImpactDelivery {
    attack: Attack,
    direction: [f32; 3],
    point: [f32; 3],
    power: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DoorImpactParityOutcome {
    shatter_glass: bool,
    state: ParityDoorState,
    angle: f32,
    using_action: i32,
    erase_dyn_coll: bool,
    act_state_changed: bool,
}

#[derive(Clone, Copy, Debug)]
struct DoorParitySnapshot {
    actor_id: u32,
    act_state: u32,
    state: DoorMotionState,
    angle: f32,
    max_angle: f32,
    open_speed: f32,
    close_speed: f32,
    door_flags: u32,
    reverse: bool,
    locked: bool,
    open: bool,
    using_action: i32,
}

impl DoorParitySnapshot {
    fn from_engine(actor_id: u32, act_state: u32, door: &EngineDoorState) -> Self {
        Self {
            actor_id,
            act_state,
            state: door.motion_state().unwrap_or(DoorMotionState::Closed),
            angle: if door.angle.is_finite() {
                door.angle
            } else {
                0.0
            },
            max_angle: if door.max_angle.is_finite() && door.max_angle > 0.0 {
                door.max_angle
            } else {
                std::f32::consts::FRAC_PI_2
            },
            open_speed: if door.open_speed.is_finite() && door.open_speed > 0.0 {
                door.open_speed
            } else {
                0.004
            },
            close_speed: if door.close_speed.is_finite() && door.close_speed > 0.0 {
                door.close_speed
            } else {
                0.004
            },
            door_flags: door.flags,
            reverse: door.reverse != 0,
            locked: door.locked != 0,
            open: door.open != 0,
            using_action: door.using_object.item.ammo_loaded,
        }
    }

    fn fallback(frame_id: u32) -> Self {
        Self {
            actor_id: frame_id,
            act_state: ACTSTATE_ACTIVE,
            state: DoorMotionState::Closed,
            angle: 0.0,
            max_angle: std::f32::consts::FRAC_PI_2,
            open_speed: 0.004,
            close_speed: 0.004,
            door_flags: 0,
            reverse: false,
            locked: false,
            open: false,
            using_action: 2000,
        }
    }
}

fn dispatch_door_hit_ai_change_state(
    snapshot: DoorParitySnapshot,
    property: &[u8],
    frame_name: &[u8],
    delivery: ImpactDelivery,
    dt_ms: u32,
) -> DoorImpactParityOutcome {
    let mut parity_door = ParityDoorActor::new(snapshot.actor_id);
    parity_door.base.act_state = snapshot.act_state as i32;
    parity_door.state = ParityDoorState::from_u8(snapshot.state as u8);
    parity_door.angle = snapshot.angle;
    parity_door.max_angle = snapshot.max_angle;
    parity_door.open_speed = snapshot.open_speed;
    parity_door.close_speed = snapshot.close_speed;
    parity_door.door_flags = snapshot.door_flags;
    parity_door.reverse = snapshot.reverse;
    parity_door.locked = snapshot.locked;
    parity_door.open = snapshot.open;
    parity_door.using_object.ammo_loaded = snapshot.using_action;

    let hit_event = ParityHitEvent {
        hit_type: match delivery.attack {
            Attack::Bullet => PARITY_HIT_SHOT,
            Attack::Strike => PARITY_HIT_STROKE,
        },
        v1: ParityVec3::new(
            delivery.direction[0],
            delivery.direction[1],
            delivery.direction[2],
        ),
        v2: ParityVec3::new(delivery.point[0], delivery.point[1], delivery.point[2]),
        v3: ParityVec3::new(
            -delivery.direction[0],
            -delivery.direction[1],
            -delivery.direction[2],
        ),
        damage: if delivery.power.is_finite() && delivery.power > 0.0 {
            delivery.power
        } else {
            1.0
        },
        attacker_id: None,
        attacker_type: 0,
        extra: 0,
        hit_frame_property: Some(String::from_utf8_lossy(property).into_owned()),
        hit_frame_name: Some(String::from_utf8_lossy(frame_name).into_owned()),
    };

    let mut env = DoorEnv::default();
    let _ = parity_door.hit(&hit_event, &mut env);
    parity_door.ai(dt_ms, &mut env);
    parity_door.change_state(&mut env);

    DoorImpactParityOutcome {
        shatter_glass: !env.broken_glasses.is_empty(),
        state: parity_door.state,
        angle: parity_door.angle,
        using_action: parity_door.using_object.ammo_loaded,
        erase_dyn_coll: !env.dyn_erased.is_empty(),
        act_state_changed: env.act_state_changed,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DogImpactParityOutcome {
    energy: f32,
    state: EngineDogState,
    looks_for_enemy: bool,
    blood_drops: i32,
    head_lost: bool,
    dead: bool,
    act_state_changed: bool,
}

#[derive(Clone, Copy, Debug)]
struct DogTargetSnapshot {
    actor_id: u32,
    act_state: u32,
    pos: [f32; 3],
}

fn dispatch_dog_hit_and_ai(
    target: DogTargetSnapshot,
    dog_state: &DogActorState,
    delivery: ImpactDelivery,
    player_snapshot: Option<DogEnemySnapshot>,
    dt_ms: u32,
) -> DogImpactParityOutcome {
    let mut parity_dog = ParityDogActor::new(target.actor_id);
    parity_dog.base.act_state = target.act_state as i32;
    parity_dog.base.pos = ParityVec3::new(target.pos[0], target.pos[1], target.pos[2]);
    parity_dog.base.dir = ParityVec3::new(
        dog_state.move_dir[0],
        dog_state.move_dir[1],
        dog_state.move_dir[2],
    );
    parity_dog.walk_speed = dog_state.walk_speed;
    parity_dog.run_speed = dog_state.run_speed;
    parity_dog.acceleration = dog_state.acceleration;
    parity_dog.max_energy = dog_state.max_energy;
    parity_dog.sound_ids = dog_state.sound_ids;
    parity_dog.damage = dog_state.damage;
    parity_dog.attack_range = dog_state.attack_range;
    parity_dog.aggressive = dog_state.aggressive;
    parity_dog.state = ParityDogState::from_i32(dog_state.state as i32);
    parity_dog.energy = dog_state.energy;
    parity_dog.speed = dog_state.speed;
    parity_dog.move_dir = parity_dog.base.dir;
    parity_dog.goal = ParityVec3::new(dog_state.goal[0], dog_state.goal[1], dog_state.goal[2]);
    parity_dog.looks_for_enemy = dog_state.looks_for_enemy;
    parity_dog.bloody_paws = dog_state.bloody_paws;
    parity_dog.blood_drops = dog_state.blood_drops.clamp(0, i32::from(u8::MAX)) as u8;
    parity_dog.track_steps_max = dog_state.track_steps_max.clamp(0, i32::from(u8::MAX)) as u8;
    parity_dog.track_steps = dog_state.track_steps.clamp(0, i32::from(u8::MAX)) as u8;
    parity_dog.ticks_anim = true;
    if let Some(frame) = parity_dog.frame.as_mut() {
        frame.set_pos(parity_dog.base.pos);
    }

    let safe_damage = if delivery.power.is_finite() && delivery.power > 0.0 {
        delivery.power
    } else {
        10.0
    };
    let hit_event = ParityHitEvent {
        hit_type: match delivery.attack {
            Attack::Bullet => PARITY_HIT_SHOT,
            Attack::Strike => PARITY_HIT_STROKE,
        },
        v1: ParityVec3::new(
            delivery.direction[0],
            delivery.direction[1],
            delivery.direction[2],
        ),
        v2: ParityVec3::new(delivery.point[0], delivery.point[1], delivery.point[2]),
        v3: ParityVec3::new(
            -delivery.direction[0],
            -delivery.direction[1],
            -delivery.direction[2],
        ),
        damage: safe_damage,
        attacker_id: player_snapshot.as_ref().map(|p| p.actor_id),
        attacker_type: if player_snapshot.is_some() {
            PARITY_ACTOR_PLAYER
        } else {
            0
        },
        extra: 0,
        hit_frame_property: None,
        hit_frame_name: None,
    };

    let mut env = DogEnv {
        game_effects: PARITY_OPTION_HIGH,
        player: player_snapshot,
        ..DogEnv::default()
    };
    let _ = parity_dog.hit(&hit_event, &mut env);
    parity_dog.ai(dt_ms, &mut env);
    if parity_dog.state == ParityDogState::Death
        && parity_dog.anim_machine.anim_time >= parity_dog.anim_machine.anim_length
    {
        parity_dog.ai(0, &mut env);
    }

    let mapped_state =
        EngineDogState::from_i32(parity_dog.state as i32).unwrap_or(EngineDogState::Idle);
    DogImpactParityOutcome {
        energy: parity_dog.energy,
        state: mapped_state,
        looks_for_enemy: parity_dog.looks_for_enemy,
        blood_drops: i32::from(parity_dog.blood_drops),
        head_lost: dog_state.head_lost || !env.dropped_heads.is_empty(),
        dead: parity_dog.energy <= 0.0 || parity_dog.state == ParityDogState::Death,
        act_state_changed: env.act_state_changed,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DynObjectImpactParityOutcome {
    velocity: [f32; 3],
    rot_velocity: [f32; 3],
    force_sum: [f32; 3],
    torque_sum: [f32; 3],
    awake: bool,
    woke: bool,
    sleep_delay: i32,
    act_state_changed: bool,
}

fn dispatch_dyn_object_impact(
    actor_id: u32,
    act_state: u32,
    dyn_state: &DynObjectActorState,
    delivery: ImpactDelivery,
    attacker_id: u32,
) -> DynObjectImpactParityOutcome {
    let mut parity_dyn = ParityDynObjectActor::new(actor_id);
    parity_dyn.base.act_state = act_state as i32;
    parity_dyn.density = dyn_state.density;
    parity_dyn.friction = dyn_state.friction;
    parity_dyn.side_friction = dyn_state.side_friction;
    parity_dyn.restitution = dyn_state.restitution;
    parity_dyn.is_cylinder = dyn_state.is_cylinder;
    parity_dyn.mass = if dyn_state.mass.is_finite() && dyn_state.mass >= 0.1 {
        dyn_state.mass
    } else {
        1.0
    };
    parity_dyn.inv_mass = if dyn_state.inv_mass.is_finite() && dyn_state.inv_mass > 0.0 {
        dyn_state.inv_mass
    } else {
        1.0 / parity_dyn.mass
    };
    parity_dyn.inertia = ParityVec3::new(
        dyn_state.inertia[0],
        dyn_state.inertia[1],
        dyn_state.inertia[2],
    );
    parity_dyn.inv_inertia = ParityVec3::new(
        dyn_state.inv_inertia[0],
        dyn_state.inv_inertia[1],
        dyn_state.inv_inertia[2],
    );
    parity_dyn.half_size = ParityVec3::new(
        dyn_state.half_size[0],
        dyn_state.half_size[1],
        dyn_state.half_size[2],
    );
    for (dst, src) in parity_dyn.corners.iter_mut().zip(dyn_state.corners.iter()) {
        *dst = ParityVec3::new(src[0], src[1], src[2]);
    }
    parity_dyn.awake = dyn_state.awake;
    parity_dyn.woke = dyn_state.woke;
    parity_dyn.in_contact = dyn_state.in_contact;
    parity_dyn.sleep_delay = dyn_state.sleep_delay;
    parity_dyn.force_sum = ParityVec3::new(
        dyn_state.force_sum[0],
        dyn_state.force_sum[1],
        dyn_state.force_sum[2],
    );
    parity_dyn.torque_sum = ParityVec3::new(
        dyn_state.torque_sum[0],
        dyn_state.torque_sum[1],
        dyn_state.torque_sum[2],
    );

    let pose_pos = ParityVec3::new(
        dyn_state.pose_pos[0],
        dyn_state.pose_pos[1],
        dyn_state.pose_pos[2],
    );
    let mut pose_mat = ParityMat4 {
        m: rows(dyn_state.pose_matrix),
    };
    pose_mat.set_row(3, pose_pos);
    let mut frame = ParitySimpleFrame {
        id: actor_id,
        matrix: pose_mat,
        pos: pose_pos,
        scale: ParityVec3::ONE,
        ..ParitySimpleFrame::default()
    };
    frame.set_pos(pose_pos);
    parity_dyn.frame = Some(frame);

    let cur = parity_dyn.cur_part;
    parity_dyn.parts[cur].pose.pos = pose_pos;
    parity_dyn.parts[cur].pose.matrix = pose_mat;
    parity_dyn.parts[cur].velocity = ParityVec3::new(
        dyn_state.velocity[0],
        dyn_state.velocity[1],
        dyn_state.velocity[2],
    );
    parity_dyn.parts[cur].rot_velocity = ParityVec3::new(
        dyn_state.rot_velocity[0],
        dyn_state.rot_velocity[1],
        dyn_state.rot_velocity[2],
    );
    let mut inv_inertia_mat = ParityMat4::IDENTITY;
    inv_inertia_mat.m[0][0] = if dyn_state.inv_inertia[0].is_finite() {
        dyn_state.inv_inertia[0]
    } else {
        1.0
    };
    inv_inertia_mat.m[1][1] = if dyn_state.inv_inertia[1].is_finite() {
        dyn_state.inv_inertia[1]
    } else {
        1.0
    };
    inv_inertia_mat.m[2][2] = if dyn_state.inv_inertia[2].is_finite() {
        dyn_state.inv_inertia[2]
    } else {
        1.0
    };
    parity_dyn.parts[cur].inv_matrix = inv_inertia_mat;

    let safe_power = if delivery.power.is_finite() && delivery.power > 0.0 {
        delivery.power
    } else {
        10.0
    };
    let dir = ParityVec3::new(
        delivery.direction[0],
        delivery.direction[1],
        delivery.direction[2],
    );
    let pt = ParityVec3::new(delivery.point[0], delivery.point[1], delivery.point[2]);

    let mut env = DynEnv::default();
    match delivery.attack {
        Attack::Bullet => {
            let hit_event = ParityHitEvent {
                hit_type: PARITY_HIT_SHOT,
                v1: dir,
                v2: pt,
                v3: -dir,
                damage: safe_power,
                attacker_id: Some(attacker_id),
                attacker_type: PARITY_ACTOR_PLAYER,
                extra: 0,
                hit_frame_property: None,
                hit_frame_name: None,
            };
            let _ = parity_dyn.hit(&hit_event, &mut env);
        }
        Attack::Strike => {
            let coll_event = ParityCollisionEvent {
                actor_id: attacker_id,
                actor_type: PARITY_ACTOR_PLAYER,
                actor_frame_id: None,
                v1: pt,
                v2: dir,
                v3: -dir,
                force: safe_power,
            };
            let _ = parity_dyn.collision(&coll_event, &mut env);
        }
    }

    let part = &parity_dyn.parts[parity_dyn.cur_part];
    let finite_vec = |v: ParityVec3, fallback: [f32; 3]| {
        if v.x.is_finite() && v.y.is_finite() && v.z.is_finite() {
            [v.x, v.y, v.z]
        } else {
            fallback
        }
    };
    DynObjectImpactParityOutcome {
        velocity: finite_vec(part.velocity, dyn_state.velocity),
        rot_velocity: finite_vec(part.rot_velocity, dyn_state.rot_velocity),
        force_sum: finite_vec(parity_dyn.force_sum, dyn_state.force_sum),
        torque_sum: finite_vec(parity_dyn.torque_sum, dyn_state.torque_sum),
        awake: parity_dyn.awake,
        woke: parity_dyn.woke,
        sleep_delay: parity_dyn.sleep_delay,
        act_state_changed: env.act_state_changed,
    }
}

impl MissionLoadSession {
    fn resolve_door_snapshot_for_frame(
        &self,
        frame_ref: FrameReferenceId,
        frame: FrameKey,
    ) -> DoorParitySnapshot {
        let Some(loader) = self.loader.as_ref() else {
            return DoorParitySnapshot::fallback(frame_ref.identity());
        };
        let world = &loader.content.actors.world;
        let mut chain = [None; 8];
        let mut cur = Some(frame);
        for slot in &mut chain {
            let Some(key) = cur else {
                break;
            };
            *slot = Some(self.arena.lookup_reference(key));
            cur = self.arena.links(key).ok().and_then(|l| l.parent);
        }
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(base) = world.state(actor) else {
                    continue;
                };
                if base.vtable != ActorVtable::Door {
                    continue;
                }
                let Some(door_frame) = base.frame else {
                    continue;
                };
                if door_frame == frame_ref || chain.contains(&Some(door_frame)) {
                    if let Ok(door) = world.door(actor) {
                        return DoorParitySnapshot::from_engine(
                            actor.identity(),
                            base.act_state(),
                            door,
                        );
                    }
                }
            }
        }
        DoorParitySnapshot::fallback(frame_ref.identity())
    }

    fn dispatch_live_door_impact(
        &self,
        frame_ref: FrameReferenceId,
        frame: FrameKey,
        property: &[u8],
        frame_name: &[u8],
        delivery: ImpactDelivery,
    ) -> DoorImpactParityOutcome {
        let snapshot = self.resolve_door_snapshot_for_frame(frame_ref, frame);
        let outcome = dispatch_door_hit_ai_change_state(snapshot, property, frame_name, delivery, 0);
        let _door_motion_check = (outcome.state, outcome.angle, outcome.using_action, outcome.erase_dyn_coll);
        outcome
    }

    fn deliver_dog_dynamic_impact(
        &mut self,
        actor: ActorReferenceId,
        delivery: ImpactDelivery,
    ) -> Result<(), String> {
        let player_snapshot = self.resolve_gameplay_player_actor().map(|player| {
            let ppos = self.game_inline.player_pos();
            DogEnemySnapshot {
                actor_id: player.identity(),
                pos: ParityVec3::new(ppos[0], ppos[1], ppos[2]),
                in_car: self.gameplay_tick.in_car.is_some(),
                dead: self.gameplay_tick.combat.game_over,
            }
        });
        let dog_pos = self
            .resolve_live_actor_frame(actor)
            .and_then(|f| self.arena.frame_world_position(f).ok())
            .filter(|p| p.iter().all(|v| v.is_finite()));
        let loader = self.loader.as_mut().ok_or("lost dog hit owner")?;
        let world = &mut loader.content.actors.world;
        let base = world.state(actor).map_err(shot_error)?;
        let act_state = base.act_state();
        let pos = dog_pos.unwrap_or_else(|| base.pos());
        let dog_snapshot = world.dog(actor).map_err(shot_error)?.clone();

        let outcome = dispatch_dog_hit_and_ai(
            DogTargetSnapshot {
                actor_id: actor.identity(),
                act_state,
                pos,
            },
            &dog_snapshot,
            delivery,
            player_snapshot,
            16,
        );

        let dog = world.dog_mut(actor).map_err(shot_error)?;
        dog.energy = outcome.energy;
        dog.state = outcome.state;
        dog.looks_for_enemy = outcome.looks_for_enemy;
        dog.blood_drops = outcome.blood_drops;
        dog.head_lost = outcome.head_lost;
        if outcome.dead {
            let base_mut = world.state_mut_inner(actor).map_err(shot_error)?;
            base_mut.set_dead(true);
            base_mut.set_alive(false);
        }
        if outcome.act_state_changed {
            let _ = world.set_actor_act_state(
                actor,
                ACTSTATE_NONE,
                Some(self.game_inline.act_state_changed_mut()),
            );
        }
        Ok(())
    }

    fn deliver_dyn_object_dynamic_impact(
        &mut self,
        actor: ActorReferenceId,
        delivery: ImpactDelivery,
    ) -> Result<(), String> {
        let attacker_id = self
            .resolve_gameplay_player_actor()
            .map_or(1, |p| p.identity());
        let loader = self.loader.as_mut().ok_or("lost dyn_object hit owner")?;
        let world = &mut loader.content.actors.world;
        let act_state = world.state(actor).map_err(shot_error)?.act_state();
        let dyn_snapshot = world.dyn_object(actor).map_err(shot_error)?.clone();

        let outcome = dispatch_dyn_object_impact(
            actor.identity(),
            act_state,
            &dyn_snapshot,
            delivery,
            attacker_id,
        );

        let dyn_obj = world.dyn_object_mut(actor).map_err(shot_error)?;
        dyn_obj.velocity = outcome.velocity;
        dyn_obj.rot_velocity = outcome.rot_velocity;
        dyn_obj.force_sum = outcome.force_sum;
        dyn_obj.torque_sum = outcome.torque_sum;
        dyn_obj.awake = outcome.awake;
        dyn_obj.woke = outcome.woke;
        dyn_obj.sleep_delay = outcome.sleep_delay;
        if outcome.act_state_changed || outcome.awake {
            let _ = world.set_actor_act_state(
                actor,
                ACTSTATE_ACTIVE,
                Some(self.game_inline.act_state_changed_mut()),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lhr_decomp_parity::vc6_dog_dynobj_door_parity::{
        USING_ACTION_CLOSE_DOOR, USING_ACTION_OPEN_DOOR,
    };

    #[test]
    fn door_actor_live_bridge_handles_glass_hit_ai_swing_and_change_state() {
        let delivery = ImpactDelivery {
            attack: Attack::Bullet,
            direction: [0.0, 0.0, 1.0],
            point: [1.0, 1.2, 2.0],
            power: 30.0,
        };
        let opening = DoorParitySnapshot {
            actor_id: 21,
            act_state: ACTSTATE_ACTIVE,
            state: DoorMotionState::Opening,
            angle: 1.5,
            max_angle: std::f32::consts::FRAC_PI_2,
            open_speed: 0.004,
            close_speed: 0.004,
            door_flags: 0,
            reverse: false,
            locked: false,
            open: false,
            using_action: USING_ACTION_OPEN_DOOR,
        };
        let glass_outcome =
            dispatch_door_hit_ai_change_state(opening, b"glass_pane", b"door_glass", delivery, 100);
        assert!(glass_outcome.shatter_glass);
        assert_eq!(glass_outcome.state, ParityDoorState::Open);
        assert!((glass_outcome.angle - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert_eq!(glass_outcome.using_action, USING_ACTION_CLOSE_DOOR);
        assert!(glass_outcome.act_state_changed);
        assert!(!glass_outcome.erase_dyn_coll);

        // Wood door in ACTSTATE_NONE triggers C_door::ChangeState dynamic collision erasure.
        let retired = DoorParitySnapshot {
            act_state: ACTSTATE_NONE,
            state: DoorMotionState::Closed,
            angle: 0.0,
            ..opening
        };
        let wood_outcome =
            dispatch_door_hit_ai_change_state(retired, b"wood", b"door_wood", delivery, 16);
        assert!(!wood_outcome.shatter_glass);
        assert!(wood_outcome.erase_dyn_coll);
    }

    #[test]
    fn dog_actor_live_bridge_handles_shot_damage_and_lethal_ai_transition() {
        let mut dog_state = DogActorState::new();
        dog_state.energy = 100.0;
        dog_state.blood_drops = 0;
        let target = DogTargetSnapshot {
            actor_id: 30,
            act_state: ACTSTATE_ACTIVE,
            pos: [0.0, 0.0, 0.0],
        };
        let player = Some(DogEnemySnapshot {
            actor_id: 7,
            pos: ParityVec3::new(0.0, 0.0, 5.0),
            in_car: false,
            dead: false,
        });

        let non_lethal = dispatch_dog_hit_and_ai(
            target,
            &dog_state,
            ImpactDelivery {
                attack: Attack::Bullet,
                direction: [0.0, 0.0, -1.0],
                point: [0.0, 0.5, 0.0],
                power: 35.0,
            },
            player.clone(),
            16,
        );
        assert!((non_lethal.energy - 65.0).abs() < 1e-5);
        assert_eq!(non_lethal.state, EngineDogState::Hit);
        assert!(non_lethal.looks_for_enemy);
        assert!(!non_lethal.dead);
        assert!(non_lethal.blood_drops > 0);

        // Lethal hit drops energy <= 0 and transitions through DogActor::hit + DogActor::ai to Death.
        dog_state.energy = 20.0;
        let lethal = dispatch_dog_hit_and_ai(
            target,
            &dog_state,
            ImpactDelivery {
                attack: Attack::Bullet,
                direction: [0.0, 0.0, -1.0],
                point: [0.0, 0.5, 0.0],
                power: 50.0,
            },
            player,
            1000,
        );
        assert!(lethal.energy <= 0.0);
        assert_eq!(lethal.state, EngineDogState::Death);
        assert!(lethal.dead);
        assert!(lethal.act_state_changed);
    }

    #[test]
    fn dyn_object_actor_live_bridge_dispatches_hit_and_collision_impulses() {
        let mut dyn_state = DynObjectActorState::new();
        dyn_state.init_mass_from_bounds([[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]], [1.0, 1.0, 1.0]);
        dyn_state.pose_pos = [0.0, 1.0, 5.0];

        // Bullet hit invokes C_dyn_object::Hit (external_impuls) and wakes the rigid body.
        let bullet_out = dispatch_dyn_object_impact(
            40,
            ACTSTATE_ACTIVE,
            &dyn_state,
            ImpactDelivery {
                attack: Attack::Bullet,
                direction: [0.0, 0.0, 1.0],
                point: [0.0, 1.2, 4.5],
                power: 40.0,
            },
            1,
        );
        assert!(bullet_out.awake);
        assert!(bullet_out.woke);
        assert_eq!(bullet_out.sleep_delay, 5);
        assert!(bullet_out.velocity[2] > 0.0);

        // Melee strike invokes C_dyn_object::Collision (add_force) and accumulates force_sum.
        let strike_out = dispatch_dyn_object_impact(
            40,
            ACTSTATE_ACTIVE,
            &dyn_state,
            ImpactDelivery {
                attack: Attack::Strike,
                direction: [1.0, 0.0, 0.0],
                point: [-0.5, 1.0, 5.0],
                power: 15.0,
            },
            1,
        );
        assert!(strike_out.awake);
        assert!(strike_out.woke);
        assert_eq!(strike_out.sleep_delay, 5);
        assert!(strike_out.force_sum[0] > 0.0);
    }
}
