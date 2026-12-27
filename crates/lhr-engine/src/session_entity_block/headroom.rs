//! ResetAfterBlock and HUMAN_RESET share Do_Crouched's stand-up sweep over
//! the session's current collision owners.

use super::super::SessionHumanCollisionResolver;
use super::{actor_error, frame_key, ActorReferenceId, EntityBlockWorld, ModelArena};
use crate::collision_dispatch::CollisionPrimitive;
use crate::collision_line::Triangle;
use crate::collision_swept::{
    add, div, mul, number, sub, SphereParam, SphereSweepError, SphereSweepRequest,
};
use crate::collision_swept_world::sphere_in_tree_level;
use crate::collision_volumes::Volume;
use crate::dynamic_collision_queries::sphere::{headroom_hit, DynamicSphereObjectResult};
use crate::game_collision::{
    CellVolume, CollisionLevel, CollisionLevelPhase, DynamicCollisionResolver, GameCollision,
    DYNCOLLF_UPPER,
};
use lhr_assets::klz::PrimitiveKind;
use std::ops::Range;

fn sweep_error(e: SphereSweepError) -> String {
    format!("Do_Crouched sphere: {e:?}")
}

impl EntityBlockWorld<'_> {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:6133. Clear the temporary
    // exclusion even if a reached cell or descriptor could not be resolved.
    pub(super) fn headroom_clear(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
    ) -> Result<bool, String> {
        Self::actor_headroom_clear(self.actors, self.collision, arena, actor)
    }

    pub(in crate::mission_load_session) fn actor_headroom_clear(
        world: &mut crate::actor_world::ActorWorld,
        collision: &mut GameCollision,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
    ) -> Result<bool, String> {
        let frame = frame_key(arena, world.state(actor).map_err(actor_error)?.frame_id())?;
        let mut origin = arena
            .frame_world_position(frame)
            .map_err(|e| format!("Do_Crouched frame: {e:?}"))?;
        origin[1] = add(origin[1], 1.).map_err(sweep_error)?;
        let human = world.human(actor).map_err(actor_error)?;
        // Do_Crouched uses colls/num_colls directly, not the combined ghost list.
        let keys: Vec<_> = human
            .runtime
            .coll_objects
            .iter()
            .flatten()
            .map(|o| o.key())
            .collect();
        collision.dyn_set_next_coll_owner_mult(Some(&keys), 0);
        let mut resolver = SessionHumanCollisionResolver { world, arena };
        let result = stand_up(collision, &mut resolver, origin);
        collision.dyn_set_next_coll_owner(None, 0);
        result
    }
}

// mafia-re 2a0d9f5 game/collision/g_c_sph.cpp:95,1398. Dynamic bounds
// include the neighbouring cells, with an unsigned clamp on the upper end.
fn cells(
    lo: f32,
    hi: f32,
    base: f32,
    step: f32,
    count: u32,
    dynamic: bool,
) -> Result<Range<u32>, SphereSweepError> {
    if step <= 0. || count > i32::MAX as u32 {
        return Err(SphereSweepError::InvalidGrid);
    }
    let index = |v: f32| {
        if !(-2147483648.0..2147483648.0).contains(&v) {
            return Err(SphereSweepError::NumericDomain);
        }
        let i = v as i32;
        crate::native_precision::record_precision(i as f32 != v);
        Ok(i)
    };
    let inv = div(1., step)?;
    let min = mul(sub(lo, base)?, inv)?;
    let max = mul(sub(hi, base)?, inv)?;
    let (begin, end) = if dynamic {
        (index(sub(min, 1.)?)?, index(add(max, 2.)?)? as u32)
    } else {
        (index(min)?, index(add(max, 1.)?)?.max(0) as u32)
    };
    Ok(begin.max(0) as u32..end.min(count))
}

fn stand_up(
    collision: &GameCollision,
    resolver: &mut impl DynamicCollisionResolver<Error = String>,
    origin: [f32; 3],
) -> Result<bool, String> {
    let Some(level) = collision.level() else {
        return Ok(true);
    };
    if level.phase() != CollisionLevelPhase::Coherent {
        return Err(format!(
            "Do_Crouched: incomplete collision level {:?}",
            level.phase()
        ));
    }
    let mut q = SphereParam::new(&SphereSweepRequest {
        origin,
        delta: [0., 0.55, 0.],
        radius: 0.3,
        selector: DYNCOLLF_UPPER as i32,
        reject_mask: 0,
    })
    .map_err(sweep_error)?;
    let mut hit = false;
    if let Some(g) = collision.dynamic_grid() {
        let xs = cells(
            q.min_xz[0],
            q.max_xz[0],
            g.min_x,
            g.cell_size_x,
            g.width,
            true,
        )
        .map_err(sweep_error)?;
        let zs = cells(
            q.min_xz[1],
            q.max_xz[1],
            g.min_z,
            g.cell_size_z,
            g.height,
            true,
        )
        .map_err(sweep_error)?;
        'dynamic: for z in zs {
            for x in xs.clone() {
                let Some(cell) = collision.dynamic_slot(x, z) else {
                    continue;
                };
                for &key in &cell.objects {
                    if collision.next_coll_owners().contains(&key) {
                        continue;
                    }
                    let obj = resolver
                        .dynamic_object(key)?
                        .ok_or_else(|| format!("Do_Crouched: missing dynamic object {key:?}"))?;
                    if obj.flags & DYNCOLLF_UPPER != 0 {
                        continue;
                    }
                    let obj = obj.clone();
                    match headroom_hit(&mut q, &obj, || {
                        resolver
                            .resolve_matrix(obj.inv_matrix.ok_or("Do_Crouched: no inverse matrix")?)
                    })? {
                        DynamicSphereObjectResult::Miss => {}
                        DynamicSphereObjectResult::Hit => hit = true,
                        DynamicSphereObjectResult::Abort => {
                            hit = false;
                            break 'dynamic;
                        }
                    }
                }
            }
        }
    }

    let g = level.grid().ok_or("Do_Crouched: missing static grid")?;
    if g.width < 0
        || g.height < 0
        || (g.width as usize).checked_mul(g.height as usize) != Some(level.cells.len())
    {
        return Err("Do_Crouched: invalid cell table".into());
    }
    let xs = cells(
        q.min_xz[0],
        q.max_xz[0],
        g.min_x,
        g.cell_size_x,
        g.width as u32,
        false,
    )
    .map_err(sweep_error)?;
    let zs = cells(
        q.min_xz[1],
        q.max_xz[1],
        g.min_z,
        g.cell_size_z,
        g.height as u32,
        false,
    )
    .map_err(sweep_error)?;
    let min_y = sub(origin[1], q.radius).map_err(sweep_error)?;
    for z in zs {
        for x in xs.clone() {
            let cell = &level.cells[z as usize * g.width as usize + x as usize];
            if min_y <= number(cell.max_y).map_err(sweep_error)? {
                hit |= static_cell(level, &cell.references, &mut q)?;
            }
        }
    }
    Ok(!hit)
}

fn static_cell(
    level: &CollisionLevel,
    references: &[CellVolume],
    q: &mut SphereParam,
) -> Result<bool, String> {
    let mut hit = false;
    for reference in references {
        let CellVolume::Primitive(p) = *reference else {
            return Err("Do_Crouched: unresolved level reference".into());
        };
        let identity = p.index as u32;
        let candidate = if p.kind == PrimitiveKind::Triangle {
            let properties = level
                .triangles
                .get(p.index)
                .ok_or("Do_Crouched: missing face")?
                .properties;
            if properties & q.reject_mask != 0 {
                continue;
            }
            let vertices = level
                .triangle_positions(p.index)
                .ok_or("Do_Crouched: missing vertices")?;
            if vertices[0][0] > q.max_xz[0] {
                break;
            }
            let plane = level
                .triangle_plane(p.index)
                .ok_or("Do_Crouched: missing plane")?;
            CollisionPrimitive::Triangle(Triangle {
                properties,
                vertices,
                plane,
                identity,
            })
        } else {
            let properties = level
                .volume(p)
                .ok_or("Do_Crouched: missing volume")?
                .properties;
            if properties & q.reject_mask != 0 {
                continue;
            }
            let geometry = level
                .volume_geometry(p)
                .ok_or("Do_Crouched: missing volume geometry")?;
            CollisionPrimitive::Volume(Volume {
                properties,
                geometry,
                identity,
            })
        };
        hit |= sphere_in_tree_level(std::slice::from_ref(&candidate), q).map_err(sweep_error)?;
    }
    Ok(hit)
}
