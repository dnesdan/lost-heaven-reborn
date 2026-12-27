//! Dynamic contacts for finite shots and strikes. Camera and cover queries
//! are read-only with respect to the VM. The committed attack owns the hit.
#![forbid(unsafe_code)]

use super::{human_target::Attack, mission_script_tick, MissionLoadSession};
use crate::actor_world::{
    live_frame_key, ActorCollisionResolver, ActorPhase, ActorProgramKind, ActorVtable, ActorWorld,
    DetectorHit,
};
use crate::billboard_state::{product_bill_matrix, BillboardMatrixInput};
use crate::collision_query::{prepare_line_query, CollisionLineRequest};
use crate::collision_scene::{
    line_intersects_box, line_intersects_sphere, test_collision_geo_point,
    test_collision_geo_setup, test_visual, RayState, VisualCollisionMesh, VisualFaceGroup,
};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{DynamicCollisionKey, DYNCOLLF_LOWER, DYNCOLL_OBB};
use crate::model_loading::ModelArena;
use crate::native_precision::{add, mul, sub};
use crate::native_transform::{
    vector_scale, vector_set_normalized, vector_square, vector_sub, SMatrix,
};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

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
        ActorVtable::BoxNew | ActorVtable::PublicPhysics => Some(DynamicImpact::Physical(actor)),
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
            DynamicImpact::Door(Some(frame)) => {
                // mafia-re 2a0d9f5 game/actors/C_door.cpp:72-82, GAME 0x439480.
                let frame = live_frame_key(&self.arena, frame)?;
                let property = self
                    .arena
                    .frame_property_or_empty(frame)
                    .map_err(shot_error)?;
                if property.windows(5).any(|s| s == b"glass") {
                    self.shatter_glass_frame(frame, direction);
                }
                return Ok(());
            }
            DynamicImpact::Physical(actor) => {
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
