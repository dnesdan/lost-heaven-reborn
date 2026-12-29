//! Incremental GPU scene mesh, lighting, normal, reflection, and trailing HUD
//! overlay synchronization over [`lhr_render::Renderer`].
#![forbid(unsafe_code)]

use lhr_engine::{
    mafia_hud_assets::MafiaHudAssets,
    session_hud_overlay::{
        build_hud_overlay_mesh, build_hud_overlay_texture_with_assets_into,
        hud_overlay_fingerprint, LiveHudTelemetry,
    },
};
use lhr_render::{Mesh, MeshLighting, RenderMaterial, Renderer, Vertex};
use std::{ops::Range, sync::Arc};

/// Incremental GPU scene synchronizer over [`lhr_render::Renderer`].
///
/// When the mesh topology/texture set is stable across frames, only modified
/// vertex buffers (e.g. moving player/car/wheels) and materials are updated in
/// place; when visibility or city block streaming changes the mesh set, only
/// the differing inner draw range is replaced while preserving cached GPU
/// textures.
///
/// When an interactive GPU HUD overlay is installed via [`Self::sync_hud_overlay`],
/// it occupies the exact trailing draw slot (`self.meshes.len()`, i.e.
/// `renderer.draws.last()`), outside `0..self.meshes.len()`, so scene mesh
/// splicing automatically preserves the HUD draw without reallocating its GPU
/// texture across frames.
#[derive(Default)]
pub(super) struct SceneGpuSync {
    meshes: Vec<Mesh>,
    has_lighting: Vec<bool>,
    last_draw_lighting_fingerprints: Vec<Option<u64>>,
    last_draw_normals: Vec<Option<(usize, u64)>>,
    reflections: Vec<(f32, [f32; 3])>,
    pub(super) hud_overlay_viewport: Option<[u32; 2]>,
    hud_overlay_empty: bool,
    hud_rgba_scratch: Vec<u8>,
    last_hud_fingerprint: Option<(u64, Option<usize>)>,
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

impl SceneGpuSync {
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

    /// Synchronize a fully transparent 1×1 HUD overlay (suppressing the in-game
    /// combat HUD on menu and cutscene scenes while preserving the trailing
    /// overlay draw slot so opening the `Esc` pause menu remains seamless).
    /// Skips re-uploading on subsequent frames while already empty.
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

fn vertices_equal(a: &[Vertex], b: &[Vertex]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(va, vb)| va.position == vb.position && va.uv == vb.uv)
}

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
