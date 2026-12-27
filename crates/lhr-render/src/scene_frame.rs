//! Camera matrices and draw membership supplied by the canonical engine Scene.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanarReflectionConfig {
    pub enabled: bool,
    pub plane_y: f32,
    pub ripple_strength: f32,
    pub scale_divisor: u32,
}

impl Default for PlanarReflectionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            plane_y: 0.0,
            ripple_strength: 0.012,
            scale_divisor: 2,
        }
    }
}

fn flip_front_face(face: FrontFace) -> FrontFace {
    match face {
        FrontFace::CounterClockwise => FrontFace::Clockwise,
        FrontFace::Clockwise => FrontFace::CounterClockwise,
    }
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
                .any(|&i| self.draws[i].reflection_parameters[3] > 0.001);

        let mut encoder = self.device.create_command_encoder(&Default::default());
        let shadow_map_for_main = if self.shadow_map.enabled && !frame.main.draws.is_empty() {
            let sun_vp = self.sun_view_projection();
            let shadow_view = self.shadow_map_view(self.shadow_map.resolution);
            let shadow_cam_buf =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Sun shadow camera uniform"),
                        contents: bytemuck::cast_slice(&sun_vp.to_cols_array()),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
            let shadow_cam_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Sun shadow camera bind group"),
                layout: &self.shadow_camera_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: shadow_cam_buf.as_entire_binding(),
                }],
            });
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
                pass.set_pipeline(&self.shadow_pipeline);
                pass.set_bind_group(0, &shadow_cam_group, &[]);
                for &index in &frame.main.draws {
                    let draw = &self.draws[index];
                    let casts_shadow = match draw.policy {
                        RenderMaterial::Legacy | RenderMaterial::OriginalNull { .. } => true,
                        RenderMaterial::Original(m) => {
                            matches!(m.alpha, AlphaMode::Opaque | AlphaMode::ColorKey)
                                && matches!(
                                    m.queue,
                                    MaterialQueue::Opaque | MaterialQueue::ColorKey
                                )
                        }
                    };
                    if !casts_shadow {
                        continue;
                    }
                    pass.set_vertex_buffer(0, draw.vertex.slice(..));
                    pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..draw.count, 0, 0..1);
                }
            }
            Some((shadow_view, sun_vp))
        } else {
            None
        };
        let planar_view_for_main = if run_planar_reflection {
            let divisor = self.planar_reflection.scale_divisor.max(1);
            let refl_w = (width / divisor).max(1);
            let refl_h = (height / divisor).max(1);
            let (refl_color, refl_msaa, refl_depth) = self.planar_reflection_target(refl_w, refl_h);

            let plane_y = self.planar_reflection.plane_y;
            let mirror_mat = Mat4::from_cols_array(&[
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                2.0 * plane_y,
                0.0,
                1.0,
            ]);
            let backdrop_mirror = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
            let refl_eye = [
                self.lab_eye[0],
                2.0 * plane_y - self.lab_eye[1],
                self.lab_eye[2],
            ];
            let r_left = (left * refl_w / width).min(refl_w.saturating_sub(1));
            let r_top = (top * refl_h / height).min(refl_h.saturating_sub(1));
            let r_right = (right * refl_w / width).clamp(r_left + 1, refl_w);
            let r_bottom = (bottom * refl_h / height).clamp(r_top + 1, refl_h);

            let refl_passes = [
                (
                    frame.backdrop.view_projection * backdrop_mirror,
                    &frame.backdrop.draws,
                    false,
                ),
                (
                    frame.main.view_projection * mirror_mat,
                    &frame.main.draws,
                    true,
                ),
            ];
            let mut refl_cull = frame.initial_cull;
            for (pass_idx, (vp, draws, is_main)) in refl_passes.into_iter().enumerate() {
                let cam_buf = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Planar reflection pass camera"),
                        contents: bytemuck::cast_slice(&vp.to_cols_array()),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                let mut refl_lab =
                    self.lab_uniform(refl_w, refl_h, is_main, false, Some(refl_eye), false);
                if is_main {
                    refl_lab.planar_reflection[3] = 1.0;
                }
                let env_buf = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Planar reflection lab uniform"),
                        contents: bytemuck::bytes_of(&refl_lab),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                let lights = if is_main {
                    &self.dynamic_lights_buffer
                } else {
                    &self.zero_dynamic_lights_buffer
                };
                let refl_cam_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Planar reflection camera group"),
                    layout: &self.camera_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: cam_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: env_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: lights.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(
                                &self.planar_fallback_view,
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::Sampler(
                                &self.planar_reflection_sampler,
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: wgpu::BindingResource::TextureView(
                                &self.shadow_fallback_view,
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                        },
                    ],
                });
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
                pass.set_bind_group(0, &refl_cam_group, &[]);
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
                        // Skip strongly reflective surfaces (water/mirrors) to prevent self-reflection.
                        if is_main && draw.reflection_parameters[3] > 0.5 {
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
                            }
                            RenderMaterial::Original(m) => {
                                let mut key: PipelineKey = m.into();
                                key.front_face = flip_front_face(key.front_face);
                                pass.set_pipeline(&self.original_pipelines[&(key, is_main)]);
                                pass.set_bind_group(2, &draw.parameters, &[]);
                                pass.set_bind_group(3, &draw.lighting_material.group, &[]);
                                pass.set_vertex_buffer(1, draw.lighting_vertex.slice(..));
                            }
                        }
                        pass.set_bind_group(1, &draw.material.group, &[]);
                        pass.set_vertex_buffer(0, draw.vertex.slice(..));
                        pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..draw.count, 0, 0..1);
                    }
                }
            }
            Some(refl_color)
        } else {
            None
        };

        // Each pass owns an immutable matrix allocation. Queue writes into one
        // shared uniform would make all three passes observe the final matrix.
        let cameras: Vec<_> = [&frame.backdrop, &frame.main, &frame.near]
            .into_iter()
            .enumerate()
            .map(|(number, layer)| {
                let buffer = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Canonical Scene pass camera"),
                        contents: bytemuck::cast_slice(&layer.view_projection.to_cols_array()),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                // Backdrop geometry retains source color and ignores host
                // lighting, fog, debug views and model transforms.
                let use_planar = number == 1 && planar_view_for_main.is_some();
                let mut lab_data =
                    self.lab_uniform(width, height, number != 0, false, None, use_planar);
                let shadow_tex_view = if number == 1 {
                    if let Some((ref shadow_view, sun_vp)) = shadow_map_for_main {
                        lab_data.sun_view_proj = sun_vp.to_cols_array_2d();
                        lab_data.shadow_params = [
                            1.0,
                            self.shadow_map.strength,
                            self.shadow_map.bias,
                            1.0 / self.shadow_map.resolution as f32,
                        ];
                        shadow_view
                    } else {
                        &self.shadow_fallback_view
                    }
                } else {
                    &self.shadow_fallback_view
                };
                let environment =
                    self.device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("Canonical Scene host preview parameters"),
                            contents: bytemuck::bytes_of(&lab_data),
                            usage: wgpu::BufferUsages::UNIFORM,
                        });
                let lights = if number == 0 {
                    &self.zero_dynamic_lights_buffer
                } else {
                    &self.dynamic_lights_buffer
                };
                let refl_tex_view = if use_planar {
                    planar_view_for_main.as_ref().unwrap()
                } else {
                    &self.planar_fallback_view
                };
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Canonical Scene pass camera"),
                    layout: &self.camera_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: environment.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: lights.as_entire_binding(),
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
                    ],
                })
            })
            .collect();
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
            pass.set_bind_group(0, &cameras[number], &[]);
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
                        }
                        RenderMaterial::Original(m) => {
                            current_cull = (!m.two_sided).then_some(m.front_face);
                            pass.set_pipeline(&self.original_pipelines[&(m.into(), number != 0)]);
                            pass.set_bind_group(2, &draw.parameters, &[]);
                            pass.set_bind_group(3, &draw.lighting_material.group, &[]);
                            pass.set_vertex_buffer(1, draw.lighting_vertex.slice(..));
                        }
                    }
                    pass.set_bind_group(1, &draw.material.group, &[]);
                    pass.set_vertex_buffer(0, draw.vertex.slice(..));
                    pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..draw.count, 0, 0..1);
                }
            }
            if number == 1 {
                self.world_fx.draw(&mut pass, &cameras[1]);
            }
        }
        self.render_lab_precipitation(&mut encoder, view, &cameras[1], frame.viewport);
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
        });
        let disabled = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        assert_eq!(baseline, disabled);

        // Enabled: water surface below center must pick up bright red reflection from the above-plane quad.
        renderer.set_planar_reflection(PlanarReflectionConfig {
            enabled: true,
            plane_y: 0.0,
            ripple_strength: 0.0,
            scale_divisor: 2,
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
}
