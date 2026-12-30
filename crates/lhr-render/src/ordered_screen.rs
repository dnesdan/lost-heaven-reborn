use super::{material, upload_meshes, write_capture, AlphaMode, Draw, Mesh, Renderer, Texture};
use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, Weak};
use wgpu::util::DeviceExt;

const SHADER: &str = r#"
@group(0) @binding(0) var<uniform> projection: mat4x4<f32>;
@group(1) @binding(0) var color_texture: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
struct MaterialParameters { color: vec4<f32>, unused: vec4<f32>, unused_reflection: vec4<f32> };
@group(2) @binding(0) var<uniform> material: MaterialParameters;
struct Output {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex fn vertex(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>) -> Output {
    var output: Output;
    output.position = projection * vec4<f32>(position.xy, 0.0, 1.0);
    output.uv = uv;
    return output;
}
fn decode_srgb(rgb: vec3<f32>) -> vec3<f32> {
    return select(rgb / 12.92, pow((rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), rgb > vec3<f32>(0.04045));
}
fn sampled_color(input: Output) -> vec4<f32> {
    return textureSample(color_texture, color_sampler, input.uv);
}
fn target_srgb(color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(decode_srgb(color.rgb), color.a);
}
@fragment fn fragment(input: Output) -> @location(0) vec4<f32> {
    return sampled_color(input) * material.color;
}
@fragment fn fragment_srgb_target(input: Output) -> @location(0) vec4<f32> {
    return target_srgb(sampled_color(input) * material.color);
}
"#;

pub(super) fn pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    camera_layout: &wgpu::BindGroupLayout,
    texture_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ordered screen batches"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Ordered screen batches"),
        bind_group_layouts: &[camera_layout, texture_layout, material_layout],
        push_constant_ranges: &[],
    });
    let fragment = if format.is_srgb() {
        "fragment_srgb_target"
    } else {
        "fragment"
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Ordered screen batches: alpha blend, no depth or cull"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<super::Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(fragment),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: material::blend(AlphaMode::Blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

pub(super) fn raw_texture_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    texture: &wgpu::Texture,
    linear: bool,
    repeat: [bool; 2],
) -> Option<wgpu::BindGroup> {
    if !texture.format().is_srgb() {
        return None;
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("Ordered screen raw UNORM view"),
        format: Some(texture.format().remove_srgb_suffix()),
        base_mip_level: 0,
        mip_level_count: Some(1),
        ..Default::default()
    });
    let filter = if linear {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    };
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Ordered screen raw texture sampler"),
        mag_filter: filter,
        min_filter: filter,
        address_mode_u: if repeat[0] {
            wgpu::AddressMode::Repeat
        } else {
            wgpu::AddressMode::ClampToEdge
        },
        address_mode_v: if repeat[1] {
            wgpu::AddressMode::Repeat
        } else {
            wgpu::AddressMode::ClampToEdge
        },
        ..Default::default()
    });
    Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Ordered screen raw texture binding"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    }))
}

fn projection(width: u32, height: u32, canvas: [f32; 2]) -> Result<Mat4, String> {
    if width == 0
        || height == 0
        || canvas
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.)
    {
        return Err("Ordered screen viewport or canvas is invalid".into());
    }
    let projection = Mat4::orthographic_rh(0., canvas[0], canvas[1], 0., -1., 1.);
    if !projection.is_finite() {
        return Err("Ordered screen canvas projection is nonfinite".into());
    }
    Ok(projection)
}

/// A temporary ordered draw list on the existing renderer and material cache.
/// Uploads do not replace scene meshes or reset any scene/overlay state.
pub struct OrderedScreenBatch<'renderer> {
    renderer: &'renderer Renderer,
    draws: Vec<Draw>,
    sources: Vec<Arc<Texture>>,
}

impl OrderedScreenBatch<'_> {
    /// Append one mesh, validating it at the point the caller emits it.
    pub fn push(&mut self, mut mesh: Mesh) -> Result<(), String> {
        if mesh.texture.is_none()
            && matches!(mesh.material, super::RenderMaterial::OriginalNull { .. })
        {
            // The screen shader multiplies the sample by the per-draw diffuse RGBA.
            // A unit sample preserves that RGBA when the menu binds no texture.
            static UNIT_SAMPLE: std::sync::LazyLock<Arc<Texture>> =
                std::sync::LazyLock::new(|| {
                    Arc::new(Texture {
                        width: 1,
                        height: 1,
                        rgba: vec![255; 4],
                        repeat: [false; 2],
                    })
                });
            mesh.texture = Some(Arc::clone(&UNIT_SAMPLE));
        }
        let renderer = self.renderer;
        self.draws.extend(upload_meshes(
            &renderer.device,
            &renderer.queue,
            &renderer.texture_layout,
            &renderer.material_layout,
            &renderer.default_env_view,
            &renderer.default_env_sampler,
            renderer.linear,
            renderer.anisotropy_clamp,
            false,
            std::slice::from_ref(&mesh),
            &mut renderer.materials.borrow_mut(),
        )?);
        self.sources.extend(mesh.texture);
        Ok(())
    }

    /// Encode the full target in pixel coordinates without submitting it.
    /// The target must belong to this renderer's device.
    pub fn encode(&self, target: &wgpu::Texture) -> Result<wgpu::CommandEncoder, String> {
        self.validate_target(target)?;
        let width = target.width();
        let height = target.height();
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer.encode_ordered_draws(
            &view,
            width,
            height,
            [width as f32, height as f32],
            &self.draws,
        )
    }

    /// Composite the ordered draws onto an existing target without clearing (`LoadOp::Load`).
    pub fn encode_over(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
    ) -> Result<(), String> {
        self.validate_target(target)?;
        let width = target.width();
        let height = target.height();
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        self.encode_over_view(encoder, &view, width, height, [width as f32, height as f32])
    }

    /// Composite the ordered draws onto an existing texture view without clearing (`LoadOp::Load`).
    pub fn encode_over_view(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        canvas: [f32; 2],
    ) -> Result<(), String> {
        self.renderer.encode_ordered_draws_into(
            encoder,
            view,
            width,
            height,
            canvas,
            &self.draws,
            wgpu::LoadOp::Load,
        )
    }

    fn validate_target(&self, target: &wgpu::Texture) -> Result<(), String> {
        if target.format() != self.renderer.format
            || !target
                .usage()
                .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
            || target.dimension() != wgpu::TextureDimension::D2
            || target.depth_or_array_layers() != 1
            || target.sample_count() != 1
            || target.mip_level_count() != 1
        {
            return Err("Ordered screen target is incompatible with the renderer".into());
        }
        Ok(())
    }
}

impl Drop for OrderedScreenBatch<'_> {
    fn drop(&mut self) {
        self.sources.clear();
        self.renderer
            .materials
            .borrow_mut()
            .retain(|_, cached| cached.source.strong_count() != 0);
    }
}

impl Renderer {
    pub fn ordered_screen_batch(&self) -> OrderedScreenBatch<'_> {
        OrderedScreenBatch {
            renderer: self,
            draws: Vec::new(),
            sources: Vec::new(),
        }
    }

    /// Draw every uploaded mesh in supplied order, alpha blended over opaque black.
    /// Position XY are top-left canvas pixels; Z, scene lighting, alpha tests,
    /// material queues, culling and depth are ignored. UVs are unchanged and
    /// sampled RGBA multiplies the material RGBA (white for Legacy materials).
    /// A viewport-sized canvas uses actual pixels; other canvas sizes scale X/Y
    /// independently, without aspect fitting or an added half-pixel offset.
    pub fn render_ordered_screen(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        canvas: [f32; 2],
    ) -> Result<wgpu::CommandEncoder, String> {
        self.encode_ordered_draws(view, width, height, canvas, &self.draws)
    }

    fn encode_ordered_draws(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        canvas: [f32; 2],
        draws: &[Draw],
    ) -> Result<wgpu::CommandEncoder, String> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Ordered screen frame"),
            });
        self.encode_ordered_draws_into(
            &mut encoder,
            view,
            width,
            height,
            canvas,
            draws,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
        )?;
        Ok(encoder)
    }

    fn encode_ordered_draws_into(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        canvas: [f32; 2],
        draws: &[Draw],
        load: wgpu::LoadOp<wgpu::Color>,
    ) -> Result<(), String> {
        let projection = projection(width, height, canvas)?;
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Ordered screen frame projection"),
                contents: bytemuck::cast_slice(&projection.to_cols_array()),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ordered screen frame projection"),
            layout: &self.camera_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.lab_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.zero_dynamic_lights_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.planar_fallback_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.planar_reflection_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&self.shadow_fallback_view),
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
                    resource: self.zero_projectors_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: wgpu::BindingResource::TextureView(&self.projector_atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::Sampler(&self.projector_sampler),
                },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Ordered screen batches"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_viewport(0., 0., width as f32, height as f32, 0., 1.);
            pass.set_bind_group(0, &group, &[]);
            pass.set_pipeline(&self.ordered_screen_pipeline);
            for draw in draws {
                pass.set_bind_group(
                    1,
                    draw.ordered_raw_group
                        .as_ref()
                        .unwrap_or(&draw.material.group),
                    &[],
                );
                pass.set_bind_group(2, &draw.parameters, &[]);
                pass.set_vertex_buffer(0, draw.vertex.slice(..));
                pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..draw.count, 0, 0..1);
            }
        }
        Ok(())
    }

    /// Read RGBA8 pixels from the same GPU path used by render_ordered_screen.
    pub fn readback_ordered_screen(
        &self,
        width: u32,
        height: u32,
        canvas: [f32; 2],
    ) -> Result<Vec<u8>, String> {
        projection(width, height, canvas)?;
        self.readback_using(width, height, |view| {
            self.render_ordered_screen(view, width, height, canvas)
        })
    }

    /// Write a PNG from the ordered screen GPU readback, never a CPU rasterizer.
    pub fn capture_ordered_screen(
        &self,
        width: u32,
        height: u32,
        canvas: [f32; 2],
        path: &Path,
    ) -> Result<(), String> {
        let rgba = self.readback_ordered_screen(width, height, canvas)?;
        write_capture(width, height, &rgba, path)
    }

    /// Upload a batched 2D GPU HUD sprite list into reusable persistent GPU buffers.
    /// Rejects nonfinite or malformed batches without mutating existing HUD state.
    pub fn upload_hud_batch(&mut self, batch: &HudSpriteBatch) -> Result<(), String> {
        self.hud_batch
            .upload(&self.device, &self.queue, &self.texture_layout, batch)
    }

    /// Clear the uploaded batched 2D HUD and release unreferenced cached textures.
    pub fn clear_hud_batch(&mut self) {
        self.hud_batch.clear();
    }

    /// Composite the currently uploaded batched 2D HUD onto `view` using `LoadOp::Load`.
    pub fn render_hud_batch_over(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        canvas: [f32; 2],
    ) -> Result<(), String> {
        let proj = projection(width, height, canvas)?;
        self.hud_batch
            .draw_over(&self.queue, encoder, view, width, height, proj);
        Ok(())
    }
}

/// Per-vertex payload for batched GPU 2D HUD rendering (48 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HudBatchVertex {
    /// Top-left-origin canvas pixel coordinates.
    pub position: [f32; 2],
    /// Texture coordinates (`[0, 0]` top-left to `[1, 1]` bottom-right).
    pub uv: [f32; 2],
    /// Normalized RGBA tint (`0.0..=1.0`, multiplied with sampled texture RGBA).
    pub color: [f32; 4],
    /// Optional circular clip mask `[center_x, center_y, radius, feather_px]` in canvas pixels.
    /// When `radius <= 0.0`, circular clipping is disabled.
    pub clip_circle: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<HudBatchVertex>() == 48);

/// Sampling filter for a batched 2D HUD sprite run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HudFilterMode {
    #[default]
    Linear,
    Nearest,
}

/// A contiguous index range sharing one texture binding and filter mode.
#[derive(Clone)]
pub struct HudSpriteRun {
    /// `None` uses the built-in 1x1 opaque white texture (for solid-color quads).
    pub texture: Option<Arc<Texture>>,
    pub filter: HudFilterMode,
    pub index_range: Range<u32>,
}

impl std::fmt::Debug for HudSpriteRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HudSpriteRun")
            .field(
                "texture",
                &self
                    .texture
                    .as_ref()
                    .map(|t| (t.width, t.height, Arc::as_ptr(t))),
            )
            .field("filter", &self.filter)
            .field("index_range", &self.index_range)
            .finish()
    }
}

/// Batched 2D HUD geometry builder that auto-coalesces adjacent quads sharing `(texture, filter)`.
#[derive(Clone, Debug, Default)]
pub struct HudSpriteBatch {
    pub vertices: Vec<HudBatchVertex>,
    pub indices: Vec<u32>,
    pub runs: Vec<HudSpriteRun>,
}

impl HudSpriteBatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.runs.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn quad_count(&self) -> usize {
        self.indices.len() / 6
    }

    pub fn run_count(&self) -> usize {
        self.runs.len()
    }

    /// Push an arbitrary 4-corner quad (`[top_left, top_right, bottom_right, bottom_left]`),
    /// auto-coalescing with the trailing run when `(Arc::ptr_eq, filter)` matches.
    pub fn push_quad(
        &mut self,
        corners: [[f32; 2]; 4],
        uvs: [[f32; 2]; 4],
        color: [f32; 4],
        clip_circle: [f32; 4],
        texture: Option<Arc<Texture>>,
        filter: HudFilterMode,
    ) {
        let base = self.vertices.len() as u32;
        let index_start = self.indices.len() as u32;
        for i in 0..4 {
            self.vertices.push(HudBatchVertex {
                position: corners[i],
                uv: uvs[i],
                color,
                clip_circle,
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        let index_end = self.indices.len() as u32;
        let can_coalesce = self.runs.last().is_some_and(|last| {
            last.filter == filter
                && match (&last.texture, &texture) {
                    (None, None) => true,
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    _ => false,
                }
        });
        if can_coalesce {
            if let Some(last) = self.runs.last_mut() {
                last.index_range.end = index_end;
            }
        } else {
            self.runs.push(HudSpriteRun {
                texture,
                filter,
                index_range: index_start..index_end,
            });
        }
    }

    /// Push an axis-aligned solid-color rectangle in canvas pixels.
    pub fn push_colored_quad(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.push_quad(
            [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            color,
            [0.0; 4],
            None,
            HudFilterMode::Linear,
        );
    }

    /// Push an oriented 4-corner solid-color quad (e.g. rotated dial needle or polygon wedge).
    pub fn push_colored_corners(&mut self, corners: [[f32; 2]; 4], color: [f32; 4]) {
        self.push_quad(
            corners,
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            color,
            [0.0; 4],
            None,
            HudFilterMode::Linear,
        );
    }

    /// Push an axis-aligned textured rectangle (supports atlas sub-rects via `uv_min..uv_max`).
    pub fn push_textured_quad(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv_min: [f32; 2],
        uv_max: [f32; 2],
        color: [f32; 4],
        texture: Arc<Texture>,
        filter: HudFilterMode,
    ) {
        self.push_quad(
            [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            [
                [uv_min[0], uv_min[1]],
                [uv_max[0], uv_min[1]],
                [uv_max[0], uv_max[1]],
                [uv_min[0], uv_max[1]],
            ],
            color,
            [0.0; 4],
            Some(texture),
            filter,
        );
    }

    /// Push an axis-aligned rectangle clipped against `clip_circle = [cx, cy, radius, feather_px]`.
    pub fn push_clipped_quad(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv_min: [f32; 2],
        uv_max: [f32; 2],
        color: [f32; 4],
        clip_circle: [f32; 4],
        texture: Option<Arc<Texture>>,
        filter: HudFilterMode,
    ) {
        self.push_quad(
            [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            [
                [uv_min[0], uv_min[1]],
                [uv_max[0], uv_min[1]],
                [uv_max[0], uv_max[1]],
                [uv_min[0], uv_max[1]],
            ],
            color,
            clip_circle,
            texture,
            filter,
        );
    }
}

const HUD_BATCH_SHADER: &str = r#"
@group(0) @binding(0) var<uniform> projection: mat4x4<f32>;
@group(1) @binding(0) var color_texture: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;

struct HudOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) canvas_pos: vec2<f32>,
    @location(3) clip_circle: vec4<f32>,
};

@vertex fn vertex_hud(
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) clip_circle: vec4<f32>,
) -> HudOutput {
    var out: HudOutput;
    out.position = projection * vec4<f32>(position, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    out.canvas_pos = position;
    out.clip_circle = clip_circle;
    return out;
}

fn decode_srgb(rgb: vec3<f32>) -> vec3<f32> {
    return select(
        rgb / 12.92,
        pow((rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)),
        rgb > vec3<f32>(0.04045),
    );
}

fn eval_hud_color(input: HudOutput) -> vec4<f32> {
    var color = textureSample(color_texture, color_sampler, input.uv) * input.color;
    if input.clip_circle.z > 0.0 {
        let dist = length(input.canvas_pos - input.clip_circle.xy);
        let radius = input.clip_circle.z;
        let feather = max(input.clip_circle.w, 0.0);
        if feather > 1e-4 {
            let mask = 1.0 - smoothstep(max(radius - feather, 0.0), radius, dist);
            color.a *= mask;
        } else if dist > radius {
            discard;
        }
    }
    if color.a <= 0.001 {
        discard;
    }
    return vec4<f32>(clamp(color.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(color.a, 0.0, 1.0));
}

@fragment fn fragment_hud(input: HudOutput) -> @location(0) vec4<f32> {
    return eval_hud_color(input);
}

@fragment fn fragment_hud_srgb(input: HudOutput) -> @location(0) vec4<f32> {
    let color = eval_hud_color(input);
    return vec4<f32>(decode_srgb(color.rgb), color.a);
}
"#;

struct CachedHudTexture {
    source: Weak<Texture>,
    group: Arc<wgpu::BindGroup>,
    _texture: wgpu::Texture,
}

struct UploadedHudRun {
    bind_group: Arc<wgpu::BindGroup>,
    index_range: Range<u32>,
}

pub(crate) struct HudBatchGpu {
    pipeline: wgpu::RenderPipeline,
    proj_buffer: wgpu::Buffer,
    proj_group: wgpu::BindGroup,
    white_group: Arc<wgpu::BindGroup>,
    linear_samplers: [wgpu::Sampler; 4],
    nearest_samplers: [wgpu::Sampler; 4],
    texture_cache: HashMap<(usize, HudFilterMode), CachedHudTexture>,
    vertex_buffer: Option<wgpu::Buffer>,
    vertex_capacity: usize,
    index_buffer: Option<wgpu::Buffer>,
    index_capacity: usize,
    uploaded_runs: Vec<UploadedHudRun>,
    uploaded_sources: Vec<Arc<Texture>>,
}

fn create_hud_samplers(device: &wgpu::Device, filter: wgpu::FilterMode) -> [wgpu::Sampler; 4] {
    let mode = |repeat: bool| {
        if repeat {
            wgpu::AddressMode::Repeat
        } else {
            wgpu::AddressMode::ClampToEdge
        }
    };
    std::array::from_fn(|bits| {
        let rep_u = (bits & 1) != 0;
        let rep_v = (bits & 2) != 0;
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Batched HUD sampler"),
            mag_filter: filter,
            min_filter: filter,
            mipmap_filter: wgpu::FilterMode::Nearest,
            address_mode_u: mode(rep_u),
            address_mode_v: mode(rep_v),
            ..Default::default()
        })
    })
}

impl HudBatchGpu {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    ) -> Self {
        let proj_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Batched HUD projection layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: std::num::NonZeroU64::new(64),
                },
                count: None,
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Batched GPU 2D HUD shader"),
            source: wgpu::ShaderSource::Wgsl(HUD_BATCH_SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Batched GPU 2D HUD pipeline layout"),
            bind_group_layouts: &[&proj_layout, texture_layout],
            push_constant_ranges: &[],
        });
        let fragment = if format.is_srgb() {
            "fragment_hud_srgb"
        } else {
            "fragment_hud"
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Batched GPU 2D HUD pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_hud"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HudBatchVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
                        1 => Float32x2,
                        2 => Float32x4,
                        3 => Float32x4
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fragment),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let proj_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Batched HUD projection uniform"),
            contents: bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let proj_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Batched HUD projection group"),
            layout: &proj_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: proj_buffer.as_entire_binding(),
            }],
        });
        let linear_samplers = create_hud_samplers(device, wgpu::FilterMode::Linear);
        let nearest_samplers = create_hud_samplers(device, wgpu::FilterMode::Nearest);
        let white_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Batched HUD 1x1 white texture"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &white_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[255u8, 255, 255, 255],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            white_tex.size(),
        );
        let white_group = Arc::new(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Batched HUD 1x1 white group"),
            layout: texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &white_tex.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&nearest_samplers[0]),
                },
            ],
        }));
        Self {
            pipeline,
            proj_buffer,
            proj_group,
            white_group,
            linear_samplers,
            nearest_samplers,
            texture_cache: HashMap::new(),
            vertex_buffer: None,
            vertex_capacity: 0,
            index_buffer: None,
            index_capacity: 0,
            uploaded_runs: Vec::new(),
            uploaded_sources: Vec::new(),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.uploaded_runs.clear();
        self.uploaded_sources.clear();
        self.texture_cache
            .retain(|_, cached| cached.source.strong_count() != 0);
    }

    pub(crate) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture_layout: &wgpu::BindGroupLayout,
        batch: &HudSpriteBatch,
    ) -> Result<(), String> {
        for v in &batch.vertices {
            if v.position
                .iter()
                .chain(&v.uv)
                .chain(&v.color)
                .chain(&v.clip_circle)
                .any(|x| !x.is_finite())
            {
                return Err("HUD batch vertex contains nonfinite values".into());
            }
        }
        if batch
            .indices
            .iter()
            .any(|&i| i as usize >= batch.vertices.len())
        {
            return Err("HUD batch index out of bounds".into());
        }
        for run in &batch.runs {
            if run.index_range.start > run.index_range.end
                || run.index_range.end as usize > batch.indices.len()
            {
                return Err("HUD batch run index range out of bounds".into());
            }
            if let Some(tex) = &run.texture {
                if tex.width == 0
                    || tex.height == 0
                    || tex.width > 8192
                    || tex.height > 8192
                    || tex.rgba.len() != tex.width as usize * tex.height as usize * 4
                {
                    return Err("HUD batch texture dimensions or data are invalid".into());
                }
            }
        }

        if batch.runs.is_empty() || batch.indices.is_empty() {
            self.clear();
            return Ok(());
        }

        if self.vertex_capacity < batch.vertices.len() {
            let cap = batch.vertices.len().next_power_of_two().max(256);
            let vb = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Batched HUD vertices"),
                size: (cap * std::mem::size_of::<HudBatchVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vertex_buffer = Some(vb);
            self.vertex_capacity = cap;
        }
        if self.index_capacity < batch.indices.len() {
            let cap = batch.indices.len().next_power_of_two().max(384);
            let ib = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Batched HUD indices"),
                size: (cap * std::mem::size_of::<u32>()) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.index_buffer = Some(ib);
            self.index_capacity = cap;
        }
        if let Some(vb) = &self.vertex_buffer {
            queue.write_buffer(vb, 0, bytemuck::cast_slice(&batch.vertices));
        }
        if let Some(ib) = &self.index_buffer {
            queue.write_buffer(ib, 0, bytemuck::cast_slice(&batch.indices));
        }

        let mut next_runs = Vec::with_capacity(batch.runs.len());
        let mut next_sources = Vec::new();
        for run in &batch.runs {
            if run.index_range.is_empty() {
                continue;
            }
            let bind_group = match &run.texture {
                None => Arc::clone(&self.white_group),
                Some(tex) => {
                    next_sources.push(Arc::clone(tex));
                    let key = (Arc::as_ptr(tex) as usize, run.filter);
                    if let Some(cached) = self
                        .texture_cache
                        .get(&key)
                        .filter(|c| c.source.strong_count() != 0)
                    {
                        Arc::clone(&cached.group)
                    } else {
                        let gpu_tex = device.create_texture(&wgpu::TextureDescriptor {
                            label: Some("Batched HUD texture"),
                            size: wgpu::Extent3d {
                                width: tex.width,
                                height: tex.height,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::COPY_DST,
                            view_formats: &[],
                        });
                        queue.write_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: &gpu_tex,
                                mip_level: 0,
                                origin: wgpu::Origin3d::ZERO,
                                aspect: wgpu::TextureAspect::All,
                            },
                            &tex.rgba,
                            wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(tex.width * 4),
                                rows_per_image: Some(tex.height),
                            },
                            gpu_tex.size(),
                        );
                        let sampler_idx =
                            usize::from(tex.repeat[0]) | (usize::from(tex.repeat[1]) << 1);
                        let sampler = match run.filter {
                            HudFilterMode::Linear => &self.linear_samplers[sampler_idx],
                            HudFilterMode::Nearest => &self.nearest_samplers[sampler_idx],
                        };
                        let group =
                            Arc::new(device.create_bind_group(&wgpu::BindGroupDescriptor {
                                label: Some("Batched HUD texture group"),
                                layout: texture_layout,
                                entries: &[
                                    wgpu::BindGroupEntry {
                                        binding: 0,
                                        resource: wgpu::BindingResource::TextureView(
                                            &gpu_tex.create_view(&Default::default()),
                                        ),
                                    },
                                    wgpu::BindGroupEntry {
                                        binding: 1,
                                        resource: wgpu::BindingResource::Sampler(sampler),
                                    },
                                ],
                            }));
                        self.texture_cache.insert(
                            key,
                            CachedHudTexture {
                                source: Arc::downgrade(tex),
                                group: Arc::clone(&group),
                                _texture: gpu_tex,
                            },
                        );
                        group
                    }
                }
            };
            next_runs.push(UploadedHudRun {
                bind_group,
                index_range: run.index_range.clone(),
            });
        }
        self.uploaded_runs = next_runs;
        self.uploaded_sources = next_sources;
        self.texture_cache
            .retain(|_, cached| cached.source.strong_count() != 0);
        Ok(())
    }

    pub(crate) fn draw_over(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        projection: Mat4,
    ) {
        if self.uploaded_runs.is_empty() {
            return;
        }
        let (Some(vb), Some(ib)) = (&self.vertex_buffer, &self.index_buffer) else {
            return;
        };
        queue.write_buffer(
            &self.proj_buffer,
            0,
            bytemuck::cast_slice(&projection.to_cols_array()),
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Batched GPU 2D HUD"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.proj_group, &[]);
        pass.set_vertex_buffer(0, vb.slice(..));
        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
        for run in &self.uploaded_runs {
            pass.set_bind_group(1, run.bind_group.as_ref(), &[]);
            pass.draw_indexed(run.index_range.clone(), 0, 0..1);
        }
    }
}

#[cfg(test)]
#[path = "ordered_screen_tests.rs"]
mod tests;

#[cfg(test)]
mod hud_batch_tests {
    use super::*;
    use crate::{
        DrawInstance, FrontFace, MaterialQueue, OriginalMaterial, RenderMaterial, ResidentMeshDesc,
        ResidentSceneFrame, ResidentScenePass, Scene, Vertex,
    };

    #[test]
    fn hud_sprite_batch_layout_and_run_coalescing() {
        assert_eq!(std::mem::size_of::<HudBatchVertex>(), 48);
        let tex_a = Arc::new(Texture {
            width: 2,
            height: 2,
            rgba: vec![255; 16],
            repeat: [false; 2],
        });
        let tex_b = Arc::new(Texture {
            width: 2,
            height: 2,
            rgba: vec![128; 16],
            repeat: [false; 2],
        });
        let mut batch = HudSpriteBatch::new();
        assert!(batch.is_empty());
        // 3 adjacent colored quads coalesce into 1 run.
        batch.push_colored_quad(0.0, 0.0, 10.0, 10.0, [1.0, 0.0, 0.0, 1.0]);
        batch.push_colored_quad(10.0, 0.0, 10.0, 10.0, [0.0, 1.0, 0.0, 1.0]);
        batch.push_clipped_quad(
            20.0,
            0.0,
            10.0,
            10.0,
            [0.0, 0.0],
            [1.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
            [25.0, 5.0, 4.0, 1.0],
            None,
            HudFilterMode::Linear,
        );
        assert_eq!(batch.quad_count(), 3);
        assert_eq!(batch.run_count(), 1);
        assert_eq!(batch.runs[0].index_range, 0..18);

        // 2 adjacent textured quads sharing tex_a + Linear coalesce into run #2.
        batch.push_textured_quad(
            0.0,
            10.0,
            8.0,
            8.0,
            [0.0, 0.0],
            [0.5, 0.5],
            [1.0; 4],
            Arc::clone(&tex_a),
            HudFilterMode::Linear,
        );
        batch.push_textured_quad(
            8.0,
            10.0,
            8.0,
            8.0,
            [0.5, 0.5],
            [1.0, 1.0],
            [1.0; 4],
            Arc::clone(&tex_a),
            HudFilterMode::Linear,
        );
        assert_eq!(batch.run_count(), 2);
        assert_eq!(batch.runs[1].index_range, 18..30);

        // Switching filter on tex_a splits run #3.
        batch.push_textured_quad(
            16.0,
            10.0,
            8.0,
            8.0,
            [0.0, 0.0],
            [1.0, 1.0],
            [1.0; 4],
            Arc::clone(&tex_a),
            HudFilterMode::Nearest,
        );
        assert_eq!(batch.run_count(), 3);

        // Switching to tex_b splits run #4.
        batch.push_textured_quad(
            24.0,
            10.0,
            8.0,
            8.0,
            [0.0, 0.0],
            [1.0, 1.0],
            [1.0; 4],
            Arc::clone(&tex_b),
            HudFilterMode::Nearest,
        );
        assert_eq!(batch.run_count(), 4);
        assert_eq!(batch.quad_count(), 7);
    }

    fn pixel_at(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let off = (y * width + x) * 4;
        rgba[off..off + 4].try_into().unwrap()
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn gpu_hud_batch_circular_clip_textured_and_colored_over_3d_unorm_and_srgb() {
        let adapter = pollster::block_on(crate::instance().request_adapter(&Default::default()))
            .expect("HUD batch GPU test requires a graphics adapter");
        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = pollster::block_on(Renderer::with_adapter(
                &adapter,
                &Scene { meshes: Vec::new() },
                format,
                false,
            ))
            .unwrap();

            // 3D background quad filling the 64x64 viewport in solid dark blue [20, 40, 180].
            let bg_verts = [
                ([-1.0, -1.0, 0.5], [0.0, 1.0]),
                ([1.0, -1.0, 0.5], [1.0, 1.0]),
                ([1.0, 1.0, 0.5], [1.0, 0.0]),
                ([-1.0, 1.0, 0.5], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec();
            let bg_id = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &bg_verts,
                    indices: &[0, 1, 2, 0, 2, 3],
                    normals: None,
                    lighting: None,
                    skin_weights: None,
                    texture: Some(Arc::new(Texture {
                        width: 1,
                        height: 1,
                        rgba: vec![20, 40, 180, 255],
                        repeat: [false; 2],
                    })),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            let frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![DrawInstance::new(
                        bg_id,
                        Mat4::IDENTITY,
                        RenderMaterial::Original(OriginalMaterial {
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
                    )],
                },
                near: ResidentScenePass::default(),
                bones: Vec::new(),
            };

            // Build a batched HUD with:
            // 1) Circular-clipped bright green textured radar disc at center (20, 20), radius 12, feather 1.0
            // 2) Solid bright red HUD bar at bottom-right (36..60, 44..60)
            let radar_tex = Arc::new(Texture {
                width: 2,
                height: 2,
                rgba: vec![
                    40, 220, 40, 255, 40, 220, 40, 255, 40, 220, 40, 255, 40, 220, 40, 255,
                ],
                repeat: [false; 2],
            });
            let mut hud = HudSpriteBatch::new();
            hud.push_clipped_quad(
                4.0,
                4.0,
                32.0,
                32.0,
                [0.0, 0.0],
                [1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
                [20.0, 20.0, 12.0, 1.0],
                Some(Arc::clone(&radar_tex)),
                HudFilterMode::Linear,
            );
            hud.push_colored_quad(36.0, 44.0, 24.0, 16.0, [0.95, 0.1, 0.1, 1.0]);
            renderer.upload_hud_batch(&hud).unwrap();

            let rgba = renderer
                .readback_resident_scene_frame_with_hud_batch(64, 64, &frame, [64.0, 64.0])
                .unwrap();

            // Inside circular clip (20, 20): green radar texture.
            let inside_disc = pixel_at(&rgba, 64, 20, 20);
            assert!(
                inside_disc[1].abs_diff(220) <= 3
                    && inside_disc[0].abs_diff(40) <= 3
                    && inside_disc[3] == 255,
                "inside circular radar clip should show green texture ({format:?}): {inside_disc:?}"
            );
            // Inside quad bounds (6, 6) but OUTSIDE circle (dist ~ 19.8 > 12): must show 3D blue scene!
            let outside_disc = pixel_at(&rgba, 64, 6, 6);
            assert!(
                outside_disc[0].abs_diff(20) <= 3
                    && outside_disc[1].abs_diff(40) <= 3
                    && outside_disc[2].abs_diff(180) <= 3,
                "outside circular radar clip should preserve 3D blue scene ({format:?}): {outside_disc:?}"
            );
            // Solid colored HUD bar (48, 52): bright red.
            let red_bar = pixel_at(&rgba, 64, 48, 52);
            assert!(
                red_bar[0] > 235 && red_bar[1] < 32 && red_bar[2] < 32 && red_bar[3] == 255,
                "solid colored HUD bar should be bright red ({format:?}): {red_bar:?}"
            );

            // Legacy SceneRenderFrame + HUD batch path also composites identically.
            let legacy_frame = crate::SceneRenderFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: crate::SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: Vec::new(),
                },
                main: crate::SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: Vec::new(),
                },
                near: crate::SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: Vec::new(),
                },
            };
            let legacy_hud_rgba = renderer
                .readback_scene_frame_with_hud_batch(64, 64, &legacy_frame, [64.0, 64.0])
                .unwrap();
            let legacy_bar = pixel_at(&legacy_hud_rgba, 64, 48, 52);
            assert!(
                legacy_bar[0] > 235 && legacy_bar[1] < 32 && legacy_bar[2] < 32,
                "legacy SceneRenderFrame + HUD batch failed ({format:?}): {legacy_bar:?}"
            );

            // Dropping CPU Arc<Texture> + clearing HUD batch prunes the Weak texture cache.
            assert_eq!(renderer.hud_batch.texture_cache.len(), 1);
            drop(hud);
            drop(radar_tex);
            renderer.clear_hud_batch();
            assert!(renderer.hud_batch.texture_cache.is_empty());

            // Also verify OrderedScreenBatch::encode_over composites without clearing the 3D scene!
            let mut ordered = renderer.ordered_screen_batch();
            ordered
                .push(Mesh {
                    vertices: vec![
                        Vertex {
                            position: [40.0, 4.0, 0.0],
                            uv: [0.0, 0.0],
                        },
                        Vertex {
                            position: [60.0, 4.0, 0.0],
                            uv: [1.0, 0.0],
                        },
                        Vertex {
                            position: [60.0, 24.0, 0.0],
                            uv: [1.0, 1.0],
                        },
                        Vertex {
                            position: [40.0, 24.0, 0.0],
                            uv: [0.0, 1.0],
                        },
                    ],
                    indices: vec![0, 1, 2, 0, 2, 3],
                    texture: None,
                    material: RenderMaterial::OriginalNull {
                        color: [1.0, 1.0, 0.0, 1.0],
                        sort_center: [0.0; 3],
                        visual_z_bias: false,
                    },
                })
                .unwrap();
            let over_rgba = renderer
                .readback_texture_using(64, 64, |tex| {
                    let view = tex.create_view(&Default::default());
                    let mut enc = renderer.render_resident_scene_frame(&view, 64, 64, &frame)?;
                    ordered.encode_over(&mut enc, tex)?;
                    Ok(enc)
                })
                .unwrap();
            let yellow_corner = pixel_at(&over_rgba, 64, 50, 14);
            let blue_scene = pixel_at(&over_rgba, 64, 16, 48);
            assert!(
                yellow_corner[0] > 250 && yellow_corner[1] > 250 && yellow_corner[2] < 5,
                "OrderedScreenBatch::encode_over failed to draw yellow quad ({format:?}): {yellow_corner:?}"
            );
            assert!(
                blue_scene[0].abs_diff(20) <= 3 && blue_scene[2].abs_diff(180) <= 3,
                "OrderedScreenBatch::encode_over cleared 3D background ({format:?}): {blue_scene:?}"
            );
        }
    }
}
