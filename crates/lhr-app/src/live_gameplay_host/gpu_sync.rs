//! Incremental GPU scene mesh, lighting, normal, reflection, and trailing HUD
//! overlay synchronization over [`lhr_render::Renderer`].
#![forbid(unsafe_code)]

use lhr_engine::{
    car_inspection::{DetectedMirrorPlane, ResidentSceneSnapshot, StaticMeshKey},
    mafia_hud_assets::MafiaHudAssets,
    session_hud_overlay::{
        build_gpu_hud_sprite_batch, build_hud_overlay_mesh,
        build_hud_overlay_texture_with_assets_into, hud_overlay_fingerprint, hud_uses_cpu_fallback,
        GpuHudAtlasCache, LiveHudTelemetry,
    },
};
use lhr_render::{
    Mesh, MeshLighting, PlanarReflectionConfig, RenderMaterial, Renderer, ResidentMeshDesc,
    ResidentMeshId, SceneProjector, Vertex,
};
#[cfg(test)]
use std::ops::Range;
use std::{collections::HashMap, sync::Arc};

/// Resident pool hysteresis threshold: entries unused for `<= 300` frames are
/// retained in GPU memory so brief camera pans / frustum culls never re-upload.
pub(crate) const RESIDENT_POOL_EVICT_AFTER_FRAMES: u64 = 300;
/// Soft upper bound on cached GPU-resident meshes before oldest entries are evicted.
pub(crate) const RESIDENT_POOL_MAX_ENTRIES: usize = 8192;

/// Bookkeeping metadata for one GPU-resident static/dynamic/skinned mesh slot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ResidentPoolEntry {
    pub(crate) id: ResidentMeshId,
    pub(crate) last_used_frame: u64,
    pub(crate) water_local_y: Option<f32>,
    pub(crate) dynamic_lighting_fp: Option<u64>,
    pub(crate) dynamic_vertex_fp: Option<u64>,
}

/// Incremental GPU scene synchronizer over [`lhr_render::Renderer`].
///
/// Supports both:
/// - The high-FPS GPU-resident scene pool (`sync_resident` / `is_resident` /
///   `clear_resident_pool`) paired with batched GPU 2D HUD routing
///   (`sync_gpu_hud_or_fallback`), and
/// - The legacy `sync` (test-only) / `sync_hud_overlay` draw-splice path used by
///   fullscreen static CPU modal overlays.
///
/// When an interactive CPU HUD overlay is installed via [`Self::sync_hud_overlay`],
/// it occupies the exact trailing draw slot (`self.meshes.len()`, i.e.
/// `renderer.draws.last()`), outside `0..self.meshes.len()`, so scene mesh
/// splicing automatically preserves the HUD draw without reallocating its GPU
/// texture across frames.
#[derive(Default)]
pub(crate) struct SceneGpuSync {
    meshes: Vec<Mesh>,
    #[cfg(test)]
    has_lighting: Vec<bool>,
    #[cfg(test)]
    last_draw_lighting_fingerprints: Vec<Option<u64>>,
    #[cfg(test)]
    last_draw_normals: Vec<Option<(usize, u64)>>,
    #[cfg(test)]
    reflections: Vec<(f32, [f32; 3])>,
    pub(super) hud_overlay_viewport: Option<[u32; 2]>,
    hud_overlay_empty: bool,
    hud_rgba_scratch: Vec<u8>,
    last_hud_fingerprint: Option<(u64, Option<usize>)>,
    resident_pool: HashMap<StaticMeshKey, ResidentPoolEntry>,
    resident_frame_counter: u64,
    gpu_hud_active: bool,
    default_headlight_projector_texture: Option<Arc<lhr_render::Texture>>,
    default_headlight_projector_loaded: bool,
}

#[inline]
fn fnv_mix_u64(hash: &mut u64, value: u64) {
    *hash ^= value;
    *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
}

pub(super) fn mesh_lighting_fingerprint(lighting: &MeshLighting) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    match lighting.mode {
        lhr_render::LightingMode::LightMap {
            base_texture,
            modulate_2x,
        } => {
            fnv_mix_u64(&mut h, 1);
            fnv_mix_u64(
                &mut h,
                u64::from(base_texture) | (u64::from(modulate_2x) << 1),
            );
        }
        lhr_render::LightingMode::VertexColors { modulate_2x } => {
            fnv_mix_u64(&mut h, 2);
            fnv_mix_u64(&mut h, u64::from(modulate_2x));
        }
    }
    match lighting.atlas.as_ref() {
        Some(atlas) => {
            fnv_mix_u64(&mut h, 1);
            fnv_mix_u64(&mut h, Arc::as_ptr(atlas) as usize as u64);
            fnv_mix_u64(
                &mut h,
                u64::from(atlas.width) | (u64::from(atlas.height) << 32),
            );
        }
        None => fnv_mix_u64(&mut h, 0),
    }
    fnv_mix_u64(&mut h, lighting.uv2.len() as u64);
    for &[u, v] in &lighting.uv2 {
        let bits = u64::from(u.to_bits()) | (u64::from(v.to_bits()) << 32);
        fnv_mix_u64(&mut h, bits);
    }
    fnv_mix_u64(&mut h, lighting.colors.len() as u64);
    for &[r, g, b, a] in &lighting.colors {
        let rg = u64::from(r.to_bits()) | (u64::from(g.to_bits()) << 32);
        let ba = u64::from(b.to_bits()) | (u64::from(a.to_bits()) << 32);
        fnv_mix_u64(&mut h, rg);
        fnv_mix_u64(&mut h, ba);
    }
    h
}

#[cfg(test)]
pub(super) fn mesh_normals_fingerprint(normals: &[[f32; 3]]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    fnv_mix_u64(&mut h, normals.len() as u64);
    for &[x, y, z] in normals {
        let xy = u64::from(x.to_bits()) | (u64::from(y.to_bits()) << 32);
        fnv_mix_u64(&mut h, xy);
        fnv_mix_u64(&mut h, u64::from(z.to_bits()));
    }
    h
}

pub(super) fn mesh_vertices_fingerprint(vertices: &[Vertex]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    fnv_mix_u64(&mut h, vertices.len() as u64);
    for v in vertices {
        let xy = u64::from(v.position[0].to_bits()) | (u64::from(v.position[1].to_bits()) << 32);
        let zu = u64::from(v.position[2].to_bits()) | (u64::from(v.uv[0].to_bits()) << 32);
        fnv_mix_u64(&mut h, xy);
        fnv_mix_u64(&mut h, zu);
        fnv_mix_u64(&mut h, u64::from(v.uv[1].to_bits()));
    }
    h
}

/// Remove resident mesh entries unused for more than `max_idle_frames` frames,
/// and if the pool still exceeds `max_entries`, evict the oldest entries from
/// prior frames (`last_used_frame < frame_counter`) until `pool.len() <= max_entries`.
/// Returns every evicted GPU mesh id so the caller can release them cleanly.
pub(crate) fn evict_stale_resident_entries(
    pool: &mut HashMap<StaticMeshKey, ResidentPoolEntry>,
    frame_counter: u64,
    max_idle_frames: u64,
    max_entries: usize,
) -> Vec<ResidentMeshId> {
    let mut evicted = Vec::new();
    pool.retain(|_, entry| {
        if frame_counter.saturating_sub(entry.last_used_frame) <= max_idle_frames {
            true
        } else {
            evicted.push(entry.id);
            false
        }
    });
    if pool.len() > max_entries {
        let excess = pool.len() - max_entries;
        let mut by_age: Vec<(u64, u32, StaticMeshKey)> = pool
            .iter()
            .filter(|(_, entry)| entry.last_used_frame < frame_counter)
            .map(|(&key, entry)| (entry.last_used_frame, entry.id.0, key))
            .collect();
        by_age.sort_unstable_by_key(|&(last_used, id, _)| (last_used, id));
        for (_, _, key) in by_age.into_iter().take(excess) {
            if let Some(entry) = pool.remove(&key) {
                evicted.push(entry.id);
            }
        }
    }
    evicted
}

fn hud_raster_viewport(viewport: [u32; 2]) -> [u32; 2] {
    let w = viewport[0].max(1);
    let h = viewport[1].max(1);
    if h > 1080 {
        let hud_h = 1080u32;
        let hud_w = ((u64::from(w) * 1080) / u64::from(h)).max(1) as u32;
        [hud_w, hud_h]
    } else {
        [w, h]
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum HudOverlaySlotAction {
    /// Insert the HUD overlay draw at `index..index` (first interactive frame).
    Insert(usize),
    /// Update the existing HUD overlay texture in-place via `Renderer::update_texture`.
    UpdateInPlace(usize),
    /// Replace the HUD overlay mesh at `index..index + 1` after a viewport resize.
    ReplaceOnResize(usize),
}

pub(super) fn hud_overlay_slot_action(
    scene_mesh_count: usize,
    current_viewport: Option<[u32; 2]>,
    next_viewport: [u32; 2],
) -> HudOverlaySlotAction {
    match current_viewport {
        None => HudOverlaySlotAction::Insert(scene_mesh_count),
        Some(vp) if vp == next_viewport => HudOverlaySlotAction::UpdateInPlace(scene_mesh_count),
        Some(_) => HudOverlaySlotAction::ReplaceOnResize(scene_mesh_count),
    }
}

/// Resolve planar reflection parameters for either a detected `I3D_mirror` plane
/// (vertical wall mirror such as `autosalon/zrcadlo.4ds` or horizontal puddle
/// `kaluz*.4ds`) or a horizontal river/water plane at `water_y`.
#[allow(dead_code)]
pub(crate) fn resolve_planar_reflection_from_mirror_or_water(
    mirror: Option<DetectedMirrorPlane>,
    water_y: Option<f32>,
    enabled: bool,
) -> PlanarReflectionConfig {
    if !enabled {
        return PlanarReflectionConfig::default();
    }
    if let Some(m) = mirror {
        if !m.is_horizontal {
            PlanarReflectionConfig::from_plane(m.normal, m.center, false, 0.0, 1)
        } else {
            PlanarReflectionConfig::from_plane(m.normal, m.center, true, 0.004, 2)
        }
    } else if let Some(y) = water_y.filter(|v| v.is_finite()) {
        PlanarReflectionConfig {
            enabled: true,
            plane_y: y,
            plane_normal: [0.0, 1.0, 0.0],
            plane_d: None,
            is_water: true,
            ripple_strength: 0.012,
            scale_divisor: 2,
        }
    } else {
        PlanarReflectionConfig::default()
    }
}

impl SceneGpuSync {
    #[cfg(test)]
    pub(super) fn sync(
        &mut self,
        renderer: &mut Renderer,
        next_meshes: Vec<Mesh>,
        lighting: &[Option<MeshLighting>],
        draw_normals: &[Option<Vec<[f32; 3]>>],
        reflections: &[(f32, [f32; 3])],
    ) -> Result<(), String> {
        if lighting.len() != next_meshes.len() {
            return Err("Scene snapshot mesh count and lighting count differ".into());
        }
        if draw_normals.len() != next_meshes.len() {
            return Err("Scene snapshot mesh count and normal count differ".into());
        }
        if reflections.len() != next_meshes.len() {
            return Err("Scene snapshot mesh count and reflection count differ".into());
        }
        let old_len = self.meshes.len();
        let next_len = next_meshes.len();
        let (old_range, new_range) = mesh_replacement_ranges(&self.meshes, &next_meshes);
        let prefix = old_range.start;
        let suffix = old_len - old_range.end;
        if !old_range.is_empty() || !new_range.is_empty() {
            renderer.replace_meshes(old_range.clone(), &next_meshes[new_range.clone()])?;
            self.has_lighting.splice(
                old_range.clone(),
                std::iter::repeat_n(false, new_range.len()),
            );
            self.last_draw_lighting_fingerprints.splice(
                old_range.clone(),
                std::iter::repeat_n(None, new_range.len()),
            );
            self.last_draw_normals.splice(
                old_range.clone(),
                std::iter::repeat_n(None, new_range.len()),
            );
            self.reflections.splice(
                old_range,
                std::iter::repeat_n((0.0_f32, [1.0_f32, 1.0, 1.0]), new_range.len()),
            );
        }
        for (index, mesh) in next_meshes.iter().enumerate().take(prefix) {
            let prev = &self.meshes[index];
            if !vertices_equal(&prev.vertices, &mesh.vertices) {
                renderer.update_mesh_vertices(index, &mesh.vertices)?;
            }
            if prev.material != mesh.material {
                renderer.update_render_material(index, mesh.material)?;
            }
        }
        for offset in 0..suffix {
            let old_index = old_len - suffix + offset;
            let new_index = next_len - suffix + offset;
            let prev = &self.meshes[old_index];
            let mesh = &next_meshes[new_index];
            if !vertices_equal(&prev.vertices, &mesh.vertices) {
                renderer.update_mesh_vertices(new_index, &mesh.vertices)?;
            }
            if prev.material != mesh.material {
                renderer.update_render_material(new_index, mesh.material)?;
            }
        }
        for (index, entry) in lighting.iter().enumerate() {
            match entry {
                Some(mesh_lighting) => {
                    let fp = mesh_lighting_fingerprint(mesh_lighting);
                    if !self.has_lighting[index]
                        || self.last_draw_lighting_fingerprints[index] != Some(fp)
                    {
                        renderer.set_mesh_lighting(index, mesh_lighting)?;
                        self.has_lighting[index] = true;
                        self.last_draw_lighting_fingerprints[index] = Some(fp);
                    }
                }
                None if self.has_lighting[index] => {
                    renderer.clear_mesh_lighting(index)?;
                    self.has_lighting[index] = false;
                    self.last_draw_lighting_fingerprints[index] = None;
                }
                None => {}
            }
        }
        for (index, entry) in draw_normals.iter().enumerate() {
            match entry {
                Some(normals) => {
                    let fp = (normals.len(), mesh_normals_fingerprint(normals));
                    if self.last_draw_normals[index] != Some(fp) {
                        renderer.set_mesh_normals(index, normals)?;
                        self.last_draw_normals[index] = Some(fp);
                    }
                }
                None if self.last_draw_normals[index].is_some() => {
                    renderer.clear_mesh_normals(index)?;
                    self.last_draw_normals[index] = None;
                }
                None => {}
            }
        }
        for (index, &(raw_strength, raw_tint)) in reflections.iter().enumerate() {
            let normalized = if raw_strength.is_finite() && raw_strength > 0.001 {
                let tint = raw_tint.map(|c| {
                    if c.is_finite() {
                        c.clamp(0.0, 2.0)
                    } else {
                        1.0
                    }
                });
                (raw_strength.clamp(0.0, 1.0), tint)
            } else {
                (0.0, [1.0, 1.0, 1.0])
            };
            let prev = self.reflections[index];
            let changed = (prev.0 - normalized.0).abs() > 1e-4
                || (prev.1[0] - normalized.1[0]).abs() > 1e-4
                || (prev.1[1] - normalized.1[1]).abs() > 1e-4
                || (prev.1[2] - normalized.1[2]).abs() > 1e-4;
            if changed {
                if normalized.0 <= 0.001 {
                    renderer.clear_mesh_reflection(index)?;
                } else {
                    renderer.set_mesh_reflection(index, normalized.0, normalized.1)?;
                }
                self.reflections[index] = normalized;
            }
        }
        self.meshes = next_meshes;
        Ok(())
    }

    pub(super) fn hud_design(&self, fallback_viewport: [u32; 2]) -> [f32; 2] {
        let vp = self.hud_overlay_viewport.unwrap_or(fallback_viewport);
        [vp[0].max(1) as f32, vp[1].max(1) as f32]
    }

    pub(super) fn sync_hud_overlay_texture(
        &mut self,
        renderer: &mut Renderer,
        viewport: [u32; 2],
        texture: lhr_render::Texture,
    ) -> Result<(), String> {
        let design = [viewport[0] as f32, viewport[1] as f32];
        match hud_overlay_slot_action(self.meshes.len(), self.hud_overlay_viewport, viewport) {
            HudOverlaySlotAction::UpdateInPlace(hud_index) => {
                renderer.update_texture(hud_index, &texture)?;
            }
            HudOverlaySlotAction::ReplaceOnResize(hud_index) => {
                let mesh = build_hud_overlay_mesh(design, Arc::new(texture));
                renderer.replace_meshes(hud_index..hud_index + 1, &[mesh])?;
                self.hud_overlay_viewport = Some(viewport);
            }
            HudOverlaySlotAction::Insert(hud_index) => {
                let mesh = build_hud_overlay_mesh(design, Arc::new(texture));
                renderer.replace_meshes(hud_index..hud_index, &[mesh])?;
                self.hud_overlay_viewport = Some(viewport);
            }
        }
        self.hud_overlay_empty = false;
        self.last_hud_fingerprint = None;
        Ok(())
    }

    /// Synchronize the live fullscreen 1930s Mafia HUD overlay at the trailing
    /// draw slot (`self.meshes.len()`), updating its GPU texture in-place at
    /// steady viewport size and cleanly replacing it on window resize.
    ///
    /// Above 1080p, rasterizes at an aspect-preserving `hud_w × 1080` canvas
    /// so GPU bilinear scaling keeps 4K crisp at 4× lower CPU & PCIe cost.
    /// Reuses `self.hud_rgba_scratch` to eliminate per-frame multi-megabyte
    /// heap churn and skips both rasterization and `renderer.update_texture`
    /// whenever the quantized HUD fingerprint is unchanged.
    pub(super) fn sync_hud_overlay(
        &mut self,
        renderer: &mut Renderer,
        viewport: [u32; 2],
        telemetry: &LiveHudTelemetry,
        hud_assets: Option<&MafiaHudAssets>,
    ) -> Result<(), String> {
        let hud_vp = hud_raster_viewport(viewport);
        let assets_ptr = hud_assets.map(|a| std::ptr::from_ref(a) as usize);
        let fingerprint = (
            hud_overlay_fingerprint(hud_vp, telemetry, hud_assets.is_some()),
            assets_ptr,
        );
        if !self.hud_overlay_empty
            && self.hud_overlay_viewport == Some(hud_vp)
            && self.last_hud_fingerprint == Some(fingerprint)
        {
            return Ok(());
        }
        let [w, h] = build_hud_overlay_texture_with_assets_into(
            hud_vp[0],
            hud_vp[1],
            telemetry,
            hud_assets,
            &mut self.hud_rgba_scratch,
        );
        let raster_vp = [w, h];
        let design = [w as f32, h as f32];
        match hud_overlay_slot_action(self.meshes.len(), self.hud_overlay_viewport, raster_vp) {
            HudOverlaySlotAction::UpdateInPlace(hud_index) => {
                // Temporarily move `hud_rgba_scratch` into the upload wrapper and
                // reclaim its backing allocation immediately after `update_texture`.
                let rgba = std::mem::take(&mut self.hud_rgba_scratch);
                let texture = lhr_render::Texture {
                    width: w,
                    height: h,
                    rgba,
                    repeat: [false, false],
                };
                let result = renderer.update_texture(hud_index, &texture);
                self.hud_rgba_scratch = texture.rgba;
                result?;
            }
            HudOverlaySlotAction::ReplaceOnResize(hud_index) => {
                let texture = lhr_render::Texture {
                    width: w,
                    height: h,
                    rgba: self.hud_rgba_scratch.clone(),
                    repeat: [false, false],
                };
                let mesh = build_hud_overlay_mesh(design, Arc::new(texture));
                renderer.replace_meshes(hud_index..hud_index + 1, &[mesh])?;
                self.hud_overlay_viewport = Some(raster_vp);
            }
            HudOverlaySlotAction::Insert(hud_index) => {
                let texture = lhr_render::Texture {
                    width: w,
                    height: h,
                    rgba: self.hud_rgba_scratch.clone(),
                    repeat: [false, false],
                };
                let mesh = build_hud_overlay_mesh(design, Arc::new(texture));
                renderer.replace_meshes(hud_index..hud_index, &[mesh])?;
                self.hud_overlay_viewport = Some(raster_vp);
            }
        }
        self.hud_overlay_empty = false;
        self.last_hud_fingerprint = Some(fingerprint);
        Ok(())
    }

    /// Returns `true` if `key` is already uploaded in the persistent GPU resident pool.
    pub(crate) fn is_resident(&self, key: StaticMeshKey) -> bool {
        self.resident_pool.contains_key(&key)
    }

    /// Returns `true` when the active live HUD is routed through the batched GPU 2D path.
    pub(crate) fn is_gpu_hud_active(&self) -> bool {
        self.gpu_hud_active
    }

    /// Synchronize a [`ResidentSceneSnapshot`] against the persistent GPU-resident
    /// mesh pool, uploading only cache misses and changed dynamic vertices/lighting,
    /// evicting entries unused for more than 300 frames (or beyond the 8192 cap),
    /// and returning per-draw [`ResidentMeshId`]s aligned with `snapshot.draws`.
    pub(crate) fn sync_resident(
        &mut self,
        renderer: &mut Renderer,
        snapshot: &mut ResidentSceneSnapshot,
    ) -> Result<Vec<ResidentMeshId>, String> {
        self.resident_frame_counter = self.resident_frame_counter.saturating_add(1);
        let frame_counter = self.resident_frame_counter;
        let mut mesh_ids = Vec::with_capacity(snapshot.draws.len());
        let mut fallback_water_ys: Vec<f32> = Vec::new();
        let need_water_fallback = snapshot.detected_water_plane_y.is_none();

        for draw in &snapshot.draws {
            if let Some(entry) = self.resident_pool.get_mut(&draw.key) {
                entry.last_used_frame = frame_counter;
                if let Some(verts) = draw.dynamic_vertices.as_deref() {
                    let fp = mesh_vertices_fingerprint(verts);
                    if entry.dynamic_vertex_fp != Some(fp) {
                        renderer.update_resident_mesh_vertices(entry.id, verts)?;
                        entry.dynamic_vertex_fp = Some(fp);
                    }
                }
                if let Some(lit) = draw.dynamic_lighting.as_ref() {
                    let fp = mesh_lighting_fingerprint(lit);
                    if entry.dynamic_lighting_fp != Some(fp) {
                        renderer.update_resident_mesh_lighting(entry.id, Some(lit))?;
                        entry.dynamic_lighting_fp = Some(fp);
                    }
                }
                if need_water_fallback && draw.is_water_candidate {
                    if let Some(local_y) = entry.water_local_y {
                        let world_y = draw
                            .model
                            .transform_point3(glam::Vec3::new(0.0, local_y, 0.0))
                            .y;
                        if world_y.is_finite() {
                            fallback_water_ys.push(world_y);
                        }
                    }
                }
                mesh_ids.push(entry.id);
            } else {
                let payload = draw
                    .payload
                    .as_ref()
                    .ok_or("Resident scene draw missing upload payload on cache miss")?;
                let id = renderer.upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &payload.vertices,
                    indices: &payload.indices,
                    normals: payload.normals.as_deref(),
                    lighting: payload.lighting.as_ref(),
                    skin_weights: payload.skin_weights.as_deref(),
                    texture: payload.texture.clone(),
                    srgb_texture: matches!(draw.material, RenderMaterial::Legacy),
                    generate_mipmaps: true,
                    env_map: payload.env_map.as_ref(),
                })?;
                let mut dynamic_vertex_fp = None;
                if let Some(verts) = draw.dynamic_vertices.as_deref() {
                    if let Err(err) = renderer.update_resident_mesh_vertices(id, verts) {
                        let _ = renderer.free_resident_mesh(id);
                        return Err(err);
                    }
                    dynamic_vertex_fp = Some(mesh_vertices_fingerprint(verts));
                }
                let mut dynamic_lighting_fp = None;
                if let Some(lit) = draw.dynamic_lighting.as_ref() {
                    if let Err(err) = renderer.update_resident_mesh_lighting(id, Some(lit)) {
                        let _ = renderer.free_resident_mesh(id);
                        return Err(err);
                    }
                    dynamic_lighting_fp = Some(mesh_lighting_fingerprint(lit));
                }
                if need_water_fallback && draw.is_water_candidate {
                    if let Some(local_y) = payload.water_local_y {
                        let world_y = draw
                            .model
                            .transform_point3(glam::Vec3::new(0.0, local_y, 0.0))
                            .y;
                        if world_y.is_finite() {
                            fallback_water_ys.push(world_y);
                        }
                    }
                }
                self.resident_pool.insert(
                    draw.key,
                    ResidentPoolEntry {
                        id,
                        last_used_frame: frame_counter,
                        water_local_y: payload.water_local_y,
                        dynamic_lighting_fp,
                        dynamic_vertex_fp,
                    },
                );
                mesh_ids.push(id);
            }
        }

        if need_water_fallback && !fallback_water_ys.is_empty() {
            fallback_water_ys.sort_by(f32::total_cmp);
            snapshot.detected_water_plane_y = Some(fallback_water_ys[fallback_water_ys.len() / 2]);
        }

        let evicted = evict_stale_resident_entries(
            &mut self.resident_pool,
            frame_counter,
            RESIDENT_POOL_EVICT_AFTER_FRAMES,
            RESIDENT_POOL_MAX_ENTRIES,
        );
        for id in evicted {
            let _ = renderer.free_resident_mesh(id);
        }

        Ok(mesh_ids)
    }

    /// Release all GPU-resident meshes held in the pool (called on mission reload / close).
    pub(crate) fn clear_resident_pool(&mut self, renderer: &mut Renderer) {
        for (_, entry) in self.resident_pool.drain() {
            let _ = renderer.free_resident_mesh(entry.id);
        }
        self.resident_frame_counter = 0;
    }

    /// Lazily load `maps/9projector.bmp` once from `installation` for projected
    /// vehicle headlight beams (`ProjectorMode::AddFade`), skipping repeated
    /// archive/filesystem probes if the optional asset is absent.
    #[allow(dead_code)]
    pub(crate) fn load_default_headlight_projector_texture(
        &mut self,
        installation: &lhr_assets::Installation,
    ) {
        if self.default_headlight_projector_loaded {
            return;
        }
        self.default_headlight_projector_loaded = true;
        let Ok(Some(bytes)) = installation.read_optional("maps/9projector.bmp") else {
            return;
        };
        let decoded = lhr_assets::decode_bmp_original(&bytes)
            .ok()
            .or_else(|| lhr_assets::decode_bmp(&bytes).ok());
        if let Some(tex) = decoded {
            let expected_len = (tex.width as usize)
                .checked_mul(tex.height as usize)
                .and_then(|px| px.checked_mul(4));
            if tex.width > 0
                && tex.height > 0
                && tex.width <= 8192
                && tex.height <= 8192
                && expected_len == Some(tex.rgba.len())
            {
                self.default_headlight_projector_texture = Some(Arc::new(lhr_render::Texture {
                    width: tex.width,
                    height: tex.height,
                    rgba: tex.rgba,
                    repeat: [false, false],
                }));
            }
        }
    }

    /// Return the cached `maps/9projector.bmp` headlight projector texture, if loaded.
    #[allow(dead_code)]
    pub(crate) fn default_headlight_projector_texture(&self) -> Option<&Arc<lhr_render::Texture>> {
        self.default_headlight_projector_texture.as_ref()
    }

    /// Synchronize active world-space scene projectors (`I3D_projector`) and
    /// their optional textures with `renderer`, clearing GPU projectors when empty.
    #[allow(dead_code)]
    pub(crate) fn sync_projectors(
        &mut self,
        renderer: &mut Renderer,
        projectors: &[SceneProjector],
        textures: &[Option<Arc<lhr_render::Texture>>],
    ) -> Result<(), String> {
        if projectors.is_empty() {
            renderer.clear_projectors();
            Ok(())
        } else {
            renderer.set_projectors(projectors, textures)
        }
    }

    /// Associated-function alias of [`resolve_planar_reflection_from_mirror_or_water`].
    #[allow(dead_code)]
    pub(crate) fn resolve_planar_reflection_from_mirror_or_water(
        mirror: Option<DetectedMirrorPlane>,
        water_y: Option<f32>,
        enabled: bool,
    ) -> PlanarReflectionConfig {
        resolve_planar_reflection_from_mirror_or_water(mirror, water_y, enabled)
    }

    /// Clear the batched GPU 2D HUD and switch back to the CPU overlay path.
    pub(crate) fn clear_gpu_hud(&mut self, renderer: &mut Renderer) {
        renderer.clear_hud_batch();
        self.gpu_hud_active = false;
    }

    /// Clear the batched GPU 2D HUD while keeping GPU HUD rendering active so
    /// bare menu/cutscene frames emit zero HUD draw calls without a 1×1 CPU upload.
    pub(crate) fn sync_empty_gpu_hud(&mut self, renderer: &mut Renderer) {
        renderer.clear_hud_batch();
        self.gpu_hud_active = true;
    }

    /// Route live gameplay/cutscene HUD to the batched GPU 2D sprite pipeline
    /// (`Ok(true)`), and route static fullscreen modals to the fingerprinted
    /// CPU RGBA8 overlay (`Ok(false)`).
    pub(crate) fn sync_gpu_hud_or_fallback(
        &mut self,
        renderer: &mut Renderer,
        viewport: [u32; 2],
        telemetry: &LiveHudTelemetry,
        script_menu_open: bool,
        hud_assets: Option<&MafiaHudAssets>,
        gpu_hud_atlas: &GpuHudAtlasCache,
    ) -> Result<bool, String> {
        if hud_uses_cpu_fallback(telemetry, script_menu_open) {
            renderer.clear_hud_batch();
            self.gpu_hud_active = false;
            self.sync_hud_overlay(renderer, viewport, telemetry, hud_assets)?;
            Ok(false)
        } else {
            let batch = build_gpu_hud_sprite_batch(
                telemetry,
                viewport[0],
                viewport[1],
                hud_assets,
                gpu_hud_atlas,
            );
            renderer.upload_hud_batch(&batch)?;
            self.gpu_hud_active = true;
            Ok(true)
        }
    }

    /// Synchronize a fully transparent 1×1 HUD overlay (suppressing the in-game
    /// combat HUD on menu and cutscene scenes while preserving the trailing
    /// overlay draw slot so opening the `Esc` pause menu remains seamless).
    /// Skips re-uploading on subsequent frames while already empty.
    #[allow(dead_code)]
    pub(super) fn sync_empty_hud_overlay(
        &mut self,
        renderer: &mut Renderer,
        _viewport: [u32; 2],
    ) -> Result<(), String> {
        if self.hud_overlay_empty && self.hud_overlay_viewport == Some([1, 1]) {
            return Ok(());
        }
        let texture = lhr_render::Texture {
            width: 1,
            height: 1,
            rgba: vec![0u8, 0, 0, 0],
            repeat: [false, false],
        };
        self.sync_hud_overlay_texture(renderer, [1, 1], texture)?;
        self.hud_overlay_empty = true;
        self.last_hud_fingerprint = None;
        Ok(())
    }
}

#[cfg(test)]
impl SceneGpuSync {
    pub(super) fn insert_resident_entry_for_test(
        &mut self,
        key: StaticMeshKey,
        id: ResidentMeshId,
        last_used_frame: u64,
    ) {
        self.resident_pool.insert(
            key,
            ResidentPoolEntry {
                id,
                last_used_frame,
                water_local_y: None,
                dynamic_lighting_fp: None,
                dynamic_vertex_fp: None,
            },
        );
    }

    pub(super) fn resident_pool_len(&self) -> usize {
        self.resident_pool.len()
    }

    pub(super) fn evict_resident_entries_for_test(
        &mut self,
        frame_counter: u64,
    ) -> Vec<ResidentMeshId> {
        self.resident_frame_counter = frame_counter;
        evict_stale_resident_entries(
            &mut self.resident_pool,
            frame_counter,
            RESIDENT_POOL_EVICT_AFTER_FRAMES,
            RESIDENT_POOL_MAX_ENTRIES,
        )
    }
}

#[cfg(test)]
fn vertices_equal(a: &[Vertex], b: &[Vertex]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(va, vb)| va.position == vb.position && va.uv == vb.uv)
}

#[cfg(test)]
fn same_draw_storage(a: &Mesh, b: &Mesh) -> bool {
    a.vertices.len() == b.vertices.len()
        && a.indices == b.indices
        && matches!(a.material, RenderMaterial::Legacy)
            == matches!(b.material, RenderMaterial::Legacy)
        && match (&a.texture, &b.texture) {
            (None, None) => true,
            (Some(ta), Some(tb)) => {
                Arc::ptr_eq(ta, tb)
                    || (ta.width == tb.width
                        && ta.height == tb.height
                        && ta.repeat == tb.repeat
                        && ta.rgba == tb.rgba)
            }
            _ => false,
        }
}

#[cfg(test)]
pub(super) fn mesh_replacement_ranges(
    current: &[Mesh],
    next: &[Mesh],
) -> (Range<usize>, Range<usize>) {
    let prefix = current
        .iter()
        .zip(next.iter())
        .take_while(|(a, b)| same_draw_storage(a, b))
        .count();
    let suffix = current[prefix..]
        .iter()
        .rev()
        .zip(next[prefix..].iter().rev())
        .take_while(|(a, b)| same_draw_storage(a, b))
        .count();
    (prefix..current.len() - suffix, prefix..next.len() - suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_24bit_bmp(width: u32, height: u32, bgr: [u8; 3]) -> Vec<u8> {
        let row_stride = (width as usize * 3 + 3) & !3;
        let pixel_bytes = row_stride * height as usize;
        let file_size = 54 + pixel_bytes;
        let mut out = Vec::with_capacity(file_size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_size as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(width as i32).to_le_bytes());
        out.extend_from_slice(&(height as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..height {
            for _ in 0..width {
                out.extend_from_slice(&bgr);
            }
            out.resize(out.len() + (row_stride - width as usize * 3), 0);
        }
        out
    }

    #[test]
    fn resolve_planar_reflection_handles_disabled_water_and_absent_planes() {
        let disabled = resolve_planar_reflection_from_mirror_or_water(None, Some(-4.8), false);
        assert!(!disabled.enabled);

        let water = resolve_planar_reflection_from_mirror_or_water(None, Some(-4.8), true);
        assert!(water.enabled);
        assert_eq!(water.plane_y, -4.8);
        assert_eq!(water.plane_normal, [0.0, 1.0, 0.0]);
        assert_eq!(water.plane_d, None);
        assert!(water.is_water);
        assert!((water.ripple_strength - 0.012).abs() < 1e-6);
        assert_eq!(water.scale_divisor, 2);

        let none = SceneGpuSync::resolve_planar_reflection_from_mirror_or_water(None, None, true);
        assert!(!none.enabled);

        let nonfinite = resolve_planar_reflection_from_mirror_or_water(None, Some(f32::NAN), true);
        assert!(!nonfinite.enabled);
    }

    #[test]
    fn load_default_headlight_projector_texture_loads_bmp_once_and_handles_absence() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root =
            std::env::temp_dir().join(format!("lhr-gpu-sync-proj-{}-{unique}", std::process::id()));
        let maps = root.join("maps");
        std::fs::create_dir_all(&maps).unwrap();

        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut absent_sync = SceneGpuSync::default();
        absent_sync.load_default_headlight_projector_texture(&installation);
        assert!(absent_sync.default_headlight_projector_texture().is_none());

        std::fs::write(
            maps.join("9projector.bmp"),
            minimal_24bit_bmp(4, 4, [64, 180, 255]),
        )
        .unwrap();
        let installation_with_bmp = lhr_assets::Installation::open(&root).unwrap();
        let mut present_sync = SceneGpuSync::default();
        present_sync.load_default_headlight_projector_texture(&installation_with_bmp);
        let tex = present_sync
            .default_headlight_projector_texture()
            .expect("9projector.bmp loaded");
        assert_eq!(tex.width, 4);
        assert_eq!(tex.height, 4);
        assert_eq!(tex.repeat, [false, false]);
        assert_eq!(tex.rgba.len(), 64);
        assert_eq!(&tex.rgba[0..4], &[255, 180, 64, 255]);

        let ptr_before = Arc::as_ptr(tex);
        present_sync.load_default_headlight_projector_texture(&installation_with_bmp);
        let ptr_after = Arc::as_ptr(
            present_sync
                .default_headlight_projector_texture()
                .expect("cached texture"),
        );
        assert_eq!(ptr_before, ptr_after);

        let _ = std::fs::remove_dir_all(&root);
    }
}
