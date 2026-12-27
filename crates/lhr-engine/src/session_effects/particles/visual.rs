//! Host presentation only. WorldFx has analytic primitives and no material
//! slots. Read the actual LOD0 dimensions and tint from the live model
//! before it is released. Do not retain frame or texture handles across
//! model-cache eviction.
#![forbid(unsafe_code)]

use crate::frame_transform::FrameKey;
use crate::model_loading::ModelArena;

#[derive(Debug)]
pub(crate) struct ParticleSprite {
    pub(crate) size: [f32; 3],
    pub(crate) color: [f32; 4],
    pub(crate) animated: bool,
}

impl ParticleSprite {
    pub(super) fn read(arena: &ModelArena, key: FrameKey) -> Result<Self, String> {
        let object = arena
            .frame_object_resources(key)
            .map_err(|error| format!("particle visual: {error:?}"))?
            .ok_or("particle visual has no object resources")?;
        let owner = arena
            .loaded_visual_resources()
            .ok_or("particle visual owner unavailable")?;
        let objects = owner.objects();
        let resources = objects.managed().resources();
        let mesh = objects
            .object(object)
            .map_err(|error| format!("particle object: {error:?}"))?
            .mesh
            .ok_or("particle visual has no mesh")?;
        let level = resources
            .mesh_object(mesh)
            .map_err(|error| format!("particle mesh: {error:?}"))?
            .levels[0]
            .ok_or("particle mesh has no first level")?;
        let lod = resources
            .mesh_level(level)
            .map_err(|error| format!("particle LOD0: {error:?}"))?;
        let group = lod
            .fgroups
            .ok_or("particle visual has no first face group")?;
        let material = resources
            .face_group_material(group)
            .map_err(|error| format!("particle face group: {error:?}"))?
            .ok_or("particle visual has no material")?;
        let material = resources
            .material(material)
            .map_err(|error| format!("particle material: {error:?}"))?;
        let texture = match &material.animation {
            Some(animation) => animation.textures.first().copied().flatten(),
            None => material.texture,
        };
        let tint = texture
            .map(|key| owner.cpu_texture(key))
            .transpose()
            .map_err(|error| format!("particle texture: {error:?}"))?
            .and_then(texture_tint)
            .unwrap_or_else(|| {
                std::array::from_fn(|i| {
                    (material.diffuse[i] + material.emissive[i]).clamp(0.0, 1.0)
                })
            });
        Ok(Self {
            size: std::array::from_fn(|i| lod.bbox[1][i] - lod.bbox[0][i]),
            color: [tint[0], tint[1], tint[2], material.alpha],
            animated: material.animation.is_some(),
        })
    }
}

/// Collapse the image to a single alpha-weighted tint for the host shader.
/// The shape, UVs and per-particle animated material are not reproduced.
fn texture_tint(texture: &lhr_assets::Texture) -> Option<[f32; 3]> {
    let mut weight = 0u64;
    let mut sum = [0u64; 3];
    for pixel in texture.rgba.as_chunks::<4>().0 {
        let alpha = u64::from(pixel[3]);
        weight += alpha;
        for i in 0..3 {
            sum[i] += alpha * u64::from(pixel[i]);
        }
    }
    (weight > 0).then(|| sum.map(|v| v as f32 / (255.0 * weight as f32)))
}
