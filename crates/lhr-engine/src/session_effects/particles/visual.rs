//! Host presentation extraction for particle sprites: reads LOD0 bounds,
//! material flags/emissive/opacity, and decodes static or animated texture
//! frames (including `+.bmp` grayscale alpha masks and color-keyed BMP alpha)
//! into standalone `Arc<lhr_render::Texture>`s before temporary models are
//! released. No `ModelArena` frame or `LoadedVisualResources` handle is
//! retained across release.
#![forbid(unsafe_code)]

use crate::frame_transform::FrameKey;
use crate::loaded_visual_resources::LoadedVisualResources;
use crate::model_loading::ModelArena;
use crate::visual_resources::TextureKey;
use std::collections::BTreeMap;
use std::sync::Arc;

/// `MATF_ADD_MODE` (LS3DF additive blend material flag).
const MATF_ADD_MODE: u32 = 0x8000_0000;
/// `MATF_TXT_ALPHA` (separate `+.bmp` alpha map or TGA alpha channel).
const MATF_TXT_ALPHA: u32 = 0x4000_0000;
/// `MATF_CKEY_ALPHA` (color-keyed indexed BMP alpha).
const MATF_CKEY_ALPHA: u32 = 0x2000_0000;
/// `MATF_ANIM_TEXTURE` (animated diffuse frame sequence).
const MATF_ANIM_TEXTURE: u32 = 0x0400_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TextureCacheKey {
    diffuse_id: u64,
    alpha_id: Option<u64>,
    preserve_color_alpha: bool,
}

/// Session-scoped cache of decoded particle GPU textures keyed by source
/// `(TextureKey, Option<TextureKey>)` identity and alpha mode so repeated
/// emitter spawns share `Arc<lhr_render::Texture>` allocations.
#[derive(Default)]
pub(super) struct ParticleTextureCache {
    entries: BTreeMap<TextureCacheKey, Arc<lhr_render::Texture>>,
}

impl std::fmt::Debug for ParticleTextureCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParticleTextureCache")
            .field("len", &self.entries.len())
            .finish()
    }
}

impl ParticleTextureCache {
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn get_or_decode(
        &mut self,
        owner: &LoadedVisualResources,
        diffuse: TextureKey,
        material_flags: u32,
    ) -> Result<Arc<lhr_render::Texture>, String> {
        let pixels = owner
            .inspection_texture_pixels(diffuse)
            .map_err(|error| format!("particle texture: {error:?}"))?;
        let alpha_key = pixels.alpha.as_ref().map(|_| diffuse);
        let preserve_color_alpha = (material_flags & (MATF_CKEY_ALPHA | MATF_TXT_ALPHA)) != 0;
        let cache_key = TextureCacheKey {
            diffuse_id: diffuse.0,
            alpha_id: alpha_key.map(|k| k.0),
            preserve_color_alpha,
        };
        if let Some(existing) = self.entries.get(&cache_key) {
            return Ok(Arc::clone(existing));
        }

        let color = &pixels.color;
        let width = color.width;
        let height = color.height;
        let size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or("particle texture size overflow")?;
        if width == 0 || height == 0 || color.rgba.len() != size {
            return Err("particle CPU texture is incomplete".into());
        }

        let mut rgba = Vec::new();
        rgba.try_reserve_exact(size)
            .map_err(|_| "particle texture allocation unavailable")?;
        rgba.extend_from_slice(&color.rgba);

        // Exact `InspectionAlpha` grayscale alpha-mask composition matching
        // `car_inspection.rs`: apply grayscale `+.bmp` mask R channel into A,
        // keep color-keyed BMP / TGA alpha when flagged without a separate
        // mask, and otherwise force opaque alpha 255.
        if let Some(mask) = pixels.alpha.as_ref() {
            if (mask.width, mask.height) != (width, height) || mask.rgba.len() != size {
                return Err("particle alpha image extent is unavailable".into());
            }
            let gray = mask
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[0] == pixel[1] && pixel[1] == pixel[2]);
            for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                pixel[3] = if gray { mask.rgba[index * 4] } else { 255 };
            }
        } else if !preserve_color_alpha {
            for pixel in rgba.as_chunks_mut::<4>().0.iter_mut() {
                pixel[3] = 255;
            }
        }

        let texture = Arc::new(lhr_render::Texture {
            width,
            height,
            rgba,
            repeat: [false, false],
        });
        self.entries.insert(cache_key, Arc::clone(&texture));
        Ok(texture)
    }
}

/// Decoded sprite metadata and standalone GPU textures extracted from a
/// particle effect's template visual before its temporary model is released.
#[derive(Clone)]
pub struct ParticleSprite {
    pub size: [f32; 3],
    pub color: [f32; 4],
    pub texture_tint: [f32; 3],
    pub animated: bool,
    pub frames: Vec<Arc<lhr_render::Texture>>,
    pub frame_delay_ms: u32,
    pub loop_frame: usize,
    pub additive: bool,
    pub radius: f32,
}

impl std::fmt::Debug for ParticleSprite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParticleSprite")
            .field("size", &self.size)
            .field("color", &self.color)
            .field("texture_tint", &self.texture_tint)
            .field("animated", &self.animated)
            .field("frames_len", &self.frames.len())
            .field("frame_delay_ms", &self.frame_delay_ms)
            .field("loop_frame", &self.loop_frame)
            .field("additive", &self.additive)
            .field("radius", &self.radius)
            .finish()
    }
}

/// Cached visual template independent of per-part `EffectPart::blend`.
#[derive(Clone, Debug)]
pub(super) struct SpriteTemplate {
    pub(super) sprite: ParticleSprite,
    pub(super) material_additive: bool,
    pub(super) has_emissive: bool,
}

impl SpriteTemplate {
    pub(super) fn with_blend(&self, part_blend: i32) -> ParticleSprite {
        let mut sprite = self.sprite.clone();
        sprite.additive =
            self.material_additive || (part_blend == 0 && self.has_emissive) || part_blend == 2;
        sprite
    }
}

impl ParticleSprite {
    /// Select the animation frame index for a particle of age `age_ms`.
    pub fn frame_index_for_age(&self, age_ms: u32) -> usize {
        let delay = self.frame_delay_ms;
        if delay == 0 || self.frames.len() <= 1 {
            return 0;
        }
        let raw = (age_ms / delay) as usize;
        if raw < self.frames.len() {
            raw
        } else {
            let loop_frame = self.loop_frame.min(self.frames.len() - 1);
            loop_frame + ((raw - loop_frame) % (self.frames.len() - loop_frame).max(1))
        }
    }

    /// Return the decoded GPU texture frame for a particle of age `age_ms`.
    pub fn frame_for_age(&self, age_ms: u32) -> Option<Arc<lhr_render::Texture>> {
        let index = self.frame_index_for_age(age_ms);
        self.frames.get(index).cloned()
    }

    /// Return the decoded GPU texture frame for a recorded `anim_current_frame`.
    pub fn frame_for_index(&self, frame_index: i32) -> Option<Arc<lhr_render::Texture>> {
        if self.frames.is_empty() {
            return None;
        }
        let index = usize::try_from(frame_index)
            .unwrap_or(0)
            .min(self.frames.len() - 1);
        self.frames.get(index).cloned()
    }

    pub(super) fn read(
        arena: &ModelArena,
        key: FrameKey,
        part_blend: i32,
        cache: &mut ParticleTextureCache,
    ) -> Result<Self, String> {
        Ok(Self::read_template(arena, key, cache)?.with_blend(part_blend))
    }

    pub(super) fn read_template(
        arena: &ModelArena,
        key: FrameKey,
        cache: &mut ParticleTextureCache,
    ) -> Result<SpriteTemplate, String> {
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

        let anim_keys: Vec<TextureKey> = if (material.flags & MATF_ANIM_TEXTURE) != 0 {
            material
                .animation
                .as_ref()
                .map(|anim| anim.textures.iter().flatten().copied().collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let texture_keys: Vec<TextureKey> = if !anim_keys.is_empty() {
            anim_keys
        } else {
            material.texture.into_iter().collect()
        };

        let mut frames = Vec::with_capacity(texture_keys.len());
        for tex_key in texture_keys {
            frames.push(cache.get_or_decode(owner, tex_key, material.flags)?);
        }

        let tint = frames
            .first()
            .and_then(|tex| texture_tint_rgba(&tex.rgba))
            .unwrap_or_else(|| {
                std::array::from_fn(|i| {
                    (material.diffuse[i] + material.emissive[i]).clamp(0.0, 1.0)
                })
            });
        let (animated, frame_delay_ms, loop_frame) = match material.animation.as_ref() {
            Some(anim) => (
                true,
                u32::try_from(anim.frame_delay).unwrap_or(0),
                usize::try_from(anim.loop_frame).unwrap_or(0),
            ),
            None => (false, 0, 0),
        };
        let size: [f32; 3] = std::array::from_fn(|i| lod.bbox[1][i] - lod.bbox[0][i]);
        let radius = 0.5 * size[0].abs().max(size[1].abs()).max(size[2].abs());
        let material_additive = (material.flags & MATF_ADD_MODE) != 0;
        let has_emissive = material.emissive.iter().any(|&c| c > 0.0);

        Ok(SpriteTemplate {
            sprite: ParticleSprite {
                size,
                color: [tint[0], tint[1], tint[2], material.alpha],
                texture_tint: tint,
                animated,
                frames,
                frame_delay_ms,
                loop_frame,
                additive: material_additive,
                radius,
            },
            material_additive,
            has_emissive,
        })
    }
}

/// Collapse a decoded RGBA8 image to a single alpha-weighted tint for fallback
/// untextured WorldFx shaders and existing unit tests.
fn texture_tint_rgba(rgba: &[u8]) -> Option<[f32; 3]> {
    let mut weight = 0u64;
    let mut sum = [0u64; 3];
    for pixel in rgba.as_chunks::<4>().0 {
        let alpha = u64::from(pixel[3]);
        weight += alpha;
        for i in 0..3 {
            sum[i] += alpha * u64::from(pixel[i]);
        }
    }
    (weight > 0).then(|| sum.map(|v| v as f32 / (255.0 * weight as f32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_frame(tag: u8) -> Arc<lhr_render::Texture> {
        Arc::new(lhr_render::Texture {
            width: 1,
            height: 1,
            rgba: vec![tag, tag, tag, 255],
            repeat: [false, false],
        })
    }

    #[test]
    fn animated_sprite_frame_selection_respects_delay_and_loop_frame() {
        let frames: Vec<_> = (0..6u8).map(dummy_frame).collect();
        let mut sprite = ParticleSprite {
            size: [1.0, 1.0, 0.0],
            color: [1.0; 4],
            texture_tint: [1.0; 3],
            animated: true,
            frames: frames.clone(),
            frame_delay_ms: 180,
            loop_frame: 0,
            additive: true,
            radius: 0.5,
        };

        // Full cycle with loop_frame == 0 (FLAME1_0000..0005 at 180ms/frame).
        assert_eq!(sprite.frame_index_for_age(0), 0);
        assert_eq!(sprite.frame_index_for_age(179), 0);
        assert_eq!(sprite.frame_index_for_age(180), 1);
        assert_eq!(sprite.frame_index_for_age(360), 2);
        assert_eq!(sprite.frame_index_for_age(900), 5);
        assert_eq!(sprite.frame_index_for_age(1080), 0);
        assert_eq!(sprite.frame_index_for_age(1260), 1);
        assert!(Arc::ptr_eq(&sprite.frame_for_age(360).unwrap(), &frames[2]));

        // Non-zero loop_frame wraparound: 0 -> 1 -> 2 -> 3 -> 4 -> 5 -> 2 -> 3 -> 4 -> 5 -> 2.
        sprite.loop_frame = 2;
        assert_eq!(sprite.frame_index_for_age(0), 0);
        assert_eq!(sprite.frame_index_for_age(180), 1);
        assert_eq!(sprite.frame_index_for_age(360), 2);
        assert_eq!(sprite.frame_index_for_age(900), 5);
        assert_eq!(sprite.frame_index_for_age(1080), 2);
        assert_eq!(sprite.frame_index_for_age(1260), 3);
        assert_eq!(sprite.frame_index_for_age(1440), 4);
        assert_eq!(sprite.frame_index_for_age(1620), 5);
        assert_eq!(sprite.frame_index_for_age(1800), 2);
        assert!(Arc::ptr_eq(
            &sprite.frame_for_age(1260).unwrap(),
            &frames[3]
        ));

        // Zero delay or single frame stays at frame 0.
        sprite.frame_delay_ms = 0;
        assert_eq!(sprite.frame_index_for_age(500), 0);
        sprite.frame_delay_ms = 180;
        sprite.loop_frame = 99; // clamped safely to last frame
        assert_eq!(sprite.frame_index_for_age(1080), 5);
        sprite.frames.truncate(1);
        assert_eq!(sprite.frame_index_for_age(500), 0);
    }
}
