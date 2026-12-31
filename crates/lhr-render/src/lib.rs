//! Small indexed textured renderer. Source coordinate conversion belongs to asset intake.
#![forbid(unsafe_code)]
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
    path::Path,
    sync::{mpsc, Arc, Weak},
};
use wgpu::util::DeviceExt;
mod lab_environment;
mod lighting;
mod material;
mod ordered_screen;
mod projectors;
mod resident;
mod scene_frame;
mod world_fx;
pub use lab_environment::{DebugView, FogMode, LabEnvironment, Weather};
pub use lighting::{LightingMode, LightingUploadStatistics, MeshLighting};
use material::PipelineKey;
pub use material::{
    AlphaMode, FrontFace, MaterialQueue, MeshEnvMap, OriginalMaterial, RenderMaterial,
    ENVBLEND_ADD, ENVBLEND_ALPHA, ENVBLEND_FACTOR, ENVBLEND_MODULATE, ENVBLEND_MODULATE2X,
    ENVMODE_PROJECT_X, ENVMODE_PROJECT_Y, ENVMODE_PROJECT_Z, ENVMODE_REFLECT_Y, ENVMODE_REFLECT_Z,
};
pub use ordered_screen::{
    HudBatchVertex, HudFilterMode, HudSpriteBatch, HudSpriteRun, OrderedScreenBatch,
};
pub use projectors::{
    GpuProjector, ProjectorMode, ProjectorsUniform, SceneProjector, MAX_PROJECTORS,
    PROJECTOR_ATLAS_SIZE,
};
pub use resident::{
    compute_normal_matrix, DrawInstance, GpuBoneMatrixPair, GpuDrawInstance, ResidentMeshDesc,
    ResidentMeshId, ResidentSceneFrame, ResidentScenePass, SkinWeightVertex,
    DRAW_INSTANCE_FLAG_SUPPRESS_BAKED_LIGHTING, DRAW_INSTANCE_FLAG_USE_INSTANCE_MATERIAL,
    INITIAL_RESIDENT_BONES_CAPACITY, INITIAL_RESIDENT_INSTANCES_CAPACITY,
};
pub use scene_frame::{PlanarReflectionConfig, SceneRenderFrame, SceneRenderPass};
pub use world_fx::{
    DynamicLight, TexturedWorldFxQuad, WorldFxBatch, WorldFxBlend, WorldFxKind, WorldFxQuad,
    MAX_DYNAMIC_LIGHTS, MAX_WORLD_FX_QUADS,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
}
#[derive(Clone)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub repeat: [bool; 2],
}
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub texture: Option<Arc<Texture>>,
    pub material: RenderMaterial,
}
pub struct Scene {
    pub meshes: Vec<Mesh>,
}
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub near: f32,
    pub far: f32,
    pub vertical_fov_radians: f32,
}
impl Camera {
    pub fn validate(&self) -> Result<(), String> {
        let direction = self.target - self.eye;
        if !self.eye.is_finite()
            || !self.target.is_finite()
            || !self.up.is_finite()
            || self.eye.abs().max_element() > 1.0e8
            || self.target.abs().max_element() > 1.0e8
            || direction.length_squared() < 1.0e-8
            || direction
                .normalize()
                .cross(self.up.normalize_or_zero())
                .length_squared()
                < 1.0e-6
            || !self.near.is_finite()
            || !self.far.is_finite()
            || self.near <= 0.0
            || self.far <= self.near
            || !self.vertical_fov_radians.is_finite()
            || !(0.0..std::f32::consts::PI).contains(&self.vertical_fov_radians)
            || self.vertical_fov_radians == 0.
            || !self.matrix(1.0).is_finite()
        {
            return Err("Camera position, basis, clipping range or FOV is invalid".into());
        }
        Ok(())
    }
    pub fn fit(scene: &Scene) -> Result<Self, String> {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for vertex in scene.meshes.iter().flat_map(|m| &m.vertices) {
            let p = Vec3::from_array(vertex.position);
            if !p.is_finite() {
                return Err("Scene contains nonfinite coordinates".into());
            }
            min = min.min(p);
            max = max.max(p);
        }
        if !min.is_finite() {
            return Err("Scene has no vertices".into());
        }
        Self::fit_bounds(min.to_array(), max.to_array())
    }
    /// Host camera bootstrap from actual owned bounds, before LOD selection.
    pub fn fit_bounds(min: [f32; 3], max: [f32; 3]) -> Result<Self, String> {
        let min = Vec3::from_array(min);
        let max = Vec3::from_array(max);
        if !min.is_finite() || !max.is_finite() || !min.cmple(max).all() {
            return Err("Camera bounds are unavailable".into());
        }
        let center = (min + max) * 0.5;
        let radius = (max - min).length().max(0.1) * 0.5;
        if !center.is_finite()
            || center.abs().max_element() > 1.0e8
            || !radius.is_finite()
            || radius > 1.0e8
        {
            return Err("Scene bounds exceed supported range".into());
        }
        let result = Self {
            vertical_fov_radians: 50f32.to_radians(),
            eye: center + Vec3::new(1.0, 0.65, 1.0).normalize() * radius * 2.8,
            target: center,
            up: Vec3::Y,
            near: (radius / 1000.0).max(0.001),
            far: radius * 20.0,
        };
        result.validate()?;
        Ok(result)
    }
    /// One source of truth for this host renderer's vertical projection FOV.
    pub fn vertical_fov_radians(&self) -> f32 {
        self.vertical_fov_radians
    }
    /// Source LS3DF's LOD correction takes horizontal FOV, unlike glam's
    /// vertical-FOV projection. Include the actual current viewport aspect.
    pub fn horizontal_fov_radians(&self, viewport: [u32; 2]) -> Result<f32, String> {
        if viewport.contains(&0) {
            return Err("Camera viewport is empty".into());
        }
        if !self.vertical_fov_radians.is_finite()
            || self.vertical_fov_radians <= 0.
            || self.vertical_fov_radians >= std::f32::consts::PI
        {
            return Err("Camera vertical FOV is invalid".into());
        }
        let aspect = viewport[0] as f32 / viewport[1] as f32;
        Ok(2. * ((self.vertical_fov_radians() * 0.5).tan() * aspect).atan())
    }
    fn matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.vertical_fov_radians(), aspect, self.near, self.far)
            * Mat4::look_at_rh(self.eye, self.target, self.up)
    }
}
struct Draw {
    vertex: wgpu::Buffer,
    vertex_count: usize,
    index: wgpu::Buffer,
    count: u32,
    material: Arc<GpuMaterial>,
    ordered_raw_group: Option<wgpu::BindGroup>,
    source: Weak<Texture>,
    parameters: wgpu::BindGroup,
    parameters_buffer: wgpu::Buffer,
    policy: RenderMaterial,
    lighting_vertex: wgpu::Buffer,
    lighting_vertices: Vec<[f32; 6]>,
    lighting_material: Arc<GpuMaterial>,
    lighting_atlas_source: Weak<Texture>,
    lighting_parameters: [f32; 3],
    reflection_parameters: [f32; 4],
    env_params: [f32; 4],
    env_uv_offset: [f32; 2],
    env_alpha: Option<f32>,
    is_planar_reflector: bool,
    no_fog: bool,
    _env_texture: Option<Arc<GpuMaterial>>,
    normal_vertex: wgpu::Buffer,
    normal_bytes: Vec<u8>,
    bounding_sphere: Cell<[f32; 4]>,
}
impl Draw {
    fn material_parameters_uniform(&self) -> material::MaterialParametersUniform {
        let mut reflection = self.reflection_parameters;
        let env_alpha = self.env_alpha.unwrap_or(0.0);
        if self.env_params[0] > 0.5 && reflection[3] <= 0.0 && env_alpha > 0.0 {
            reflection[3] = env_alpha;
        }
        material::MaterialParametersUniform::pack(
            self.policy,
            self.lighting_parameters,
            reflection,
            self.env_params,
            self.no_fog,
            self.is_planar_reflector,
            self.env_uv_offset,
        )
    }
}
struct GpuMaterial {
    group: wgpu::BindGroup,
    texture: wgpu::Texture,
    repeat: [bool; 2],
}
struct CachedMaterial {
    source: Weak<Texture>,
    material: Arc<GpuMaterial>,
}
type MaterialCache = HashMap<(usize, bool), CachedMaterial>;
struct DepthTarget {
    size: [u32; 2],
    sample_count: u32,
    view: wgpu::TextureView,
}
struct MsaaColorTarget {
    size: [u32; 2],
    sample_count: u32,
    view: wgpu::TextureView,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowMapConfig {
    pub enabled: bool,
    pub resolution: u32,
    pub half_extent: f32,
    pub bias: f32,
    pub strength: f32,
    pub focus_center: [f32; 3],
}

impl Default for ShadowMapConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            resolution: 1024,
            half_extent: 65.0,
            bias: 0.0018,
            strength: 0.42,
            focus_center: [0.0; 3],
        }
    }
}

struct ShadowMapTarget {
    resolution: u32,
    generation: u64,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

struct SunShadowProjection {
    view_proj: Mat4,
    right: Vec3,
    up: Vec3,
    sun_dir: Vec3,
    snapped_center: Vec3,
    half_extent: f32,
}

impl SunShadowProjection {
    fn intersects_sphere(&self, sphere: [f32; 4]) -> bool {
        let center = Vec3::new(sphere[0], sphere[1], sphere[2]);
        let radius = sphere[3];
        if !center.is_finite() || !radius.is_finite() {
            return true;
        }
        let rel = center - self.snapped_center;
        let h = self.half_extent;
        if rel.dot(self.right).abs() > h + radius || rel.dot(self.up).abs() > h + radius {
            return false;
        }
        let dist_from_sun = 2.0 * h - rel.dot(self.sun_dir);
        dist_from_sun + radius >= 0.1 && dist_from_sun - radius <= 4.0 * h
    }
}

struct PassUniformSlot {
    camera_buffer: wgpu::Buffer,
    lab_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

struct MainPassBindGroupCache {
    planar_id: Option<u64>,
    shadow_id: Option<u64>,
    bind_group: wgpu::BindGroup,
}

pub(crate) struct ScenePassResources {
    shadow_camera_buffer: wgpu::Buffer,
    shadow_camera_group: wgpu::BindGroup,
    planar_backdrop: PassUniformSlot,
    planar_main: PassUniformSlot,
    backdrop: PassUniformSlot,
    main_camera_buffer: wgpu::Buffer,
    main_lab_buffer: wgpu::Buffer,
    main_group_cache: RefCell<Option<MainPassBindGroupCache>>,
    near: PassUniformSlot,
}

/// Source-inspired host ordering: opaque, color-keyed opaque, then blended
/// groups back-to-front by projected view depth of their supplied bounds.
/// The source's known opaque key0 (NULL material or no effective texture)
/// precedes nonzero texture keys. Render builds sort entries in reverse
/// face-group order; stable radix passes preserve that order for key0 ties.
/// Concrete texture UID batching and quantized depth keys remain separate.
pub(crate) fn compare_material_draw_order(
    mat_a: RenderMaterial,
    a: usize,
    mat_b: RenderMaterial,
    b: usize,
    matrix: Mat4,
) -> std::cmp::Ordering {
    let queue = |mat: RenderMaterial| match mat {
        RenderMaterial::Legacy => MaterialQueue::Opaque,
        RenderMaterial::Original(m) => m.queue,
        RenderMaterial::OriginalNull { .. } => MaterialQueue::Opaque,
    };
    let depth = |mat: RenderMaterial| match mat {
        RenderMaterial::Legacy => 0.0,
        RenderMaterial::OriginalNull { sort_center, .. } => {
            (matrix * Vec3::from_array(sort_center).extend(1.0)).z
        }
        RenderMaterial::Original(m) => (matrix * Vec3::from_array(m.sort_center).extend(1.0)).z,
    };
    let qa = queue(mat_a);
    let qb = queue(mat_b);
    qa.cmp(&qb).then_with(|| {
        if qa == MaterialQueue::Transparent {
            depth(mat_b).total_cmp(&depth(mat_a)).then_with(|| b.cmp(&a))
        } else {
            let zero_order = if qa == MaterialQueue::Opaque {
                mat_b
                    .opaque_sort_zero()
                    .cmp(&mat_a.opaque_sort_zero())
            } else {
                std::cmp::Ordering::Equal
            };
            zero_order.then_with(|| {
                if mat_a.opaque_sort_zero() && mat_b.opaque_sort_zero() {
                    b.cmp(&a)
                } else {
                    a.cmp(&b)
                }
            })
        }
    })
}

struct PlanarReflectionTarget {
    size: [u32; 2],
    sample_count: u32,
    generation: u64,
    color_view: wgpu::TextureView,
    msaa_color_view: Option<wgpu::TextureView>,
    depth_view: wgpu::TextureView,
}

/// Keep the queue paired with the device for a window's entire lifetime.
/// A new scene needs fresh pipelines and resource caches, even when it
/// continues presenting to the same swapchain.
#[derive(Clone)]
pub struct RenderDevice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    msaa_x4_formats: [bool; 4],
    depth_msaa_x4: bool,
}

impl RenderDevice {
    pub async fn request(adapter: &wgpu::Adapter) -> Result<Self, String> {
        let supports_x4 = |fmt: wgpu::TextureFormat| {
            adapter
                .get_texture_format_features(fmt)
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
        };
        let msaa_x4_formats = [
            supports_x4(wgpu::TextureFormat::Rgba8Unorm),
            supports_x4(wgpu::TextureFormat::Rgba8UnormSrgb),
            supports_x4(wgpu::TextureFormat::Bgra8Unorm),
            supports_x4(wgpu::TextureFormat::Bgra8UnormSrgb),
        ];
        let depth_msaa_x4 = supports_x4(material::ORIGINAL_DEPTH_FORMAT);
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("LHR renderer"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .map_err(|_| "Graphics device initialization failed")?;
        Ok(Self {
            device,
            queue,
            msaa_x4_formats,
            depth_msaa_x4,
        })
    }

    fn supports_msaa_x4(&self, format: wgpu::TextureFormat) -> bool {
        if !self.depth_msaa_x4 {
            return false;
        }
        match format {
            wgpu::TextureFormat::Rgba8Unorm => self.msaa_x4_formats[0],
            wgpu::TextureFormat::Rgba8UnormSrgb => self.msaa_x4_formats[1],
            wgpu::TextureFormat::Bgra8Unorm => self.msaa_x4_formats[2],
            wgpu::TextureFormat::Bgra8UnormSrgb => self.msaa_x4_formats[3],
            _ => false,
        }
    }
}

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    shader: wgpu::ShaderModule,
    pipeline: wgpu::RenderPipeline,
    backdrop_pipeline: wgpu::RenderPipeline,
    inspection_cutout_pipeline: wgpu::RenderPipeline,
    inspection_alpha_cutout: bool,
    overlay_pipeline: wgpu::RenderPipeline,
    ordered_screen_pipeline: wgpu::RenderPipeline,
    overlay_buffer: wgpu::Buffer,
    overlay_group: wgpu::BindGroup,
    camera_layout: wgpu::BindGroupLayout,
    shadow_camera_layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    lab_buffer: wgpu::Buffer,
    dynamic_lights_buffer: wgpu::Buffer,
    zero_dynamic_lights_buffer: wgpu::Buffer,
    identity_draw_instance_buffer: wgpu::Buffer,
    identity_bone_palette_buffer: wgpu::Buffer,
    default_material_buffer: wgpu::Buffer,
    default_material_group: wgpu::BindGroup,
    default_env_view: wgpu::TextureView,
    default_env_sampler: wgpu::Sampler,
    projectors_buffer: wgpu::Buffer,
    zero_projectors_buffer: wgpu::Buffer,
    projector_atlas_texture: wgpu::Texture,
    projector_atlas_view: wgpu::TextureView,
    projector_sampler: wgpu::Sampler,
    projector_atlas_sources: [Weak<Texture>; MAX_PROJECTORS],
    planar_reflection: PlanarReflectionConfig,
    planar_fallback_view: wgpu::TextureView,
    planar_reflection_sampler: wgpu::Sampler,
    planar_target: RefCell<Option<PlanarReflectionTarget>>,
    shadow_map: ShadowMapConfig,
    shadow_fallback_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    shadow_pipeline: wgpu::RenderPipeline,
    shadow_cutout_pipeline: wgpu::RenderPipeline,
    shadow_skinned_pipeline: wgpu::RenderPipeline,
    shadow_cutout_skinned_pipeline: wgpu::RenderPipeline,
    shadow_target: RefCell<Option<ShadowMapTarget>>,
    scene_passes: ScenePassResources,
    resident_passes: RefCell<ScenePassResources>,
    resident_meshes: Vec<Option<resident::ResidentMeshSlot>>,
    resident_free_list: Vec<u32>,
    resident_live_count: usize,
    resident_instances_buffer: RefCell<wgpu::Buffer>,
    resident_instances_capacity: Cell<usize>,
    resident_bones_buffer: RefCell<wgpu::Buffer>,
    resident_bones_capacity: Cell<usize>,
    target_generation: Cell<u64>,
    world_fx: world_fx::WorldFxGpu,
    hud_batch: ordered_screen::HudBatchGpu,
    lab_weather_pipeline: wgpu::RenderPipeline,
    lab_environment: LabEnvironment,
    lab_eye: [f32; 3],
    lab_seconds: f32,
    lab_model_transform: Mat4,
    lab_hidden_draws: std::collections::HashSet<usize>,
    draws: Vec<Draw>,
    texture_layout: wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    original_pipelines: HashMap<(PipelineKey, bool), wgpu::RenderPipeline>,
    original_skinned_pipelines: RefCell<HashMap<(PipelineKey, bool), wgpu::RenderPipeline>>,
    linear: bool,
    anisotropy_clamp: u16,
    msaa_samples: u32,
    msaa_x4_supported: bool,
    msaa_x4_formats: [bool; 4],
    depth_msaa_x4: bool,
    materials: RefCell<MaterialCache>,
    lighting_materials: RefCell<MaterialCache>,
    env_materials: RefCell<MaterialCache>,
    lighting_uploads: lighting::LightingUploadStatistics,
    depth: RefCell<Option<DepthTarget>>,
    msaa_color: RefCell<Option<MsaaColorTarget>>,
}
impl Renderer {
    /// Opt-in host inspection policy: discard sampled alpha below 0.5.
    /// The default scene renderer and overlay retain their previous behavior.
    pub fn set_inspection_alpha_cutout(&mut self, enabled: bool) {
        self.inspection_alpha_cutout = enabled;
    }
    pub async fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        scene: &Scene,
        format: wgpu::TextureFormat,
        linear: bool,
    ) -> Result<Self, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await
            .ok_or("No compatible graphics adapter")?;
        Self::with_adapter(&adapter, scene, format, linear).await
    }
    pub async fn with_adapter(
        adapter: &wgpu::Adapter,
        scene: &Scene,
        format: wgpu::TextureFormat,
        linear: bool,
    ) -> Result<Self, String> {
        Self::with_device(RenderDevice::request(adapter).await?, scene, format, linear)
    }

    pub fn render_device(&self) -> RenderDevice {
        RenderDevice {
            device: self.device.clone(),
            queue: self.queue.clone(),
            msaa_x4_formats: self.msaa_x4_formats,
            depth_msaa_x4: self.depth_msaa_x4,
        }
    }

    pub fn msaa_samples(&self) -> u32 {
        self.msaa_samples
    }

    pub fn anisotropy_clamp(&self) -> u16 {
        self.anisotropy_clamp
    }

    /// Configure opt-in half-res planar reflections for mirrors and water surfaces.
    /// Disabled by default so existing rendering remains 100% bit-identical.
    pub fn set_planar_reflection(&mut self, mut config: PlanarReflectionConfig) {
        if !config.plane_y.is_finite() {
            config.plane_y = 0.0;
        }
        if !config.ripple_strength.is_finite() {
            config.ripple_strength = 0.012;
        } else {
            config.ripple_strength = config.ripple_strength.clamp(0.0, 0.25);
        }
        config.scale_divisor = config.scale_divisor.clamp(1, 8);
        let n_raw = Vec3::from_array(config.plane_normal);
        if !n_raw.is_finite() {
            config.plane_normal = [0.0, 1.0, 0.0];
        } else if let Some(n) = n_raw.try_normalize() {
            config.plane_normal = n.to_array();
        } else {
            config.plane_normal = [0.0, 1.0, 0.0];
        }
        if let Some(d) = config.plane_d {
            if !d.is_finite() {
                config.plane_d = None;
            }
        }
        if !config.enabled {
            let had_target = self.planar_target.borrow_mut().take().is_some();
            if had_target || self.planar_reflection.enabled {
                *self.scene_passes.main_group_cache.borrow_mut() = None;
                *self.resident_passes.borrow().main_group_cache.borrow_mut() = None;
            }
        }
        self.planar_reflection = config;
    }

    /// Configure opt-in directional sun shadow mapping.
    /// Disabled by default so existing rendering remains 100% bit-identical.
    pub fn set_shadow_map(&mut self, mut config: ShadowMapConfig) {
        config.resolution = config.resolution.clamp(256, 2048);
        if !config.half_extent.is_finite() || config.half_extent <= 0.0 {
            config.half_extent = 65.0;
        } else {
            config.half_extent = config.half_extent.clamp(0.5, 10_000.0);
        }
        if !config.bias.is_finite() {
            config.bias = 0.0018;
        } else {
            config.bias = config.bias.clamp(0.0, 0.1);
        }
        if !config.strength.is_finite() {
            config.strength = 0.42;
        } else {
            config.strength = config.strength.clamp(0.0, 0.85);
        }
        for c in &mut config.focus_center {
            if !c.is_finite() {
                *c = 0.0;
            } else {
                *c = c.clamp(-1.0e8, 1.0e8);
            }
        }
        if !config.enabled {
            let had_target = self.shadow_target.borrow_mut().take().is_some();
            if had_target || self.shadow_map.enabled {
                *self.scene_passes.main_group_cache.borrow_mut() = None;
                *self.resident_passes.borrow().main_group_cache.borrow_mut() = None;
            }
        }
        self.shadow_map = config;
    }

    /// Set scene MSAA sample count (`1` or `4`). Falls back to `1` if the adapter
    /// does not support `MULTISAMPLE_X4` for the target/depth formats.
    /// Rebuilds scene and world FX pipelines while keeping overlays and weather at 1x.
    pub fn set_msaa_samples(&mut self, samples: u32) -> Result<u32, String> {
        if !matches!(samples, 1 | 4) {
            return Err(format!(
                "Unsupported MSAA sample count {samples}: expected 1 or 4"
            ));
        }
        let actual = if samples == 4 && !self.msaa_x4_supported {
            1
        } else {
            samples
        };
        if actual == self.msaa_samples {
            return Ok(actual);
        }
        let (pipeline, backdrop_pipeline, inspection_cutout_pipeline) = build_scene_pipelines(
            &self.device,
            &self.shader,
            &self.camera_layout,
            &self.texture_layout,
            self.format,
            actual,
        );
        let original_pipelines = build_original_pipelines(
            &self.device,
            &self.shader,
            &self.camera_layout,
            &self.texture_layout,
            &self.material_layout,
            self.format,
            actual,
        );
        self.world_fx.rebuild_pipelines(
            &self.device,
            &self.shader,
            &self.camera_layout,
            &self.texture_layout,
            self.format,
            actual,
        );
        self.pipeline = pipeline;
        self.backdrop_pipeline = backdrop_pipeline;
        self.inspection_cutout_pipeline = inspection_cutout_pipeline;
        self.original_pipelines = original_pipelines;
        self.original_skinned_pipelines.borrow_mut().clear();
        self.msaa_samples = actual;
        *self.depth.borrow_mut() = None;
        *self.msaa_color.borrow_mut() = None;
        *self.planar_target.borrow_mut() = None;
        *self.scene_passes.main_group_cache.borrow_mut() = None;
        *self.resident_passes.borrow().main_group_cache.borrow_mut() = None;
        Ok(actual)
    }

    /// Set texture anisotropic filtering clamp (`1`, `4`, or `16`).
    /// Rebuilds existing texture samplers and bind groups cleanly.
    pub fn set_anisotropy_clamp(&mut self, clamp: u16) {
        let normalized = match clamp {
            16 => 16,
            4 => 4,
            _ => 1,
        };
        if normalized == self.anisotropy_clamp {
            return;
        }
        self.anisotropy_clamp = normalized;
        let mut rebuilt: HashMap<usize, Arc<GpuMaterial>> = HashMap::new();
        let rebuild_mat = |old: &Arc<GpuMaterial>,
                           rebuilt: &mut HashMap<usize, Arc<GpuMaterial>>|
         -> Arc<GpuMaterial> {
            let ptr = Arc::as_ptr(old) as usize;
            if let Some(existing) = rebuilt.get(&ptr) {
                return Arc::clone(existing);
            }
            let sampler =
                create_material_sampler(&self.device, self.linear, old.repeat, normalized);
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.texture_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &old.texture.create_view(&Default::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
            let next = Arc::new(GpuMaterial {
                group,
                texture: old.texture.clone(),
                repeat: old.repeat,
            });
            rebuilt.insert(ptr, Arc::clone(&next));
            next
        };

        for draw in &mut self.draws {
            let same_lighting = Arc::ptr_eq(&draw.lighting_material, &draw.material);
            draw.material = rebuild_mat(&draw.material, &mut rebuilt);
            if same_lighting {
                draw.lighting_material = Arc::clone(&draw.material);
            }
        }
        for slot in self.resident_meshes.iter_mut().flatten() {
            let same_lighting = Arc::ptr_eq(&slot.lighting_material, &slot.material);
            slot.material = rebuild_mat(&slot.material, &mut rebuilt);
            if same_lighting {
                slot.lighting_material = Arc::clone(&slot.material);
            }
        }
        let mut cache = self.materials.borrow_mut();
        cache.retain(|_, cached| cached.source.strong_count() != 0);
        for cached in cache.values_mut() {
            cached.material = rebuild_mat(&cached.material, &mut rebuilt);
        }
    }

    pub fn with_device(
        gpu: RenderDevice,
        scene: &Scene,
        format: wgpu::TextureFormat,
        linear: bool,
    ) -> Result<Self, String> {
        let msaa_x4_supported = gpu.supports_msaa_x4(format);
        let RenderDevice {
            device,
            queue,
            msaa_x4_formats,
            depth_msaa_x4,
        } = gpu;
        let layouts = create_bind_group_layouts(&device);
        let fallbacks = create_default_fallback_resources(&device, &queue, &layouts.material);
        let buffers = create_shared_gpu_buffers(&device, &queue);
        let (camera_group, overlay_group) =
            create_primary_camera_bind_groups(&device, &layouts.camera, &fallbacks, &buffers);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
        });
        let shadow_pipelines = build_shadow_pipelines(&device, &shader, &layouts);
        let (pipeline, backdrop_pipeline, inspection_cutout_pipeline) = build_scene_pipelines(
            &device,
            &shader,
            &layouts.camera,
            &layouts.texture,
            format,
            1,
        );
        let original_pipelines = build_original_pipelines(
            &device,
            &shader,
            &layouts.camera,
            &layouts.texture,
            &layouts.material,
            format,
            1,
        );
        let overlay_pipeline = build_overlay_pipeline(&device, &shader, &layouts, format);
        let ordered_screen_pipeline = ordered_screen::pipeline(
            &device,
            format,
            &layouts.camera,
            &layouts.texture,
            &layouts.material,
        );
        let world_fx = world_fx::WorldFxGpu::new(
            &device,
            &shader,
            &layouts.camera,
            &layouts.texture,
            format,
            1,
        );
        let hud_batch =
            ordered_screen::HudBatchGpu::new(&device, &queue, &layouts.texture, format);
        let lab_weather_pipeline =
            build_lab_weather_pipeline(&device, &shader, &layouts.camera, format);
        let (scene_passes, resident_passes) =
            create_initial_pass_resources(&device, &layouts, &fallbacks, &buffers);
        let mut materials = MaterialCache::new();
        let draws = upload_meshes(
            &device,
            &queue,
            &layouts.texture,
            &layouts.material,
            &fallbacks.default_env_view,
            &fallbacks.default_env_sampler,
            linear,
            1,
            true,
            &scene.meshes,
            &mut materials,
        )?;
        Ok(Self {
            device,
            queue,
            format,
            shader,
            pipeline,
            backdrop_pipeline,
            inspection_cutout_pipeline,
            inspection_alpha_cutout: false,
            overlay_pipeline,
            ordered_screen_pipeline,
            overlay_buffer: buffers.overlay_buffer,
            overlay_group,
            camera_layout: layouts.camera,
            shadow_camera_layout: layouts.shadow_camera,
            camera_buffer: buffers.camera_buffer,
            camera_group,
            lab_buffer: buffers.lab_buffer,
            dynamic_lights_buffer: buffers.dynamic_lights_buffer,
            zero_dynamic_lights_buffer: buffers.zero_dynamic_lights_buffer,
            identity_draw_instance_buffer: buffers.identity_draw_instance_buffer,
            identity_bone_palette_buffer: buffers.identity_bone_palette_buffer,
            default_material_buffer: fallbacks.default_material_buffer,
            default_material_group: fallbacks.default_material_group,
            default_env_view: fallbacks.default_env_view,
            default_env_sampler: fallbacks.default_env_sampler,
            projectors_buffer: buffers.projectors_buffer,
            zero_projectors_buffer: buffers.zero_projectors_buffer,
            projector_atlas_texture: buffers.projector_atlas_texture,
            projector_atlas_view: buffers.projector_atlas_view,
            projector_sampler: buffers.projector_sampler,
            projector_atlas_sources: std::array::from_fn(|_| Weak::new()),
            planar_reflection: PlanarReflectionConfig::default(),
            planar_fallback_view: fallbacks.planar_fallback_view,
            planar_reflection_sampler: fallbacks.planar_reflection_sampler,
            planar_target: RefCell::new(None),
            shadow_map: ShadowMapConfig::default(),
            shadow_fallback_view: fallbacks.shadow_fallback_view,
            shadow_sampler: fallbacks.shadow_sampler,
            shadow_pipeline: shadow_pipelines.shadow,
            shadow_cutout_pipeline: shadow_pipelines.shadow_cutout,
            shadow_skinned_pipeline: shadow_pipelines.shadow_skinned,
            shadow_cutout_skinned_pipeline: shadow_pipelines.shadow_cutout_skinned,
            shadow_target: RefCell::new(None),
            scene_passes,
            resident_passes: RefCell::new(resident_passes),
            resident_meshes: Vec::new(),
            resident_free_list: Vec::new(),
            resident_live_count: 0,
            resident_instances_buffer: RefCell::new(buffers.resident_instances_buffer),
            resident_instances_capacity: Cell::new(resident::INITIAL_RESIDENT_INSTANCES_CAPACITY),
            resident_bones_buffer: RefCell::new(buffers.resident_bones_buffer),
            resident_bones_capacity: Cell::new(resident::INITIAL_RESIDENT_BONES_CAPACITY),
            target_generation: Cell::new(1),
            world_fx,
            hud_batch,
            lab_weather_pipeline,
            lab_environment: LabEnvironment::default(),
            lab_eye: [0.; 3],
            lab_seconds: 0.,
            lab_model_transform: Mat4::IDENTITY,
            lab_hidden_draws: Default::default(),
            draws,
            texture_layout: layouts.texture,
            material_layout: layouts.material,
            original_pipelines,
            original_skinned_pipelines: RefCell::new(HashMap::new()),
            linear,
            anisotropy_clamp: 1,
            msaa_samples: 1,
            msaa_x4_supported,
            msaa_x4_formats,
            depth_msaa_x4,
            materials: RefCell::new(materials),
            lighting_materials: RefCell::new(MaterialCache::new()),
            env_materials: RefCell::new(MaterialCache::new()),
            lighting_uploads: Default::default(),
            depth: RefCell::new(None),
            msaa_color: RefCell::new(None),
        })
    }
    /// Replace a contiguous set of draws on the existing device. Unaffected
    /// draws, camera state and pipelines remain owned by this renderer.
    /// Empty ranges insert draws; an empty slice removes the selected draws.
    /// Invalid input leaves the existing draw list intact.
    pub fn replace_meshes(&mut self, range: Range<usize>, meshes: &[Mesh]) -> Result<(), String> {
        if range.start > range.end || range.end > self.draws.len() {
            return Err("Replacement mesh range is unavailable".into());
        }
        if range.is_empty() && meshes.is_empty() {
            return Ok(());
        }
        let next = upload_meshes(
            &self.device,
            &self.queue,
            &self.texture_layout,
            &self.material_layout,
            &self.default_env_view,
            &self.default_env_sampler,
            self.linear,
            self.anisotropy_clamp,
            true,
            meshes,
            &mut self.materials.borrow_mut(),
        )?;
        self.draws.splice(range, next);
        self.lab_hidden_draws.clear();
        self.materials
            .borrow_mut()
            .retain(|_, cached| cached.source.strong_count() != 0);
        self.lighting_materials
            .borrow_mut()
            .retain(|_, cached| cached.source.strong_count() != 0);
        self.env_materials
            .borrow_mut()
            .retain(|_, cached| cached.source.strong_count() != 0);
        Ok(())
    }
    pub fn render(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        camera: &Camera,
    ) -> wgpu::CommandEncoder {
        if width == 0 || height == 0 {
            return self.device.create_command_encoder(&Default::default());
        }
        self.render_layers_preview(
            view,
            width,
            height,
            camera.matrix(width as f32 / height as f32),
            None,
            true,
            Some(camera.eye.to_array()),
        )
    }
    /// Draw screen-space pixels on a fixed design canvas, preserving its aspect ratio.
    pub fn render_screen(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        design: [f32; 2],
    ) -> wgpu::CommandEncoder {
        if width == 0 || height == 0 {
            return self.device.create_command_encoder(&Default::default());
        }
        self.render_layers_preview(
            view,
            width,
            height,
            screen_matrix(width, height, design),
            None,
            false,
            None,
        )
    }
    /// Replace pixels of an existing material without recreating the device or geometry.
    pub fn update_texture(&self, index: usize, pixels: &Texture) -> Result<(), String> {
        let draw = self.draws.get(index).ok_or("Texture index unavailable")?;
        if pixels.width != draw.material.texture.width()
            || pixels.height != draw.material.texture.height()
            || pixels.rgba.len() != pixels.width as usize * pixels.height as usize * 4
        {
            return Err("Replacement texture dimensions differ".into());
        }
        upload_texture_with_mips(
            &self.queue,
            &draw.material.texture,
            pixels.width,
            pixels.height,
            &pixels.rgba,
            draw.material.texture.mip_level_count(),
        );
        // This mutable upload no longer represents the immutable CPU source.
        // Existing draws keep their shared GPU allocation; a future upload of
        // the old source must not observe the replacement pixels.
        let mut cache = self.materials.borrow_mut();
        let key = (
            draw.source.as_ptr() as usize,
            draw.material.texture.format().is_srgb(),
        );
        if cache
            .get(&key)
            .is_some_and(|cached| Arc::ptr_eq(&cached.material, &draw.material))
        {
            cache.remove(&key);
        }
        Ok(())
    }
    /// Update per-draw scalar/queue/cull decisions without duplicating its GPU
    /// texture or replacing geometry. The source owner supplies a fresh center.
    pub fn update_render_material(
        &mut self,
        index: usize,
        material: RenderMaterial,
    ) -> Result<(), String> {
        if !material.valid() {
            return Err("Invalid render material".into());
        }
        let draw = self.draws.get_mut(index).ok_or("Mesh index unavailable")?;
        draw.policy = material;
        let uniform = draw.material_parameters_uniform();
        self.queue
            .write_buffer(&draw.parameters_buffer, 0, bytemuck::bytes_of(&uniform));
        Ok(())
    }
    /// Set per-draw Fresnel environment reflection strength (`0.0..=1.0`) and RGB tint (`0.0..=2.0`).
    /// Rejects nonfinite or out-of-range values without mutating existing state.
    pub fn set_mesh_reflection(
        &mut self,
        index: usize,
        strength: f32,
        tint: [f32; 3],
    ) -> Result<(), String> {
        if !strength.is_finite()
            || !(0.0..=1.0).contains(&strength)
            || tint
                .into_iter()
                .any(|v| !v.is_finite() || !(0.0..=2.0).contains(&v))
        {
            return Err("Invalid mesh reflection strength or tint".into());
        }
        let draw = self.draws.get_mut(index).ok_or("Mesh index unavailable")?;
        draw.reflection_parameters = [tint[0], tint[1], tint[2], strength];
        let uniform = draw.material_parameters_uniform();
        self.queue
            .write_buffer(&draw.parameters_buffer, 0, bytemuck::bytes_of(&uniform));
        Ok(())
    }
    /// Clear per-draw environment reflection back to default (`strength = 0.0`, white tint).
    pub fn clear_mesh_reflection(&mut self, index: usize) -> Result<(), String> {
        let draw = self.draws.get_mut(index).ok_or("Mesh index unavailable")?;
        draw.reflection_parameters = material::DEFAULT_REFLECTION_PARAMETERS;
        let uniform = draw.material_parameters_uniform();
        self.queue
            .write_buffer(&draw.parameters_buffer, 0, bytemuck::bytes_of(&uniform));
        Ok(())
    }
    pub(crate) fn get_or_upload_env_texture(&self, source: &Arc<Texture>) -> Arc<GpuMaterial> {
        let key = (Arc::as_ptr(source) as usize, false);
        let mut cache = self.env_materials.borrow_mut();
        cache.retain(|_, entry| entry.source.strong_count() != 0);
        if let Some(entry) = cache.get(&key) {
            return Arc::clone(&entry.material);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("4DS environment map texture"),
            size: wgpu::Extent3d {
                width: source.width,
                height: source.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &source.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(source.width * 4),
                rows_per_image: Some(source.height),
            },
            texture.size(),
        );
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("4DS env texture group"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.default_env_sampler),
                },
            ],
        });
        let material = Arc::new(GpuMaterial {
            texture,
            group,
            repeat: [true, true],
        });
        cache.insert(
            key,
            CachedMaterial {
                source: Arc::downgrade(source),
                material: Arc::clone(&material),
            },
        );
        material
    }
    /// Attach or clear (`None`) a real 4DS environment map texture and LS3DF
    /// `EnvProcess` blending settings on a legacy draw.
    pub fn set_mesh_env_map(
        &mut self,
        index: usize,
        env: Option<&MeshEnvMap>,
    ) -> Result<(), String> {
        if index >= self.draws.len() {
            return Err("Mesh index unavailable".into());
        }
        if let Some(env) = env {
            env.validate()?;
            let gpu_env = self.get_or_upload_env_texture(&env.texture);
            let env_view = gpu_env.texture.create_view(&Default::default());
            let draw = &mut self.draws[index];
            draw.env_params = env.packed_env_params();
            draw.env_uv_offset = env.uv_offset;
            draw.env_alpha = Some(env.alpha);
            draw._env_texture = Some(gpu_env);
            draw.parameters = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Per-draw material parameters with env map"),
                layout: &self.material_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: draw.parameters_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&env_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.default_env_sampler),
                    },
                ],
            });
            let uniform = draw.material_parameters_uniform();
            self.queue
                .write_buffer(&draw.parameters_buffer, 0, bytemuck::bytes_of(&uniform));
        } else {
            let draw = &mut self.draws[index];
            draw.env_params = [0.0; 4];
            draw.env_uv_offset = [0.0; 2];
            draw.env_alpha = None;
            draw._env_texture = None;
            draw.parameters = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Per-draw material parameters"),
                layout: &self.material_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: draw.parameters_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.default_env_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.default_env_sampler),
                    },
                ],
            });
            let uniform = draw.material_parameters_uniform();
            self.queue
                .write_buffer(&draw.parameters_buffer, 0, bytemuck::bytes_of(&uniform));
        }
        self.env_materials
            .borrow_mut()
            .retain(|_, cached| cached.source.strong_count() != 0);
        Ok(())
    }
    /// Mark or unmark a legacy draw as a planar reflector (water / `I3D_mirror`),
    /// preventing self-reflection without hiding env-mapped chrome vehicles.
    pub fn set_mesh_planar_reflector(&mut self, index: usize, is_planar: bool) {
        let Some(draw) = self.draws.get_mut(index) else {
            return;
        };
        if draw.is_planar_reflector == is_planar {
            return;
        }
        draw.is_planar_reflector = is_planar;
        let uniform = draw.material_parameters_uniform();
        self.queue
            .write_buffer(&draw.parameters_buffer, 0, bytemuck::bytes_of(&uniform));
    }
    /// Mark or unmark a legacy draw as exempt from distance and layered fog (`VISF_NO_FOG`).
    pub fn set_mesh_no_fog(&mut self, index: usize, no_fog: bool) {
        let Some(draw) = self.draws.get_mut(index) else {
            return;
        };
        if draw.no_fog == no_fog {
            return;
        }
        draw.no_fog = no_fog;
        let uniform = draw.material_parameters_uniform();
        self.queue
            .write_buffer(&draw.parameters_buffer, 0, bytemuck::bytes_of(&uniform));
    }
    /// Upload per-vertex smooth normals for an existing draw. Unchanged bytes
    /// perform zero GPU writes; nonfinite values or count mismatches fail cleanly.
    pub fn set_mesh_normals(&mut self, index: usize, normals: &[[f32; 3]]) -> Result<(), String> {
        let draw = self.draws.get_mut(index).ok_or("Mesh index unavailable")?;
        if normals.len() != draw.vertex_count {
            return Err("Mesh normal count differs".into());
        }
        if normals.iter().flatten().any(|v| !v.is_finite()) {
            return Err("Mesh normals contain nonfinite values".into());
        }
        let incoming: &[u8] = bytemuck::cast_slice(normals);
        if draw.normal_bytes.as_slice() == incoming {
            return Ok(());
        }
        draw.normal_bytes.copy_from_slice(incoming);
        self.queue
            .write_buffer(&draw.normal_vertex, 0, &draw.normal_bytes);
        Ok(())
    }
    /// Clear per-vertex smooth normals back to zero (restoring derivative face normals).
    pub fn clear_mesh_normals(&mut self, index: usize) -> Result<(), String> {
        let draw = self.draws.get_mut(index).ok_or("Mesh index unavailable")?;
        if draw.normal_bytes.iter().all(|&b| b == 0) {
            return Ok(());
        }
        draw.normal_bytes.fill(0);
        self.queue
            .write_buffer(&draw.normal_vertex, 0, &draw.normal_bytes);
        Ok(())
    }
    /// Queue replacement vertices for an existing draw, preserving its topology and material.
    ///
    /// Updates take effect on the next queue submission, like `update_texture`.
    /// The caller owns pose evaluation and coordinate conversion. This upload
    /// interface does not implement or approximate original animation behavior.
    pub fn update_mesh_vertices(&self, index: usize, vertices: &[Vertex]) -> Result<(), String> {
        let draw = self.draws.get(index).ok_or("Mesh index unavailable")?;
        validate_vertex_replacement(draw.vertex_count, vertices)?;
        draw.bounding_sphere.set(compute_bounding_sphere(vertices));
        self.queue
            .write_buffer(&draw.vertex, 0, bytemuck::cast_slice(vertices));
        Ok(())
    }
    fn depth_view(&self, width: u32, height: u32) -> wgpu::TextureView {
        let mut cached = self.depth.borrow_mut();
        if let Some(target) = cached.as_ref().filter(|target| {
            target.size == [width, height] && target.sample_count == self.msaa_samples
        }) {
            return target.view.clone();
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Scene depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: self.msaa_samples,
            dimension: wgpu::TextureDimension::D2,
            format: material::ORIGINAL_DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        *cached = Some(DepthTarget {
            size: [width, height],
            sample_count: self.msaa_samples,
            view: view.clone(),
        });
        view
    }
    fn msaa_color_view(&self, width: u32, height: u32) -> Option<wgpu::TextureView> {
        if self.msaa_samples <= 1 {
            return None;
        }
        let mut cached = self.msaa_color.borrow_mut();
        if let Some(target) = cached.as_ref().filter(|target| {
            target.size == [width, height] && target.sample_count == self.msaa_samples
        }) {
            return Some(target.view.clone());
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Scene MSAA color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: self.msaa_samples,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        *cached = Some(MsaaColorTarget {
            size: [width, height],
            sample_count: self.msaa_samples,
            view: view.clone(),
        });
        Some(view)
    }
    fn next_target_generation(&self) -> u64 {
        let next = self.target_generation.get().wrapping_add(1).max(1);
        self.target_generation.set(next);
        next
    }
    fn shadow_map_view(&self, resolution: u32) -> (wgpu::TextureView, u64) {
        let mut cached = self.shadow_target.borrow_mut();
        if let Some(target) = cached
            .as_ref()
            .filter(|target| target.resolution == resolution)
        {
            return (target.view.clone(), target.generation);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Sun shadow map depth"),
            size: wgpu::Extent3d {
                width: resolution,
                height: resolution,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let generation = self.next_target_generation();
        *cached = Some(ShadowMapTarget {
            resolution,
            generation,
            _texture: texture,
            view: view.clone(),
        });
        (view, generation)
    }
    fn sun_view_projection(&self, camera_forward: Option<Vec3>) -> SunShadowProjection {
        compute_sun_shadow_projection(self.lab_environment, self.shadow_map, camera_forward)
    }
    fn planar_reflection_target(
        &self,
        width: u32,
        height: u32,
    ) -> (
        wgpu::TextureView,
        Option<wgpu::TextureView>,
        wgpu::TextureView,
        u64,
    ) {
        let mut cached = self.planar_target.borrow_mut();
        if let Some(target) = cached
            .as_ref()
            .filter(|t| t.size == [width, height] && t.sample_count == self.msaa_samples)
        {
            return (
                target.color_view.clone(),
                target.msaa_color_view.clone(),
                target.depth_view.clone(),
                target.generation,
            );
        }
        let color_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Planar reflection color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());
        let msaa_color_view = if self.msaa_samples > 1 {
            let msaa_tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Planar reflection MSAA color"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: self.msaa_samples,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            Some(msaa_tex.create_view(&Default::default()))
        } else {
            None
        };
        let depth_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Planar reflection depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: self.msaa_samples,
            dimension: wgpu::TextureDimension::D2,
            format: material::ORIGINAL_DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());
        let generation = self.next_target_generation();
        *cached = Some(PlanarReflectionTarget {
            size: [width, height],
            sample_count: self.msaa_samples,
            generation,
            color_view: color_view.clone(),
            msaa_color_view: msaa_color_view.clone(),
            depth_view: depth_view.clone(),
        });
        (color_view, msaa_color_view, depth_view, generation)
    }
    /// Render a scene followed by the final mesh as an alpha-composited design-canvas overlay.
    pub fn render_with_overlay(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        camera: &Camera,
        design: [f32; 2],
    ) -> wgpu::CommandEncoder {
        if width == 0 || height == 0 {
            return self.device.create_command_encoder(&Default::default());
        }
        self.render_layers_preview(
            view,
            width,
            height,
            camera.matrix(width as f32 / height as f32),
            Some(design),
            true,
            Some(camera.eye.to_array()),
        )
    }
    fn render_layers_preview(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        matrix: Mat4,
        overlay: Option<[f32; 2]>,
        preview: bool,
        eye: Option<[f32; 3]>,
    ) -> wgpu::CommandEncoder {
        if width == 0 || height == 0 {
            return self.device.create_command_encoder(&Default::default());
        }
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::cast_slice(&matrix.to_cols_array()),
        );
        self.queue.write_buffer(
            &self.lab_buffer,
            0,
            bytemuck::bytes_of(&self.lab_uniform(width, height, preview, preview, eye, false)),
        );
        let depth_view = self.depth_view(width, height);
        let msaa_view = self.msaa_color_view(width, height);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let (color_view, resolve_target) = match &msaa_view {
                Some(msaa) => (msaa, Some(view)),
                None => (view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.lab_clear_color(preview)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(if self.inspection_alpha_cutout {
                &self.inspection_cutout_pipeline
            } else {
                &self.pipeline
            });
            pass.set_bind_group(0, &self.camera_group, &[]);
            let count = self
                .draws
                .len()
                .saturating_sub(usize::from(overlay.is_some()));
            let mut current_cull = None;
            let sort_matrix = if preview {
                matrix * self.lab_model_transform
            } else {
                matrix
            };
            for index in self.draw_order(count, sort_matrix) {
                let draw = &self.draws[index];
                match draw.policy {
                    RenderMaterial::Legacy => pass.set_pipeline(if self.inspection_alpha_cutout {
                        &self.inspection_cutout_pipeline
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
                        pass.set_pipeline(&self.original_pipelines[&(key, true)]);
                        pass.set_bind_group(2, &draw.parameters, &[]);
                        pass.set_bind_group(3, &draw.lighting_material.group, &[]);
                        pass.set_vertex_buffer(1, draw.lighting_vertex.slice(..));
                        pass.set_vertex_buffer(2, draw.normal_vertex.slice(..));
                    }
                    RenderMaterial::Original(m) => {
                        current_cull = (!m.two_sided).then_some(m.front_face);
                        pass.set_pipeline(&self.original_pipelines[&(m.into(), true)]);
                        pass.set_bind_group(2, &draw.parameters, &[]);
                        pass.set_bind_group(3, &draw.lighting_material.group, &[]);
                        pass.set_vertex_buffer(1, draw.lighting_vertex.slice(..));
                        pass.set_vertex_buffer(2, draw.normal_vertex.slice(..));
                    }
                }
                if preview && self.lab_hidden_draws.contains(&index) {
                    continue;
                }
                pass.set_bind_group(1, &draw.material.group, &[]);
                pass.set_vertex_buffer(0, draw.vertex.slice(..));
                pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..draw.count, 0, 0..1);
            }
            if preview {
                self.world_fx.draw(&mut pass, &self.camera_group);
            }
        }
        if preview {
            self.render_lab_precipitation(
                &mut encoder,
                view,
                &self.camera_group,
                [0, 0, width, height],
            );
        }
        if let Some(design) = overlay {
            self.render_overlay(&mut encoder, view, width, height, design);
        }
        encoder
    }
    fn render_overlay(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        design: [f32; 2],
    ) {
        self.queue.write_buffer(
            &self.overlay_buffer,
            0,
            bytemuck::cast_slice(&screen_matrix(width, height, design).to_cols_array()),
        );
        if let Some(draw) = self.draws.last() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Menu overlay"),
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
            pass.set_pipeline(&self.overlay_pipeline);
            pass.set_bind_group(0, &self.overlay_group, &[]);
            pass.set_bind_group(1, &draw.material.group, &[]);
            pass.set_vertex_buffer(0, draw.vertex.slice(..));
            pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..draw.count, 0, 0..1);
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_main_pass_bind_group(
        &self,
        passes: &ScenePassResources,
        label: &str,
        instances_buffer: &wgpu::Buffer,
        bones_buffer: &wgpu::Buffer,
        planar: Option<(&wgpu::TextureView, u64)>,
        shadow: Option<(&wgpu::TextureView, u64)>,
    ) -> wgpu::BindGroup {
        let desired_planar_id = planar.map(|(_, gen)| gen);
        let desired_shadow_id = shadow.map(|(_, gen)| gen);
        let mut cache = passes.main_group_cache.borrow_mut();
        let rebuild = match cache.as_ref() {
            Some(entry) => {
                entry.planar_id != desired_planar_id || entry.shadow_id != desired_shadow_id
            }
            None => true,
        };
        if rebuild {
            let refl_tex_view = planar
                .map(|(v, _)| v)
                .unwrap_or(&self.planar_fallback_view);
            let shadow_tex_view = shadow
                .map(|(v, _)| v)
                .unwrap_or(&self.shadow_fallback_view);
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.camera_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: passes.main_camera_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: passes.main_lab_buffer.as_entire_binding(),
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
                        resource: wgpu::BindingResource::Sampler(&self.planar_reflection_sampler),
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
                        resource: instances_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: bones_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: self.projectors_buffer.as_entire_binding(),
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
            *cache = Some(MainPassBindGroupCache {
                planar_id: desired_planar_id,
                shadow_id: desired_shadow_id,
                bind_group,
            });
        }
        cache.as_ref().expect("populated cache").bind_group.clone()
    }
    fn compare_draw_order(&self, a: usize, b: usize, matrix: Mat4) -> std::cmp::Ordering {
        compare_material_draw_order(self.draws[a].policy, a, self.draws[b].policy, b, matrix)
    }
    fn draw_order(&self, count: usize, matrix: Mat4) -> Vec<usize> {
        let mut order: Vec<_> = (0..count).collect();
        order.sort_by(|&a, &b| self.compare_draw_order(a, b, matrix));
        order
    }
    pub fn capture(
        &self,
        width: u32,
        height: u32,
        camera: &Camera,
        path: &Path,
    ) -> Result<(), String> {
        let rgba = self.readback(width, height, camera)?;
        write_capture(width, height, &rgba, path)
    }
    pub fn capture_screen(
        &self,
        width: u32,
        height: u32,
        design: [f32; 2],
        path: &Path,
    ) -> Result<(), String> {
        let rgba = self.readback_screen(width, height, design)?;
        write_capture(width, height, &rgba, path)
    }
    pub fn capture_with_overlay(
        &self,
        width: u32,
        height: u32,
        camera: &Camera,
        design: [f32; 2],
        path: &Path,
    ) -> Result<(), String> {
        let rgba = self.readback_using(width, height, |view| {
            Ok(self.render_with_overlay(view, width, height, camera, design))
        })?;
        write_capture(width, height, &rgba, path)
    }
    #[cfg(test)]
    fn readback_matrix(
        &self,
        width: u32,
        height: u32,
        matrix: Mat4,
        overlay: Option<[f32; 2]>,
    ) -> Result<Vec<u8>, String> {
        self.readback_using(width, height, |view| {
            Ok(self.render_layers_preview(view, width, height, matrix, overlay, true, None))
        })
    }
    fn readback_using(
        &self,
        width: u32,
        height: u32,
        render: impl FnOnce(&wgpu::TextureView) -> Result<wgpu::CommandEncoder, String>,
    ) -> Result<Vec<u8>, String> {
        self.readback_texture_using(width, height, |texture| {
            render(&texture.create_view(&Default::default()))
        })
    }
    fn readback_texture_using(
        &self,
        width: u32,
        height: u32,
        render: impl FnOnce(&wgpu::Texture) -> Result<wgpu::CommandEncoder, String>,
    ) -> Result<Vec<u8>, String> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            return Err("Capture size outside supported range".into());
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let row = (width * 4 + 255) & !255;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = render(&texture)?;
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            texture.size(),
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|_| "Capture readback disconnected")?
            .map_err(|_| "Capture readback failed")?;
        let mapped = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for bytes in mapped.chunks_exact(row as usize) {
            rgba.extend_from_slice(&bytes[..width as usize * 4]);
        }
        drop(mapped);
        buffer.unmap();
        if matches!(
            self.format,
            wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
        ) {
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        Ok(rgba)
    }
    /// Offscreen RGBA8 readback of the same scene/pipeline used for presentation.
    pub fn readback(&self, width: u32, height: u32, camera: &Camera) -> Result<Vec<u8>, String> {
        self.readback_using(width, height, |view| {
            Ok(self.render(view, width, height, camera))
        })
    }
    pub fn readback_screen(
        &self,
        width: u32,
        height: u32,
        design: [f32; 2],
    ) -> Result<Vec<u8>, String> {
        self.readback_using(width, height, |view| {
            Ok(self.render_screen(view, width, height, design))
        })
    }
}
fn write_capture(width: u32, height: u32, rgba: &[u8], path: &Path) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|_| "Cannot create capture output")?;
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .map_err(|_| "Cannot write capture header")?
        .write_image_data(rgba)
        .map_err(|_| "Cannot write capture image")?;
    Ok(())
}

fn create_material_sampler(
    device: &wgpu::Device,
    linear: bool,
    repeat: [bool; 2],
    anisotropy_clamp: u16,
) -> wgpu::Sampler {
    let filter = if linear || anisotropy_clamp > 1 {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    };
    let mipmap_filter = if linear || anisotropy_clamp > 1 {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    };
    device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter,
        anisotropy_clamp: anisotropy_clamp.max(1),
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
    })
}

struct BindGroupLayouts {
    camera: wgpu::BindGroupLayout,
    shadow_camera: wgpu::BindGroupLayout,
    texture: wgpu::BindGroupLayout,
    material: wgpu::BindGroupLayout,
}

fn create_camera_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: std::num::NonZeroU64::new(80),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: std::num::NonZeroU64::new(
                        std::mem::size_of::<resident::GpuDrawInstance>() as u64,
                    ),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 8,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: std::num::NonZeroU64::new(128),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 9,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: std::num::NonZeroU64::new(
                        std::mem::size_of::<projectors::ProjectorsUniform>() as u64,
                    ),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 10,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 11,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn create_bind_group_layouts(device: &wgpu::Device) -> BindGroupLayouts {
    let camera = create_camera_bind_group_layout(device);
    let shadow_camera = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Sun shadow camera layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: std::num::NonZeroU64::new(
                        std::mem::size_of::<resident::GpuDrawInstance>() as u64,
                    ),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 8,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: std::num::NonZeroU64::new(128),
                },
                count: None,
            },
        ],
    });
    let texture = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let material = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Original material parameters"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    BindGroupLayouts {
        camera,
        shadow_camera,
        texture,
        material,
    }
}

struct DefaultFallbackResources {
    planar_fallback_view: wgpu::TextureView,
    planar_reflection_sampler: wgpu::Sampler,
    shadow_fallback_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    default_env_view: wgpu::TextureView,
    default_env_sampler: wgpu::Sampler,
    default_material_buffer: wgpu::Buffer,
    default_material_group: wgpu::BindGroup,
}

fn create_1x1_rgba_texture_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    rgba: [u8; 4],
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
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
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        texture.size(),
    );
    texture.create_view(&Default::default())
}

fn create_default_fallback_resources(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    material_layout: &wgpu::BindGroupLayout,
) -> DefaultFallbackResources {
    let planar_fallback_view =
        create_1x1_rgba_texture_view(device, queue, "Planar reflection fallback 1x1", [0, 0, 0, 255]);
    let planar_reflection_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Planar reflection sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    let shadow_fallback_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Sun shadow map fallback 1x1"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let shadow_fallback_view = shadow_fallback_texture.create_view(&Default::default());
    {
        let mut init_encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Initialize fallback shadow depth"),
        });
        let _pass = init_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Clear fallback shadow depth"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &shadow_fallback_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        drop(_pass);
        queue.submit(Some(init_encoder.finish()));
    }
    let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Sun shadow comparison sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        compare: Some(wgpu::CompareFunction::LessEqual),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    let default_env_view = create_1x1_rgba_texture_view(
        device,
        queue,
        "Default env map 1x1 white",
        [255, 255, 255, 255],
    );
    let default_env_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Default env map sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Nearest,
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        ..Default::default()
    });
    let default_material_uniform =
        material::MaterialParametersUniform::from_material(RenderMaterial::Legacy);
    let default_material_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Default material uniform"),
        contents: bytemuck::bytes_of(&default_material_uniform),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let default_material_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Default material bind group"),
        layout: material_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: default_material_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&default_env_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&default_env_sampler),
            },
        ],
    });
    DefaultFallbackResources {
        planar_fallback_view,
        planar_reflection_sampler,
        shadow_fallback_view,
        shadow_sampler,
        default_env_view,
        default_env_sampler,
        default_material_buffer,
        default_material_group,
    }
}

struct SharedGpuBuffers {
    camera_buffer: wgpu::Buffer,
    lab_buffer: wgpu::Buffer,
    overlay_buffer: wgpu::Buffer,
    dynamic_lights_buffer: wgpu::Buffer,
    zero_dynamic_lights_buffer: wgpu::Buffer,
    identity_draw_instance_buffer: wgpu::Buffer,
    identity_bone_palette_buffer: wgpu::Buffer,
    resident_instances_buffer: wgpu::Buffer,
    resident_bones_buffer: wgpu::Buffer,
    projectors_buffer: wgpu::Buffer,
    zero_projectors_buffer: wgpu::Buffer,
    projector_atlas_texture: wgpu::Texture,
    projector_atlas_view: wgpu::TextureView,
    projector_sampler: wgpu::Sampler,
}

fn create_shared_gpu_buffers(device: &wgpu::Device, queue: &wgpu::Queue) -> SharedGpuBuffers {
    let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let lab_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Engine Lab presentation uniform"),
        size: std::mem::size_of::<lab_environment::LabUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let overlay_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Screen projection"),
        contents: bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let zero_lights = world_fx::DynamicLightsStorage::default();
    let dynamic_lights_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Dynamic world lights"),
        contents: bytemuck::bytes_of(&zero_lights),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    });
    let zero_dynamic_lights_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Zero dynamic lights"),
        contents: bytemuck::bytes_of(&zero_lights),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let identity_draw_instance_buffer =
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Identity draw instance storage"),
            contents: bytemuck::bytes_of(&resident::GpuDrawInstance::IDENTITY),
            usage: wgpu::BufferUsages::STORAGE,
        });
    let identity_bone_palette_buffer =
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Identity bone palette storage"),
            contents: bytemuck::bytes_of(&resident::GpuBoneMatrixPair::IDENTITY),
            usage: wgpu::BufferUsages::STORAGE,
        });
    let resident_instances_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Resident draw instances storage"),
        size: (resident::INITIAL_RESIDENT_INSTANCES_CAPACITY
            * std::mem::size_of::<resident::GpuDrawInstance>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let resident_bones_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Resident bone matrices storage"),
        size: (resident::INITIAL_RESIDENT_BONES_CAPACITY
            * std::mem::size_of::<resident::GpuBoneMatrixPair>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let zero_projectors = projectors::ProjectorsUniform::default();
    let projectors_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Scene projectors uniform"),
        contents: bytemuck::bytes_of(&zero_projectors),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let zero_projectors_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Zero scene projectors uniform"),
        contents: bytemuck::bytes_of(&zero_projectors),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let (projector_atlas_texture, projector_atlas_view, projector_sampler) =
        projectors::create_projector_atlas(device, queue);
    SharedGpuBuffers {
        camera_buffer,
        lab_buffer,
        overlay_buffer,
        dynamic_lights_buffer,
        zero_dynamic_lights_buffer,
        identity_draw_instance_buffer,
        identity_bone_palette_buffer,
        resident_instances_buffer,
        resident_bones_buffer,
        projectors_buffer,
        zero_projectors_buffer,
        projector_atlas_texture,
        projector_atlas_view,
        projector_sampler,
    }
}

fn create_primary_camera_bind_groups(
    device: &wgpu::Device,
    camera_layout: &wgpu::BindGroupLayout,
    fallbacks: &DefaultFallbackResources,
    buffers: &SharedGpuBuffers,
) -> (wgpu::BindGroup, wgpu::BindGroup) {
    let build_group =
        |camera_buf: &wgpu::Buffer, lights_buf: &wgpu::Buffer, projectors_buf: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: camera_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: camera_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: buffers.lab_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: lights_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(
                            &fallbacks.planar_fallback_view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(
                            &fallbacks.planar_reflection_sampler,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(
                            &fallbacks.shadow_fallback_view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::Sampler(&fallbacks.shadow_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: buffers.identity_draw_instance_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: buffers.identity_bone_palette_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: projectors_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 10,
                        resource: wgpu::BindingResource::TextureView(&buffers.projector_atlas_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 11,
                        resource: wgpu::BindingResource::Sampler(&buffers.projector_sampler),
                    },
                ],
            })
        };
    let camera_group = build_group(
        &buffers.camera_buffer,
        &buffers.dynamic_lights_buffer,
        &buffers.projectors_buffer,
    );
    let overlay_group = build_group(
        &buffers.overlay_buffer,
        &buffers.zero_dynamic_lights_buffer,
        &buffers.zero_projectors_buffer,
    );
    (camera_group, overlay_group)
}

struct ShadowPipelines {
    shadow: wgpu::RenderPipeline,
    shadow_skinned: wgpu::RenderPipeline,
    shadow_cutout: wgpu::RenderPipeline,
    shadow_cutout_skinned: wgpu::RenderPipeline,
}

fn build_shadow_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layouts: &BindGroupLayouts,
) -> ShadowPipelines {
    let shadow_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Sun shadow pipeline layout"),
        bind_group_layouts: &[&layouts.shadow_camera],
        push_constant_ranges: &[],
    });
    let shadow_depth_stencil = Some(wgpu::DepthStencilState {
        format: wgpu::TextureFormat::Depth32Float,
        depth_write_enabled: true,
        depth_compare: wgpu::CompareFunction::LessEqual,
        stencil: Default::default(),
        bias: wgpu::DepthBiasState {
            constant: 2,
            slope_scale: 1.5,
            clamp: 0.0,
        },
    });
    let shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Sun shadow depth pass"),
        layout: Some(&shadow_pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_shadow"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: 20,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
            }],
            compilation_options: Default::default(),
        },
        fragment: None,
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: shadow_depth_stencil.clone(),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    let shadow_skinned = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Sun shadow skinned depth pass"),
        layout: Some(&shadow_pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_shadow_skinned"),
            buffers: &[
                wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<resident::SkinWeightVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![5 => Uint16x2, 6 => Float32],
                },
            ],
            compilation_options: Default::default(),
        },
        fragment: None,
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: shadow_depth_stencil.clone(),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    let shadow_cutout_pipeline_layout =
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Sun shadow cutout pipeline layout"),
            bind_group_layouts: &[&layouts.shadow_camera, &layouts.texture, &layouts.material],
            push_constant_ranges: &[],
        });
    let shadow_cutout = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Sun shadow alpha cutout pass"),
        layout: Some(&shadow_cutout_pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_shadow_cutout"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: 20,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_shadow_cutout"),
            targets: &[],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: shadow_depth_stencil.clone(),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    let shadow_cutout_skinned = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Sun shadow alpha cutout skinned pass"),
        layout: Some(&shadow_cutout_pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_shadow_cutout_skinned"),
            buffers: &[
                wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<resident::SkinWeightVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![5 => Uint16x2, 6 => Float32],
                },
            ],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_shadow_cutout"),
            targets: &[],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: shadow_depth_stencil,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    ShadowPipelines {
        shadow,
        shadow_skinned,
        shadow_cutout,
        shadow_cutout_skinned,
    }
}

fn build_overlay_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layouts: &BindGroupLayouts,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[&layouts.camera, &layouts.texture],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: 20,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if format.is_srgb() {
                "fragment"
            } else {
                "fragment_overlay_unorm"
            }),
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
    })
}

fn build_lab_weather_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    camera_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let weather_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Engine Lab precipitation layout"),
        bind_group_layouts: &[camera_layout],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Engine Lab screen-space precipitation preview"),
        layout: Some(&weather_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex_weather"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fragment_weather"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

fn create_initial_pass_resources(
    device: &wgpu::Device,
    layouts: &BindGroupLayouts,
    fallbacks: &DefaultFallbackResources,
    buffers: &SharedGpuBuffers,
) -> (ScenePassResources, ScenePassResources) {
    let scene_passes = create_scene_pass_resources(
        device,
        &layouts.shadow_camera,
        &layouts.camera,
        &buffers.dynamic_lights_buffer,
        &buffers.zero_dynamic_lights_buffer,
        &fallbacks.planar_fallback_view,
        &fallbacks.planar_reflection_sampler,
        &fallbacks.shadow_fallback_view,
        &fallbacks.shadow_sampler,
        &buffers.identity_draw_instance_buffer,
        &buffers.identity_bone_palette_buffer,
        &buffers.projectors_buffer,
        &buffers.zero_projectors_buffer,
        &buffers.projector_atlas_view,
        &buffers.projector_sampler,
    );
    let resident_passes = create_scene_pass_resources(
        device,
        &layouts.shadow_camera,
        &layouts.camera,
        &buffers.dynamic_lights_buffer,
        &buffers.zero_dynamic_lights_buffer,
        &fallbacks.planar_fallback_view,
        &fallbacks.planar_reflection_sampler,
        &fallbacks.shadow_fallback_view,
        &fallbacks.shadow_sampler,
        &buffers.resident_instances_buffer,
        &buffers.resident_bones_buffer,
        &buffers.projectors_buffer,
        &buffers.zero_projectors_buffer,
        &buffers.projector_atlas_view,
        &buffers.projector_sampler,
    );
    (scene_passes, resident_passes)
}

fn build_scene_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    camera_layout: &wgpu::BindGroupLayout,
    texture_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> (
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
) {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[camera_layout, texture_layout],
        push_constant_ranges: &[],
    });
    let scene_pipeline = |fragment_entry, depth_enabled| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(if depth_enabled {
                    "vertex_lab"
                } else {
                    "vertex"
                }),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fragment_entry),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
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
                depth_write_enabled: depth_enabled,
                depth_compare: if depth_enabled {
                    wgpu::CompareFunction::Less
                } else {
                    wgpu::CompareFunction::Always
                },
                stencil: Default::default(),
                bias: Default::default(),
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
    (
        scene_pipeline("fragment_lab", true),
        scene_pipeline("fragment", false),
        scene_pipeline("fragment_inspection_cutout", true),
    )
}

fn build_original_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    camera_layout: &wgpu::BindGroupLayout,
    texture_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> HashMap<(PipelineKey, bool), wgpu::RenderPipeline> {
    let original_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Original material pipeline layout"),
        bind_group_layouts: &[
            camera_layout,
            texture_layout,
            material_layout,
            texture_layout,
        ],
        push_constant_ranges: &[],
    });
    let mut original_pipelines = HashMap::new();
    for depth_enabled in [true, false] {
        for alpha in [
            AlphaMode::Opaque,
            AlphaMode::ColorKey,
            AlphaMode::Blend,
            AlphaMode::Additive,
        ] {
            for two_sided in [false, true] {
                for front_face in [FrontFace::CounterClockwise, FrontFace::Clockwise] {
                    for visual_z_bias in [false, true] {
                        let key = PipelineKey {
                            alpha,
                            two_sided,
                            front_face,
                            visual_z_bias,
                        };
                        let pipeline =
                            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                                label: Some("Original material draw"),
                                layout: Some(&original_layout),
                                vertex: wgpu::VertexState {
                                    module: shader,
                                    entry_point: Some("vertex_original"),
                                    buffers: &[
                                        wgpu::VertexBufferLayout {
                                            array_stride: 20,
                                            step_mode: wgpu::VertexStepMode::Vertex,
                                            attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2],
                                        },
                                        wgpu::VertexBufferLayout {
                                            array_stride: 24,
                                            step_mode: wgpu::VertexStepMode::Vertex,
                                            attributes: &wgpu::vertex_attr_array![2=>Float32x2,3=>Float32x4],
                                        },
                                        wgpu::VertexBufferLayout {
                                            array_stride: 12,
                                            step_mode: wgpu::VertexStepMode::Vertex,
                                            attributes: &wgpu::vertex_attr_array![4=>Float32x3],
                                        },
                                    ],
                                    compilation_options: Default::default(),
                                },
                                fragment: Some(wgpu::FragmentState {
                                    module: shader,
                                    entry_point: Some(if format.is_srgb() {
                                        "fragment_original_srgb"
                                    } else {
                                        "fragment_original"
                                    }),
                                    targets: &[Some(wgpu::ColorTargetState {
                                        format,
                                        blend: material::blend(alpha),
                                        write_mask: wgpu::ColorWrites::ALL,
                                    })],
                                    compilation_options: Default::default(),
                                }),
                                primitive: wgpu::PrimitiveState {
                                    cull_mode: (!two_sided).then_some(wgpu::Face::Back),
                                    front_face: match front_face {
                                        FrontFace::CounterClockwise => wgpu::FrontFace::Ccw,
                                        FrontFace::Clockwise => wgpu::FrontFace::Cw,
                                    },
                                    ..Default::default()
                                },
                                depth_stencil: Some(wgpu::DepthStencilState {
                                    format: material::ORIGINAL_DEPTH_FORMAT,
                                    depth_write_enabled: depth_enabled
                                        && !matches!(
                                            key.alpha,
                                            AlphaMode::Blend | AlphaMode::Additive
                                        ),
                                    depth_compare: if depth_enabled {
                                        wgpu::CompareFunction::LessEqual
                                    } else {
                                        wgpu::CompareFunction::Always
                                    },
                                    stencil: Default::default(),
                                    bias: material::visual_depth_bias(
                                        material::ORIGINAL_DEPTH_FORMAT,
                                        visual_z_bias,
                                    ),
                                }),
                                multisample: wgpu::MultisampleState {
                                    count: sample_count,
                                    mask: !0,
                                    alpha_to_coverage_enabled: false,
                                },
                                multiview: None,
                                cache: None,
                            });
                        original_pipelines.insert((key, depth_enabled), pipeline);
                    }
                }
            }
        }
    }
    original_pipelines
}

fn build_original_skinned_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    camera_layout: &wgpu::BindGroupLayout,
    texture_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    sample_count: u32,
    key: PipelineKey,
    depth_enabled: bool,
) -> wgpu::RenderPipeline {
    let original_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Original skinned material pipeline layout"),
        bind_group_layouts: &[
            camera_layout,
            texture_layout,
            material_layout,
            texture_layout,
        ],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Original skinned material draw"),
        layout: Some(&original_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex_original_skinned"),
            buffers: &[
                wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2],
                },
                wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![2=>Float32x2,3=>Float32x4],
                },
                wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![4=>Float32x3],
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<resident::SkinWeightVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![5=>Uint16x2,6=>Float32],
                },
            ],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if format.is_srgb() {
                "fragment_original_srgb"
            } else {
                "fragment_original"
            }),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: material::blend(key.alpha),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: (!key.two_sided).then_some(wgpu::Face::Back),
            front_face: match key.front_face {
                FrontFace::CounterClockwise => wgpu::FrontFace::Ccw,
                FrontFace::Clockwise => wgpu::FrontFace::Cw,
            },
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: material::ORIGINAL_DEPTH_FORMAT,
            depth_write_enabled: depth_enabled
                && !matches!(key.alpha, AlphaMode::Blend | AlphaMode::Additive),
            depth_compare: if depth_enabled {
                wgpu::CompareFunction::LessEqual
            } else {
                wgpu::CompareFunction::Always
            },
            stencil: Default::default(),
            bias: material::visual_depth_bias(material::ORIGINAL_DEPTH_FORMAT, key.visual_z_bias),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview: None,
        cache: None,
    })
}

fn create_pass_uniform_slot(
    device: &wgpu::Device,
    camera_layout: &wgpu::BindGroupLayout,
    lights: &wgpu::Buffer,
    planar_view: &wgpu::TextureView,
    planar_sampler: &wgpu::Sampler,
    shadow_view: &wgpu::TextureView,
    shadow_sampler: &wgpu::Sampler,
    draw_instances: &wgpu::Buffer,
    bone_matrices: &wgpu::Buffer,
    projectors: &wgpu::Buffer,
    projector_atlas_view: &wgpu::TextureView,
    projector_sampler: &wgpu::Sampler,
    label: &str,
) -> PassUniformSlot {
    let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let lab_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: std::mem::size_of::<lab_environment::LabUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: camera_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: lab_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: lights.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(planar_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(planar_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(shadow_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(shadow_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: draw_instances.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: bone_matrices.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: projectors.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: wgpu::BindingResource::TextureView(projector_atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: wgpu::BindingResource::Sampler(projector_sampler),
            },
        ],
    });
    PassUniformSlot {
        camera_buffer,
        lab_buffer,
        bind_group,
    }
}

fn create_scene_pass_resources(
    device: &wgpu::Device,
    shadow_camera_layout: &wgpu::BindGroupLayout,
    camera_layout: &wgpu::BindGroupLayout,
    dynamic_lights: &wgpu::Buffer,
    zero_lights: &wgpu::Buffer,
    planar_fallback_view: &wgpu::TextureView,
    planar_sampler: &wgpu::Sampler,
    shadow_fallback_view: &wgpu::TextureView,
    shadow_sampler: &wgpu::Sampler,
    draw_instances: &wgpu::Buffer,
    bone_matrices: &wgpu::Buffer,
    projectors: &wgpu::Buffer,
    zero_projectors: &wgpu::Buffer,
    projector_atlas_view: &wgpu::TextureView,
    projector_sampler: &wgpu::Sampler,
) -> ScenePassResources {
    let shadow_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Persistent sun shadow camera uniform"),
        contents: bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let shadow_camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Persistent sun shadow camera group"),
        layout: shadow_camera_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: shadow_camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: draw_instances.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: bone_matrices.as_entire_binding(),
            },
        ],
    });
    let planar_backdrop = create_pass_uniform_slot(
        device,
        camera_layout,
        zero_lights,
        planar_fallback_view,
        planar_sampler,
        shadow_fallback_view,
        shadow_sampler,
        draw_instances,
        bone_matrices,
        zero_projectors,
        projector_atlas_view,
        projector_sampler,
        "Persistent planar reflection backdrop pass",
    );
    let planar_main = create_pass_uniform_slot(
        device,
        camera_layout,
        dynamic_lights,
        planar_fallback_view,
        planar_sampler,
        shadow_fallback_view,
        shadow_sampler,
        draw_instances,
        bone_matrices,
        projectors,
        projector_atlas_view,
        projector_sampler,
        "Persistent planar reflection main pass",
    );
    let backdrop = create_pass_uniform_slot(
        device,
        camera_layout,
        zero_lights,
        planar_fallback_view,
        planar_sampler,
        shadow_fallback_view,
        shadow_sampler,
        draw_instances,
        bone_matrices,
        zero_projectors,
        projector_atlas_view,
        projector_sampler,
        "Persistent canonical backdrop pass",
    );
    let main_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Persistent canonical main pass camera"),
        contents: bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let main_lab_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Persistent canonical main pass lab"),
        size: std::mem::size_of::<lab_environment::LabUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let near = create_pass_uniform_slot(
        device,
        camera_layout,
        dynamic_lights,
        planar_fallback_view,
        planar_sampler,
        shadow_fallback_view,
        shadow_sampler,
        draw_instances,
        bone_matrices,
        projectors,
        projector_atlas_view,
        projector_sampler,
        "Persistent canonical near pass",
    );
    ScenePassResources {
        shadow_camera_buffer,
        shadow_camera_group,
        planar_backdrop,
        planar_main,
        backdrop,
        main_camera_buffer,
        main_lab_buffer,
        main_group_cache: RefCell::new(None),
        near,
    }
}

fn compute_sun_shadow_projection(
    env: LabEnvironment,
    shadow_map: ShadowMapConfig,
    camera_forward: Option<Vec3>,
) -> SunShadowProjection {
    let azimuth = env.sun_azimuth_degrees.to_radians();
    let elevation = env.sun_elevation_degrees.to_radians();
    let mut sun_dir = Vec3::new(
        elevation.cos() * azimuth.sin(),
        elevation.sin(),
        elevation.cos() * azimuth.cos(),
    );
    if !sun_dir.is_finite() || sun_dir.length_squared() < 1e-6 {
        sun_dir = Vec3::new(0.4, 0.85, 0.35);
    }
    sun_dir.y = sun_dir.y.max(0.05);
    sun_dir = sun_dir.normalize();
    let focus = Vec3::from_array(shadow_map.focus_center);
    let half_extent = shadow_map.half_extent;
    let center = match camera_forward {
        Some(fwd) if fwd.is_finite() && fwd.length_squared() > 1e-6 => {
            focus + fwd.normalize() * (half_extent * 0.35)
        }
        _ => focus,
    };
    let up_hint = if sun_dir.y.abs() > 0.98 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    // Orthonormal light basis matching Mat4::look_at_rh(sun_eye, snapped_center, up_hint).
    let light_forward = -sun_dir;
    let right = light_forward.cross(up_hint).normalize();
    let light_up = right.cross(light_forward);
    // Snap light-space XY center to exact shadow-texel increments to eliminate shadow swimming.
    let texel_size = (2.0 * half_extent) / shadow_map.resolution.max(1) as f32;
    let snapped_x = (center.dot(right) / texel_size).round() * texel_size;
    let snapped_y = (center.dot(light_up) / texel_size).round() * texel_size;
    let snapped_z = center.dot(sun_dir);
    let snapped_center = right * snapped_x + light_up * snapped_y + sun_dir * snapped_z;
    let sun_eye = snapped_center + sun_dir * (half_extent * 2.0);
    let view = Mat4::look_at_rh(sun_eye, snapped_center, up_hint);
    let proj = Mat4::orthographic_rh(
        -half_extent,
        half_extent,
        -half_extent,
        half_extent,
        0.1,
        half_extent * 4.0,
    );
    SunShadowProjection {
        view_proj: proj * view,
        right,
        up: light_up,
        sun_dir,
        snapped_center,
        half_extent,
    }
}

fn compute_bounding_sphere(vertices: &[Vertex]) -> [f32; 4] {
    if vertices.is_empty() {
        return [0.0; 4];
    }
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for v in vertices {
        let p = Vec3::from_array(v.position);
        min = min.min(p);
        max = max.max(p);
    }
    let center = (min + max) * 0.5;
    let mut max_dist_sq = 0.0f32;
    for v in vertices {
        let d2 = (Vec3::from_array(v.position) - center).length_squared();
        if d2 > max_dist_sq {
            max_dist_sq = d2;
        }
    }
    [center.x, center.y, center.z, max_dist_sq.sqrt()]
}

/// Alpha-aware box-filter downsampling for one mip level.
/// Weights RGB by alpha so transparent texels do not bleed dark halos into
/// ColorKey / alpha-tested foliage edges, while averaging alpha cleanly.
fn downsample_mip_rgba(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst: &mut Vec<u8>,
    dst_w: u32,
    dst_h: u32,
) {
    dst.clear();
    dst.resize(dst_w as usize * dst_h as usize * 4, 0);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    for dy in 0..dh {
        let y0 = dy * 2;
        let y1 = if dy + 1 == dh && sh > 1 {
            sh
        } else {
            (y0 + 2).min(sh)
        };
        for dx in 0..dw {
            let x0 = dx * 2;
            let x1 = if dx + 1 == dw && sw > 1 {
                sw
            } else {
                (x0 + 2).min(sw)
            };
            let mut sum_a = 0u32;
            let mut sum_r = 0u32;
            let mut sum_g = 0u32;
            let mut sum_b = 0u32;
            let mut raw_r = 0u32;
            let mut raw_g = 0u32;
            let mut raw_b = 0u32;
            let mut count = 0u32;
            for sy in y0..y1 {
                let row = sy * sw;
                for sx in x0..x1 {
                    let off = (row + sx) * 4;
                    let r = u32::from(src[off]);
                    let g = u32::from(src[off + 1]);
                    let b = u32::from(src[off + 2]);
                    let a = u32::from(src[off + 3]);
                    sum_a += a;
                    sum_r += r * a;
                    sum_g += g * a;
                    sum_b += b * a;
                    raw_r += r;
                    raw_g += g;
                    raw_b += b;
                    count += 1;
                }
            }
            let out_off = (dy * dw + dx) * 4;
            let out_a = ((sum_a + count / 2) / count) as u8;
            let (out_r, out_g, out_b) = if let Some(denom) = std::num::NonZeroU32::new(sum_a) {
                let half = sum_a / 2;
                (
                    ((sum_r + half) / denom.get()) as u8,
                    ((sum_g + half) / denom.get()) as u8,
                    ((sum_b + half) / denom.get()) as u8,
                )
            } else {
                (
                    ((raw_r + count / 2) / count) as u8,
                    ((raw_g + count / 2) / count) as u8,
                    ((raw_b + count / 2) / count) as u8,
                )
            };
            dst[out_off] = out_r;
            dst[out_off + 1] = out_g;
            dst[out_off + 2] = out_b;
            dst[out_off + 3] = out_a;
        }
    }
}

fn upload_texture_with_mips(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    rgba: &[u8],
    mip_level_count: u32,
) {
    let mut mip_w = width;
    let mut mip_h = height;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(mip_w * 4),
            rows_per_image: Some(mip_h),
        },
        wgpu::Extent3d {
            width: mip_w,
            height: mip_h,
            depth_or_array_layers: 1,
        },
    );
    if mip_level_count <= 1 {
        return;
    }
    let mut prev: Vec<u8> = Vec::new();
    let mut curr: Vec<u8> = Vec::new();
    for level in 1..mip_level_count {
        let src = if level == 1 { rgba } else { &prev };
        let next_w = (mip_w / 2).max(1);
        let next_h = (mip_h / 2).max(1);
        downsample_mip_rgba(src, mip_w, mip_h, &mut curr, next_w, next_h);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &curr,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(next_w * 4),
                rows_per_image: Some(next_h),
            },
            wgpu::Extent3d {
                width: next_w,
                height: next_h,
                depth_or_array_layers: 1,
            },
        );
        std::mem::swap(&mut prev, &mut curr);
        mip_w = next_w;
        mip_h = next_h;
    }
}

fn should_generate_mipmaps(
    generate_mipmaps: bool,
    material: RenderMaterial,
    repeat: [bool; 2],
) -> bool {
    generate_mipmaps && !(matches!(material, RenderMaterial::Legacy) && !repeat[0] && !repeat[1])
}

fn upload_meshes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
    default_env_view: &wgpu::TextureView,
    default_env_sampler: &wgpu::Sampler,
    linear: bool,
    anisotropy_clamp: u16,
    generate_mipmaps: bool,
    meshes: &[Mesh],
    materials: &mut MaterialCache,
) -> Result<Vec<Draw>, String> {
    let mut draws = Vec::new();
    // Validate the whole replacement before allocating or changing the cache.
    for mesh in meshes {
        if !mesh.material.valid() {
            return Err("Invalid render material".into());
        }
        if mesh.indices.is_empty()
            || mesh.indices.len() % 3 != 0
            || mesh
                .indices
                .iter()
                .any(|&i| i as usize >= mesh.vertices.len())
        {
            return Err("Invalid mesh triangle indices".into());
        }
        if mesh
            .vertices
            .iter()
            .any(|v| v.position.iter().chain(&v.uv).any(|x| !x.is_finite()))
        {
            return Err("Nonfinite mesh vertex".into());
        }
        let tex = mesh
            .texture
            .as_ref()
            .ok_or("Mesh material has no texture or diffuse color")?;
        if tex.width == 0
            || tex.height == 0
            || tex.width > 8192
            || tex.height > 8192
            || tex.rgba.len() != tex.width as usize * tex.height as usize * 4
        {
            return Err("Invalid texture dimensions or data".into());
        }
        u32::try_from(mesh.indices.len()).map_err(|_| "Too many indices")?;
    }
    materials.retain(|_, cached| cached.source.strong_count() != 0);
    for mesh in meshes {
        let tex = mesh
            .texture
            .as_ref()
            .ok_or("Mesh material has no texture or diffuse color")?;
        let srgb = matches!(mesh.material, RenderMaterial::Legacy);
        let key = (Arc::as_ptr(tex) as usize, srgb);
        let mip_level_count =
            if should_generate_mipmaps(generate_mipmaps, mesh.material, tex.repeat) {
                tex.width.max(tex.height).ilog2() + 1
            } else {
                1
            };
        let material = if let Some(cached) = materials
            .get(&key)
            .filter(|cached| cached.material.texture.mip_level_count() >= mip_level_count)
        {
            Arc::clone(&cached.material)
        } else {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: tex.width,
                    height: tex.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: if srgb {
                    wgpu::TextureFormat::Rgba8UnormSrgb
                } else {
                    wgpu::TextureFormat::Rgba8Unorm
                },
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: if srgb {
                    &[wgpu::TextureFormat::Rgba8Unorm]
                } else {
                    &[]
                },
            });
            upload_texture_with_mips(
                queue,
                &texture,
                tex.width,
                tex.height,
                &tex.rgba,
                mip_level_count,
            );
            let sampler = create_material_sampler(device, linear, tex.repeat, anisotropy_clamp);
            let material = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: texture_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &texture.create_view(&Default::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
            let material = Arc::new(GpuMaterial {
                texture,
                group: material,
                repeat: tex.repeat,
            });
            materials.insert(
                key,
                CachedMaterial {
                    source: Arc::downgrade(tex),
                    material: Arc::clone(&material),
                },
            );
            material
        };
        let ordered_raw_group = ordered_screen::raw_texture_group(
            device,
            texture_layout,
            &material.texture,
            linear,
            tex.repeat,
        );
        let initial_uniform = material::MaterialParametersUniform::from_material(mesh.material);
        let parameters_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Per-draw material parameters"),
            contents: bytemuck::bytes_of(&initial_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let parameters = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Per-draw material parameters"),
            layout: material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: parameters_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(default_env_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(default_env_sampler),
                },
            ],
        });
        let lighting_vertices = vec![[0f32, 0., 0., 0., 0., 1.]; mesh.vertices.len()];
        let lighting_vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Default original lighting vertices"),
            contents: bytemuck::cast_slice(&lighting_vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let normal_bytes = vec![0u8; mesh.vertices.len() * std::mem::size_of::<[f32; 3]>()];
        let normal_vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Default mesh vertex normals"),
            contents: &normal_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let bounding_sphere = Cell::new(compute_bounding_sphere(&mesh.vertices));
        draws.push(Draw {
            vertex: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            }),
            vertex_count: mesh.vertices.len(),
            index: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            count: mesh
                .indices
                .len()
                .try_into()
                .map_err(|_| "Too many indices")?,
            lighting_material: Arc::clone(&material),
            lighting_atlas_source: Weak::new(),
            lighting_vertices,
            lighting_vertex,
            lighting_parameters: [0., 1., 1.],
            reflection_parameters: material::DEFAULT_REFLECTION_PARAMETERS,
            env_params: [0.0; 4],
            env_uv_offset: [0.0; 2],
            env_alpha: None,
            is_planar_reflector: false,
            no_fog: false,
            _env_texture: None,
            normal_vertex,
            normal_bytes,
            bounding_sphere,
            ordered_raw_group,
            material,
            source: Arc::downgrade(tex),
            parameters,
            parameters_buffer,
            policy: mesh.material,
        });
    }
    Ok(draws)
}
fn validate_vertex_replacement(expected: usize, vertices: &[Vertex]) -> Result<(), String> {
    if vertices.len() != expected {
        return Err("Replacement vertex count differs".into());
    }
    if vertices
        .iter()
        .any(|v| v.position.iter().chain(&v.uv).any(|x| !x.is_finite()))
    {
        return Err("Replacement vertices contain nonfinite values".into());
    }
    Ok(())
}
fn screen_matrix(width: u32, height: u32, design: [f32; 2]) -> Mat4 {
    if width == 0
        || height == 0
        || !design[0].is_finite()
        || !design[1].is_finite()
        || design[0] <= 0.0
        || design[1] <= 0.0
    {
        return Mat4::IDENTITY;
    }
    let scale = (width as f32 / design[0]).min(height as f32 / design[1]);
    let x = design[0] * scale / width as f32;
    let y = design[1] * scale / height as f32;
    let matrix = Mat4::from_scale(Vec3::new(x, y, 1.0))
        * Mat4::orthographic_rh(0.0, design[0], design[1], 0.0, -1.0, 1.0);
    if matrix.is_finite() {
        matrix
    } else {
        Mat4::IDENTITY
    }
}
pub fn instance() -> wgpu::Instance {
    #[cfg(windows)]
    let backends =
        wgpu::Backends::VULKAN.with_env() & (wgpu::Backends::VULKAN | wgpu::Backends::DX12);
    #[cfg(not(windows))]
    let backends = wgpu::Backends::VULKAN | wgpu::Backends::METAL;
    wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Explicitly opt in: the workspace logic suite must also run without a GPU.
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn gpu_resources_survive_replacement_and_invalidate_mutable_uploads() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .expect("GPU resource test requires a graphics adapter");
        let source = Arc::new(Texture {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
            repeat: [true; 2],
        });
        let mesh = || Mesh {
            material: Default::default(),
            vertices: vec![
                Vertex {
                    position: [0., 0., 0.],
                    uv: [0.; 2],
                },
                Vertex {
                    position: [1., 0., 0.],
                    uv: [0.; 2],
                },
                Vertex {
                    position: [0., 1., 0.],
                    uv: [0.; 2],
                },
            ],
            indices: vec![0, 1, 2],
            texture: Some(Arc::clone(&source)),
        };
        let scene = Scene {
            meshes: vec![mesh(), mesh()],
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        let first = Arc::clone(&renderer.draws[0].material);
        assert!(Arc::ptr_eq(&first, &renderer.draws[1].material));
        renderer.replace_meshes(0..2, &[mesh()]).unwrap();
        assert!(Arc::ptr_eq(&first, &renderer.draws[0].material));
        assert_eq!(renderer.materials.borrow().len(), 1);

        let mut invalid = mesh();
        invalid.indices[0] = 99;
        assert!(renderer.replace_meshes(0..1, &[invalid]).is_err());
        assert!(Arc::ptr_eq(&first, &renderer.draws[0].material));

        renderer
            .update_texture(
                0,
                &Texture {
                    width: 1,
                    height: 1,
                    rgba: vec![0, 0, 0, 255],
                    repeat: [true; 2],
                },
            )
            .unwrap();
        assert!(renderer.materials.borrow().is_empty());
        renderer.replace_meshes(1..1, &[mesh()]).unwrap();
        assert!(!Arc::ptr_eq(&first, &renderer.draws[1].material));
        let pristine = Arc::clone(&renderer.draws[1].material);
        // A further edit of the old generation must not evict the original
        // source's newer, untouched allocation from the cache.
        renderer
            .update_texture(
                0,
                &Texture {
                    width: 1,
                    height: 1,
                    rgba: vec![128, 0, 0, 255],
                    repeat: [true; 2],
                },
            )
            .unwrap();
        renderer.replace_meshes(2..2, &[mesh()]).unwrap();
        assert!(Arc::ptr_eq(&pristine, &renderer.draws[2].material));

        let depth = renderer.depth_view(32, 16);
        assert_eq!(depth, renderer.depth_view(32, 16));
        assert_ne!(depth, renderer.depth_view(16, 32));
        drop(scene);
        drop(source);
        renderer.replace_meshes(0..3, &[]).unwrap();
        assert!(renderer.materials.borrow().is_empty());
        renderer.device.poll(wgpu::Maintain::Wait);
    }

    #[test]
    fn replacement_geometry_preserves_topology_and_requires_finite_attributes() {
        let valid = Vertex {
            position: [1.0, -2.0, 3.0],
            uv: [0.0, 1.0],
        };
        assert!(validate_vertex_replacement(3, &[valid; 3]).is_ok());
        assert!(validate_vertex_replacement(3, &[valid; 2]).is_err());
        assert!(validate_vertex_replacement(3, &[valid; 4]).is_err());
        let mut invalid = [valid; 3];
        invalid[2].position[0] = f32::NAN;
        assert!(validate_vertex_replacement(3, &invalid).is_err());
        invalid[2] = valid;
        invalid[2].uv[1] = f32::INFINITY;
        assert!(validate_vertex_replacement(3, &invalid).is_err());
    }

    #[test]
    fn horizontal_lod_fov_matches_actual_projection_for_square_and_wide_viewports() {
        let mut camera = Camera {
            vertical_fov_radians: 50f32.to_radians(),
            eye: Vec3::Z,
            target: Vec3::ZERO,
            up: Vec3::Y,
            near: 0.1,
            far: 100.,
        };
        for degrees in [30.0f32, 50., 100.] {
            camera.vertical_fov_radians = degrees.to_radians();
            camera.validate().unwrap();
            for viewport in [[100, 100], [1600, 900]] {
                let aspect = viewport[0] as f32 / viewport[1] as f32;
                let horizontal = camera.horizontal_fov_radians(viewport).unwrap();
                let projection = camera.matrix(aspect);
                assert!((projection.x_axis.x - 1. / (horizontal * 0.5).tan()).abs() < 1e-6);
            }
        }
        assert!(
            (camera.horizontal_fov_radians([100, 100]).unwrap() - camera.vertical_fov_radians())
                .abs()
                < 1e-6
        );
        assert!(
            camera.horizontal_fov_radians([1600, 900]).unwrap() > camera.vertical_fov_radians()
        );
        assert!(camera.horizontal_fov_radians([0, 100]).is_err());
    }
    #[test]
    fn invalid_fov_is_rejected_before_projection_or_lod_selection() {
        let mut camera = Camera {
            eye: Vec3::Z,
            target: Vec3::ZERO,
            up: Vec3::Y,
            near: 0.1,
            far: 100.,
            vertical_fov_radians: 50f32.to_radians(),
        };
        camera.validate().unwrap();
        for fov in [0., -0.1, std::f32::consts::PI, f32::INFINITY, f32::NAN] {
            camera.vertical_fov_radians = fov;
            assert!(camera.validate().is_err());
            assert!(camera.horizontal_fov_radians([960, 640]).is_err());
        }
    }

    #[test]
    fn authored_camera_rejects_collapsed_and_vertical_bases() {
        let mut camera = Camera {
            vertical_fov_radians: 50f32.to_radians(),
            eye: Vec3::splat(1.0e30),
            target: Vec3::splat(1.0e30),
            up: Vec3::Y,
            near: 0.1,
            far: 100.0,
        };
        assert!(camera.validate().is_err());
        camera.eye = Vec3::ZERO;
        camera.target = Vec3::Y;
        assert!(camera.validate().is_err());
        camera.target = Vec3::Z;
        assert!(camera.validate().is_ok());
    }
    #[test]
    fn fitted_camera_contains_all_fixture_vertices_in_depth_and_view() {
        let scene = Scene {
            meshes: vec![Mesh {
                material: Default::default(),
                vertices: [-1.0, 1.0]
                    .into_iter()
                    .flat_map(|x| {
                        [-2.0, 2.0].into_iter().flat_map(move |y| {
                            [-3.0, 3.0].into_iter().map(move |z| Vertex {
                                position: [x, y, z],
                                uv: [0.0; 2],
                            })
                        })
                    })
                    .collect(),
                indices: vec![],
                texture: None,
            }],
        };
        let camera = Camera::fit(&scene).unwrap();
        for vertex in &scene.meshes[0].vertices {
            let clip = camera.matrix(1.5) * Vec3::from_array(vertex.position).extend(1.0);
            let ndc = clip.truncate() / clip.w;
            assert!(ndc.x.abs() < 1.0 && ndc.y.abs() < 1.0);
            assert!((0.0..1.0).contains(&ndc.z));
        }
    }

    #[test]
    fn huge_finite_constant_coordinates_cannot_collapse_eye_to_target() {
        let scene = Scene {
            meshes: vec![Mesh {
                material: Default::default(),
                vertices: vec![Vertex {
                    position: [1.0e30; 3],
                    uv: [0.0; 2],
                }],
                indices: vec![],
                texture: None,
            }],
        };
        assert!(Camera::fit(&scene).is_err());
    }

    #[test]
    fn empty_or_nonfinite_geometry_cannot_produce_a_camera() {
        assert!(Camera::fit(&Scene { meshes: vec![] }).is_err());
        let invalid = Scene {
            meshes: vec![Mesh {
                material: Default::default(),
                vertices: vec![Vertex {
                    position: [f32::NAN, 0.0, 0.0],
                    uv: [0.0; 2],
                }],
                indices: vec![],
                texture: None,
            }],
        };
        assert!(Camera::fit(&invalid).is_err());
    }

    #[test]
    fn screen_matrix_guards_zero_viewport_and_nonpositive_or_nonfinite_design() {
        for (w, h, design) in [
            (0, 600, [800.0, 600.0]),
            (800, 0, [800.0, 600.0]),
            (800, 600, [0.0, 600.0]),
            (800, 600, [800.0, -1.0]),
            (800, 600, [f32::NAN, 600.0]),
            (800, 600, [800.0, f32::INFINITY]),
            (800, 600, [f32::MIN_POSITIVE, 600.0]),
        ] {
            let m = screen_matrix(w, h, design);
            assert!(
                m.is_finite(),
                "nonfinite matrix for ({w}, {h}, {design:?}): {m:?}"
            );
        }
        assert!(screen_matrix(800, 600, [800.0, 600.0]).is_finite());
    }

    #[test]
    fn mipmap_box_filter_is_alpha_aware_and_handles_odd_dimensions() {
        // 1) Opaque 2x2 averages cleanly.
        let opaque = [
            100, 50, 0, 255, 200, 150, 100, 255, 100, 50, 0, 255, 200, 150, 100, 255,
        ];
        let mut out = Vec::new();
        downsample_mip_rgba(&opaque, 2, 2, &mut out, 1, 1);
        assert_eq!(out, vec![150, 100, 50, 255]);

        // 2) ColorKey foliage edge: 2 green opaque texels + 2 transparent black texels.
        //    Alpha averages to 128, while alpha-weighted RGB retains pure green with zero dark halo!
        let foliage = [20, 180, 30, 255, 0, 0, 0, 0, 0, 0, 0, 0, 20, 180, 30, 255];
        downsample_mip_rgba(&foliage, 2, 2, &mut out, 1, 1);
        assert_eq!(out, vec![20, 180, 30, 128]);

        // 3) All-transparent block falls back to unweighted RGB cleanly without divide-by-zero.
        let transparent = [10, 20, 30, 0, 30, 40, 50, 0, 10, 20, 30, 0, 30, 40, 50, 0];
        downsample_mip_rgba(&transparent, 2, 2, &mut out, 1, 1);
        assert_eq!(out, vec![20, 30, 40, 0]);

        // 4) Odd 3x3 -> 1x1 covers all 9 texels cleanly.
        let mut odd = vec![0u8; 3 * 3 * 4];
        for px in odd.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[90, 180, 27, 255]);
        }
        downsample_mip_rgba(&odd, 3, 3, &mut out, 1, 1);
        assert_eq!(out, vec![90, 180, 27, 255]);

        // 5) Rectangular 4x1 -> 2x1 -> 1x1.
        let strip = [
            0, 0, 0, 255, 200, 100, 50, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        ];
        downsample_mip_rgba(&strip, 4, 1, &mut out, 2, 1);
        assert_eq!(out, vec![100, 50, 25, 255, 255, 255, 255, 255]);
    }

    #[test]
    fn mipmap_policy_skips_non_repeating_legacy_quads_and_keeps_scene_textures() {
        let original = RenderMaterial::Original(OriginalMaterial {
            color: [1.0; 4],
            alpha: AlphaMode::Opaque,
            queue: MaterialQueue::Opaque,
            has_texture: true,
            color_key_reference: 0,
            two_sided: false,
            front_face: FrontFace::CounterClockwise,
            visual_z_bias: false,
            sort_center: [0.0; 3],
        });
        let original_null = RenderMaterial::OriginalNull {
            color: [1.0; 4],
            visual_z_bias: false,
            sort_center: [0.0; 3],
        };
        // Non-repeating Legacy quads (HUD overlay, FMV video quads, menu screens) stay single-mip.
        assert!(!should_generate_mipmaps(
            true,
            RenderMaterial::Legacy,
            [false, false]
        ));
        // Repeating Legacy 3D textures and Original/OriginalNull scene textures generate mipmaps.
        assert!(should_generate_mipmaps(
            true,
            RenderMaterial::Legacy,
            [true, true]
        ));
        assert!(should_generate_mipmaps(
            true,
            RenderMaterial::Legacy,
            [true, false]
        ));
        assert!(should_generate_mipmaps(true, original, [false, false]));
        assert!(should_generate_mipmaps(true, original, [true, true]));
        assert!(should_generate_mipmaps(true, original_null, [false, false]));
        // Explicit generate_mipmaps = false (OrderedScreenBatch) always stays single-mip.
        assert!(!should_generate_mipmaps(false, original, [true, true]));
        assert!(!should_generate_mipmaps(
            false,
            RenderMaterial::Legacy,
            [true, true]
        ));
    }

    #[test]
    fn bounding_sphere_and_shadow_frustum_culling_accept_inside_and_reject_outside() {
        let verts = [
            [-2.0, -1.0, -3.0],
            [4.0, 5.0, 3.0],
            [-2.0, 5.0, -3.0],
            [4.0, -1.0, 3.0],
        ]
        .map(|position| Vertex {
            position,
            uv: [0.0, 0.0],
        });
        let sphere = compute_bounding_sphere(&verts);
        assert!((sphere[0] - 1.0).abs() < 1e-5);
        assert!((sphere[1] - 2.0).abs() < 1e-5);
        assert!((sphere[2] - 0.0).abs() < 1e-5);
        let expected_r = (3.0f32 * 3.0 + 3.0 * 3.0 + 3.0 * 3.0).sqrt();
        assert!((sphere[3] - expected_r).abs() < 1e-5);

        let proj = SunShadowProjection {
            view_proj: Mat4::IDENTITY,
            right: Vec3::X,
            up: Vec3::Z,
            sun_dir: Vec3::Y,
            snapped_center: Vec3::ZERO,
            half_extent: 20.0,
        };
        assert!(proj.intersects_sphere([0.0, 0.0, 0.0, 1.0]));
        assert!(proj.intersects_sphere([20.9, 0.0, 0.0, 1.0]));
        assert!(!proj.intersects_sphere([22.0, 0.0, 0.0, 1.0]));
        assert!(!proj.intersects_sphere([0.0, 0.0, -25.0, 2.0]));
        // Beyond far plane (dist_from_sun = 40 - (-50) = 90 > 80 + 1).
        assert!(!proj.intersects_sphere([0.0, -50.0, 0.0, 1.0]));
        // Behind near plane (dist_from_sun = 40 - 45 = -5, -5 + 1 < 0.1).
        assert!(!proj.intersects_sphere([0.0, 45.0, 0.0, 1.0]));
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn gpu_mipmaps_generate_full_chain_for_scene_textures_and_single_mip_for_1x1_and_hud() {
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .expect("GPU mipmap test requires a graphics adapter");
        // 16x16 high-frequency checkerboard (alternating black and white pixels).
        let mut checker = Vec::with_capacity(16 * 16 * 4);
        for y in 0..16u32 {
            for x in 0..16u32 {
                let c = if (x + y) % 2 == 0 { 255u8 } else { 0u8 };
                checker.extend_from_slice(&[c, c, c, 255]);
            }
        }
        let checker_tex = Arc::new(Texture {
            width: 16,
            height: 16,
            rgba: checker,
            repeat: [true; 2],
        });
        let unit_tex = Arc::new(Texture {
            width: 1,
            height: 1,
            rgba: vec![200, 100, 50, 255],
            repeat: [false; 2],
        });
        let checker_quad = Mesh {
            vertices: [
                ([-1.0, -1.0, 0.0], [0.0, 16.0]),
                ([1.0, -1.0, 0.0], [16.0, 16.0]),
                ([1.0, 1.0, 0.0], [16.0, 0.0]),
                ([-1.0, 1.0, 0.0], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::clone(&checker_tex)),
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
        };
        let unit_quad = Mesh {
            texture: Some(unit_tex),
            ..Mesh {
                vertices: checker_quad.vertices.clone(),
                indices: checker_quad.indices.clone(),
                texture: None,
                material: checker_quad.material,
            }
        };
        let legacy_screen_tex = Arc::new(Texture {
            width: 16,
            height: 16,
            rgba: vec![128; 16 * 16 * 4],
            repeat: [false; 2],
        });
        let legacy_screen_quad = Mesh {
            vertices: checker_quad.vertices.clone(),
            indices: checker_quad.indices.clone(),
            texture: Some(legacy_screen_tex),
            material: RenderMaterial::Legacy,
        };
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &Scene {
                meshes: vec![checker_quad, unit_quad, legacy_screen_quad],
            },
            wgpu::TextureFormat::Rgba8Unorm,
            true,
        ))
        .unwrap();
        // 16x16 scene texture gets full 5-level mip chain; 1x1 and non-repeating Legacy 2D screen quad stay at 1 mip.
        assert_eq!(renderer.draws[0].material.texture.mip_level_count(), 5);
        assert_eq!(renderer.draws[1].material.texture.mip_level_count(), 1);
        assert_eq!(renderer.draws[2].material.texture.mip_level_count(), 1);
        renderer.set_anisotropy_clamp(4);

        // Fresh 16x16 HUD texture uploaded via OrderedScreenBatch stays at mip_level_count == 1.
        let hud_tex = Arc::new(Texture {
            width: 16,
            height: 16,
            rgba: vec![255; 16 * 16 * 4],
            repeat: [false; 2],
        });
        let mut hud_batch = renderer.ordered_screen_batch();
        hud_batch
            .push(Mesh {
                vertices: [
                    ([0.0, 0.0, 0.0], [0.0, 0.0]),
                    ([16.0, 0.0, 0.0], [1.0, 0.0]),
                    ([16.0, 16.0, 0.0], [1.0, 1.0]),
                    ([0.0, 16.0, 0.0], [0.0, 1.0]),
                ]
                .map(|(position, uv)| Vertex { position, uv })
                .to_vec(),
                indices: vec![0, 1, 2, 0, 2, 3],
                texture: Some(hud_tex),
                material: RenderMaterial::Legacy,
            })
            .unwrap();
        // Verify cache entry created for HUD texture has mip_level_count == 1.
        assert!(renderer
            .materials
            .borrow()
            .values()
            .any(|cached| cached.material.texture.width() == 16
                && cached.material.texture.mip_level_count() == 1));
        drop(hud_batch);

        // Draw heavily minified checkerboard (16 repeats across 32 pixels = 8 texels/pixel -> mip 3+).
        // With generated mipmaps, center pixel must average to mid-gray (~128) instead of 0 or 255.
        let frame = SceneRenderFrame {
            initial_cull: None,
            viewport: [0, 0, 32, 32],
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
        let rgba = renderer.readback_scene_frame(32, 32, &frame).unwrap();
        let center = &rgba[(16 * 32 + 16) * 4..(16 * 32 + 16) * 4 + 4];
        assert!(
            center[0].abs_diff(128) <= 6
                && center[1].abs_diff(128) <= 6
                && center[2].abs_diff(128) <= 6,
            "expected filtered mid-gray from generated mipmaps: {center:?}"
        );

        // update_texture must regenerate all mip levels so minified view updates cleanly to red.
        let mut solid_red = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..256 {
            solid_red.extend_from_slice(&[240, 20, 20, 255]);
        }
        renderer
            .update_texture(
                0,
                &Texture {
                    width: 16,
                    height: 16,
                    rgba: solid_red,
                    repeat: [true; 2],
                },
            )
            .unwrap();
        let updated = renderer.readback_scene_frame(32, 32, &frame).unwrap();
        let red_center = &updated[(16 * 32 + 16) * 4..(16 * 32 + 16) * 4 + 4];
        assert!(
            red_center[0].abs_diff(240) <= 3 && red_center[1].abs_diff(20) <= 3,
            "expected update_texture to update mip chain: {red_center:?}"
        );
    }
}

#[cfg(test)]
mod material_gpu_tests;
