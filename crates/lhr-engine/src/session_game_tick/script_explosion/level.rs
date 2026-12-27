//! Static KLZ queries and level-side effects of NewExplosion.
#![forbid(unsafe_code)]

use super::{game, position, FrameKey, FrameKind, LiveExplosion, MAX_LOOKUP_VISITS};
use crate::collision_volumes::VolumeGeometry;
use crate::game_collision::{CellVolume, LevelVolume};
use crate::native_precision::{add, div, mul, sub};
use crate::native_transform::{
    vector_add, vector_length, vector_scale, vector_square, vector_sub, SMatrix,
};
use lhr_assets::klz::{PrimitiveId, PrimitiveKind};

// mafia-re 2a0d9f5 game/collision/g_c_linebs.cpp:17-86. GAME RVA
// 0x1c9e70 checked against REA. Only the two oriented boxes and AABB
// participate, with the half diagonal measured before the center transform.
fn in_locality(shape: VolumeGeometry, pos: [f32; 3], radius: f32) -> bool {
    let (min, max, transform) = match shape {
        VolumeGeometry::Aabb { min, max } => (min, max, None),
        VolumeGeometry::Obb {
            extent_min,
            extent_max,
            matrix,
            ..
        }
        | VolumeGeometry::XtObb {
            extent_min,
            extent_max,
            matrix,
            ..
        } => (extent_min, extent_max, Some(SMatrix { elements: matrix })),
        VolumeGeometry::Sphere { .. } | VolumeGeometry::Cylinder { .. } => return false,
    };
    let midpoint = vector_scale(vector_add(min, max), 0.5);
    let center = transform.map_or(midpoint, |m| m.transform_point(midpoint));
    let half = vector_scale(vector_sub(max, min), 0.5);
    let reach = add(vector_length(half), radius);
    vector_square(vector_sub(pos, center)) <= mul(reach, reach)
}

fn cell_span(center: f32, radius: f32, origin: f32, size: f32, count: i32) -> std::ops::Range<i32> {
    let scale = div(1.0, size);
    let first = mul(sub(sub(center, radius), origin), scale) as i32;
    let end = add(mul(sub(add(center, radius), origin), scale), 1.0) as i32;
    first.max(0)..end.min(count)
}

impl LiveExplosion<'_> {
    // mafia-re 2a0d9f5 game/collision/g_c_linebs.cpp:90-142. Preserve
    // cell and primitive order. One KLZ object may occur in multiple cells.
    pub(super) fn local_collisions(
        &self,
        pos: [f32; 3],
        radius: f32,
        mat_min: u8,
        mat_max: u8,
    ) -> Result<Vec<PrimitiveId>, String> {
        let mut result = Vec::new();
        let Some(level) = self.session.collision.level() else {
            return Ok(result);
        };
        let grid = level.grid().ok_or("EXPLOSION incomplete KLZ grid")?;
        let xs = cell_span(pos[0], radius, grid.min_x, grid.cell_size_x, grid.width);
        let zs = cell_span(pos[2], radius, grid.min_z, grid.cell_size_z, grid.height);
        for z in zs {
            for x in xs.clone() {
                let index = z as usize * grid.width as usize + x as usize;
                let cell = level.cells.get(index).ok_or("EXPLOSION missing KLZ cell")?;
                if cell.max_y < sub(pos[1], radius) {
                    continue;
                }
                for &reference in &cell.references {
                    let CellVolume::Primitive(id) = reference else {
                        return Err("EXPLOSION unresolved KLZ volume".into());
                    };
                    if id.kind == PrimitiveKind::Triangle || result.contains(&id) {
                        continue;
                    }
                    let volume = level.volume(id).ok_or("EXPLOSION unknown KLZ volume")?;
                    let flags = volume.properties;
                    let material = (flags >> 24) as u8;
                    if flags & (game::COLLHF_NONFACE | game::COLLHF_DISABLED)
                        != game::COLLHF_NONFACE
                        || !(mat_min..=mat_max).contains(&material)
                    {
                        continue;
                    }
                    let shape = level
                        .volume_geometry(id)
                        .ok_or("EXPLOSION missing KLZ geometry")?;
                    if !in_locality(shape, pos, radius) {
                        continue;
                    }
                    result.push(id);
                }
            }
        }
        Ok(result)
    }

    pub(super) fn local_volume(&self, id: PrimitiveId) -> Result<&LevelVolume, String> {
        self.session
            .collision
            .level()
            .and_then(|level| level.volume(id))
            .ok_or_else(|| "EXPLOSION unknown local volume".into())
    }

    pub(super) fn disable_volume(&mut self, id: PrimitiveId) -> Result<(), String> {
        self.session
            .collision
            .level_mut()
            .ok_or("EXPLOSION lost KLZ level")?
            .or_volume_flags(id, game::COLLHF_DISABLED)?;
        Ok(())
    }

    // mafia-re 2a0d9f5 game/vehicles/VE_BreakageGlass.cpp:388-454.
    // REA GAME RVA 0x162170 checks VISUAL and OBJ_ after the caller
    // disables the KLZ volume. A standalone CreateVisual(OBJECT) also
    // has that class before it acquires a mesh resource.
    pub(super) fn shatter_pane(
        &mut self,
        frame: FrameKey,
        dir: [f32; 3],
        name: &str,
    ) -> Result<(), String> {
        let arena = &mut self.session.arena;
        let kind = arena
            .state(frame)
            .map_err(|e| format!("BreakGlass frame: {e:?}"))?
            .kind;
        if kind != FrameKind::Mesh {
            return Ok(());
        }
        let standalone = arena
            .frame(frame)
            .map_err(|e| format!("BreakGlass object: {e:?}"))?
            .standalone_visual_object;
        if !standalone && !matches!(arena.plain_object_visual_type(frame), Ok(0x5f4a424f)) {
            self.report_limit("BreakGlass could not verify a plain OBJ_ mesh");
            return Ok(());
        }
        if self.session.shatter_glass_visual(frame, dir) {
            self.report_limit("BreakGlass uses the host shard pool for mesh fragments");
            let pos = position(&mut self.session.arena, frame)?;
            self.session.play_explosion_glass_sample(name, pos)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_crash_obj.cpp:21-38,159-194. Use
    // the mission's hierarchy, KLZ and hidden-frame list. The separate
    // driving-world crash cache does not own mission frame identities.
    pub(super) fn crash_frame(
        &mut self,
        frame: FrameKey,
        _pos: [f32; 3],
        _dir: [f32; 3],
        _power: f32,
    ) -> Result<(), String> {
        let arena = &mut self.session.arena;
        let mut root = frame;
        let mut remaining = MAX_LOOKUP_VISITS;
        while arena
            .state(root)
            .map_err(|e| format!("EXPLOSION crash model: {e:?}"))?
            .kind
            != FrameKind::Model
        {
            if remaining == 0 {
                return Err("EXPLOSION cyclic model parents".into());
            }
            remaining -= 1;
            let Some(parent) = arena
                .links(root)
                .map_err(|e| format!("EXPLOSION crash parent: {e:?}"))?
                .parent
            else {
                return Ok(());
            };
            root = parent;
        }
        let identity = arena.lookup_reference(root);
        if self.session.game_lists.hidden_frames.contains(&identity) {
            return Ok(());
        }
        let level = self
            .session
            .collision
            .level_mut()
            .ok_or("EXPLOSION lost KLZ level")?;
        let mut pending = vec![root];
        let mut volumes = Vec::new();
        while let Some(at) = pending.pop() {
            level.find_colls_by_frame(at, &mut volumes);
            for &id in &volumes {
                level.or_volume_flags(id, game::COLLHF_DISABLED)?;
            }
            let mut child = arena
                .links(at)
                .map_err(|e| format!("EXPLOSION crash child: {e:?}"))?
                .child;
            while let Some(key) = child {
                if remaining == 0 {
                    return Err("EXPLOSION cyclic model children".into());
                }
                remaining -= 1;
                pending.push(key);
                child = arena
                    .links(key)
                    .map_err(|e| format!("EXPLOSION crash link: {e:?}"))?
                    .next;
            }
        }
        self.session.game_lists.hidden_frames.push(identity);
        arena
            .set_frame_on(root, 0)
            .map_err(|e| format!("EXPLOSION hide model: {e:?}"))?;
        crate::actor_world::debustize_frame(arena, Some(root))?;
        self.report_limit(
            "CreateCrashModel lacks mission crash pieces, semaphore and telephone removal",
        );
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:4690-4749,4837-4846.
    // Two samples for the unused direction, one for the angle. A real
    // projector additionally consumes the size draw. The track texture is
    // a menu resource, not a ModelArena texture with an interchangeable ID.
    pub(super) fn grenade_track(&mut self, _pos: [f32; 3]) -> Result<(), String> {
        self.random()?;
        self.random()?;
        self.random()?;
        let owner = &self.session.track_resources;
        if owner.track_textures[1].is_none() {
            return Ok(());
        }
        let index = owner.track_projector_next as usize;
        let slot = owner
            .track_projectors
            .get(index)
            .ok_or("EXPLOSION missing projector slot")?;
        if slot.in_collision {
            return Err("EXPLOSION projector collision removal unavailable".into());
        }
        if slot.frame.is_some() {
            self.random()?;
            self.report_limit(
                "CreateTrackEffect lacks a live texture binding for the grenade projector",
            );
        }
        game::advance_track_projector(&mut self.session.track_resources.track_projector_next);
        Ok(())
    }
}
