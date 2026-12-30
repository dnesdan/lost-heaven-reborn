//! Camera matrices and draw membership supplied by the canonical engine Scene.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanarReflectionConfig {
    pub enabled: bool,
    pub plane_y: f32,
    pub ripple_strength: f32,
    pub scale_divisor: u32,
    /// Unit normal of the reflection plane (defaults to `[0.0, 1.0, 0.0]`).
    pub plane_normal: [f32; 3],
    /// Plane offset `d` in `n · x + d = 0`. When `None`, resolves to `(Vec3::Y, -self.plane_y)`.
    pub plane_d: Option<f32>,
    /// `true` for horizontal water (enables ripples & water UV scroll), `false` for solid mirrors (`I3D_mirror`).
    pub is_water: bool,
}

impl Default for PlanarReflectionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            plane_y: 0.0,
            ripple_strength: 0.012,
            scale_divisor: 2,
            plane_normal: [0.0, 1.0, 0.0],
            plane_d: None,
            is_water: true,
        }
    }
}

impl PlanarReflectionConfig {
    /// Construct an enabled planar reflection configuration for an arbitrary plane
    /// passing through `point` with surface normal `normal`.
    pub fn from_plane(
        normal: [f32; 3],
        point: [f32; 3],
        is_water: bool,
        ripple_strength: f32,
        scale_divisor: u32,
    ) -> Self {
        let n = Vec3::from_array(normal.map(|v| if v.is_finite() { v } else { 0.0 }))
            .try_normalize()
            .unwrap_or(Vec3::Y);
        let p = Vec3::from_array(point.map(|v| if v.is_finite() { v } else { 0.0 }));
        let d = -n.dot(p);
        let ripple = if ripple_strength.is_finite() {
            ripple_strength.clamp(0.0, 0.25)
        } else {
            0.0
        };
        Self {
            enabled: true,
            plane_y: p.y,
            ripple_strength: ripple,
            scale_divisor: scale_divisor.clamp(1, 8),
            plane_normal: n.to_array(),
            plane_d: Some(d),
            is_water,
        }
    }

    /// Resolve the reflection plane equation `n · x + d = 0` with unit normal `n`.
    /// When `plane_d` is `None`, resolves to `(Vec3::Y, -self.plane_y)`.
    pub fn resolved_plane(&self) -> (Vec3, f32) {
        if let Some(d) = self.plane_d {
            if d.is_finite() {
                let n_raw = Vec3::from_array(self.plane_normal);
                if n_raw.is_finite() {
                    if let Some(n) = n_raw.try_normalize() {
                        return (n, d);
                    }
                }
            }
        }
        let py = if self.plane_y.is_finite() {
            self.plane_y
        } else {
            0.0
        };
        (Vec3::Y, -py)
    }
}

/// Compute exact Householder reflection matrix `mirror_mat`, translation-free
/// `backdrop_mirror`, reflected camera eye `refl_eye`, and oriented plane
/// `[nx, ny, nz, d]` with `n · eye + d >= 0`.
pub(crate) fn householder_reflection_matrices(
    n_raw: Vec3,
    d_raw: f32,
    eye: Vec3,
) -> (Mat4, Mat4, Vec3, [f32; 4]) {
    let mut n = n_raw.try_normalize().unwrap_or(Vec3::Y);
    let mut d = if d_raw.is_finite() { d_raw } else { 0.0 };
    if n.dot(eye) + d < -1e-6 {
        n = -n;
        d = -d;
    }
    let nx = n.x;
    let ny = n.y;
    let nz = n.z;
    let backdrop_mirror = Mat4::from_cols_array(&[
        1.0 - 2.0 * nx * nx,
        -2.0 * ny * nx,
        -2.0 * nz * nx,
        0.0,
        -2.0 * nx * ny,
        1.0 - 2.0 * ny * ny,
        -2.0 * nz * ny,
        0.0,
        -2.0 * nx * nz,
        -2.0 * ny * nz,
        1.0 - 2.0 * nz * nz,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]);
    let mirror_mat = Mat4::from_cols_array(&[
        1.0 - 2.0 * nx * nx,
        -2.0 * ny * nx,
        -2.0 * nz * nx,
        0.0,
        -2.0 * nx * ny,
        1.0 - 2.0 * ny * ny,
        -2.0 * nz * ny,
        0.0,
        -2.0 * nx * nz,
        -2.0 * ny * nz,
        1.0 - 2.0 * nz * nz,
        0.0,
        -2.0 * d * nx,
        -2.0 * d * ny,
        -2.0 * d * nz,
        1.0,
    ]);
    let refl_eye = eye - 2.0 * (n.dot(eye) + d) * n;
    (mirror_mat, backdrop_mirror, refl_eye, [nx, ny, nz, d])
}

pub(crate) fn flip_front_face(face: FrontFace) -> FrontFace {
    match face {
        FrontFace::CounterClockwise => FrontFace::Clockwise,
        FrontFace::Clockwise => FrontFace::CounterClockwise,
    }
}

pub(crate) fn camera_forward_from_vp(vp: Mat4) -> Option<Vec3> {
    // For right-handed perspective_rh * look_at_rh, row 3 xyz equals +camera_forward.
    // Orthographic matrices have row 3 xyz == 0 and return None.
    let fwd = Vec3::new(vp.x_axis.w, vp.y_axis.w, vp.z_axis.w);
    if fwd.is_finite() && fwd.length_squared() > 1e-6 {
        Some(fwd.normalize())
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShadowCastKind {
    None,
    Opaque,
    Cutout,
}

#[derive(Clone, Debug)]
pub struct SceneRenderPass {
    /// Column-major GPU matrix. The engine owns source-camera evaluation.
    pub view_projection: Mat4,
    pub draws: Vec<usize>,
}
#[derive(Clone, Debug)]
pub struct SceneRenderFrame {
    /// Original Scene viewport rectangle boundaries, in target pixels.
    pub viewport: [u32; 4],
    /// Explicit presentation driver prestate for null-material draws. None
    /// means culling disabled. Native driver initialization is a separate owner.
    pub initial_cull: Option<FrontFace>,
    pub backdrop: SceneRenderPass,
    pub main: SceneRenderPass,
    pub near: SceneRenderPass,
}
impl Renderer {
    /// Source order: backdrop without depth, ordinary sectors with depth,
    /// then near sector after clearing depth while retaining scene color.
    pub fn render_scene_frame(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        frame: &SceneRenderFrame,
    ) -> Result<wgpu::CommandEncoder, String> {
        let [left, top, right, bottom] = frame.viewport;
        if left >= right || top >= bottom || right > width || bottom > height {
            return Err("Scene viewport cannot be represented by the GPU target".into());
        }
        for layer in [&frame.backdrop, &frame.main, &frame.near] {
            if !layer.view_projection.is_finite()
                || layer.draws.iter().any(|&i| i >= self.draws.len())
            {
                return Err("Scene pass matrix or draw membership is unavailable".into());
            }
        }
        let run_planar_reflection = self.planar_reflection.enabled
            && frame
                .main
                .draws
                .iter()
                .any(|&i| self.draws[i].is_planar_reflector);

        let mut encoder = self.device.create_command_encoder(&Default::default());
        let shadow_map_for_main = if self.shadow_map.enabled && !frame.main.draws.is_empty() {
            let sun_proj =
                self.sun_view_projection(camera_forward_from_vp(frame.main.view_projection));
            let (shadow_view, shadow_gen) = self.shadow_map_view(self.shadow_map.resolution);
            self.queue.write_buffer(
                &self.scene_passes.shadow_camera_buffer,
                0,
                bytemuck::cast_slice(&sun_proj.view_proj.to_cols_array()),
            );
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Sun directional shadow pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &shadow_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                let mut active_kind: Option<ShadowCastKind> = None;
                for &index in &frame.main.draws {
                    let draw = &self.draws[index];
                    let cast_kind = match draw.policy {
                        RenderMaterial::Legacy | RenderMaterial::OriginalNull { .. } => {
                            ShadowCastKind::Opaque
                        }
                        RenderMaterial::Original(m) => match m.alpha {
                            AlphaMode::Opaque if matches!(m.queue, MaterialQueue::Opaque) => {
                                ShadowCastKind::Opaque
                            }
                            AlphaMode::ColorKey => ShadowCastKind::Cutout,
                            _ => ShadowCastKind::None,
                        },
                    };
                    if cast_kind == ShadowCastKind::None {
                        continue;
                    }
                    if !sun_proj.intersects_sphere(draw.bounding_sphere.get()) {
                        continue;
                    }
                    if active_kind != Some(cast_kind) {
                        match cast_kind {
                            ShadowCastKind::Opaque => pass.set_pipeline(&self.shadow_pipeline),
                            ShadowCastKind::Cutout => {
                                pass.set_pipeline(&self.shadow_cutout_pipeline)
                            }
                            ShadowCastKind::None => unreachable!(),
                        }
                        pass.set_bind_group(0, &self.scene_passes.shadow_camera_group, &[]);
                        active_kind = Some(cast_kind);
                    }
                    if cast_kind == ShadowCastKind::Cutout {
                        pass.set_bind_group(1, &draw.material.group, &[]);
                        pass.set_bind_group(2, &draw.parameters, &[]);
                    }
                    pass.set_vertex_buffer(0, draw.vertex.slice(..));
                    pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..draw.count, 0, 0..1);
                }
            }
            Some((shadow_view, shadow_gen, sun_proj.view_proj))
        } else {
            None
        };
        let planar_view_for_main = if run_planar_reflection {
            let divisor = self.planar_reflection.scale_divisor.max(1);
            let refl_w = (width / divisor).max(1);
            let refl_h = (height / divisor).max(1);
            let (refl_color, refl_msaa, refl_depth, planar_gen) =
                self.planar_reflection_target(refl_w, refl_h);

            let (plane_n, plane_d) = self.planar_reflection.resolved_plane();
            let (mirror_mat, backdrop_mirror, refl_eye_vec, oriented_plane) =
                householder_reflection_matrices(plane_n, plane_d, Vec3::from_array(self.lab_eye));
            let refl_eye = refl_eye_vec.to_array();
            let r_left = (left * refl_w / width).min(refl_w.saturating_sub(1));
            let r_top = (top * refl_h / height).min(refl_h.saturating_sub(1));
            let r_right = (right * refl_w / width).clamp(r_left + 1, refl_w);
            let r_bottom = (bottom * refl_h / height).clamp(r_top + 1, refl_h);

            let refl_passes = [
                (
                    frame.backdrop.view_projection * backdrop_mirror,
                    &frame.backdrop.draws,
                    false,
                    &self.scene_passes.planar_backdrop,
                ),
                (
                    frame.main.view_projection * mirror_mat,
                    &frame.main.draws,
                    true,
                    &self.scene_passes.planar_main,
                ),
            ];
            let mut refl_cull = frame.initial_cull;
            for (pass_idx, (vp, draws, is_main, slot)) in refl_passes.into_iter().enumerate() {
                self.queue.write_buffer(
                    &slot.camera_buffer,
                    0,
                    bytemuck::cast_slice(&vp.to_cols_array()),
                );
                let mut refl_lab =
                    self.lab_uniform(refl_w, refl_h, is_main, false, Some(refl_eye), false);
                refl_lab.planar_plane = oriented_plane;
                if is_main {
                    refl_lab.planar_reflection[3] = 1.0;
                }
                self.queue
                    .write_buffer(&slot.lab_buffer, 0, bytemuck::bytes_of(&refl_lab));
                let (color_view, resolve_target) = match &refl_msaa {
                    Some(msaa) => (
                        msaa,
                        if pass_idx == 1 {
                            Some(&refl_color)
                        } else {
                            None
                        },
                    ),
                    None => (&refl_color, None),
                };
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(if is_main {
                        "Planar reflection main"
                    } else {
                        "Planar reflection backdrop"
                    }),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        resolve_target,
                        ops: wgpu::Operations {
                            load: if pass_idx == 0 {
                                wgpu::LoadOp::Clear(self.lab_clear_color(true))
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &refl_depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_viewport(
                    r_left as f32,
                    r_top as f32,
                    (r_right - r_left) as f32,
                    (r_bottom - r_top) as f32,
                    0.,
                    1.,
                );
                pass.set_scissor_rect(r_left, r_top, r_right - r_left, r_bottom - r_top);
                pass.set_bind_group(0, &slot.bind_group, &[]);
                if !draws.is_empty() {
                    let mut ordered = draws.clone();
                    if is_main {
                        ordered.sort_by(|&a, &b| self.compare_draw_order(a, b, vp));
                    } else {
                        let distance = |index: usize| match self.draws[index].policy {
                            RenderMaterial::Original(m) => {
                                Vec3::from_array(m.sort_center).length_squared()
                            }
                            RenderMaterial::Legacy => 0.,
                            RenderMaterial::OriginalNull { sort_center, .. } => {
                                Vec3::from_array(sort_center).length_squared()
                            }
                        };
                        ordered.sort_by(|&a, &b| {
                            distance(b)
                                .total_cmp(&distance(a))
                                .then_with(|| self.compare_draw_order(a, b, vp))
                        });
                    }
                    for index in ordered {
                        let draw = &self.draws[index];
                        if let RenderMaterial::Original(m) = draw.policy {
                            refl_cull = (!m.two_sided).then_some(m.front_face);
                        }
                        // Skip planar reflector surfaces (water / I3D_mirror) to prevent self-reflection
                        // while preserving env-mapped chrome vehicles in the mirror reflection.
                        if is_main && draw.is_planar_reflector {
                            continue;
                        }
                        match draw.policy {
                            RenderMaterial::Legacy => pass.set_pipeline(if is_main {
                                &self.pipeline
                            } else {
                                &self.backdrop_pipeline
                            }),
                            RenderMaterial::OriginalNull { visual_z_bias, .. } => {
                                let key = PipelineKey {
                                    alpha: AlphaMode::Opaque,
                                    two_sided: refl_cull.is_none(),
                                    front_face: flip_front_face(
                                        refl_cull.unwrap_or(FrontFace::CounterClockwise),
                                    ),
                                    visual_z_bias,
                                };
                                pass.set_pipeline(&self.original_pipelines[&(key, is_main)]);
                                pass.set_bind_group(2, &draw.parameters, &[]);
                                pass.set_bind_group(3, &draw.lighting_material.group, &[]);
                                pass.set_vertex_buffer(1, draw.lighting_vertex.slice(..));
                                pass.set_vertex_buffer(2, draw.normal_vertex.slice(..));
                            }
                            RenderMaterial::Original(m) => {
                                let mut key: PipelineKey = m.into();
                                key.front_face = flip_front_face(key.front_face);
                                pass.set_pipeline(&self.original_pipelines[&(key, is_main)]);
                                pass.set_bind_group(2, &draw.parameters, &[]);
                                pass.set_bind_group(3, &draw.lighting_material.group, &[]);
                                pass.set_vertex_buffer(1, draw.lighting_vertex.slice(..));
                                pass.set_vertex_buffer(2, draw.normal_vertex.slice(..));
                            }
                        }
                        pass.set_bind_group(1, &draw.material.group, &[]);
                        pass.set_vertex_buffer(0, draw.vertex.slice(..));
                        pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..draw.count, 0, 0..1);
                    }
                }
            }
            Some((refl_color, planar_gen))
        } else {
            None
        };

        // Update each persistent pass uniform buffer independently so all three
        // passes observe their own camera matrix and LabUniform without churn.
        self.queue.write_buffer(
            &self.scene_passes.backdrop.camera_buffer,
            0,
            bytemuck::cast_slice(&frame.backdrop.view_projection.to_cols_array()),
        );
        let backdrop_lab = self.lab_uniform(width, height, false, false, None, false);
        self.queue.write_buffer(
            &self.scene_passes.backdrop.lab_buffer,
            0,
            bytemuck::bytes_of(&backdrop_lab),
        );

        let use_planar = planar_view_for_main.is_some();
        self.queue.write_buffer(
            &self.scene_passes.main_camera_buffer,
            0,
            bytemuck::cast_slice(&frame.main.view_projection.to_cols_array()),
        );
        let mut main_lab = self.lab_uniform(width, height, true, false, None, use_planar);
        if let Some((_, _, sun_vp)) = shadow_map_for_main {
            main_lab.sun_view_proj = sun_vp.to_cols_array_2d();
            main_lab.shadow_params = [
                1.0,
                self.shadow_map.strength,
                self.shadow_map.bias,
                1.0 / self.shadow_map.resolution as f32,
            ];
        }
        self.queue.write_buffer(
            &self.scene_passes.main_lab_buffer,
            0,
            bytemuck::bytes_of(&main_lab),
        );
        let desired_planar_id = planar_view_for_main.as_ref().map(|(_, gen)| *gen);
        let desired_shadow_id = shadow_map_for_main.as_ref().map(|(_, gen, _)| *gen);
        let main_bind_group = {
            let mut cache = self.scene_passes.main_group_cache.borrow_mut();
            let rebuild = match cache.as_ref() {
                Some(entry) => {
                    entry.planar_id != desired_planar_id || entry.shadow_id != desired_shadow_id
                }
                None => true,
            };
            if rebuild {
                let refl_tex_view = planar_view_for_main
                    .as_ref()
                    .map(|(v, _)| v)
                    .unwrap_or(&self.planar_fallback_view);
                let shadow_tex_view = shadow_map_for_main
                    .as_ref()
                    .map(|(v, _, _)| v)
                    .unwrap_or(&self.shadow_fallback_view);
                let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Canonical Scene main pass camera"),
                    layout: &self.camera_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.scene_passes.main_camera_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: self.scene_passes.main_lab_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: self.dynamic_lights_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(refl_tex_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::Sampler(
                                &self.planar_reflection_sampler,
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: wgpu::BindingResource::TextureView(shadow_tex_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: self.identity_draw_instance_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 8,
                            resource: self.identity_bone_palette_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 9,
                            resource: self.projectors_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 10,
                            resource: wgpu::BindingResource::TextureView(
                                &self.projector_atlas_view,
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 11,
                            resource: wgpu::BindingResource::Sampler(&self.projector_sampler),
                        },
                    ],
                });
                *cache = Some(MainPassBindGroupCache {
                    planar_id: desired_planar_id,
                    shadow_id: desired_shadow_id,
                    bind_group,
                });
            }
            cache.as_ref().expect("populated cache").bind_group.clone()
        };

        self.queue.write_buffer(
            &self.scene_passes.near.camera_buffer,
            0,
            bytemuck::cast_slice(&frame.near.view_projection.to_cols_array()),
        );
        let near_lab = self.lab_uniform(width, height, true, false, None, false);
        self.queue.write_buffer(
            &self.scene_passes.near.lab_buffer,
            0,
            bytemuck::bytes_of(&near_lab),
        );

        let cameras = [
            &self.scene_passes.backdrop.bind_group,
            &main_bind_group,
            &self.scene_passes.near.bind_group,
        ];
        let depth = self.depth_view(width, height);
        let msaa_color = self.msaa_color_view(width, height);
        let mut current_cull = frame.initial_cull;
        for (number, layer) in [&frame.backdrop, &frame.main, &frame.near]
            .into_iter()
            .enumerate()
        {
            let (color_view, resolve_target) = match &msaa_color {
                Some(msaa) => (msaa, if number == 2 { Some(view) } else { None }),
                None => (view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(["Scene backdrop", "Scene main sectors", "Scene near sector"][number]),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: if number == 0 {
                            wgpu::LoadOp::Clear(self.lab_clear_color(true))
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_viewport(
                left as f32,
                top as f32,
                (right - left) as f32,
                (bottom - top) as f32,
                0.,
                1.,
            );
            pass.set_scissor_rect(left, top, right - left, bottom - top);
            pass.set_bind_group(0, cameras[number], &[]);
            if !layer.draws.is_empty() {
                // Engine face-group selection supplies source order. Preserve that
                // membership, then apply the existing material queue policy.
                let mut ordered = layer.draws.clone();
                if number == 0 {
                    let distance = |index: usize| match self.draws[index].policy {
                        RenderMaterial::Original(m) => {
                            Vec3::from_array(m.sort_center).length_squared()
                        }
                        RenderMaterial::Legacy => 0.,
                        RenderMaterial::OriginalNull { sort_center, .. } => {
                            Vec3::from_array(sort_center).length_squared()
                        }
                    };
                    ordered.sort_by(|&a, &b| {
                        distance(b)
                            .total_cmp(&distance(a))
                            .then_with(|| self.compare_draw_order(a, b, layer.view_projection))
                    });
                } else {
                    ordered.sort_by(|&a, &b| self.compare_draw_order(a, b, layer.view_projection));
                }
                for index in ordered {
                    let draw = &self.draws[index];
                    match draw.policy {
                        RenderMaterial::Legacy => pass.set_pipeline(if number == 0 {
                            &self.backdrop_pipeline
                        } else {
                            &self.pipeline
                        }),
                        RenderMaterial::OriginalNull { visual_z_bias, .. } => {
                            let key = PipelineKey {
                                alpha: AlphaMode::Opaque,
                                two_sided: current_cull.is_none(),
                                front_face: current_cull.unwrap_or(FrontFace::CounterClockwise),
                                visual_z_bias,
                            };
                            pass.set_pipeline(&self.original_pipelines[&(key, number != 0)]);
                            pass.set_bind_group(2, &draw.parameters, &[]);
                            pass.set_bind_group(3, &draw.lighting_material.group, &[]);
                            pass.set_vertex_buffer(1, draw.lighting_vertex.slice(..));
                            pass.set_vertex_buffer(2, draw.normal_vertex.slice(..));
                        }
                        RenderMaterial::Original(m) => {
                            current_cull = (!m.two_sided).then_some(m.front_face);
                            pass.set_pipeline(&self.original_pipelines[&(m.into(), number != 0)]);
                            pass.set_bind_group(2, &draw.parameters, &[]);
                            pass.set_bind_group(3, &draw.lighting_material.group, &[]);
                            pass.set_vertex_buffer(1, draw.lighting_vertex.slice(..));
                            pass.set_vertex_buffer(2, draw.normal_vertex.slice(..));
                        }
                    }
                    pass.set_bind_group(1, &draw.material.group, &[]);
                    pass.set_vertex_buffer(0, draw.vertex.slice(..));
                    pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..draw.count, 0, 0..1);
                }
            }
            if number == 1 {
                self.world_fx.draw(&mut pass, cameras[1]);
            }
        }
        self.render_lab_precipitation(&mut encoder, view, cameras[1], frame.viewport);
        Ok(encoder)
    }
    pub fn render_scene_frame_with_overlay(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        frame: &SceneRenderFrame,
        design: [f32; 2],
    ) -> Result<wgpu::CommandEncoder, String> {
        let mut encoder = self.render_scene_frame(view, width, height, frame)?;
        self.render_overlay(&mut encoder, view, width, height, design);
        Ok(encoder)
    }
    pub fn render_scene_frame_with_hud_batch(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        frame: &SceneRenderFrame,
        canvas: [f32; 2],
    ) -> Result<wgpu::CommandEncoder, String> {
        let mut encoder = self.render_scene_frame(view, width, height, frame)?;
        self.render_hud_batch_over(&mut encoder, view, width, height, canvas)?;
        Ok(encoder)
    }
    pub fn readback_scene_frame_with_hud_batch(
        &self,
        width: u32,
        height: u32,
        frame: &SceneRenderFrame,
        canvas: [f32; 2],
    ) -> Result<Vec<u8>, String> {
        self.readback_using(width, height, |view| {
            self.render_scene_frame_with_hud_batch(view, width, height, frame, canvas)
        })
    }
    pub fn capture_scene_frame_with_hud_batch(
        &self,
        width: u32,
        height: u32,
        frame: &SceneRenderFrame,
        canvas: [f32; 2],
        path: &Path,
    ) -> Result<(), String> {
        let rgba = self.readback_scene_frame_with_hud_batch(width, height, frame, canvas)?;
        write_capture(width, height, &rgba, path)
    }
    pub fn capture_scene_frame_with_overlay(
        &self,
        width: u32,
        height: u32,
        frame: &SceneRenderFrame,
        design: [f32; 2],
        path: &Path,
    ) -> Result<(), String> {
        let rgba = self.readback_using(width, height, |view| {
            self.render_scene_frame_with_overlay(view, width, height, frame, design)
        })?;
        write_capture(width, height, &rgba, path)
    }
    pub fn readback_scene_frame(
        &self,
        width: u32,
        height: u32,
        frame: &SceneRenderFrame,
    ) -> Result<Vec<u8>, String> {
        self.readback_using(width, height, |view| {
            self.render_scene_frame(view, width, height, frame)
        })
    }
    pub fn capture_scene_frame(
        &self,
        width: u32,
        height: u32,
        frame: &SceneRenderFrame,
        path: &Path,
    ) -> Result<(), String> {
        let rgba = self.readback_scene_frame(width, height, frame)?;
        write_capture(width, height, &rgba, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn quad(rgb: [u8; 3], z: f32) -> Mesh {
        Mesh {
            material: RenderMaterial::Original(OriginalMaterial {
                color: [1.; 4],
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: [0., 0., z],
            }),
            vertices: [[-1., -1., z], [1., -1., z], [1., 1., z], [-1., 1., z]]
                .map(|position| Vertex {
                    position,
                    uv: [0.; 2],
                })
                .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![rgb[0], rgb[1], rgb[2], 255],
                repeat: [false; 2],
            })),
        }
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn three_camera_passes_retain_color_disable_backdrop_depth_clear_near_and_apply_viewport() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let scene = Scene {
            meshes: vec![
                quad([0, 0, 255], 0.01),
                quad([255, 0, 0], 0.1),
                quad([0, 255, 0], 0.9),
            ],
        };
        let renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [8, 8, 56, 56],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![0],
            },
            main: SceneRenderPass {
                view_projection: Mat4::from_translation(Vec3::new(-0.5, 0., 0.))
                    * Mat4::from_scale(Vec3::new(0.4, 0.6, 1.)),
                draws: vec![1],
            },
            near: SceneRenderPass {
                view_projection: Mat4::from_translation(Vec3::new(0.5, 0., 0.))
                    * Mat4::from_scale(Vec3::new(0.4, 0.6, 1.)),
                draws: vec![2],
            },
        };
        let rgba = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        let pixel = |x: usize, y: usize| &rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert_eq!(pixel(2, 32), &[6, 9, 14, 255]);
        assert_eq!(pixel(16, 32), &[255, 0, 0, 255]);
        assert_eq!(pixel(32, 32), &[0, 0, 255, 255]);
        assert_eq!(pixel(48, 32), &[0, 255, 0, 255]);
        // Overlap near onto main: z=.9 must win after the source near clear.
        let mut overlap = frame.clone();
        overlap.near.view_projection = overlap.main.view_projection;
        let rgba = renderer.readback_scene_frame(64, 64, &overlap).unwrap();
        assert_eq!(
            &rgba[(32 * 64 + 16) * 4..(32 * 64 + 16) * 4 + 4],
            &[0, 255, 0, 255]
        );
        let mut invalid = frame;
        invalid.main.draws.push(99);
        assert!(renderer.readback_scene_frame(64, 64, &invalid).is_err());
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn saved_lightmap_uses_independent_uv_atlas_add_dynamic_clamp_and_modulate_2x() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let scene = Scene {
            meshes: vec![quad([255, 255, 255], 0.5)],
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 16, 16],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![0],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };
        let atlas = Arc::new(Texture {
            width: 2,
            height: 1,
            rgba: vec![32, 0, 0, 255, 0, 64, 0, 255],
            repeat: [false; 2],
        });
        let mut lighting = MeshLighting {
            uv2: vec![[0.75, 0.5]; 4],
            colors: vec![[0.1, 0., 0., 1.]; 4],
            atlas: Some(atlas),
            mode: LightingMode::LightMap {
                base_texture: true,
                modulate_2x: true,
            },
        };
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        let material = Arc::clone(&renderer.draws[0].lighting_material);
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        assert!(Arc::ptr_eq(&material, &renderer.draws[0].lighting_material));
        assert_eq!(renderer.lighting_upload_statistics().atlas_uploads, 1);
        drop(material);
        let rgba = renderer.readback_scene_frame(16, 16, &frame).unwrap();
        let pixel = &rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4];
        assert!(
            (pixel[0] as i32 - 51).abs() <= 1
                && (pixel[1] as i32 - 128).abs() <= 1
                && pixel[2] == 0
                && pixel[3] == 255,
            "{pixel:?}"
        );
        lighting.colors.fill([0.9, 0.9, 0.9, 1.]);
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        let rgba = renderer.readback_scene_frame(16, 16, &frame).unwrap();
        assert_eq!(&rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4], &[255; 4]);
        // D3D8 texture RGB is normalized bytes: gray base128 * greenLM64
        // * MODULATE2X rounds64, without sRGB decoding either sampled texture.
        renderer
            .update_texture(
                0,
                &Texture {
                    width: 1,
                    height: 1,
                    rgba: vec![128, 128, 128, 255],
                    repeat: [false; 2],
                },
            )
            .unwrap();
        lighting.colors.fill([0., 0., 0., 1.]);
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        let rgba = renderer.readback_scene_frame(16, 16, &frame).unwrap();
        let pixel = &rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4];
        assert!(
            pixel[0] == 0 && (pixel[1] as i32 - 64).abs() <= 1 && pixel[2] == 0 && pixel[3] == 255,
            "{pixel:?}"
        );
        let atlas_gpu = Arc::downgrade(&renderer.draws[0].lighting_material);
        lighting.atlas.take();
        renderer.clear_mesh_lighting(0).unwrap();
        assert!(renderer.lighting_materials.borrow().is_empty());
        assert!(atlas_gpu.upgrade().is_none());
        let rgba = renderer.readback_scene_frame(16, 16, &frame).unwrap();
        assert_eq!(
            &rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4],
            &[128, 128, 128, 255]
        );
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn saved_lightmap_cache_releases_removed_and_vertex_color_draws() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let scene = Scene {
            meshes: (0..3).map(|_| quad([255; 3], 0.5)).collect(),
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        let lightmap = |color| MeshLighting {
            uv2: vec![[0.5; 2]; 4],
            colors: vec![[0., 0., 0., 1.]; 4],
            atlas: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![color, 0, 0, 255],
                repeat: [false; 2],
            })),
            mode: LightingMode::LightMap {
                base_texture: true,
                modulate_2x: false,
            },
        };
        let lighting = [lightmap(32), lightmap(64), lightmap(96)];
        for (index, lighting) in lighting.iter().enumerate() {
            renderer.set_mesh_lighting(index, lighting).unwrap();
        }
        let [removed, unaffected, live_source] =
            std::array::from_fn(|index| Arc::downgrade(&renderer.draws[index].lighting_material));
        let retained = Arc::clone(lighting[2].atlas.as_ref().unwrap());
        drop(lighting);
        assert_eq!(renderer.lighting_materials.borrow().len(), 3);
        // An invalid replacement must not discard existing draw/cache ownership.
        let mut invalid = quad([255; 3], 0.5);
        invalid.vertices[0].position[0] = f32::NAN;
        assert!(renderer.replace_meshes(0..1, &[invalid]).is_err());
        assert!(removed.upgrade().is_some());
        assert_eq!(renderer.lighting_materials.borrow().len(), 3);
        renderer
            .replace_meshes(0..1, &[quad([255; 3], 0.5)])
            .unwrap();
        // No set/clear follows the replacement before observing reclamation.
        assert!(removed.upgrade().is_none());
        assert!(
            unaffected.upgrade().is_some(),
            "a surviving draw keeps its GPU owner"
        );
        assert!(live_source.upgrade().is_some());
        assert_eq!(renderer.lighting_materials.borrow().len(), 1);
        // A live source remains cached even if its draw temporarily disappears.
        renderer
            .replace_meshes(2..3, &[quad([255; 3], 0.5)])
            .unwrap();
        assert!(live_source.upgrade().is_some());
        let mut restored = lightmap(0);
        restored.atlas = Some(retained);
        renderer.set_mesh_lighting(2, &restored).unwrap();
        assert_eq!(renderer.lighting_upload_statistics().atlas_uploads, 3);
        assert!(Arc::ptr_eq(
            &live_source.upgrade().unwrap(),
            &renderer.draws[2].lighting_material
        ));
        // A different reused draw changes to vertex colors without a clear call.
        let mut switched = lightmap(128);
        renderer.set_mesh_lighting(0, &switched).unwrap();
        let old_atlas = Arc::downgrade(&renderer.draws[0].lighting_material);
        switched.atlas = None;
        switched.mode = LightingMode::VertexColors { modulate_2x: false };
        renderer.set_mesh_lighting(0, &switched).unwrap();
        assert!(old_atlas.upgrade().is_none());
        assert_eq!(renderer.lighting_materials.borrow().len(), 1);
        assert!(unaffected.upgrade().is_some());
        assert!(live_source.upgrade().is_some());
        drop(restored);
        renderer.replace_meshes(0..3, &[]).unwrap();
        // Empty removal must release the last atlas without a later lighting call.
        assert!(unaffected.upgrade().is_none());
        assert!(live_source.upgrade().is_none());
        assert!(renderer.lighting_materials.borrow().is_empty());
        assert!(renderer.draws.is_empty());
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn saved_lighting_buffers_reuse_allocations_and_update_exact_bytes() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let scene = Scene {
            meshes: vec![quad([255; 3], 0.5)],
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        let buffer = renderer.draws[0].lighting_vertex.clone();
        let mut lighting = MeshLighting {
            uv2: vec![[0., 0.]; 4],
            colors: vec![[0.25, 0.5, 0.75, 1.]; 4],
            atlas: None,
            mode: LightingMode::VertexColors { modulate_2x: false },
        };
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        assert_eq!(renderer.lighting_upload_statistics().vertex_uploads, 1);
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        assert_eq!(renderer.lighting_upload_statistics().vertex_uploads, 1);
        assert_eq!(renderer.draws[0].lighting_vertex, buffer);
        lighting.uv2[0][0] = -0.;
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        assert_eq!(renderer.lighting_upload_statistics().vertex_uploads, 2);
        assert_eq!(
            renderer.draws[0].lighting_vertices[0][0].to_bits(),
            (-0f32).to_bits()
        );
        lighting.colors.fill([0.75, 0.25, 0.5, 1.]);
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        assert_eq!(renderer.lighting_upload_statistics().vertex_uploads, 3);
        assert_eq!(renderer.draws[0].lighting_vertex, buffer);
        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 16, 16],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![0],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };
        let rgba = renderer.readback_scene_frame(16, 16, &frame).unwrap();
        assert_eq!(
            &rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4],
            &[191, 64, 128, 255]
        );
        // Clearing switches policy only; returning identical lighting reuses its bytes.
        renderer.clear_mesh_lighting(0).unwrap();
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        assert_eq!(renderer.lighting_upload_statistics().vertex_uploads, 3);
        lighting.colors[0][0] = f32::NAN;
        assert!(renderer.set_mesh_lighting(0, &lighting).is_err());
        assert_eq!(renderer.lighting_upload_statistics().vertex_uploads, 3);
        lighting.colors[0][0] = 0.75;
        // Topology replacement owns a new correctly sized buffer. Stale data is rejected.
        let mut triangle = quad([255; 3], 0.5);
        triangle.vertices.truncate(3);
        triangle.indices = vec![0, 1, 2];
        renderer.replace_meshes(0..1, &[triangle]).unwrap();
        assert_ne!(renderer.draws[0].lighting_vertex, buffer);
        assert_eq!(renderer.draws[0].lighting_vertex.size(), 3 * 24);
        assert!(renderer.set_mesh_lighting(0, &lighting).is_err());
        lighting.uv2.truncate(3);
        lighting.colors = vec![[1.; 4]; 3];
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        assert_eq!(renderer.lighting_upload_statistics().vertex_uploads, 4);
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn null_material_draw_inherits_the_explicit_driver_cull_state() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let mut setter = quad([255, 0, 0], 0.5);
        for v in &mut setter.vertices {
            v.position[0] += 4.;
        }
        if let RenderMaterial::Original(ref mut m) = setter.material {
            m.two_sided = false;
            m.has_texture = false;
            m.color = [1., 0., 0., 1.];
        }
        setter.texture = Some(Arc::new(Texture {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
            repeat: [false; 2],
        }));
        let mut null = quad([255; 3], 0.5);
        null.material = RenderMaterial::OriginalNull {
            color: [0., 1., 0., 1.],
            sort_center: [0., 0., 0.5],
            visual_z_bias: false,
        };
        for face in null.indices.as_chunks_mut::<3>().0 {
            face.swap(1, 2);
        }
        let scene = Scene {
            meshes: vec![null, setter],
        };
        let renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        let mut frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 16, 16],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![0],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };
        let rgba = renderer.readback_scene_frame(16, 16, &frame).unwrap();
        assert_eq!(
            &rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4],
            &[0, 255, 0, 255]
        );
        // Both have native key0: Render inserts the later setter first into
        // its stable radix list, so NULL inherits its actual cull decision.
        frame.main.draws = vec![0, 1];
        let rgba = renderer.readback_scene_frame(16, 16, &frame).unwrap();
        assert_eq!(
            &rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4],
            &[6, 9, 14, 255]
        );
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn opaque_zero_key_null_and_untextured_groups_draw_before_coplanar_texture() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let textured = quad([255, 0, 0], 0.5);
        let mut null = quad([255; 3], 0.5);
        null.material = RenderMaterial::OriginalNull {
            color: [0., 0., 0., 1.],
            sort_center: [0., 0., 0.5],
            visual_z_bias: false,
        };
        // The texture is deliberately uploaded first. The source NULL key0
        // must draw first while keeping both real coplanar triangles present.
        let scene = Scene {
            meshes: vec![textured, null],
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        assert_eq!(renderer.draw_order(2, Mat4::IDENTITY), vec![1, 0]);
        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 16, 16],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![0, 1],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };
        let rgba = renderer.readback_scene_frame(16, 16, &frame).unwrap();
        assert_eq!(
            &rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4],
            &[255, 0, 0, 255]
        );
        // An ordinary material without an effective texture has the SAME
        // source key0. The source Render's reverse sort-entry construction
        // makes the later NULL group precede it within this tied zero class.
        let mut no_texture = quad([255; 3], 0.5);
        if let RenderMaterial::Original(ref mut m) = no_texture.material {
            m.has_texture = false;
        }
        renderer.replace_meshes(0..0, &[no_texture]).unwrap();
        assert_eq!(renderer.draw_order(3, Mat4::IDENTITY), vec![2, 0, 1]);
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn planar_reflection_disabled_is_bit_identical_and_enabled_reflects_above_plane_quad() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();

        // Horizontal reflective water quad on y = 0.0, covering z in [-6, -1], x in [-4, 4].
        let water = Mesh {
            material: RenderMaterial::Original(OriginalMaterial {
                color: [0.1, 0.1, 0.15, 1.0],
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: [0.0, 0.0, -3.5],
            }),
            vertices: [
                [-4.0, 0.0, -1.0],
                [4.0, 0.0, -1.0],
                [4.0, 0.0, -6.0],
                [-4.0, 0.0, -6.0],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![255, 255, 255, 255],
                repeat: [false; 2],
            })),
        };
        // Bright red quad floating above the water plane at y in [0.5, 2.5], z = -4.0.
        let red_wall = Mesh {
            material: RenderMaterial::Original(OriginalMaterial {
                color: [1.0, 1.0, 1.0, 1.0],
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: [0.0, 1.5, -4.0],
            }),
            vertices: [
                [-3.0, 0.5, -4.0],
                [3.0, 0.5, -4.0],
                [3.0, 2.5, -4.0],
                [-3.0, 2.5, -4.0],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![255, 0, 0, 255],
                repeat: [false; 2],
            })),
        };
        let scene = Scene {
            meshes: vec![water, red_wall],
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        renderer
            .set_mesh_reflection(0, 0.85, [1.0, 1.0, 1.0])
            .unwrap();
        renderer.set_mesh_planar_reflector(0, true);
        let eye = Vec3::new(0.0, 1.2, 2.0);
        let target = Vec3::new(0.0, 0.0, -4.0);
        let vp = Mat4::perspective_rh(50f32.to_radians(), 1.0, 0.1, 50.0)
            * Mat4::look_at_rh(eye, target, Vec3::Y);
        renderer
            .set_lab_environment(
                LabEnvironment {
                    enabled: true,
                    background: [0.0, 0.0, 0.0],
                    ..Default::default()
                },
                eye.to_array(),
                0.0,
            )
            .unwrap();
        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 64, 64],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: vp,
                draws: vec![0, 1],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };

        // Disabled by default: explicit disabled config must be 100% bit-identical.
        let baseline = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        renderer.set_planar_reflection(PlanarReflectionConfig {
            enabled: false,
            plane_y: 0.0,
            ripple_strength: 0.0,
            scale_divisor: 2,
            ..Default::default()
        });
        let disabled = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        assert_eq!(baseline, disabled);

        // Enabled: water surface below center must pick up bright red reflection from the above-plane quad.
        renderer.set_planar_reflection(PlanarReflectionConfig {
            enabled: true,
            plane_y: 0.0,
            ripple_strength: 0.0,
            scale_divisor: 2,
            ..Default::default()
        });
        let reflected = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        assert_ne!(baseline, reflected);
        // Sample the water region in the lower half of the 64x64 frame (row 44, col 32).
        let base_px = &baseline[(44 * 64 + 32) * 4..(44 * 64 + 32) * 4 + 4];
        let refl_px = &reflected[(44 * 64 + 32) * 4..(44 * 64 + 32) * 4 + 4];
        assert!(
            refl_px[0] > base_px[0].saturating_add(40)
                && refl_px[0] > refl_px[2].saturating_add(30),
            "expected red reflection on water surface: baseline={base_px:?}, reflected={refl_px:?}"
        );
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn msaa_4x_anisotropy_4x_and_new_world_fx_kinds_render_cleanly() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let scene = Scene {
            meshes: vec![quad([40, 50, 60], 0.5)],
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            true,
        ))
        .unwrap();

        // Invalid MSAA sample count is rejected.
        assert!(renderer.set_msaa_samples(2).is_err());
        let actual = renderer.set_msaa_samples(4).unwrap();
        assert!(actual == 4 || actual == 1);
        assert_eq!(renderer.msaa_samples(), actual);

        renderer.set_anisotropy_clamp(4);
        assert_eq!(renderer.anisotropy_clamp(), 4);

        // Queue HeadlightCone, Decal, and Lensflare quads.
        let mut fx = WorldFxBatch::new();
        fx.push(WorldFxQuad {
            corners: [
                [-0.8, -0.8, 0.2],
                [0.8, -0.8, 0.2],
                [0.8, 0.8, 0.2],
                [-0.8, 0.8, 0.2],
            ],
            color: [0.05, 0.04, 0.04, 0.8],
            kind: WorldFxKind::Decal,
            blend: WorldFxBlend::Alpha,
            phase: 0.5,
        });
        fx.push(WorldFxQuad {
            corners: [
                [-0.7, -0.7, 0.15],
                [0.7, -0.7, 0.15],
                [0.7, 0.7, 0.15],
                [-0.7, 0.7, 0.15],
            ],
            color: [1.0, 0.92, 0.72, 0.6],
            kind: WorldFxKind::HeadlightCone,
            blend: WorldFxBlend::Additive,
            phase: 0.0,
        });
        fx.push(WorldFxQuad {
            corners: [
                [-0.5, -0.5, 0.1],
                [0.5, -0.5, 0.1],
                [0.5, 0.5, 0.1],
                [-0.5, 0.5, 0.1],
            ],
            color: [1.0, 0.95, 0.80, 0.85],
            kind: WorldFxKind::Lensflare,
            blend: WorldFxBlend::Additive,
            phase: 0.25,
        });
        renderer.set_world_fx(&fx).unwrap();

        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 64, 64],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![0],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };
        let rgba = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        let center = &rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4];
        // Additive Lensflare + HeadlightCone over dark gray quad should brighten the center cleanly.
        assert!(
            center[0] > 120 && center[1] > 110 && center[3] == 255,
            "unexpected center pixel with MSAA + WorldFX: {center:?}"
        );

        // Switching back to 1x MSAA + 1x anisotropy succeeds cleanly.
        assert_eq!(renderer.set_msaa_samples(1).unwrap(), 1);
        renderer.set_anisotropy_clamp(1);
        assert_eq!(renderer.anisotropy_clamp(), 1);
        let rgba_1x = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        assert_eq!(rgba_1x.len(), 64 * 64 * 4);
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn directional_shadow_map_disabled_is_bit_identical_and_enabled_darkens_occluded_receiver() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();

        // Large bright receiver floor quad at y = 0.0, covering x,z in [-10, 10].
        let floor = Mesh {
            material: RenderMaterial::Original(OriginalMaterial {
                color: [1.0, 1.0, 1.0, 1.0],
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: [0.0, 0.0, 0.0],
            }),
            vertices: [
                [-10.0, 0.0, 10.0],
                [10.0, 0.0, 10.0],
                [10.0, 0.0, -10.0],
                [-10.0, 0.0, -10.0],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![220, 220, 220, 255],
                repeat: [false; 2],
            })),
        };
        // Caster quad at y = 3.0, centered at x = +3.0, z = 0.0 (x in [1.5, 4.5], z in [-1.5, 1.5]).
        // With sun azimuth = 90 deg, elevation = 45 deg, sun_dir = (+0.707, +0.707, 0),
        // so the shadow falls directly onto the floor at x in [-1.5, 1.5], z in [-1.5, 1.5].
        let caster = Mesh {
            material: RenderMaterial::Original(OriginalMaterial {
                color: [1.0, 1.0, 1.0, 1.0],
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: [3.0, 3.0, 0.0],
            }),
            vertices: [
                [1.5, 3.0, 1.5],
                [4.5, 3.0, 1.5],
                [4.5, 3.0, -1.5],
                [1.5, 3.0, -1.5],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![200, 80, 80, 255],
                repeat: [false; 2],
            })),
        };
        let scene = Scene {
            meshes: vec![floor, caster],
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();

        let eye = Vec3::new(0.0, 8.0, 8.0);
        let target = Vec3::new(0.0, 0.0, 0.0);
        let vp = Mat4::perspective_rh(50f32.to_radians(), 1.0, 0.1, 100.0)
            * Mat4::look_at_rh(eye, target, Vec3::Y);
        renderer
            .set_lab_environment(
                LabEnvironment {
                    enabled: false,
                    sun_azimuth_degrees: 90.0,
                    sun_elevation_degrees: 45.0,
                    ..Default::default()
                },
                eye.to_array(),
                0.0,
            )
            .unwrap();
        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 64, 64],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: vp,
                draws: vec![0, 1],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };

        // 1) Disabled by default: explicit disabled config must be 100% bit-identical.
        let baseline = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        renderer.set_shadow_map(ShadowMapConfig {
            enabled: false,
            resolution: 512,
            half_extent: 15.0,
            bias: 0.002,
            strength: 0.55,
            focus_center: [0.0, 0.0, 0.0],
        });
        let disabled = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        assert_eq!(baseline, disabled);

        // 2) Enabled: center receiver pixel (32, 32) under caster shadow must be visibly darker,
        //    while unoccluded floor on the left (12, 36) remains bright.
        renderer.set_shadow_map(ShadowMapConfig {
            enabled: true,
            resolution: 512,
            half_extent: 15.0,
            bias: 0.002,
            strength: 0.55,
            focus_center: [0.0, 0.0, 0.0],
        });
        let shadowed = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        assert_ne!(baseline, shadowed);

        let base_center = &baseline[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4];
        let shad_center = &shadowed[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4];
        let base_lit = &baseline[(36 * 64 + 12) * 4..(36 * 64 + 12) * 4 + 4];
        let shad_lit = &shadowed[(36 * 64 + 12) * 4..(36 * 64 + 12) * 4 + 4];

        assert_eq!(base_center, &[220, 220, 220, 255]);
        assert!(
            shad_center[0] < base_center[0].saturating_sub(60)
                && shad_center[1] < base_center[1].saturating_sub(60)
                && shad_center[2] < base_center[2].saturating_sub(60),
            "expected occluded receiver pixel to be darkened: baseline={base_center:?}, shadowed={shad_center:?}"
        );
        assert_eq!(
            shad_lit, base_lit,
            "expected unoccluded floor pixel to stay bright: baseline={base_lit:?}, shadowed={shad_lit:?}"
        );
    }

    #[test]
    fn camera_forward_extraction_and_shadow_texel_snapping_eliminate_swimming() {
        let eye = Vec3::new(10.0, 5.0, 12.0);
        let target = Vec3::new(14.0, 3.0, 2.0);
        let vp = Mat4::perspective_rh(50f32.to_radians(), 16.0 / 9.0, 0.1, 200.0)
            * Mat4::look_at_rh(eye, target, Vec3::Y);
        let extracted = camera_forward_from_vp(vp).expect("perspective vp has forward vector");
        let expected = (target - eye).normalize();
        assert!(
            (extracted - expected).length() < 1e-5,
            "extracted={extracted:?}, expected={expected:?}"
        );
        assert!(camera_forward_from_vp(Mat4::IDENTITY).is_none());

        // Verify texel-snapping invariance: moving focus_center arbitrarily preserves
        // fractional shadow texel coordinates of any static world point P (pure CPU math).
        let env = LabEnvironment::default();
        let res = 1024u32;
        let half_extent = 64.0f32;
        let world_point = Vec3::new(12.34, 1.5, -7.89);
        let sample_texel_fract = |cfg: ShadowMapConfig, fwd: Option<Vec3>| -> (f32, f32) {
            let proj = compute_sun_shadow_projection(env, cfg, fwd);
            let clip = proj.view_proj * world_point.extend(1.0);
            let ndc = clip.truncate() / clip.w;
            let u = (ndc.x * 0.5 + 0.5) * res as f32;
            let v = (0.5 - ndc.y * 0.5) * res as f32;
            (u.rem_euclid(1.0), v.rem_euclid(1.0))
        };
        let mut ref_fract = None;
        let mut last_cfg = ShadowMapConfig::default();
        for focus in [
            [0.0, 0.0, 0.0],
            [0.037, 0.011, -0.029],
            [3.25, 0.5, -2.65],
            [-11.2, 2.0, 8.9],
        ] {
            last_cfg = ShadowMapConfig {
                enabled: true,
                resolution: res,
                half_extent,
                bias: 0.002,
                strength: 0.4,
                focus_center: focus,
            };
            let f = sample_texel_fract(last_cfg, Some(expected));
            match ref_fract {
                None => ref_fract = Some(f),
                Some((rx, ry)) => {
                    let dx = ((f.0 - rx + 0.5).rem_euclid(1.0) - 0.5).abs();
                    let dy = ((f.1 - ry + 0.5).rem_euclid(1.0) - 0.5).abs();
                    assert!(
                        dx < 1e-3 && dy < 1e-3,
                        "shadow texel grid drifted for focus={focus:?}: ref=({rx}, {ry}), got={f:?}"
                    );
                }
            }
        }
        // Verify forward shift moves snapped_center along camera forward.
        let unshifted = compute_sun_shadow_projection(env, last_cfg, None);
        let shifted = compute_sun_shadow_projection(env, last_cfg, Some(Vec3::new(0.0, 0.0, -1.0)));
        assert!(
            shifted.snapped_center.z < unshifted.snapped_center.z - half_extent * 0.25,
            "expected forward shift toward -Z: unshifted={:?}, shifted={:?}",
            unshifted.snapped_center,
            shifted.snapped_center
        );
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn shadow_cutout_casts_alpha_tested_shadows_and_attenuates_on_lightmaps() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();

        let floor = Mesh {
            material: RenderMaterial::Original(OriginalMaterial {
                color: [1.0; 4],
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: [0.0; 3],
            }),
            vertices: [
                [-10.0, 0.0, 10.0],
                [10.0, 0.0, 10.0],
                [10.0, 0.0, -10.0],
                [-10.0, 0.0, -10.0],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![220, 220, 220, 255],
                repeat: [false; 2],
            })),
        };
        // ColorKey foliage/fence caster directly above the floor:
        // Left half (u < 0.5, x < 0) is opaque green (a=255); right half (u >= 0.5, x > 0) is transparent (a=0).
        // With straight-overhead sun (elevation = 85 deg, azimuth = 0), shadow falls right below it.
        let mut cutout_rgba = Vec::with_capacity(4 * 2 * 4);
        for _ in 0..2 {
            cutout_rgba.extend_from_slice(&[40, 160, 40, 255]);
            cutout_rgba.extend_from_slice(&[40, 160, 40, 255]);
            cutout_rgba.extend_from_slice(&[0, 0, 0, 0]);
            cutout_rgba.extend_from_slice(&[0, 0, 0, 0]);
        }
        let cutout_caster = Mesh {
            material: RenderMaterial::Original(OriginalMaterial {
                color: [1.0; 4],
                alpha: AlphaMode::ColorKey,
                queue: MaterialQueue::ColorKey,
                has_texture: true,
                color_key_reference: 128,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: [0.0, 3.0, 0.0],
            }),
            vertices: [
                ([-3.0, 3.0, 3.0], [0.0, 1.0]),
                ([3.0, 3.0, 3.0], [1.0, 1.0]),
                ([3.0, 3.0, -3.0], [1.0, 0.0]),
                ([-3.0, 3.0, -3.0], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 4,
                height: 2,
                rgba: cutout_rgba,
                repeat: [false; 2],
            })),
        };
        // Distant opaque caster far outside the shadow ortho volume (exercising sphere culling).
        let distant_caster = Mesh {
            vertices: [
                [500.0, 3.0, 500.0],
                [502.0, 3.0, 500.0],
                [502.0, 3.0, 498.0],
                [500.0, 3.0, 498.0],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![200, 200, 200, 255],
                repeat: [false; 2],
            })),
            material: floor.material,
        };
        let scene = Scene {
            meshes: vec![floor, cutout_caster, distant_caster],
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();

        // Look down at the floor from z = 9, y = 2.5 (below the y = 3 caster so the caster
        // does not occlude the camera's view of the floor!).
        let eye = Vec3::new(0.0, 2.2, 7.5);
        let target = Vec3::new(0.0, 0.0, 0.0);
        let vp = Mat4::perspective_rh(50f32.to_radians(), 1.0, 0.1, 100.0)
            * Mat4::look_at_rh(eye, target, Vec3::Y);
        renderer
            .set_lab_environment(
                LabEnvironment {
                    enabled: false,
                    sun_azimuth_degrees: 0.0,
                    sun_elevation_degrees: 88.0,
                    ..Default::default()
                },
                eye.to_array(),
                0.0,
            )
            .unwrap();
        renderer.set_shadow_map(ShadowMapConfig {
            enabled: true,
            resolution: 512,
            half_extent: 15.0,
            bias: 0.002,
            strength: 0.60,
            focus_center: [0.0, 0.0, 0.0],
        });
        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 64, 64],
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: vp,
                draws: vec![0, 1, 2],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };

        let rgba = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        // Left floor pixel (x = 22, y = 36) lies under the opaque half -> darkened by cutout shadow.
        // Right floor pixel (x = 42, y = 36) lies under the transparent half -> stays bright [220,220,220]!
        let opaque_shadow_px = &rgba[(36 * 64 + 22) * 4..(36 * 64 + 22) * 4 + 4];
        let cutout_hole_px = &rgba[(36 * 64 + 42) * 4..(36 * 64 + 42) * 4 + 4];
        assert!(
            opaque_shadow_px[0] < 130,
            "expected opaque half of ColorKey caster to shadow floor: {opaque_shadow_px:?}"
        );
        assert_eq!(
            cutout_hole_px,
            &[220, 220, 220, 255],
            "expected transparent half of ColorKey caster to let sun through: {cutout_hole_px:?}"
        );

        // Verify persistent main pass bind group cache is populated and reused on next frame.
        let cached_ids = renderer
            .scene_passes
            .main_group_cache
            .borrow()
            .as_ref()
            .map(|c| (c.planar_id, c.shadow_id));
        assert!(matches!(cached_ids, Some((None, Some(_)))));
        let second = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        assert_eq!(rgba, second);
        let cached_ids_after = renderer
            .scene_passes
            .main_group_cache
            .borrow()
            .as_ref()
            .map(|c| (c.planar_id, c.shadow_id));
        assert_eq!(cached_ids, cached_ids_after);

        // Apply a baked LightMap matching [220, 220, 220] brightness to the floor:
        // shadow darkening must be gentler on lightmapped geometry than on unlightmapped geometry.
        let lm_atlas = Arc::new(Texture {
            width: 1,
            height: 1,
            rgba: vec![220, 220, 220, 255],
            repeat: [false; 2],
        });
        let lm = MeshLighting {
            uv2: vec![[0.5, 0.5]; 4],
            colors: vec![[0.0, 0.0, 0.0, 1.0]; 4],
            atlas: Some(lm_atlas),
            mode: LightingMode::LightMap {
                base_texture: false,
                modulate_2x: false,
            },
        };
        renderer.set_mesh_lighting(0, &lm).unwrap();
        // Repeat identical set_mesh_lighting to exercise the zero-write fast path.
        renderer.set_mesh_lighting(0, &lm).unwrap();
        let lm_rgba = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        let lm_shadow_px = &lm_rgba[(36 * 64 + 22) * 4..(36 * 64 + 22) * 4 + 4];
        let lm_lit_px = &lm_rgba[(36 * 64 + 42) * 4..(36 * 64 + 42) * 4 + 4];
        assert_eq!(lm_lit_px, &[220, 220, 220, 255]);
        assert!(
            lm_shadow_px[0] > opaque_shadow_px[0].saturating_add(30) && lm_shadow_px[0] < 200,
            "expected gentler shadow attenuation on lightmapped floor: unlit={opaque_shadow_px:?}, lightmapped={lm_shadow_px:?}"
        );
    }

    #[test]
    fn planar_reflection_config_resolves_horizontal_and_householder_vertical_planes() {
        let legacy = PlanarReflectionConfig {
            enabled: true,
            plane_y: -4.5,
            ripple_strength: 0.01,
            scale_divisor: 2,
            ..Default::default()
        };
        assert!(legacy.is_water);
        let (n, d) = legacy.resolved_plane();
        assert_eq!(n, Vec3::Y);
        assert!((d - 4.5).abs() < 1e-6);

        let wall =
            PlanarReflectionConfig::from_plane([-2.0, 0.0, 0.0], [3.0, 1.0, 2.0], false, 0.0, 2);
        assert!(!wall.is_water);
        let (wn, wd) = wall.resolved_plane();
        assert!((wn - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-6);
        assert!((wd - 3.0).abs() < 1e-6);

        // Verify exact Householder involution M * M == I and camera-side orientation.
        let (m, b, refl_eye, plane) = householder_reflection_matrices(
            Vec3::new(1.0, 0.0, 0.0),
            0.0,
            Vec3::new(-4.0, 1.0, 3.0),
        );
        // Camera is on -X side, so plane flips to (-1, 0, 0, 0).
        assert_eq!(plane, [-1.0, 0.0, 0.0, 0.0]);
        assert!((refl_eye - Vec3::new(4.0, 1.0, 3.0)).length() < 1e-5);
        assert!((m * m).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        assert!((b * b).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        assert!(
            (m.transform_point3(Vec3::new(-2.0, 0.5, -1.5)) - Vec3::new(2.0, 0.5, -1.5)).length()
                < 1e-5
        );
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn vertical_wall_mirror_reflects_chrome_cube_clips_behind_wall_blocker_and_skips_scroll() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();

        let make_orig_mat = |color: [f32; 4], center: [f32; 3]| {
            RenderMaterial::Original(OriginalMaterial {
                color,
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: center,
            })
        };
        let white_tex = Arc::new(Texture {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
            repeat: [false; 2],
        });

        // Vertical wall mirror on x = 0, facing -X, covering y in [-3, 3], z in [-3, 3].
        let mirror_wall = Mesh {
            vertices: [
                [0.0, -3.0, -3.0],
                [0.0, -3.0, 3.0],
                [0.0, 3.0, 3.0],
                [0.0, 3.0, -3.0],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::clone(&white_tex)),
            material: make_orig_mat([0.05, 0.05, 0.05, 1.0], [0.0, 0.0, 0.0]),
        };

        // Front bright RED chrome quad at P = (-2.0, 0.0, -1.5) (in front of mirror, x < 0).
        // With camera at eye = (-4.0, 0.0, 3.0) looking at (0, 0, 0), mirror_mat * P = (+2.0, 0.0, -1.5)
        // lies dead-center along the reflection ray! Crucially, it has env_alpha = 0.9 and
        // is_planar_reflector = false, so it MUST NOT be hidden by self-reflection skip!
        let chrome_front = Mesh {
            vertices: [
                [-2.0, -1.2, -2.5],
                [-2.0, -1.2, -0.5],
                [-2.0, 1.2, -0.5],
                [-2.0, 1.2, -2.5],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![255, 15, 15, 255],
                repeat: [false; 2],
            })),
            material: make_orig_mat([1.0, 1.0, 1.0, 1.0], [-2.0, 0.0, -1.5]),
        };

        // Behind-wall bright BLUE blocker at B = (+2.0, 0.0, +1.5) (behind mirror wall, x > 0).
        // mirror_mat * B = (-2.0, 0.0, +1.5) lies CLOSER on the center ray than P', so if the
        // arbitrary clip plane failed to clip behind-wall geometry, blue would overwrite the red reflection!
        let behind_blocker = Mesh {
            vertices: [
                [2.0, -1.5, 0.5],
                [2.0, -1.5, 2.5],
                [2.0, 1.5, 2.5],
                [2.0, 1.5, 0.5],
            ]
            .map(|position| Vertex {
                position,
                uv: [0.5, 0.5],
            })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![10, 20, 255, 255],
                repeat: [false; 2],
            })),
            material: make_orig_mat([1.0, 1.0, 1.0, 1.0], [2.0, 0.0, 1.5]),
        };

        let eye = Vec3::new(-4.0, 0.0, 3.0);
        let vp = Mat4::perspective_rh(55f32.to_radians(), 1.0, 0.1, 100.0)
            * Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);

        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let scene = Scene {
                meshes: vec![
                    Mesh {
                        vertices: mirror_wall.vertices.clone(),
                        indices: mirror_wall.indices.clone(),
                        texture: mirror_wall.texture.clone(),
                        material: mirror_wall.material,
                    },
                    Mesh {
                        vertices: chrome_front.vertices.clone(),
                        indices: chrome_front.indices.clone(),
                        texture: chrome_front.texture.clone(),
                        material: chrome_front.material,
                    },
                    Mesh {
                        vertices: behind_blocker.vertices.clone(),
                        indices: behind_blocker.indices.clone(),
                        texture: behind_blocker.texture.clone(),
                        material: behind_blocker.material,
                    },
                ],
            };
            let mut renderer =
                pollster::block_on(Renderer::with_adapter(&adapter, &scene, format, false))
                    .unwrap();
            renderer
                .set_mesh_normals(0, &[[-1.0, 0.0, 0.0]; 4])
                .unwrap();
            renderer
                .set_mesh_reflection(0, 0.95, [1.0, 1.0, 1.0])
                .unwrap();
            renderer.set_mesh_planar_reflector(0, true);
            // Chrome front quad has high reflection (0.9) with is_planar_reflector = false!
            renderer
                .set_mesh_reflection(1, 0.9, [1.0, 1.0, 1.0])
                .unwrap();
            renderer.set_mesh_planar_reflector(1, false);

            renderer
                .set_lab_environment(
                    LabEnvironment {
                        enabled: true,
                        background: [0.0, 0.0, 0.0],
                        sun_intensity: 0.0,
                        water_uv_scroll: [0.5, 0.5],
                        ..Default::default()
                    },
                    eye.to_array(),
                    0.0,
                )
                .unwrap();
            renderer.set_planar_reflection(PlanarReflectionConfig::from_plane(
                [-1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                false,
                0.0,
                1,
            ));

            let frame = SceneRenderFrame {
                initial_cull: None,
                viewport: [0, 0, 64, 64],
                backdrop: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![],
                },
                main: SceneRenderPass {
                    view_projection: vp,
                    draws: vec![0, 1, 2],
                },
                near: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![],
                },
            };

            let rgba = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let center = &rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4];
            assert!(
                center[0] > 110 && center[0] > center[2].saturating_add(40),
                "vertical mirror must reflect front env_alpha=0.9 chrome cube and clip behind-wall blue blocker ({format:?}): center={center:?}"
            );

            // Also verify identical vertical wall mirror behavior on the GPU-resident path!
            let r_mirror = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &mirror_wall.vertices,
                    indices: &mirror_wall.indices,
                    normals: Some(&[[-1.0, 0.0, 0.0]; 4]),
                    lighting: None,
                    skin_weights: None,
                    texture: mirror_wall.texture.clone(),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            let r_chrome = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &chrome_front.vertices,
                    indices: &chrome_front.indices,
                    normals: None,
                    lighting: None,
                    skin_weights: None,
                    texture: chrome_front.texture.clone(),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            let r_behind = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &behind_blocker.vertices,
                    indices: &behind_blocker.indices,
                    normals: None,
                    lighting: None,
                    skin_weights: None,
                    texture: behind_blocker.texture.clone(),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            let mut d_mirror = DrawInstance::new(r_mirror, Mat4::IDENTITY, mirror_wall.material);
            d_mirror.reflection = [1.0, 1.0, 1.0, 0.95];
            d_mirror.is_planar_reflector = true;
            let mut d_chrome = DrawInstance::new(r_chrome, Mat4::IDENTITY, chrome_front.material);
            d_chrome.reflection = [1.0, 1.0, 1.0, 0.9];
            d_chrome.is_planar_reflector = false;
            let d_behind = DrawInstance::new(r_behind, Mat4::IDENTITY, behind_blocker.material);
            let res_frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: vp,
                    draws: vec![d_mirror, d_chrome, d_behind],
                },
                near: ResidentScenePass::default(),
                bones: Vec::new(),
            };
            let res_rgba = renderer
                .readback_resident_scene_frame(64, 64, &res_frame)
                .unwrap();
            let res_center = &res_rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4];
            assert!(
                res_center[0] > 110 && res_center[0] > res_center[2].saturating_add(40),
                "resident vertical mirror must reflect front chrome cube and clip behind-wall blocker ({format:?}): center={res_center:?}"
            );
        }
    }
}
