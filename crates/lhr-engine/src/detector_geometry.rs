//! Read the collision LOD directly from the live mesh. Private render LODs
//! can have different vertices and indices, notably after lightmap loading.
#![forbid(unsafe_code)]

use super::{GraphicsBuffer, LoadedVisualResources, ObjectResourceKey};
use crate::i3d_object::ObjectCleanupPhase;
use crate::render_clip::MATF_TWO_SIDED;
use crate::singlemesh_deformation::SkinVertex;

pub(crate) struct DetectorLod {
    pub(crate) vertices: Vec<[f32; 3]>,
    pub(crate) groups: Vec<DetectorGroup>,
}

pub(crate) struct DetectorGroup {
    pub(crate) faces: Vec<[u16; 3]>,
    pub(crate) two_sided: bool,
}

fn geometry_error(error: impl std::fmt::Debug) -> String {
    format!("detector LOD0: {error:?}")
}

impl LoadedVisualResources {
    // mafia-re 2a0d9f5 ls3df/I3D/i3d_collision.cpp:440-461. Shared
    // I3D_vertex positions except for GetVertexPos on skinned visuals.
    // The CPU views leave any existing LoadCollision locks untouched.
    pub(crate) fn detector_lod0(
        &self,
        object: ObjectResourceKey,
        skin: Option<&[SkinVertex]>,
    ) -> Result<Option<DetectorLod>, String> {
        let object = self.objects.object(object).map_err(geometry_error)?;
        if self.incomplete || object.phase != ObjectCleanupPhase::Alive {
            return Err("detector visual owner is incomplete or retiring".into());
        }
        let Some(mesh) = object.mesh else {
            return Ok(None);
        };
        let resources = self.objects.managed().resources();
        let Some(level) = resources.mesh_object(mesh).map_err(geometry_error)?.levels[0] else {
            return Ok(None);
        };
        let level = resources.mesh_level(level).map_err(geometry_error)?;
        let count = level.num_vertices as usize;
        if count == 0 || level.num_fgroups == 0 {
            return Ok(None);
        }
        let vertices = if let Some(skin) = skin {
            if skin.len() != count {
                return Err("detector skin vertex count differs from LOD0".into());
            }
            skin.iter().map(|vertex| vertex.position).collect()
        } else {
            let buffer = level.vertex_buffer;
            let bytes = self
                .inspection_graphics(
                    GraphicsBuffer::Vertex(
                        buffer
                            .graphics
                            .ok_or("detector LOD0 vertex buffer missing")?,
                    ),
                    buffer.base as usize * 32,
                    count * 32,
                    Some(0x112),
                )
                .map_err(geometry_error)?;
            bytes
                .as_chunks::<32>()
                .0
                .iter()
                .map(|vertex| {
                    std::array::from_fn(|axis| {
                        let at = axis * 4;
                        f32::from_le_bytes(vertex[at..at + 4].try_into().unwrap())
                    })
                })
                .collect()
        };

        let mut next = level.fgroups;
        let mut groups = Vec::new();
        for _ in 0..level.num_fgroups {
            let group = resources
                .face_group(next.ok_or("detector face group chain is short")?)
                .map_err(geometry_error)?;
            next = group.next;
            if group.num_faces == 0 {
                continue;
            }
            let two_sided = group
                .material
                .map(|key| resources.material(key))
                .transpose()
                .map_err(geometry_error)?
                .is_some_and(|material| material.flags & MATF_TWO_SIDED != 0);
            let buffer = group.index_buffer;
            let bytes = self
                .inspection_graphics(
                    GraphicsBuffer::Index(
                        buffer
                            .graphics
                            .ok_or("detector LOD0 index buffer missing")?,
                    ),
                    buffer.base as usize * 2,
                    group.num_faces as usize * 6,
                    None,
                )
                .map_err(geometry_error)?;
            let mut faces = Vec::with_capacity(group.num_faces as usize);
            for triangle in bytes.as_chunks::<6>().0 {
                let face = std::array::from_fn(|i| {
                    u16::from_le_bytes([triangle[i * 2], triangle[i * 2 + 1]])
                });
                if face.iter().any(|&v| v as usize >= count) {
                    return Err("detector triangle outside LOD0".into());
                }
                faces.push(face);
            }
            groups.push(DetectorGroup { faces, two_sided });
        }
        if next.is_some() {
            return Err("detector face group chain is long".into());
        }
        Ok(Some(DetectorLod { vertices, groups }))
    }
}
