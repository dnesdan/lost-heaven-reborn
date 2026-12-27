//! Dynamic world-space point/spot lights and Z-buffered 3D world FX quads.
use super::*;

pub const MAX_DYNAMIC_LIGHTS: usize = 8;
pub const MAX_WORLD_FX_QUADS: usize = 65_536;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DynamicLight {
    /// World-space position in renderer RH coordinates (`[x, y, -z]`).
    pub position: [f32; 3],
    /// Falloff radius in meters (`<= 0.0` disables this light).
    pub radius: f32,
    /// RGB tint in `[0.0, 4.0]`.
    pub color: [f32; 3],
    /// Scalar intensity in `[0.0, 8.0]`.
    pub intensity: f32,
    /// Normalized spot direction; ignored when `spot_outer_cos <= -1.0`.
    pub direction: [f32; 3],
    /// Cosine of inner full-brightness cone half-angle.
    pub spot_inner_cos: f32,
    /// Cosine of outer falloff cone half-angle (`-2.0` for omnidirectional point light).
    pub spot_outer_cos: f32,
}

fn sanitize_finite(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

impl DynamicLight {
    /// Construct an omnidirectional point light with finite-value sanitization.
    pub fn point(position: [f32; 3], radius: f32, color: [f32; 3], intensity: f32) -> Self {
        Self {
            position: position.map(sanitize_finite),
            radius: sanitize_finite(radius).max(0.0),
            color: color.map(|c| sanitize_finite(c).clamp(0.0, 4.0)),
            intensity: sanitize_finite(intensity).clamp(0.0, 8.0),
            direction: [0.0, -1.0, 0.0],
            spot_inner_cos: -2.0,
            spot_outer_cos: -2.0,
        }
    }

    /// Construct a directional spot light with finite-value sanitization.
    pub fn spot(
        position: [f32; 3],
        direction: [f32; 3],
        radius: f32,
        color: [f32; 3],
        intensity: f32,
        inner_deg: f32,
        outer_deg: f32,
    ) -> Self {
        let dir = Vec3::from_array(direction.map(sanitize_finite))
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        let inner = sanitize_finite(inner_deg).clamp(0.0, 179.9);
        let outer = sanitize_finite(outer_deg).clamp(inner + 0.05, 180.0);
        Self {
            position: position.map(sanitize_finite),
            radius: sanitize_finite(radius).max(0.0),
            color: color.map(|c| sanitize_finite(c).clamp(0.0, 4.0)),
            intensity: sanitize_finite(intensity).clamp(0.0, 8.0),
            direction: dir.to_array(),
            spot_inner_cos: inner.to_radians().cos(),
            spot_outer_cos: outer.to_radians().cos(),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.position.iter().any(|v| !v.is_finite())
            || !self.radius.is_finite()
            || self.color.iter().any(|v| !v.is_finite())
            || !self.intensity.is_finite()
            || self.direction.iter().any(|v| !v.is_finite())
            || !self.spot_inner_cos.is_finite()
            || !self.spot_outer_cos.is_finite()
        {
            return Err("Dynamic light contains nonfinite values".into());
        }
        Ok(())
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct GpuDynamicLight {
    pub pos_radius: [f32; 4],
    pub color_intensity: [f32; 4],
    pub dir_outer: [f32; 4],
    pub inner_pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct DynamicLightsUniform {
    pub count: [u32; 4],
    pub lights: [GpuDynamicLight; MAX_DYNAMIC_LIGHTS],
}

impl DynamicLightsUniform {
    pub(crate) fn from_slice(lights: &[DynamicLight]) -> Result<Self, String> {
        for light in lights {
            light.validate()?;
        }
        let mut uniform = Self::default();
        let mut count = 0usize;
        for light in lights {
            if count >= MAX_DYNAMIC_LIGHTS {
                break;
            }
            if light.radius <= 0.0 || light.intensity <= 0.0 {
                continue;
            }
            let dir = Vec3::from_array(light.direction)
                .try_normalize()
                .unwrap_or(Vec3::NEG_Z);
            let (spot_outer_cos, spot_inner_cos) = if light.spot_outer_cos > -1.0 {
                let outer = light.spot_outer_cos.clamp(-1.0, 0.9999);
                let inner = light.spot_inner_cos.clamp((outer + 1e-4).min(1.0), 1.0);
                (outer, inner)
            } else {
                (light.spot_outer_cos, light.spot_inner_cos)
            };
            uniform.lights[count] = GpuDynamicLight {
                pos_radius: [
                    light.position[0],
                    light.position[1],
                    light.position[2],
                    light.radius,
                ],
                color_intensity: [
                    light.color[0].clamp(0.0, 4.0),
                    light.color[1].clamp(0.0, 4.0),
                    light.color[2].clamp(0.0, 4.0),
                    light.intensity.clamp(0.0, 8.0),
                ],
                dir_outer: [dir.x, dir.y, dir.z, spot_outer_cos],
                inner_pad: [spot_inner_cos, 0.0, 0.0, 0.0],
            };
            count += 1;
        }
        uniform.count[0] = count as u32;
        Ok(uniform)
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WorldFxKind {
    #[default]
    Glow = 0,
    Flame = 1,
    Smoke = 2,
    MuzzleStar = 3,
    Tracer = 4,
    Solid = 5,
    Shadow = 6,
    GlassShard = 7,
    HeadlightCone = 8,
    Decal = 9,
    Lensflare = 10,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WorldFxBlend {
    #[default]
    Additive,
    Alpha,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldFxQuad {
    /// Four world-space corners in renderer RH space, CCW quad order `[bl, br, tr, tl]`.
    pub corners: [[f32; 3]; 4],
    /// RGBA tint and opacity.
    pub color: [f32; 4],
    pub kind: WorldFxKind,
    pub blend: WorldFxBlend,
    /// Animation or flicker phase in radians.
    pub phase: f32,
}

impl WorldFxQuad {
    fn validate(&self) -> Result<(), String> {
        if self.corners.iter().flatten().any(|v| !v.is_finite())
            || self.color.iter().any(|v| !v.is_finite())
            || !self.phase.is_finite()
        {
            return Err("World FX quad contains nonfinite values".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldFxBatch {
    pub quads: Vec<WorldFxQuad>,
}

impl WorldFxBatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.quads.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.quads.is_empty()
    }

    pub fn len(&self) -> usize {
        self.quads.len()
    }

    pub fn push(&mut self, quad: WorldFxQuad) {
        self.quads.push(quad);
    }

    /// Push a camera-aligned billboard quad centered at `center`.
    pub fn push_billboard(
        &mut self,
        center: [f32; 3],
        camera_right: [f32; 3],
        camera_up: [f32; 3],
        half_width: f32,
        half_height: f32,
        color: [f32; 4],
        kind: WorldFxKind,
        blend: WorldFxBlend,
        phase: f32,
    ) {
        if !half_width.is_finite()
            || !half_height.is_finite()
            || half_width <= 0.0
            || half_height <= 0.0
            || !phase.is_finite()
            || center.iter().any(|v| !v.is_finite())
            || camera_right.iter().any(|v| !v.is_finite())
            || camera_up.iter().any(|v| !v.is_finite())
            || color.iter().any(|v| !v.is_finite())
        {
            return;
        }
        let Some(right_dir) = Vec3::from_array(camera_right).try_normalize() else {
            return;
        };
        let Some(up_dir) = Vec3::from_array(camera_up).try_normalize() else {
            return;
        };
        let c = Vec3::from_array(center);
        let r = right_dir * half_width;
        let u = up_dir * half_height;
        self.quads.push(WorldFxQuad {
            corners: [
                (c - r - u).to_array(),
                (c + r - u).to_array(),
                (c + r + u).to_array(),
                (c - r + u).to_array(),
            ],
            color,
            kind,
            blend,
            phase,
        });
    }

    /// Push a ground-aligned 4-corner world quad centered at `center_rh`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_ground_quad(
        &mut self,
        center_rh: [f32; 3],
        tangent_x_rh: [f32; 3],
        tangent_z_rh: [f32; 3],
        half_x: f32,
        half_z: f32,
        color: [f32; 4],
        kind: WorldFxKind,
        blend: WorldFxBlend,
        phase: f32,
    ) {
        if !half_x.is_finite()
            || !half_z.is_finite()
            || half_x <= 0.0
            || half_z <= 0.0
            || !phase.is_finite()
            || center_rh.iter().any(|v| !v.is_finite())
            || tangent_x_rh.iter().any(|v| !v.is_finite())
            || tangent_z_rh.iter().any(|v| !v.is_finite())
            || color.iter().any(|v| !v.is_finite())
        {
            return;
        }
        let Some(tx) = Vec3::from_array(tangent_x_rh).try_normalize() else {
            return;
        };
        let Some(tz) = Vec3::from_array(tangent_z_rh).try_normalize() else {
            return;
        };
        let c = Vec3::from_array(center_rh);
        let dx = tx * half_x;
        let dz = tz * half_z;
        self.quads.push(WorldFxQuad {
            corners: [
                (c - dx - dz).to_array(),
                (c + dx - dz).to_array(),
                (c + dx + dz).to_array(),
                (c - dx + dz).to_array(),
            ],
            color,
            kind,
            blend,
            phase,
        });
    }

    /// Push a camera-facing 3D tracer ribbon from `start` to `end`.
    pub fn push_beam(
        &mut self,
        start: [f32; 3],
        end: [f32; 3],
        camera_eye: [f32; 3],
        half_width: f32,
        color: [f32; 4],
        blend: WorldFxBlend,
    ) {
        if !half_width.is_finite()
            || half_width <= 0.0
            || start.iter().any(|v| !v.is_finite())
            || end.iter().any(|v| !v.is_finite())
            || camera_eye.iter().any(|v| !v.is_finite())
            || color.iter().any(|v| !v.is_finite())
        {
            return;
        }
        let p0 = Vec3::from_array(start);
        let p1 = Vec3::from_array(end);
        let Some(axis) = (p1 - p0).try_normalize() else {
            return;
        };
        let mid = (p0 + p1) * 0.5;
        let to_eye = Vec3::from_array(camera_eye) - mid;
        let side_dir = axis
            .cross(to_eye)
            .try_normalize()
            .unwrap_or_else(|| axis.any_orthogonal_vector().normalize());
        let side = side_dir * half_width;
        self.quads.push(WorldFxQuad {
            corners: [
                (p0 - side).to_array(),
                (p1 - side).to_array(),
                (p1 + side).to_array(),
                (p0 + side).to_array(),
            ],
            color,
            kind: WorldFxKind::Tracer,
            blend,
            phase: 0.0,
        });
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct WorldFxVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub kind_phase: [f32; 2],
}

pub(crate) struct WorldFxGpu {
    ground_alpha_pipeline: wgpu::RenderPipeline,
    ground_additive_pipeline: wgpu::RenderPipeline,
    alpha_pipeline: wgpu::RenderPipeline,
    additive_pipeline: wgpu::RenderPipeline,
    vertex_buffer: Option<wgpu::Buffer>,
    vertex_capacity: usize,
    index_buffer: Option<wgpu::Buffer>,
    index_capacity: usize,
    shadow_indices: Range<u32>,
    ground_alpha_indices: Range<u32>,
    alpha_indices: Range<u32>,
    ground_additive_indices: Range<u32>,
    additive_indices: Range<u32>,
}

const GROUND_OVERLAY_DEPTH_BIAS: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: -128,
    slope_scale: -1.0,
    clamp: 0.0,
};

fn build_world_fx_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    camera_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> (
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
) {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("World FX pipeline layout"),
        bind_group_layouts: &[camera_layout],
        push_constant_ranges: &[],
    });
    let make_pipeline = |label, blend, bias| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vertex_world_fx"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<WorldFxVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x2,
                        2 => Float32x4,
                        3 => Float32x2
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fragment_world_fx"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: material::ORIGINAL_DEPTH_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias,
            }),
            multisample: wgpu::MultisampleState {
                count: sample_count,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        })
    };
    let additive_blend = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    };
    (
        make_pipeline(
            "World FX ground alpha pipeline",
            wgpu::BlendState::ALPHA_BLENDING,
            GROUND_OVERLAY_DEPTH_BIAS,
        ),
        make_pipeline(
            "World FX ground additive pipeline",
            additive_blend,
            GROUND_OVERLAY_DEPTH_BIAS,
        ),
        make_pipeline(
            "World FX alpha pipeline",
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::DepthBiasState::default(),
        ),
        make_pipeline(
            "World FX additive pipeline",
            additive_blend,
            wgpu::DepthBiasState::default(),
        ),
    )
}

impl WorldFxGpu {
    pub(crate) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        camera_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        let (ground_alpha_pipeline, ground_additive_pipeline, alpha_pipeline, additive_pipeline) =
            build_world_fx_pipelines(device, shader, camera_layout, format, sample_count);
        Self {
            ground_alpha_pipeline,
            ground_additive_pipeline,
            alpha_pipeline,
            additive_pipeline,
            vertex_buffer: None,
            vertex_capacity: 0,
            index_buffer: None,
            index_capacity: 0,
            shadow_indices: 0..0,
            ground_alpha_indices: 0..0,
            alpha_indices: 0..0,
            ground_additive_indices: 0..0,
            additive_indices: 0..0,
        }
    }

    pub(crate) fn rebuild_pipelines(
        &mut self,
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        camera_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) {
        let (ground_alpha_pipeline, ground_additive_pipeline, alpha_pipeline, additive_pipeline) =
            build_world_fx_pipelines(device, shader, camera_layout, format, sample_count);
        self.ground_alpha_pipeline = ground_alpha_pipeline;
        self.ground_additive_pipeline = ground_additive_pipeline;
        self.alpha_pipeline = alpha_pipeline;
        self.additive_pipeline = additive_pipeline;
    }

    pub(crate) fn clear(&mut self) {
        self.shadow_indices = 0..0;
        self.ground_alpha_indices = 0..0;
        self.alpha_indices = 0..0;
        self.ground_additive_indices = 0..0;
        self.additive_indices = 0..0;
    }

    pub(crate) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        batch: &WorldFxBatch,
    ) -> Result<(), String> {
        validate_world_fx_batch(batch)?;
        let quad_count = batch.quads.len();
        if quad_count == 0 {
            self.clear();
            return Ok(());
        }
        let total_vertices = quad_count
            .checked_mul(4)
            .ok_or_else(|| "World FX vertex count overflow".to_string())?;
        let total_indices = quad_count
            .checked_mul(6)
            .ok_or_else(|| "World FX index count overflow".to_string())?;
        u32::try_from(total_vertices).map_err(|_| "World FX vertex count exceeds u32")?;
        u32::try_from(total_indices).map_err(|_| "World FX index count exceeds u32")?;

        let mut vertices = Vec::with_capacity(total_vertices);
        let mut indices = Vec::with_capacity(total_indices);
        const UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

        let emit =
            |vertices: &mut Vec<WorldFxVertex>, indices: &mut Vec<u32>, quad: &WorldFxQuad| {
                let base = vertices.len() as u32;
                let kind_phase = [quad.kind as u32 as f32, quad.phase];
                for (position, uv) in quad.corners.into_iter().zip(UVS) {
                    vertices.push(WorldFxVertex {
                        position,
                        uv,
                        color: quad.color,
                        kind_phase,
                    });
                }
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            };

        let is_ground_overlay = |kind: WorldFxKind| {
            matches!(
                kind,
                WorldFxKind::Shadow | WorldFxKind::Decal | WorldFxKind::HeadlightCone
            )
        };

        // Draw order: Shadow -> Decal/GroundAlpha -> Alpha -> GroundAdditive(HeadlightCone) -> Additive(Lensflare/etc.).
        for quad in batch.quads.iter().filter(|q| q.kind == WorldFxKind::Shadow) {
            emit(&mut vertices, &mut indices, quad);
        }
        let shadow_end = indices.len() as u32;
        for quad in batch.quads.iter().filter(|q| {
            q.kind != WorldFxKind::Shadow
                && is_ground_overlay(q.kind)
                && q.blend == WorldFxBlend::Alpha
        }) {
            emit(&mut vertices, &mut indices, quad);
        }
        let ground_alpha_end = indices.len() as u32;

        for quad in batch
            .quads
            .iter()
            .filter(|q| !is_ground_overlay(q.kind) && q.blend == WorldFxBlend::Alpha)
        {
            emit(&mut vertices, &mut indices, quad);
        }
        let alpha_end = indices.len() as u32;

        for quad in batch.quads.iter().filter(|q| {
            q.kind != WorldFxKind::Shadow
                && is_ground_overlay(q.kind)
                && q.blend == WorldFxBlend::Additive
        }) {
            emit(&mut vertices, &mut indices, quad);
        }
        let ground_additive_end = indices.len() as u32;

        for quad in batch
            .quads
            .iter()
            .filter(|q| !is_ground_overlay(q.kind) && q.blend == WorldFxBlend::Additive)
        {
            emit(&mut vertices, &mut indices, quad);
        }
        let additive_end = indices.len() as u32;

        if self.vertex_capacity < vertices.len() {
            let capacity = vertices.len().next_power_of_two().max(64);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("World FX vertices"),
                size: (capacity * std::mem::size_of::<WorldFxVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vertex_buffer = Some(buffer);
            self.vertex_capacity = capacity;
        }
        if self.index_capacity < indices.len() {
            let capacity = indices.len().next_power_of_two().max(96);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("World FX indices"),
                size: (capacity * std::mem::size_of::<u32>()) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.index_buffer = Some(buffer);
            self.index_capacity = capacity;
        }
        if let Some(vb) = &self.vertex_buffer {
            queue.write_buffer(vb, 0, bytemuck::cast_slice(&vertices));
        }
        if let Some(ib) = &self.index_buffer {
            queue.write_buffer(ib, 0, bytemuck::cast_slice(&indices));
        }
        self.shadow_indices = 0..shadow_end;
        self.ground_alpha_indices = shadow_end..ground_alpha_end;
        self.alpha_indices = ground_alpha_end..alpha_end;
        self.ground_additive_indices = alpha_end..ground_additive_end;
        self.additive_indices = ground_additive_end..additive_end;
        Ok(())
    }

    pub(crate) fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        camera_group: &'a wgpu::BindGroup,
    ) {
        if self.shadow_indices.is_empty()
            && self.ground_alpha_indices.is_empty()
            && self.alpha_indices.is_empty()
            && self.ground_additive_indices.is_empty()
            && self.additive_indices.is_empty()
        {
            return;
        }
        let (Some(vb), Some(ib)) = (&self.vertex_buffer, &self.index_buffer) else {
            return;
        };
        pass.set_bind_group(0, camera_group, &[]);
        pass.set_vertex_buffer(0, vb.slice(..));
        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
        if !self.shadow_indices.is_empty() {
            pass.set_pipeline(&self.ground_alpha_pipeline);
            pass.draw_indexed(self.shadow_indices.clone(), 0, 0..1);
        }
        if !self.ground_alpha_indices.is_empty() {
            pass.set_pipeline(&self.ground_alpha_pipeline);
            pass.draw_indexed(self.ground_alpha_indices.clone(), 0, 0..1);
        }
        if !self.alpha_indices.is_empty() {
            pass.set_pipeline(&self.alpha_pipeline);
            pass.draw_indexed(self.alpha_indices.clone(), 0, 0..1);
        }
        if !self.ground_additive_indices.is_empty() {
            pass.set_pipeline(&self.ground_additive_pipeline);
            pass.draw_indexed(self.ground_additive_indices.clone(), 0, 0..1);
        }
        if !self.additive_indices.is_empty() {
            pass.set_pipeline(&self.additive_pipeline);
            pass.draw_indexed(self.additive_indices.clone(), 0, 0..1);
        }
    }
}

fn validate_world_fx_batch(batch: &WorldFxBatch) -> Result<(), String> {
    if batch.quads.len() > MAX_WORLD_FX_QUADS {
        return Err(format!(
            "World FX quad count {} exceeds maximum {MAX_WORLD_FX_QUADS}",
            batch.quads.len()
        ));
    }
    for quad in &batch.quads {
        quad.validate()?;
    }
    Ok(())
}

impl Renderer {
    /// Update up to `MAX_DYNAMIC_LIGHTS` active world-space point/spot lights.
    /// Rejects nonfinite inputs without mutating current GPU light state.
    pub fn set_dynamic_lights(&mut self, lights: &[DynamicLight]) -> Result<(), String> {
        let uniform = DynamicLightsUniform::from_slice(lights)?;
        self.queue
            .write_buffer(&self.dynamic_lights_buffer, 0, bytemuck::bytes_of(&uniform));
        Ok(())
    }

    /// Clear all active dynamic lights so scene shading runs untouched.
    pub fn clear_dynamic_lights(&mut self) {
        let uniform = DynamicLightsUniform::default();
        self.queue
            .write_buffer(&self.dynamic_lights_buffer, 0, bytemuck::bytes_of(&uniform));
    }

    /// Upload a batch of Z-buffered 3D world FX quads (billboards, beams, fire, smoke).
    /// Rejects nonfinite inputs without mutating current GPU FX state.
    pub fn set_world_fx(&mut self, batch: &WorldFxBatch) -> Result<(), String> {
        self.world_fx.upload(&self.device, &self.queue, batch)
    }

    /// Clear all queued 3D world FX quads.
    pub fn clear_world_fx(&mut self) {
        self.world_fx.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_light_constructors_sanitize_and_pack_uniform_layout() {
        assert_eq!(std::mem::size_of::<GpuDynamicLight>(), 64);
        assert_eq!(std::mem::size_of::<DynamicLightsUniform>(), 16 + 8 * 64);

        let point = DynamicLight::point([1.0, f32::NAN, -3.0], -5.0, [5.0, -1.0, 0.5], 12.0);
        assert_eq!(point.position, [1.0, 0.0, -3.0]);
        assert_eq!(point.radius, 0.0);
        assert_eq!(point.color, [4.0, 0.0, 0.5]);
        assert_eq!(point.intensity, 8.0);
        assert!(point.spot_outer_cos <= -1.0);

        let spot = DynamicLight::spot(
            [0.0, 2.0, 4.0],
            [0.0, 0.0, 0.0],
            15.0,
            [1.0, 0.9, 0.8],
            2.5,
            25.0,
            10.0,
        );
        assert_eq!(spot.direction, [0.0, 0.0, -1.0]);
        assert!(spot.spot_outer_cos > -1.0);
        assert!(spot.spot_inner_cos > spot.spot_outer_cos);

        // Nonfinite manual struct is rejected.
        let mut bad = DynamicLight::point([0.0; 3], 5.0, [1.0; 3], 1.0);
        bad.position[1] = f32::INFINITY;
        assert!(DynamicLightsUniform::from_slice(&[bad]).is_err());

        // Disabled lights are skipped and more than MAX_DYNAMIC_LIGHTS truncate to 8.
        let mut list = vec![DynamicLight::default()];
        for i in 0..12 {
            list.push(DynamicLight::point(
                [i as f32, 0.0, 0.0],
                4.0,
                [1.0; 3],
                1.0,
            ));
        }
        let uniform = DynamicLightsUniform::from_slice(&list).unwrap();
        assert_eq!(uniform.count[0], MAX_DYNAMIC_LIGHTS as u32);
        assert_eq!(uniform.lights[0].pos_radius[0], 0.0);
        assert_eq!(uniform.lights[7].pos_radius[0], 7.0);

        // Extreme or inverted spot cosines are clamped cleanly to avoid shader UB.
        let extreme_spot = DynamicLight {
            position: [0.0, 1.0, 0.0],
            radius: 10.0,
            color: [1.0; 3],
            intensity: 2.0,
            direction: [0.0, -1.0, 0.0],
            spot_outer_cos: 5.0,
            spot_inner_cos: -0.5,
        };
        let uniform = DynamicLightsUniform::from_slice(&[extreme_spot]).unwrap();
        assert_eq!(uniform.lights[0].dir_outer[3], 0.9999);
        assert_eq!(uniform.lights[0].inner_pad[0], 1.0);
        assert!(uniform.lights[0].inner_pad[0] > uniform.lights[0].dir_outer[3]);
    }

    #[test]
    fn world_fx_batch_builds_billboards_beams_and_validates() {
        let mut batch = WorldFxBatch::new();
        assert!(batch.is_empty());

        batch.push_billboard(
            [1.0, 2.0, 3.0],
            [2.0, 0.0, 0.0],
            [0.0, 3.0, 0.0],
            0.5,
            1.0,
            [1.0, 0.5, 0.2, 0.9],
            WorldFxKind::Flame,
            WorldFxBlend::Additive,
            1.25,
        );
        assert_eq!(batch.len(), 1);
        let q = batch.quads[0];
        assert_eq!(q.corners[0], [0.5, 1.0, 3.0]);
        assert_eq!(q.corners[1], [1.5, 1.0, 3.0]);
        assert_eq!(q.corners[2], [1.5, 3.0, 3.0]);
        assert_eq!(q.corners[3], [0.5, 3.0, 3.0]);
        assert_eq!(q.kind, WorldFxKind::Flame);

        batch.push_beam(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, -4.0],
            [0.0, 2.0, 0.0],
            0.1,
            [1.0, 0.9, 0.5, 1.0],
            WorldFxBlend::Additive,
        );
        assert_eq!(batch.len(), 2);
        let beam = batch.quads[1];
        assert_eq!(beam.kind, WorldFxKind::Tracer);
        // Side vector should be along +/-X with half_width 0.1.
        assert!((beam.corners[0][0].abs() - 0.1).abs() < 1e-5);
        assert!((beam.corners[3][0] + beam.corners[0][0]).abs() < 1e-5);

        // Degenerate billboards/beams are ignored safely.
        batch.push_billboard(
            [0.0; 3],
            [0.0; 3],
            [0.0, 1.0, 0.0],
            1.0,
            1.0,
            [1.0; 4],
            WorldFxKind::Glow,
            WorldFxBlend::Additive,
            0.0,
        );
        batch.push_beam(
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 5.0],
            0.1,
            [1.0; 4],
            WorldFxBlend::Additive,
        );
        assert_eq!(batch.len(), 2);

        batch.clear();
        assert!(batch.is_empty());

        let oversized = WorldFxBatch {
            quads: vec![WorldFxQuad::default(); MAX_WORLD_FX_QUADS + 1],
        };
        assert!(validate_world_fx_batch(&oversized).is_err());
    }

    #[test]
    fn world_fx_ground_quad_and_new_kinds_validate_and_layout_corners() {
        assert_eq!(WorldFxKind::Shadow as u32, 6);
        assert_eq!(WorldFxKind::GlassShard as u32, 7);
        assert_eq!(WorldFxKind::HeadlightCone as u32, 8);
        assert_eq!(WorldFxKind::Decal as u32, 9);
        assert_eq!(WorldFxKind::Lensflare as u32, 10);

        let mut batch = WorldFxBatch::new();
        batch.push_ground_quad(
            [2.0, 0.05, -3.0],
            [3.0, 0.0, 0.0],
            [0.0, 0.0, -4.0],
            1.5,
            2.5,
            [0.0, 0.0, 0.0, 0.7],
            WorldFxKind::Shadow,
            WorldFxBlend::Alpha,
            1.0,
        );
        assert_eq!(batch.len(), 1);
        let q = batch.quads[0];
        assert_eq!(q.kind, WorldFxKind::Shadow);
        assert_eq!(q.blend, WorldFxBlend::Alpha);
        assert_eq!(q.phase, 1.0);
        // Normalized tangents: tx = (1, 0, 0), tz = (0, 0, -1).
        assert_eq!(q.corners[0], [0.5, 0.05, -0.5]);
        assert_eq!(q.corners[1], [3.5, 0.05, -0.5]);
        assert_eq!(q.corners[2], [3.5, 0.05, -5.5]);
        assert_eq!(q.corners[3], [0.5, 0.05, -5.5]);

        // Reject degenerate or nonfinite inputs without mutating batch.
        batch.push_ground_quad(
            [0.0, f32::NAN, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            1.0,
            1.0,
            [0.0; 4],
            WorldFxKind::Shadow,
            WorldFxBlend::Alpha,
            0.0,
        );
        batch.push_ground_quad(
            [0.0; 3],
            [0.0; 3],
            [0.0, 0.0, 1.0],
            1.0,
            1.0,
            [0.0; 4],
            WorldFxKind::Shadow,
            WorldFxBlend::Alpha,
            0.0,
        );
        batch.push_ground_quad(
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            0.0,
            1.0,
            [0.0; 4],
            WorldFxKind::Shadow,
            WorldFxBlend::Alpha,
            0.0,
        );
        batch.push_ground_quad(
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            1.0,
            -0.5,
            [0.0; 4],
            WorldFxKind::GlassShard,
            WorldFxBlend::Alpha,
            f32::INFINITY,
        );
        assert_eq!(batch.len(), 1);
    }
}

#[cfg(test)]
mod gpu_tests {
    use super::*;

    fn quad_at_z(rgba: [u8; 4], half_extent: f32, z: f32) -> Mesh {
        Mesh {
            vertices: [
                ([-half_extent, -half_extent, z], [0.0, 1.0]),
                ([half_extent, -half_extent, z], [1.0, 1.0]),
                ([half_extent, half_extent, z], [1.0, 0.0]),
                ([-half_extent, half_extent, z], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: rgba.to_vec(),
                repeat: [false; 2],
            })),
            material: RenderMaterial::Original(OriginalMaterial {
                color: [1.0; 4],
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                visual_z_bias: false,
                sort_center: [0.0, 0.0, z],
            }),
        }
    }

    fn test_camera() -> Camera {
        Camera {
            eye: Vec3::new(0.0, 0.0, 4.0),
            target: Vec3::new(0.0, 0.0, -1.0),
            up: Vec3::Y,
            near: 0.1,
            far: 100.0,
            vertical_fov_radians: 60f32.to_radians(),
        }
    }

    fn make_renderer(scene: &Scene, format: wgpu::TextureFormat) -> Renderer {
        let adapter = pollster::block_on(instance().request_adapter(&Default::default()))
            .expect("World FX GPU test requires a graphics adapter");
        pollster::block_on(Renderer::with_adapter(&adapter, scene, format, false)).unwrap()
    }

    fn scene_frame(camera: &Camera, draws: Vec<usize>, backdrop: Vec<usize>) -> SceneRenderFrame {
        let vp = camera.matrix(1.0);
        SceneRenderFrame {
            viewport: [0, 0, 64, 64],
            initial_cull: None,
            backdrop: SceneRenderPass {
                view_projection: vp,
                draws: backdrop,
            },
            main: SceneRenderPass {
                view_projection: vp,
                draws,
            },
            near: SceneRenderPass {
                view_projection: vp,
                draws: vec![],
            },
        }
    }

    fn pixel_at(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let idx = (y * width + x) * 4;
        rgba[idx..idx + 4].try_into().unwrap()
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn dynamic_point_and_spot_lights_brighten_dark_quad_and_respect_spot_cone() {
        let scene = Scene {
            meshes: vec![quad_at_z([20, 20, 20, 255], 4.0, -1.0)],
        };
        let cam = test_camera();
        let frame = scene_frame(&cam, vec![0], vec![]);

        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = make_renderer(&scene, format);
            let baseline = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let base_center = pixel_at(&baseline, 64, 32, 32);
            assert!(
                base_center[0].abs_diff(20) <= 2 && base_center[1].abs_diff(20) <= 2,
                "unexpected baseline {base_center:?}"
            );

            // Point light near center of the quad brightens it strongly with warm orange light.
            let point = DynamicLight::point([0.0, 0.0, 0.5], 6.0, [1.0, 0.6, 0.2], 3.0);
            renderer.set_dynamic_lights(&[point]).unwrap();
            let lit_point = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let point_center = pixel_at(&lit_point, 64, 32, 32);
            assert!(
                point_center[0] > base_center[0] + 60
                    && point_center[1] > base_center[1] + 30
                    && point_center[0] > point_center[2] + 30,
                "point light did not brighten quad as expected ({format:?}): base={base_center:?}, lit={point_center:?}"
            );

            // Narrow spot light aimed straight at center (0, 0, -1): center bright, edge dark.
            let spot = DynamicLight::spot(
                [0.0, 0.0, 1.0],
                [0.0, 0.0, -1.0],
                10.0,
                [1.0, 1.0, 0.9],
                3.5,
                10.0,
                18.0,
            );
            renderer.set_dynamic_lights(&[spot]).unwrap();
            let lit_spot = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let spot_center = pixel_at(&lit_spot, 64, 32, 32);
            let spot_edge = pixel_at(&lit_spot, 64, 4, 32);
            assert!(
                spot_center[0] > base_center[0] + 70,
                "spot light center not bright ({format:?}): base={base_center:?}, center={spot_center:?}"
            );
            assert!(
                spot_edge[0].abs_diff(base_center[0]) <= 2
                    && spot_edge[1].abs_diff(base_center[1]) <= 2
                    && spot_edge[2].abs_diff(base_center[2]) <= 2,
                "spot light leaked outside outer cone ({format:?}): base={base_center:?}, edge={spot_edge:?}"
            );

            // Backdrop pass must NOT receive dynamic lights even when active lights are bound.
            let backdrop_frame = scene_frame(&cam, vec![], vec![0]);
            let backdrop_lit = renderer
                .readback_scene_frame(64, 64, &backdrop_frame)
                .unwrap();
            assert_eq!(pixel_at(&backdrop_lit, 64, 32, 32), base_center);
        }
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn world_fx_quads_respect_scene_depth_occlusion_behind_and_in_front_of_wall() {
        let scene = Scene {
            meshes: vec![quad_at_z([20, 40, 180, 255], 4.0, 0.0)],
        };
        let cam = test_camera();
        let frame = scene_frame(&cam, vec![0], vec![]);

        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = make_renderer(&scene, format);
            let wall_only = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let wall_center = pixel_at(&wall_only, 64, 32, 32);
            assert!(
                wall_center[0].abs_diff(20) <= 2 && wall_center[2].abs_diff(180) <= 2,
                "unexpected wall pixel {wall_center:?}"
            );

            // FX billboard BEHIND the opaque wall (z = -1.5 < wall z = 0.0): must be occluded!
            let mut behind = WorldFxBatch::new();
            behind.push_billboard(
                [0.0, 0.0, -1.5],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.5,
                1.5,
                [1.0, 0.5, 0.0, 1.0],
                WorldFxKind::Glow,
                WorldFxBlend::Additive,
                0.0,
            );
            behind.push_billboard(
                [0.0, 0.0, -1.2],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.5,
                1.5,
                [0.0, 1.0, 0.0, 1.0],
                WorldFxKind::Solid,
                WorldFxBlend::Alpha,
                0.0,
            );
            renderer.set_world_fx(&behind).unwrap();
            let occluded = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            assert_eq!(
                occluded, wall_only,
                "FX behind opaque wall should be completely occluded ({format:?})"
            );

            // FX billboard IN FRONT of the wall (z = +1.0 > wall z = 0.0): visibly drawn!
            let mut in_front = WorldFxBatch::new();
            in_front.push_billboard(
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.0,
                1.0,
                [1.0, 0.45, 0.05, 1.0],
                WorldFxKind::Glow,
                WorldFxBlend::Additive,
                0.0,
            );
            renderer.set_world_fx(&in_front).unwrap();
            let visible = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let fx_center = pixel_at(&visible, 64, 32, 32);
            assert!(
                fx_center[0] > wall_center[0] + 150 && fx_center[1] > wall_center[1] + 100,
                "FX in front of wall not visibly drawn ({format:?}): wall={wall_center:?}, fx={fx_center:?}"
            );

            // Alpha-blended Solid FX in front also draws cleanly over the wall.
            let mut solid_front = WorldFxBatch::new();
            solid_front.push_billboard(
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.0,
                1.0,
                [0.9, 0.1, 0.1, 1.0],
                WorldFxKind::Solid,
                WorldFxBlend::Alpha,
                0.0,
            );
            renderer.set_world_fx(&solid_front).unwrap();
            let solid_px = pixel_at(
                &renderer.readback_scene_frame(64, 64, &frame).unwrap(),
                64,
                32,
                32,
            );
            assert!(
                solid_px[0] > 180 && solid_px[2] < 80,
                "Alpha Solid FX in front of wall failed ({format:?}): {solid_px:?}"
            );

            // Also verify direct `readback` path respects depth occlusion.
            let direct_wall = {
                renderer.clear_world_fx();
                renderer.readback(64, 64, &cam).unwrap()
            };
            renderer.set_world_fx(&behind).unwrap();
            assert_eq!(renderer.readback(64, 64, &cam).unwrap(), direct_wall);
            renderer.set_world_fx(&in_front).unwrap();
            assert_ne!(renderer.readback(64, 64, &cam).unwrap(), direct_wall);
        }
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn empty_dynamic_lights_and_world_fx_leave_rendering_bit_identical() {
        let scene = Scene {
            meshes: vec![quad_at_z([96, 128, 64, 255], 2.0, -1.0)],
        };
        let cam = test_camera();
        let frame = scene_frame(&cam, vec![0], vec![]);

        let mut renderer = make_renderer(&scene, wgpu::TextureFormat::Rgba8Unorm);
        let initial_frame = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        let initial_direct = renderer.readback(64, 64, &cam).unwrap();

        renderer.set_dynamic_lights(&[]).unwrap();
        renderer.set_world_fx(&WorldFxBatch::default()).unwrap();
        assert_eq!(
            renderer.readback_scene_frame(64, 64, &frame).unwrap(),
            initial_frame
        );
        assert_eq!(renderer.readback(64, 64, &cam).unwrap(), initial_direct);

        // Exercise all FX kinds + active light, then clear and confirm exact restoration.
        let mut all_fx = WorldFxBatch::new();
        for (i, kind) in [
            WorldFxKind::Glow,
            WorldFxKind::Flame,
            WorldFxKind::Smoke,
            WorldFxKind::MuzzleStar,
            WorldFxKind::Tracer,
            WorldFxKind::Solid,
            WorldFxKind::Shadow,
            WorldFxKind::GlassShard,
        ]
        .into_iter()
        .enumerate()
        {
            all_fx.push_billboard(
                [(i as f32 - 3.5) * 0.35, 0.0, 0.5],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                0.3,
                0.3,
                [1.0, 0.7, 0.3, 0.9],
                kind,
                if matches!(
                    kind,
                    WorldFxKind::Smoke
                        | WorldFxKind::Solid
                        | WorldFxKind::Shadow
                        | WorldFxKind::GlassShard
                ) {
                    WorldFxBlend::Alpha
                } else {
                    WorldFxBlend::Additive
                },
                0.7,
            );
        }
        renderer
            .set_dynamic_lights(&[DynamicLight::point([0.0, 0.0, 1.0], 5.0, [1.0; 3], 2.0)])
            .unwrap();
        renderer.set_world_fx(&all_fx).unwrap();
        assert_ne!(
            renderer.readback_scene_frame(64, 64, &frame).unwrap(),
            initial_frame
        );

        // Invalid updates must not corrupt existing active state.
        let mut bad_fx = WorldFxBatch::new();
        bad_fx.push(WorldFxQuad {
            phase: f32::NAN,
            ..Default::default()
        });
        assert!(renderer.set_world_fx(&bad_fx).is_err());

        renderer.set_dynamic_lights(&[]).unwrap();
        renderer.clear_world_fx();
        assert_eq!(
            renderer.readback_scene_frame(64, 64, &frame).unwrap(),
            initial_frame
        );
        assert_eq!(renderer.readback(64, 64, &cam).unwrap(), initial_direct);
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn shadow_darkens_floor_and_draws_before_non_shadow_alpha_and_additive_fx() {
        let scene = Scene {
            meshes: vec![quad_at_z([210, 210, 210, 255], 4.0, 0.0)],
        };
        let cam = test_camera();
        let frame = scene_frame(&cam, vec![0], vec![]);

        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = make_renderer(&scene, format);
            let floor_only = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let floor_px = pixel_at(&floor_only, 64, 32, 32);
            assert!(
                floor_px[0].abs_diff(210) <= 2,
                "unexpected floor pixel ({format:?}): {floor_px:?}"
            );

            // Human elliptical ground contact shadow (phase < 0.5) darkens the light floor.
            let mut human_shadow = WorldFxBatch::new();
            human_shadow.push_ground_quad(
                [0.0, 0.0, 0.2],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.5,
                1.5,
                [0.0, 0.0, 0.0, 0.75],
                WorldFxKind::Shadow,
                WorldFxBlend::Alpha,
                0.0,
            );
            renderer.set_world_fx(&human_shadow).unwrap();
            let human_img = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let human_center = pixel_at(&human_img, 64, 32, 32);
            let human_corner = pixel_at(&human_img, 64, 4, 4);
            assert!(
                human_center[0] < floor_px[0] - 80,
                "human shadow did not darken floor ({format:?}): floor={floor_px:?}, shadow={human_center:?}"
            );
            assert_eq!(
                human_corner, floor_px,
                "shadow leaked outside quad bounds ({format:?})"
            );

            // Vehicle rounded-rectangle ground contact shadow (phase >= 0.5) darkens broadly inside footprint.
            let mut vehicle_shadow = WorldFxBatch::new();
            vehicle_shadow.push_ground_quad(
                [0.0, 0.0, 0.2],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.5,
                1.5,
                [0.0, 0.0, 0.0, 0.75],
                WorldFxKind::Shadow,
                WorldFxBlend::Alpha,
                1.0,
            );
            renderer.set_world_fx(&vehicle_shadow).unwrap();
            let vehicle_img = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let vehicle_center = pixel_at(&vehicle_img, 64, 32, 32);
            let vehicle_mid = pixel_at(&vehicle_img, 64, 32, 22);
            assert!(
                vehicle_center[0] < floor_px[0] - 80 && vehicle_mid[0] < floor_px[0] - 70,
                "vehicle shadow did not darken rounded-rect footprint ({format:?}): center={vehicle_center:?}, mid={vehicle_mid:?}"
            );

            // Even when Shadow is pushed AFTER non-shadow Alpha and Additive quads,
            // WorldFxGpu partitions Shadow first so it never darkens foreground FX!
            let mut layered = WorldFxBatch::new();
            layered.push_billboard(
                [0.0, 0.0, 0.6],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.0,
                1.0,
                [0.1, 0.9, 0.1, 1.0],
                WorldFxKind::Solid,
                WorldFxBlend::Alpha,
                0.0,
            );
            layered.push_billboard(
                [0.0, 0.0, 0.8],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.0,
                1.0,
                [1.0, 0.45, 0.05, 0.95],
                WorldFxKind::Glow,
                WorldFxBlend::Additive,
                0.0,
            );
            layered.push_ground_quad(
                [0.0, 0.0, 0.2],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.8,
                1.8,
                [0.0, 0.0, 0.0, 0.85],
                WorldFxKind::Shadow,
                WorldFxBlend::Alpha,
                1.0,
            );
            renderer.set_world_fx(&layered).unwrap();
            assert_eq!(renderer.world_fx.shadow_indices, 0..6);
            assert_eq!(renderer.world_fx.alpha_indices, 6..12);
            assert_eq!(renderer.world_fx.additive_indices, 12..18);

            let layered_img = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let layered_center = pixel_at(&layered_img, 64, 32, 32);
            // Foreground Solid green + Glow orange-yellow must remain bright, not darkened by Shadow.
            assert!(
                layered_center[0] > 180 && layered_center[1] > 220,
                "shadow darkened foreground FX ({format:?}): center={layered_center:?}"
            );

            // Also verify Flame + Shadow (Shadow pushed after Flame) leaves Flame bright.
            let mut flame_and_shadow = WorldFxBatch::new();
            flame_and_shadow.push_billboard(
                [0.0, 0.0, 0.5],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.4,
                1.4,
                [1.0, 0.55, 0.1, 1.0],
                WorldFxKind::Flame,
                WorldFxBlend::Additive,
                0.5,
            );
            flame_and_shadow.push_ground_quad(
                [0.0, 0.0, 0.2],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.8,
                1.8,
                [0.0, 0.0, 0.0, 0.85],
                WorldFxKind::Shadow,
                WorldFxBlend::Alpha,
                1.0,
            );
            renderer.set_world_fx(&flame_and_shadow).unwrap();
            let flame_img = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let flame_center = pixel_at(&flame_img, 64, 32, 32);
            assert!(
                flame_center[0] > 200 && flame_center[1] > 150,
                "shadow darkened foreground Flame ({format:?}): center={flame_center:?}"
            );
        }
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn glass_shard_renders_sharp_bright_shards_across_rotations_without_nan() {
        let scene = Scene {
            meshes: vec![quad_at_z([12, 16, 24, 255], 4.0, 0.0)],
        };
        let cam = test_camera();
        let frame = scene_frame(&cam, vec![0], vec![]);

        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = make_renderer(&scene, format);
            let bg_only = renderer.readback_scene_frame(64, 64, &frame).unwrap();
            let bg_px = pixel_at(&bg_only, 64, 32, 32);

            for phase in [0.0f32, 0.7, 1.9, 3.4, 5.1] {
                let mut shards = WorldFxBatch::new();
                shards.push_billboard(
                    [0.0, 0.0, 0.5],
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    1.2,
                    1.2,
                    [0.72, 0.90, 1.0, 0.92],
                    WorldFxKind::GlassShard,
                    WorldFxBlend::Alpha,
                    phase,
                );
                renderer.set_world_fx(&shards).unwrap();
                let img = renderer.readback_scene_frame(64, 64, &frame).unwrap();
                let center = pixel_at(&img, 64, 32, 32);
                let corner = pixel_at(&img, 64, 4, 4);
                assert!(
                    center[2] > 170 && center[1] > 150 && center[2] >= center[0],
                    "glass shard center not icy cyan-white ({format:?}, phase={phase}): {center:?}"
                );
                assert_eq!(
                    corner, bg_px,
                    "glass shard leaked outside sharp polygon ({format:?}, phase={phase})"
                );
            }
        }
    }
}
