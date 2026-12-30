//! GPU-resident static/dynamic/skinned meshes and per-draw instance rendering.
use super::*;
use std::sync::LazyLock;

pub const INITIAL_RESIDENT_INSTANCES_CAPACITY: usize = 8192;
pub const INITIAL_RESIDENT_BONES_CAPACITY: usize = 8192;

/// `GpuDrawInstance::skin_params[2]` flag bit 0: read material parameters from `GpuDrawInstance`.
pub const DRAW_INSTANCE_FLAG_USE_INSTANCE_MATERIAL: u32 = 1 << 0;
/// `GpuDrawInstance::skin_params[2]` flag bit 1: suppress baked lightmap/vertex lighting (`cutoff.y = 0.0`).
pub const DRAW_INSTANCE_FLAG_SUPPRESS_BAKED_LIGHTING: u32 = 1 << 1;

/// Handle referencing a GPU-resident mesh uploaded via [`Renderer::upload_resident_mesh`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ResidentMeshId(pub u32);

/// Per-draw GPU storage buffer record (224 bytes, std430-compatible).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuDrawInstance {
    pub model: [[f32; 4]; 4],
    pub normal_mat: [[f32; 4]; 4],
    pub mat_color: [f32; 4],
    pub mat_cutoff: [f32; 4],
    pub mat_reflection: [f32; 4],
    /// `[has_env_tex (0/1), env_mode, env_blend, env_scale]`
    pub mat_env_params: [f32; 4],
    /// `[no_fog (0/1), is_planar_reflector (0/1), env_u_ofs, env_v_ofs]`
    pub mat_flags: [f32; 4],
    /// `[bone_offset, bone_count, flags, reserved]`
    /// - `flags` bit 0: read material from `GpuDrawInstance` instead of `@group(2) material`
    /// - `flags` bit 1: suppress baked lightmap/vertex lighting (`cutoff.y = 0.0`)
    pub skin_params: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<GpuDrawInstance>() == 224);

impl GpuDrawInstance {
    pub const IDENTITY: Self = Self {
        model: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        normal_mat: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        mat_color: [1.0, 1.0, 1.0, 1.0],
        mat_cutoff: [-1.0, 0.0, 1.0, 1.0],
        mat_reflection: [1.0, 1.0, 1.0, 0.0],
        mat_env_params: [0.0, 0.0, 0.0, 1.0],
        mat_flags: [0.0, 0.0, 0.0, 0.0],
        skin_params: [0, 0, 0, 0],
    };
}

impl Default for GpuDrawInstance {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Per-vertex 2-bone skeletal skinning weights (8 bytes, vertex buffer slot 3).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SkinWeightVertex {
    pub joints: [u16; 2],
    pub weight: f32,
}

const _: () = assert!(std::mem::size_of::<SkinWeightVertex>() == 8);

impl SkinWeightVertex {
    pub const fn rigid(joint: u16) -> Self {
        Self {
            joints: [joint, joint],
            weight: 1.0,
        }
    }

    pub const fn weighted(joint0: u16, joint1: u16, weight: f32) -> Self {
        Self {
            joints: [joint0, joint1],
            weight,
        }
    }
}

/// Per-bone position and normal transform matrices (128 bytes, std430-compatible).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuBoneMatrixPair {
    pub pos_mat: [[f32; 4]; 4],
    pub norm_mat: [[f32; 4]; 4],
}

const _: () = assert!(std::mem::size_of::<GpuBoneMatrixPair>() == 128);

impl GpuBoneMatrixPair {
    pub const IDENTITY: Self = Self {
        pos_mat: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        norm_mat: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    /// Construct from an affine position matrix, computing the inverse-transpose normal matrix.
    pub fn from_mat4(pos_mat: Mat4) -> Self {
        let norm_mat = compute_normal_matrix(pos_mat);
        Self {
            pos_mat: pos_mat.to_cols_array_2d(),
            norm_mat: norm_mat.to_cols_array_2d(),
        }
    }

    /// Construct from explicit position and normal matrices.
    pub fn from_pos_and_norm(pos_mat: Mat4, norm_mat: Mat4) -> Self {
        Self {
            pos_mat: pos_mat.to_cols_array_2d(),
            norm_mat: norm_mat.to_cols_array_2d(),
        }
    }
}

impl Default for GpuBoneMatrixPair {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Compute the inverse-transpose normal transform matrix for an affine model matrix.
pub fn compute_normal_matrix(model: Mat4) -> Mat4 {
    let upper = glam::Mat3::from_mat4(model);
    let det = upper.determinant();
    let inv_t = if det.is_finite() && det.abs() > 1e-8 {
        upper.inverse().transpose()
    } else {
        upper
    };
    Mat4::from_mat3(inv_t)
}

pub(crate) fn transform_bounding_sphere(local_sphere: [f32; 4], model: Mat4) -> [f32; 4] {
    let local_center = Vec3::new(local_sphere[0], local_sphere[1], local_sphere[2]);
    let local_radius = local_sphere[3];
    if !local_center.is_finite() || !local_radius.is_finite() {
        return local_sphere;
    }
    let world_center = model.transform_point3(local_center);
    let sx = model.x_axis.truncate().length_squared();
    let sy = model.y_axis.truncate().length_squared();
    let sz = model.z_axis.truncate().length_squared();
    let max_scale = sx.max(sy).max(sz).sqrt();
    [
        world_center.x,
        world_center.y,
        world_center.z,
        local_radius * max_scale,
    ]
}

/// Descriptor for uploading a GPU-resident mesh.
pub struct ResidentMeshDesc<'a> {
    pub vertices: &'a [Vertex],
    pub indices: &'a [u32],
    /// Optional per-vertex smooth normals (length must match `vertices.len()`).
    pub normals: Option<&'a [[f32; 3]]>,
    /// Optional saved lighting (UV2 + vertex colors + lightmap atlas/mode).
    pub lighting: Option<&'a MeshLighting>,
    /// Optional 2-bone skeletal skinning weights (length must match `vertices.len()`).
    pub skin_weights: Option<&'a [SkinWeightVertex]>,
    /// Base diffuse texture (`None` binds a shared 1x1 opaque white texture).
    pub texture: Option<Arc<Texture>>,
    /// Upload texture as sRGB (`false` for canonical Original draws).
    pub srgb_texture: bool,
    /// Generate a full alpha-aware mipmap chain when texture is > 1x1.
    pub generate_mipmaps: bool,
    /// Optional real 4DS environment map texture and LS3DF `EnvProcess` settings.
    pub env_map: Option<&'a MeshEnvMap>,
}

/// Per-frame draw instance referencing a GPU-resident mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawInstance {
    pub mesh: ResidentMeshId,
    /// World-space model matrix (column-major, RH presentation coordinates).
    pub model: Mat4,
    /// Optional explicit normal matrix; if `None`, computed via [`compute_normal_matrix`].
    pub normal_matrix: Option<Mat4>,
    /// Material policy (color tint, alpha mode, queue, cull state, visual_z_bias, sort_center).
    pub material: RenderMaterial,
    /// Reflection parameters `[tint_r, tint_g, tint_b, strength]` (`strength` in `0..=1`, tint in `0..=2`).
    pub reflection: [f32; 4],
    /// Starting bone index in [`ResidentSceneFrame::bones`].
    pub bone_offset: u32,
    /// Bone count in [`ResidentSceneFrame::bones`] (`0` for unskinned draw).
    pub bone_count: u32,
    /// When `true`, forces `cutoff.y = 0.0` (sets flag bit 1) to suppress baked lighting (e.g. wrecked cars).
    pub suppress_baked_lighting: bool,
    /// Optional explicit world-space bounding sphere `[cx, cy, cz, radius]` for shadow frustum culling.
    /// When `None`, the mesh's `local_bounding_sphere` is transformed by `model` in O(1).
    pub world_bounding_sphere: Option<[f32; 4]>,
    /// When `true`, marks water / `I3D_mirror` surfaces so planar reflection passes skip self-reflection
    /// without hiding env-mapped chrome vehicles (`is_planar_reflector = false`).
    pub is_planar_reflector: bool,
    /// When `true` (`VISF_NO_FOG`), exempts this draw from both distance fog and layered fog.
    pub no_fog: bool,
}

impl DrawInstance {
    /// Construct an unskinned resident draw instance with default reflection and baked lighting preserved.
    pub fn new(mesh: ResidentMeshId, model: Mat4, material: RenderMaterial) -> Self {
        Self {
            mesh,
            model,
            normal_matrix: None,
            material,
            reflection: material::DEFAULT_REFLECTION_PARAMETERS,
            bone_offset: 0,
            bone_count: 0,
            suppress_baked_lighting: false,
            world_bounding_sphere: None,
            is_planar_reflector: false,
            no_fog: false,
        }
    }
}

/// One camera pass (backdrop, main, or near) of a [`ResidentSceneFrame`].
#[derive(Clone, Debug)]
pub struct ResidentScenePass {
    /// Column-major GPU view-projection matrix.
    pub view_projection: Mat4,
    pub draws: Vec<DrawInstance>,
}

impl Default for ResidentScenePass {
    fn default() -> Self {
        Self {
            view_projection: Mat4::IDENTITY,
            draws: Vec::new(),
        }
    }
}

/// Full 3-pass resident scene frame + flat bone palette for GPU-resident rendering.
#[derive(Clone, Debug)]
pub struct ResidentSceneFrame {
    /// Original Scene viewport rectangle boundaries `[left, top, right, bottom]`, in target pixels.
    pub viewport: [u32; 4],
    /// Explicit driver prestate for null-material draws (`None` = culling disabled).
    pub initial_cull: Option<FrontFace>,
    pub backdrop: ResidentScenePass,
    pub main: ResidentScenePass,
    pub near: ResidentScenePass,
    /// Flat skeletal bone palette referenced by `(bone_offset, bone_count)` in skinned draws.
    pub bones: Vec<GpuBoneMatrixPair>,
}

pub(crate) struct ResidentMeshSlot {
    pub(crate) vertex: wgpu::Buffer,
    pub(crate) vertex_count: usize,
    pub(crate) index: wgpu::Buffer,
    pub(crate) index_count: u32,
    pub(crate) lighting_vertex: wgpu::Buffer,
    pub(crate) lighting_vertices: Vec<[f32; 6]>,
    pub(crate) lighting_material: Arc<GpuMaterial>,
    pub(crate) lighting_atlas_source: Weak<Texture>,
    pub(crate) lighting_parameters: [f32; 3],
    pub(crate) normal_vertex: wgpu::Buffer,
    pub(crate) normal_bytes: Vec<u8>,
    pub(crate) skin_vertex: Option<wgpu::Buffer>,
    pub(crate) material: Arc<GpuMaterial>,
    pub(crate) _source: Weak<Texture>,
    pub(crate) local_bounding_sphere: [f32; 4],
    pub(crate) env_params: [f32; 4],
    pub(crate) env_uv_offset: [f32; 2],
    pub(crate) env_alpha: f32,
    pub(crate) env_material_group: Option<wgpu::BindGroup>,
    pub(crate) _env_texture: Option<Arc<GpuMaterial>>,
}

static UNIT_WHITE_TEXTURE: LazyLock<Arc<Texture>> = LazyLock::new(|| {
    Arc::new(Texture {
        width: 1,
        height: 1,
        rgba: vec![255, 255, 255, 255],
        repeat: [false; 2],
    })
});

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResidentShadowKind {
    Opaque,
    OpaqueSkinned,
    Cutout,
    CutoutSkinned,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResidentPipelineState {
    Legacy {
        depth: bool,
    },
    Original {
        key: PipelineKey,
        depth: bool,
        skinned: bool,
    },
}

fn validate_lighting_for_count(
    vertex_count: usize,
    lighting: &MeshLighting,
) -> Result<([f32; 3], Option<&Arc<Texture>>), String> {
    if lighting.uv2.len() != vertex_count
        || lighting.colors.len() != vertex_count
        || lighting.uv2.iter().flatten().any(|v| !v.is_finite())
        || lighting
            .colors
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
    {
        return Err("Saved lighting vertex data is incomplete or invalid".into());
    }
    let (mode, factor, base) = match lighting.mode {
        LightingMode::LightMap {
            base_texture,
            modulate_2x,
        } => (
            1.0,
            if modulate_2x { 2.0 } else { 1.0 },
            if base_texture { 1.0 } else { 0.0 },
        ),
        LightingMode::VertexColors { modulate_2x } => {
            (2.0, if modulate_2x { 2.0 } else { 1.0 }, 1.0)
        }
    };
    let validated_atlas = match lighting.mode {
        LightingMode::LightMap { .. } => {
            let source = lighting
                .atlas
                .as_ref()
                .ok_or("Saved lightmap atlas is unavailable")?;
            if source.width == 0
                || source.height == 0
                || source.width > 8192
                || source.height > 8192
                || source.rgba.len() != source.width as usize * source.height as usize * 4
            {
                return Err("Saved lightmap atlas extent is invalid".into());
            }
            Some(source)
        }
        LightingMode::VertexColors { .. } => None,
    };
    Ok(([mode, factor, base], validated_atlas))
}

fn validate_draw_instance<'a>(
    inst: &DrawInstance,
    meshes: &'a [Option<ResidentMeshSlot>],
    bone_len: usize,
) -> Result<&'a ResidentMeshSlot, String> {
    let slot = meshes
        .get(inst.mesh.0 as usize)
        .and_then(|s| s.as_ref())
        .ok_or("Resident mesh id is unavailable")?;
    if !inst.model.is_finite() {
        return Err("Resident draw instance model matrix is nonfinite".into());
    }
    if let Some(norm) = inst.normal_matrix {
        if !norm.is_finite() {
            return Err("Resident draw instance normal matrix is nonfinite".into());
        }
    }
    if !inst.material.valid() {
        return Err("Invalid resident draw material".into());
    }
    let [tr, tg, tb, strength] = inst.reflection;
    if !strength.is_finite()
        || !(0.0..=1.0).contains(&strength)
        || [tr, tg, tb]
            .into_iter()
            .any(|v| !v.is_finite() || !(0.0..=2.0).contains(&v))
    {
        return Err("Invalid resident draw reflection strength or tint".into());
    }
    if let Some(sphere) = inst.world_bounding_sphere {
        if sphere.iter().any(|v| !v.is_finite()) || sphere[3] < 0.0 {
            return Err("Invalid resident draw world bounding sphere".into());
        }
    }
    if inst.bone_count > 0 {
        if matches!(inst.material, RenderMaterial::Legacy) {
            return Err(
                "Skinned resident draws require an Original or OriginalNull material".into(),
            );
        }
        if slot.skin_vertex.is_none() {
            return Err("Skinned resident draw references a mesh without skin weights".into());
        }
        let end = inst
            .bone_offset
            .checked_add(inst.bone_count)
            .ok_or("Skinned resident draw bone range overflow")?;
        if end as usize > bone_len {
            return Err("Skinned resident draw bone range exceeds frame bone palette".into());
        }
    }
    Ok(slot)
}

#[derive(Clone, Copy, Debug)]
struct ResidentSlotMaterial {
    lighting_parameters: [f32; 3],
    env_params: [f32; 4],
    env_alpha: f32,
    env_uv_offset: [f32; 2],
}

fn pack_gpu_draw_instance_from_material(
    inst: &DrawInstance,
    slot_mat: ResidentSlotMaterial,
) -> GpuDrawInstance {
    let lighting_params = if inst.suppress_baked_lighting {
        [0.0, 1.0, 1.0]
    } else {
        slot_mat.lighting_parameters
    };
    let mut reflection = inst.reflection;
    let mut env_params = slot_mat.env_params;
    if inst.suppress_baked_lighting {
        env_params[0] = 0.0;
        reflection[3] = 0.0;
    } else if env_params[0] > 0.5 && reflection[3] <= 0.0 && slot_mat.env_alpha > 0.0 {
        reflection[3] = slot_mat.env_alpha;
    }
    let params = lighting::parameters(inst.material, lighting_params, reflection);
    let normal_mat = inst
        .normal_matrix
        .unwrap_or_else(|| compute_normal_matrix(inst.model));
    let mut flags = DRAW_INSTANCE_FLAG_USE_INSTANCE_MATERIAL;
    if inst.suppress_baked_lighting {
        flags |= DRAW_INSTANCE_FLAG_SUPPRESS_BAKED_LIGHTING;
    }
    GpuDrawInstance {
        model: inst.model.to_cols_array_2d(),
        normal_mat: normal_mat.to_cols_array_2d(),
        mat_color: [params[0], params[1], params[2], params[3]],
        mat_cutoff: [params[4], params[5], params[6], params[7]],
        mat_reflection: [params[8], params[9], params[10], params[11]],
        mat_env_params: env_params,
        mat_flags: [
            if inst.no_fog { 1.0 } else { 0.0 },
            if inst.is_planar_reflector { 1.0 } else { 0.0 },
            slot_mat.env_uv_offset[0],
            slot_mat.env_uv_offset[1],
        ],
        skin_params: [inst.bone_offset, inst.bone_count, flags, 0],
    }
}

fn pack_gpu_draw_instance(inst: &DrawInstance, slot: &ResidentMeshSlot) -> GpuDrawInstance {
    pack_gpu_draw_instance_from_material(
        inst,
        ResidentSlotMaterial {
            lighting_parameters: slot.lighting_parameters,
            env_params: slot.env_params,
            env_alpha: slot.env_alpha,
            env_uv_offset: slot.env_uv_offset,
        },
    )
}

fn compare_resident_draw_order(
    draws: &[DrawInstance],
    a: usize,
    b: usize,
    matrix: Mat4,
) -> std::cmp::Ordering {
    let queue = |index: usize| match draws[index].material {
        RenderMaterial::Legacy => MaterialQueue::Opaque,
        RenderMaterial::Original(m) => m.queue,
        RenderMaterial::OriginalNull { .. } => MaterialQueue::Opaque,
    };
    let depth = |index: usize| match draws[index].material {
        RenderMaterial::Legacy => 0.0,
        RenderMaterial::OriginalNull { sort_center, .. } => {
            (matrix * Vec3::from_array(sort_center).extend(1.0)).z
        }
        RenderMaterial::Original(m) => (matrix * Vec3::from_array(m.sort_center).extend(1.0)).z,
    };
    queue(a).cmp(&queue(b)).then_with(|| {
        if queue(a) == MaterialQueue::Transparent {
            depth(b).total_cmp(&depth(a)).then_with(|| b.cmp(&a))
        } else {
            let zero_order = if queue(a) == MaterialQueue::Opaque {
                draws[b]
                    .material
                    .opaque_sort_zero()
                    .cmp(&draws[a].material.opaque_sort_zero())
            } else {
                std::cmp::Ordering::Equal
            };
            zero_order.then_with(|| {
                if draws[a].material.opaque_sort_zero() && draws[b].material.opaque_sort_zero() {
                    b.cmp(&a)
                } else {
                    a.cmp(&b)
                }
            })
        }
    })
}

impl Renderer {
    pub(crate) fn get_or_upload_resident_texture(
        &self,
        tex: &Arc<Texture>,
        srgb: bool,
        generate_mipmaps: bool,
    ) -> Arc<GpuMaterial> {
        let mut materials = self.materials.borrow_mut();
        materials.retain(|_, cached| cached.source.strong_count() != 0);
        let key = (Arc::as_ptr(tex) as usize, srgb);
        let mip_level_count = if generate_mipmaps {
            tex.width.max(tex.height).ilog2() + 1
        } else {
            1
        };
        if let Some(cached) = materials
            .get(&key)
            .filter(|cached| cached.material.texture.mip_level_count() >= mip_level_count)
        {
            return Arc::clone(&cached.material);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Resident mesh texture"),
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
            &self.queue,
            &texture,
            tex.width,
            tex.height,
            &tex.rgba,
            mip_level_count,
        );
        let sampler =
            create_material_sampler(&self.device, self.linear, tex.repeat, self.anisotropy_clamp);
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Resident mesh texture group"),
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
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let material = Arc::new(GpuMaterial {
            texture,
            group,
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
    }

    fn get_or_upload_lighting_atlas(&mut self, source: &Arc<Texture>) -> Arc<GpuMaterial> {
        let key = (Arc::as_ptr(source) as usize, false);
        let mut cache = self.lighting_materials.borrow_mut();
        cache.retain(|_, entry| entry.source.strong_count() != 0);
        if let Some(entry) = cache.get(&key) {
            return Arc::clone(&entry.material);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Resident saved lightmap linear RGB atlas"),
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
        self.lighting_uploads.atlas_uploads = self.lighting_uploads.atlas_uploads.saturating_add(1);
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Resident saved lightmap atlas"),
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
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let material = Arc::new(GpuMaterial {
            texture,
            group,
            repeat: [false; 2],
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

    /// Upload a mesh into persistent GPU residency and return its reusable [`ResidentMeshId`].
    pub fn upload_resident_mesh(
        &mut self,
        desc: &ResidentMeshDesc<'_>,
    ) -> Result<ResidentMeshId, String> {
        if desc.indices.is_empty()
            || !desc.indices.len().is_multiple_of(3)
            || desc
                .indices
                .iter()
                .any(|&i| i as usize >= desc.vertices.len())
        {
            return Err("Invalid resident mesh triangle indices".into());
        }
        if desc
            .vertices
            .iter()
            .any(|v| v.position.iter().chain(&v.uv).any(|x| !x.is_finite()))
        {
            return Err("Nonfinite resident mesh vertex".into());
        }
        let index_count =
            u32::try_from(desc.indices.len()).map_err(|_| "Too many resident indices")?;
        if let Some(normals) = desc.normals {
            if normals.len() != desc.vertices.len() {
                return Err("Resident mesh normal count differs".into());
            }
            if normals.iter().flatten().any(|v| !v.is_finite()) {
                return Err("Resident mesh normals contain nonfinite values".into());
            }
        }
        if let Some(weights) = desc.skin_weights {
            if weights.len() != desc.vertices.len() {
                return Err("Resident mesh skin weight count differs".into());
            }
            if weights.iter().any(|w| !w.weight.is_finite()) {
                return Err("Resident mesh skin weights contain nonfinite values".into());
            }
        }
        let validated_lighting = match desc.lighting {
            Some(l) => Some(validate_lighting_for_count(desc.vertices.len(), l)?),
            None => None,
        };
        if let Some(env) = desc.env_map {
            env.validate()?;
        }
        let tex_arc = match &desc.texture {
            Some(tex) => {
                if tex.width == 0
                    || tex.height == 0
                    || tex.width > 8192
                    || tex.height > 8192
                    || tex.rgba.len() != tex.width as usize * tex.height as usize * 4
                {
                    return Err("Invalid resident texture dimensions or data".into());
                }
                Arc::clone(tex)
            }
            None => Arc::clone(&UNIT_WHITE_TEXTURE),
        };

        let material = self.get_or_upload_resident_texture(
            &tex_arc,
            desc.srgb_texture,
            desc.generate_mipmaps && desc.texture.is_some(),
        );
        let vertex = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Resident mesh vertices"),
                contents: bytemuck::cast_slice(desc.vertices),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        let index = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Resident mesh indices"),
                contents: bytemuck::cast_slice(desc.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
        let normal_bytes: Vec<u8> = match desc.normals {
            Some(normals) => bytemuck::cast_slice(normals).to_vec(),
            None => vec![0u8; desc.vertices.len() * std::mem::size_of::<[f32; 3]>()],
        };
        let normal_vertex = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Resident mesh normals"),
                contents: &normal_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        let (lighting_vertices, lighting_parameters, lighting_material, lighting_atlas_source) =
            if let (Some(l), Some((params, atlas))) = (desc.lighting, validated_lighting) {
                let verts: Vec<[f32; 6]> = l
                    .uv2
                    .iter()
                    .zip(&l.colors)
                    .map(|(uv, c)| [uv[0], uv[1], c[0], c[1], c[2], c[3]])
                    .collect();
                let (lm_mat, lm_source) = match atlas {
                    Some(src) => (self.get_or_upload_lighting_atlas(src), Arc::downgrade(src)),
                    None => (Arc::clone(&material), Weak::new()),
                };
                self.lighting_uploads.vertex_uploads =
                    self.lighting_uploads.vertex_uploads.saturating_add(1);
                (verts, params, lm_mat, lm_source)
            } else {
                (
                    vec![[0.0f32, 0.0, 0.0, 0.0, 0.0, 1.0]; desc.vertices.len()],
                    [0.0, 1.0, 1.0],
                    Arc::clone(&material),
                    Weak::new(),
                )
            };
        let lighting_vertex = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Resident mesh lighting vertices"),
                contents: bytemuck::cast_slice(&lighting_vertices),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        let skin_vertex = desc.skin_weights.map(|weights| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Resident mesh skin weights"),
                    contents: bytemuck::cast_slice(weights),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        let (env_params, env_uv_offset, env_alpha, env_material_group, env_texture) =
            if let Some(env) = desc.env_map {
                let gpu_env = self.get_or_upload_env_texture(&env.texture);
                let env_view = gpu_env.texture.create_view(&Default::default());
                let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Resident mesh env material group"),
                    layout: &self.material_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.default_material_buffer.as_entire_binding(),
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
                (
                    env.packed_env_params(),
                    env.uv_offset,
                    env.alpha,
                    Some(group),
                    Some(gpu_env),
                )
            } else {
                ([0.0; 4], [0.0; 2], 0.0, None, None)
            };
        let local_bounding_sphere = compute_bounding_sphere(desc.vertices);
        let slot = ResidentMeshSlot {
            vertex,
            vertex_count: desc.vertices.len(),
            index,
            index_count,
            lighting_vertex,
            lighting_vertices,
            lighting_material,
            lighting_atlas_source,
            lighting_parameters,
            normal_vertex,
            normal_bytes,
            skin_vertex,
            material,
            _source: Arc::downgrade(&tex_arc),
            local_bounding_sphere,
            env_params,
            env_uv_offset,
            env_alpha,
            env_material_group,
            _env_texture: env_texture,
        };
        let id = if let Some(reused) = self.resident_free_list.pop() {
            self.resident_meshes[reused as usize] = Some(slot);
            reused
        } else {
            let next = u32::try_from(self.resident_meshes.len())
                .map_err(|_| "Resident mesh table overflow")?;
            self.resident_meshes.push(Some(slot));
            next
        };
        self.resident_live_count += 1;
        Ok(ResidentMeshId(id))
    }

    /// Update vertex positions/UVs of an existing GPU-resident mesh in-place.
    pub fn update_resident_mesh_vertices(
        &mut self,
        id: ResidentMeshId,
        vertices: &[Vertex],
    ) -> Result<(), String> {
        let slot = self
            .resident_meshes
            .get_mut(id.0 as usize)
            .and_then(|s| s.as_mut())
            .ok_or("Resident mesh id is unavailable")?;
        validate_vertex_replacement(slot.vertex_count, vertices)?;
        slot.local_bounding_sphere = compute_bounding_sphere(vertices);
        self.queue
            .write_buffer(&slot.vertex, 0, bytemuck::cast_slice(vertices));
        Ok(())
    }

    /// Update per-vertex smooth normals of an existing GPU-resident mesh in-place.
    pub fn update_resident_mesh_normals(
        &mut self,
        id: ResidentMeshId,
        normals: &[[f32; 3]],
    ) -> Result<(), String> {
        let slot = self
            .resident_meshes
            .get_mut(id.0 as usize)
            .and_then(|s| s.as_mut())
            .ok_or("Resident mesh id is unavailable")?;
        if normals.len() != slot.vertex_count {
            return Err("Resident mesh normal count differs".into());
        }
        if normals.iter().flatten().any(|v| !v.is_finite()) {
            return Err("Resident mesh normals contain nonfinite values".into());
        }
        let incoming: &[u8] = bytemuck::cast_slice(normals);
        if slot.normal_bytes.as_slice() == incoming {
            return Ok(());
        }
        slot.normal_bytes.copy_from_slice(incoming);
        self.queue
            .write_buffer(&slot.normal_vertex, 0, &slot.normal_bytes);
        Ok(())
    }

    /// Update or clear (`None`) saved lighting on an existing GPU-resident mesh in-place.
    pub fn update_resident_mesh_lighting(
        &mut self,
        id: ResidentMeshId,
        lighting: Option<&MeshLighting>,
    ) -> Result<(), String> {
        let Some(lighting) = lighting else {
            let slot = self
                .resident_meshes
                .get_mut(id.0 as usize)
                .and_then(|s| s.as_mut())
                .ok_or("Resident mesh id is unavailable")?;
            slot.lighting_parameters = [0.0, 1.0, 1.0];
            slot.lighting_material = Arc::clone(&slot.material);
            slot.lighting_atlas_source = Weak::new();
            self.lighting_materials
                .borrow_mut()
                .retain(|_, entry| entry.source.strong_count() != 0);
            return Ok(());
        };
        let (vertex_count, old_params, atlas_unchanged, vertices_changed) = {
            let slot = self
                .resident_meshes
                .get(id.0 as usize)
                .and_then(|s| s.as_ref())
                .ok_or("Resident mesh id is unavailable")?;
            let (next_params, validated_atlas) =
                validate_lighting_for_count(slot.vertex_count, lighting)?;
            let params_unchanged =
                bytemuck::bytes_of(&slot.lighting_parameters) == bytemuck::bytes_of(&next_params);
            let atlas_unchanged = match validated_atlas {
                Some(source) => {
                    slot.lighting_atlas_source.strong_count() > 0
                        && std::ptr::eq(slot.lighting_atlas_source.as_ptr(), Arc::as_ptr(source))
                }
                None => Arc::ptr_eq(&slot.lighting_material, &slot.material),
            };
            let vertices_changed = slot
                .lighting_vertices
                .iter()
                .zip(
                    lighting
                        .uv2
                        .iter()
                        .zip(&lighting.colors)
                        .map(|(uv, c)| [uv[0], uv[1], c[0], c[1], c[2], c[3]]),
                )
                .any(|(old, new)| bytemuck::bytes_of(old) != bytemuck::bytes_of(&new));
            if params_unchanged && atlas_unchanged && !vertices_changed {
                return Ok(());
            }
            (
                slot.vertex_count,
                next_params,
                atlas_unchanged,
                vertices_changed,
            )
        };
        let (_, validated_atlas) = validate_lighting_for_count(vertex_count, lighting)?;
        let next_atlas = if atlas_unchanged {
            None
        } else {
            Some(match validated_atlas {
                Some(src) => (self.get_or_upload_lighting_atlas(src), Arc::downgrade(src)),
                None => {
                    let slot = self.resident_meshes[id.0 as usize]
                        .as_ref()
                        .expect("validated resident slot");
                    (Arc::clone(&slot.material), Weak::new())
                }
            })
        };
        let slot = self.resident_meshes[id.0 as usize]
            .as_mut()
            .expect("validated resident slot");
        if vertices_changed {
            for (old, (uv, c)) in slot
                .lighting_vertices
                .iter_mut()
                .zip(lighting.uv2.iter().zip(&lighting.colors))
            {
                *old = [uv[0], uv[1], c[0], c[1], c[2], c[3]];
            }
            self.queue.write_buffer(
                &slot.lighting_vertex,
                0,
                bytemuck::cast_slice(&slot.lighting_vertices),
            );
            self.lighting_uploads.vertex_uploads =
                self.lighting_uploads.vertex_uploads.saturating_add(1);
        }
        if let Some((atlas, source_weak)) = next_atlas {
            slot.lighting_material = atlas;
            slot.lighting_atlas_source = source_weak;
            self.lighting_materials
                .borrow_mut()
                .retain(|_, entry| entry.source.strong_count() != 0);
        }
        slot.lighting_parameters = old_params;
        Ok(())
    }

    /// Update or clear (`None`) the 4DS environment map on an existing GPU-resident mesh.
    pub fn update_resident_mesh_env_map(
        &mut self,
        id: ResidentMeshId,
        env: Option<&MeshEnvMap>,
    ) -> Result<(), String> {
        if self
            .resident_meshes
            .get(id.0 as usize)
            .and_then(|s| s.as_ref())
            .is_none()
        {
            return Err("Resident mesh id is unavailable".into());
        }
        if let Some(env) = env {
            env.validate()?;
            let gpu_env = self.get_or_upload_env_texture(&env.texture);
            let env_view = gpu_env.texture.create_view(&Default::default());
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Resident mesh env material group"),
                layout: &self.material_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.default_material_buffer.as_entire_binding(),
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
            let slot = self.resident_meshes[id.0 as usize]
                .as_mut()
                .expect("validated resident slot");
            slot.env_params = env.packed_env_params();
            slot.env_uv_offset = env.uv_offset;
            slot.env_alpha = env.alpha;
            slot.env_material_group = Some(group);
            slot._env_texture = Some(gpu_env);
        } else {
            let slot = self.resident_meshes[id.0 as usize]
                .as_mut()
                .expect("validated resident slot");
            slot.env_params = [0.0; 4];
            slot.env_uv_offset = [0.0; 2];
            slot.env_alpha = 0.0;
            slot.env_material_group = None;
            slot._env_texture = None;
        }
        self.env_materials
            .borrow_mut()
            .retain(|_, cached| cached.source.strong_count() != 0);
        Ok(())
    }

    /// Free a GPU-resident mesh slot and reclaim unreferenced textures.
    pub fn free_resident_mesh(&mut self, id: ResidentMeshId) -> Result<(), String> {
        let entry = self
            .resident_meshes
            .get_mut(id.0 as usize)
            .ok_or("Resident mesh id is unavailable")?;
        if entry.take().is_none() {
            return Err("Resident mesh id is already freed".into());
        }
        self.resident_free_list.push(id.0);
        self.resident_live_count = self.resident_live_count.saturating_sub(1);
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

    /// Number of currently live GPU-resident meshes.
    pub fn resident_mesh_count(&self) -> usize {
        self.resident_live_count
    }

    fn ensure_resident_storage_capacity(
        &self,
        needed_instances: usize,
        needed_bones: usize,
    ) -> Result<(), String> {
        let max_binding = self.device.limits().max_storage_buffer_binding_size as usize;
        let max_instances = max_binding / std::mem::size_of::<GpuDrawInstance>();
        let max_bones = max_binding / std::mem::size_of::<GpuBoneMatrixPair>();
        if needed_instances > max_instances {
            return Err(format!(
                "Resident draw instance count {needed_instances} exceeds GPU storage limit {max_instances}"
            ));
        }
        if needed_bones > max_bones {
            return Err(format!(
                "Resident bone count {needed_bones} exceeds GPU storage limit {max_bones}"
            ));
        }
        let mut resized = false;
        if needed_instances > self.resident_instances_capacity.get() {
            let next_cap = needed_instances
                .next_power_of_two()
                .max(INITIAL_RESIDENT_INSTANCES_CAPACITY)
                .min(max_instances);
            let new_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Resident draw instances storage"),
                size: (next_cap * std::mem::size_of::<GpuDrawInstance>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            *self.resident_instances_buffer.borrow_mut() = new_buf;
            self.resident_instances_capacity.set(next_cap);
            resized = true;
        }
        if needed_bones > self.resident_bones_capacity.get() {
            let next_cap = needed_bones
                .next_power_of_two()
                .max(INITIAL_RESIDENT_BONES_CAPACITY)
                .min(max_bones);
            let new_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Resident bone matrices storage"),
                size: (next_cap * std::mem::size_of::<GpuBoneMatrixPair>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            *self.resident_bones_buffer.borrow_mut() = new_buf;
            self.resident_bones_capacity.set(next_cap);
            resized = true;
        }
        if resized {
            let inst_buf = self.resident_instances_buffer.borrow();
            let bone_buf = self.resident_bones_buffer.borrow();
            *self.resident_passes.borrow_mut() = create_scene_pass_resources(
                &self.device,
                &self.shadow_camera_layout,
                &self.camera_layout,
                &self.dynamic_lights_buffer,
                &self.zero_dynamic_lights_buffer,
                &self.planar_fallback_view,
                &self.planar_reflection_sampler,
                &self.shadow_fallback_view,
                &self.shadow_sampler,
                &inst_buf,
                &bone_buf,
                &self.projectors_buffer,
                &self.zero_projectors_buffer,
                &self.projector_atlas_view,
                &self.projector_sampler,
            );
        }
        Ok(())
    }

    fn ensure_skinned_pipeline(&self, key: PipelineKey, depth_enabled: bool) {
        let mut cache = self.original_skinned_pipelines.borrow_mut();
        cache.entry((key, depth_enabled)).or_insert_with(|| {
            build_original_skinned_pipeline(
                &self.device,
                &self.shader,
                &self.camera_layout,
                &self.texture_layout,
                &self.material_layout,
                self.format,
                self.msaa_samples,
                key,
                depth_enabled,
            )
        });
    }

    /// Encode a 3-pass GPU-resident scene frame (with optional sun shadows, planar reflections,
    /// world FX, and precipitation) into an existing [`wgpu::CommandEncoder`].
    pub fn render_resident_scene_frame_to_encoder(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        frame: &ResidentSceneFrame,
    ) -> Result<(), String> {
        let [left, top, right, bottom] = frame.viewport;
        if left >= right || top >= bottom || right > width || bottom > height {
            return Err("Scene viewport cannot be represented by the GPU target".into());
        }
        for bone in &frame.bones {
            if bone
                .pos_mat
                .iter()
                .flatten()
                .chain(bone.norm_mat.iter().flatten())
                .any(|v| !v.is_finite())
            {
                return Err("Resident frame bone palette contains nonfinite values".into());
            }
        }
        let layers = [&frame.backdrop, &frame.main, &frame.near];
        let total_draws =
            frame.backdrop.draws.len() + frame.main.draws.len() + frame.near.draws.len();
        let mut gpu_instances = Vec::with_capacity(total_draws);
        let run_planar_reflection = self.planar_reflection.enabled
            && frame.main.draws.iter().any(|d| d.is_planar_reflector);

        for (layer_idx, layer) in layers.into_iter().enumerate() {
            if !layer.view_projection.is_finite() {
                return Err("Resident scene pass matrix is nonfinite".into());
            }
            let depth_enabled = layer_idx != 0;
            for draw in &layer.draws {
                let slot = validate_draw_instance(draw, &self.resident_meshes, frame.bones.len())?;
                gpu_instances.push(pack_gpu_draw_instance(draw, slot));
                if draw.bone_count > 0 {
                    match draw.material {
                        RenderMaterial::Original(m) => {
                            let key: PipelineKey = m.into();
                            self.ensure_skinned_pipeline(key, depth_enabled);
                            if run_planar_reflection && layer_idx <= 1 {
                                let mut flipped = key;
                                flipped.front_face =
                                    scene_frame::flip_front_face(flipped.front_face);
                                self.ensure_skinned_pipeline(flipped, depth_enabled);
                            }
                        }
                        RenderMaterial::OriginalNull { visual_z_bias, .. } => {
                            for (two_sided, front_face) in [
                                (true, FrontFace::CounterClockwise),
                                (true, FrontFace::Clockwise),
                                (false, FrontFace::CounterClockwise),
                                (false, FrontFace::Clockwise),
                            ] {
                                let key = PipelineKey {
                                    alpha: AlphaMode::Opaque,
                                    two_sided,
                                    front_face,
                                    visual_z_bias,
                                };
                                self.ensure_skinned_pipeline(key, depth_enabled);
                            }
                        }
                        RenderMaterial::Legacy => unreachable!("validated above"),
                    }
                }
            }
        }

        self.ensure_resident_storage_capacity(gpu_instances.len(), frame.bones.len())?;
        if !gpu_instances.is_empty() {
            let inst_buf = self.resident_instances_buffer.borrow();
            self.queue
                .write_buffer(&inst_buf, 0, bytemuck::cast_slice(&gpu_instances));
        }
        if !frame.bones.is_empty() {
            let bone_buf = self.resident_bones_buffer.borrow();
            self.queue
                .write_buffer(&bone_buf, 0, bytemuck::cast_slice(&frame.bones));
        }

        let backdrop_base = 0u32;
        let main_base = frame.backdrop.draws.len() as u32;
        let near_base = (frame.backdrop.draws.len() + frame.main.draws.len()) as u32;

        let resident_passes = self.resident_passes.borrow();
        let skinned_pipelines = self.original_skinned_pipelines.borrow();

        // 1. Directional sun shadow pass (opaque + cutout + skinned).
        let shadow_map_for_main = if self.shadow_map.enabled && !frame.main.draws.is_empty() {
            let sun_proj = self.sun_view_projection(scene_frame::camera_forward_from_vp(
                frame.main.view_projection,
            ));
            let (shadow_view, shadow_gen) = self.shadow_map_view(self.shadow_map.resolution);
            self.queue.write_buffer(
                &resident_passes.shadow_camera_buffer,
                0,
                bytemuck::cast_slice(&sun_proj.view_proj.to_cols_array()),
            );
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Resident sun directional shadow pass"),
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
                let mut active_kind: Option<ResidentShadowKind> = None;
                let mut active_tex_ptr: Option<usize> = None;
                let mut bound_default_mat = false;
                let mut active_mesh: Option<(ResidentMeshId, bool)> = None;

                for (local_idx, draw) in frame.main.draws.iter().enumerate() {
                    let is_skinned = draw.bone_count > 0;
                    let cast_kind = match draw.material {
                        RenderMaterial::Legacy | RenderMaterial::OriginalNull { .. } => {
                            if is_skinned {
                                Some(ResidentShadowKind::OpaqueSkinned)
                            } else {
                                Some(ResidentShadowKind::Opaque)
                            }
                        }
                        RenderMaterial::Original(m) => match m.alpha {
                            AlphaMode::Opaque if matches!(m.queue, MaterialQueue::Opaque) => {
                                if is_skinned {
                                    Some(ResidentShadowKind::OpaqueSkinned)
                                } else {
                                    Some(ResidentShadowKind::Opaque)
                                }
                            }
                            AlphaMode::ColorKey => {
                                if is_skinned {
                                    Some(ResidentShadowKind::CutoutSkinned)
                                } else {
                                    Some(ResidentShadowKind::Cutout)
                                }
                            }
                            _ => None,
                        },
                    };
                    let Some(cast_kind) = cast_kind else {
                        continue;
                    };
                    let slot = self.resident_meshes[draw.mesh.0 as usize]
                        .as_ref()
                        .expect("validated resident slot");
                    let world_sphere = draw.world_bounding_sphere.unwrap_or_else(|| {
                        transform_bounding_sphere(slot.local_bounding_sphere, draw.model)
                    });
                    if !sun_proj.intersects_sphere(world_sphere) {
                        continue;
                    }
                    if active_kind != Some(cast_kind) {
                        let was_cutout = matches!(
                            active_kind,
                            Some(ResidentShadowKind::Cutout | ResidentShadowKind::CutoutSkinned)
                        );
                        match cast_kind {
                            ResidentShadowKind::Opaque => pass.set_pipeline(&self.shadow_pipeline),
                            ResidentShadowKind::OpaqueSkinned => {
                                pass.set_pipeline(&self.shadow_skinned_pipeline)
                            }
                            ResidentShadowKind::Cutout => {
                                pass.set_pipeline(&self.shadow_cutout_pipeline)
                            }
                            ResidentShadowKind::CutoutSkinned => {
                                pass.set_pipeline(&self.shadow_cutout_skinned_pipeline)
                            }
                        }
                        if active_kind.is_none() {
                            pass.set_bind_group(0, &resident_passes.shadow_camera_group, &[]);
                        }
                        let is_cutout = matches!(
                            cast_kind,
                            ResidentShadowKind::Cutout | ResidentShadowKind::CutoutSkinned
                        );
                        if is_cutout && !was_cutout {
                            active_tex_ptr = None;
                            bound_default_mat = false;
                        }
                        active_kind = Some(cast_kind);
                    }
                    if matches!(
                        cast_kind,
                        ResidentShadowKind::Cutout | ResidentShadowKind::CutoutSkinned
                    ) {
                        let tex_ptr = Arc::as_ptr(&slot.material) as usize;
                        if active_tex_ptr != Some(tex_ptr) {
                            pass.set_bind_group(1, &slot.material.group, &[]);
                            active_tex_ptr = Some(tex_ptr);
                        }
                        if !bound_default_mat {
                            pass.set_bind_group(2, &self.default_material_group, &[]);
                            bound_default_mat = true;
                        }
                    }
                    let mesh_key = (draw.mesh, is_skinned);
                    if active_mesh != Some(mesh_key) {
                        pass.set_vertex_buffer(0, slot.vertex.slice(..));
                        if is_skinned {
                            let skin_buf =
                                slot.skin_vertex.as_ref().expect("validated skinned mesh");
                            pass.set_vertex_buffer(1, skin_buf.slice(..));
                        }
                        pass.set_index_buffer(slot.index.slice(..), wgpu::IndexFormat::Uint32);
                        active_mesh = Some(mesh_key);
                    }
                    let inst_idx = main_base + local_idx as u32;
                    pass.draw_indexed(0..slot.index_count, 0, inst_idx..(inst_idx + 1));
                }
            }
            Some((shadow_view, shadow_gen, sun_proj.view_proj))
        } else {
            None
        };

        // Helper closure to record sorted resident draws into a color render pass with redundancy skipping.
        let record_resident_draws =
            |pass: &mut wgpu::RenderPass<'_>,
             draws: &[DrawInstance],
             base_offset: u32,
             ordered: &[usize],
             depth_enabled: bool,
             flip_cull: bool,
             skip_strong_reflective: bool,
             cull_state: &mut Option<FrontFace>| {
                let mut active_pipeline: Option<ResidentPipelineState> = None;
                let mut active_tex_ptr: Option<usize> = None;
                let mut active_mat_group_ptr: Option<usize> = None;
                let mut active_lighting_ptr: Option<usize> = None;
                // Mesh binding mode: 0 = Legacy (slot 0), 1 = Original (slots 0..=2), 2 = Skinned (slots 0..=3)
                let mut active_mesh: Option<(ResidentMeshId, u8)> = None;

                for &local_idx in ordered {
                    let draw = &draws[local_idx];
                    if flip_cull {
                        if let RenderMaterial::Original(m) = draw.material {
                            *cull_state = (!m.two_sided).then_some(m.front_face);
                        }
                        if skip_strong_reflective && draw.is_planar_reflector {
                            continue;
                        }
                    } else if let RenderMaterial::Original(m) = draw.material {
                        *cull_state = (!m.two_sided).then_some(m.front_face);
                    }

                    let slot = self.resident_meshes[draw.mesh.0 as usize]
                        .as_ref()
                        .expect("validated resident slot");
                    let is_skinned = draw.bone_count > 0;

                    let desired_pipeline = match draw.material {
                        RenderMaterial::Legacy => ResidentPipelineState::Legacy {
                            depth: depth_enabled,
                        },
                        RenderMaterial::OriginalNull { visual_z_bias, .. } => {
                            let mut front = cull_state.unwrap_or(FrontFace::CounterClockwise);
                            if flip_cull {
                                front = scene_frame::flip_front_face(front);
                            }
                            ResidentPipelineState::Original {
                                key: PipelineKey {
                                    alpha: AlphaMode::Opaque,
                                    two_sided: cull_state.is_none(),
                                    front_face: front,
                                    visual_z_bias,
                                },
                                depth: depth_enabled,
                                skinned: is_skinned,
                            }
                        }
                        RenderMaterial::Original(m) => {
                            let mut key: PipelineKey = m.into();
                            if flip_cull {
                                key.front_face = scene_frame::flip_front_face(key.front_face);
                            }
                            ResidentPipelineState::Original {
                                key,
                                depth: depth_enabled,
                                skinned: is_skinned,
                            }
                        }
                    };

                    if active_pipeline != Some(desired_pipeline) {
                        let was_original = matches!(
                            active_pipeline,
                            Some(ResidentPipelineState::Original { .. })
                        );
                        match desired_pipeline {
                            ResidentPipelineState::Legacy { depth } => {
                                pass.set_pipeline(if depth {
                                    &self.pipeline
                                } else {
                                    &self.backdrop_pipeline
                                });
                            }
                            ResidentPipelineState::Original {
                                key,
                                depth,
                                skinned,
                            } => {
                                if skinned {
                                    pass.set_pipeline(&skinned_pipelines[&(key, depth)]);
                                } else {
                                    pass.set_pipeline(&self.original_pipelines[&(key, depth)]);
                                }
                                if !was_original {
                                    active_mat_group_ptr = None;
                                    active_lighting_ptr = None;
                                }
                            }
                        }
                        active_pipeline = Some(desired_pipeline);
                    }

                    let tex_ptr = Arc::as_ptr(&slot.material) as usize;
                    if active_tex_ptr != Some(tex_ptr) {
                        pass.set_bind_group(1, &slot.material.group, &[]);
                        active_tex_ptr = Some(tex_ptr);
                    }

                    let mesh_mode = match desired_pipeline {
                        ResidentPipelineState::Legacy { .. } => 0u8,
                        ResidentPipelineState::Original { skinned, .. } => {
                            let mat_group = slot
                                .env_material_group
                                .as_ref()
                                .unwrap_or(&self.default_material_group);
                            let mat_ptr = std::ptr::from_ref(mat_group) as usize;
                            if active_mat_group_ptr != Some(mat_ptr) {
                                pass.set_bind_group(2, mat_group, &[]);
                                active_mat_group_ptr = Some(mat_ptr);
                            }
                            let lm_ptr = Arc::as_ptr(&slot.lighting_material) as usize;
                            if active_lighting_ptr != Some(lm_ptr) {
                                pass.set_bind_group(3, &slot.lighting_material.group, &[]);
                                active_lighting_ptr = Some(lm_ptr);
                            }
                            if skinned {
                                2u8
                            } else {
                                1u8
                            }
                        }
                    };

                    if active_mesh != Some((draw.mesh, mesh_mode)) {
                        pass.set_vertex_buffer(0, slot.vertex.slice(..));
                        if mesh_mode >= 1 {
                            pass.set_vertex_buffer(1, slot.lighting_vertex.slice(..));
                            pass.set_vertex_buffer(2, slot.normal_vertex.slice(..));
                        }
                        if mesh_mode >= 2 {
                            let skin_buf =
                                slot.skin_vertex.as_ref().expect("validated skinned mesh");
                            pass.set_vertex_buffer(3, skin_buf.slice(..));
                        }
                        pass.set_index_buffer(slot.index.slice(..), wgpu::IndexFormat::Uint32);
                        active_mesh = Some((draw.mesh, mesh_mode));
                    }

                    let inst_idx = base_offset + local_idx as u32;
                    pass.draw_indexed(0..slot.index_count, 0, inst_idx..(inst_idx + 1));
                }
            };

        // 2. Planar reflection pass (optional).
        let planar_view_for_main = if run_planar_reflection {
            let divisor = self.planar_reflection.scale_divisor.max(1);
            let refl_w = (width / divisor).max(1);
            let refl_h = (height / divisor).max(1);
            let (refl_color, refl_msaa, refl_depth, planar_gen) =
                self.planar_reflection_target(refl_w, refl_h);

            let (plane_n, plane_d) = self.planar_reflection.resolved_plane();
            let (mirror_mat, backdrop_mirror, refl_eye_vec, oriented_plane) =
                scene_frame::householder_reflection_matrices(
                    plane_n,
                    plane_d,
                    Vec3::from_array(self.lab_eye),
                );
            let refl_eye = refl_eye_vec.to_array();
            let r_left = (left * refl_w / width).min(refl_w.saturating_sub(1));
            let r_top = (top * refl_h / height).min(refl_h.saturating_sub(1));
            let r_right = (right * refl_w / width).clamp(r_left + 1, refl_w);
            let r_bottom = (bottom * refl_h / height).clamp(r_top + 1, refl_h);

            let refl_passes = [
                (
                    frame.backdrop.view_projection * backdrop_mirror,
                    &frame.backdrop.draws,
                    backdrop_base,
                    false,
                    &resident_passes.planar_backdrop,
                ),
                (
                    frame.main.view_projection * mirror_mat,
                    &frame.main.draws,
                    main_base,
                    true,
                    &resident_passes.planar_main,
                ),
            ];
            let mut refl_cull = frame.initial_cull;
            for (pass_idx, (vp, draws, base_offset, is_main, slot)) in
                refl_passes.into_iter().enumerate()
            {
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
                        "Resident planar reflection main"
                    } else {
                        "Resident planar reflection backdrop"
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
                    0.0,
                    1.0,
                );
                pass.set_scissor_rect(r_left, r_top, r_right - r_left, r_bottom - r_top);
                pass.set_bind_group(0, &slot.bind_group, &[]);
                if !draws.is_empty() {
                    let mut ordered: Vec<usize> = (0..draws.len()).collect();
                    if is_main {
                        ordered.sort_by(|&a, &b| compare_resident_draw_order(draws, a, b, vp));
                    } else {
                        let distance = |index: usize| match draws[index].material {
                            RenderMaterial::Original(m) => {
                                Vec3::from_array(m.sort_center).length_squared()
                            }
                            RenderMaterial::Legacy => 0.0,
                            RenderMaterial::OriginalNull { sort_center, .. } => {
                                Vec3::from_array(sort_center).length_squared()
                            }
                        };
                        ordered.sort_by(|&a, &b| {
                            distance(b)
                                .total_cmp(&distance(a))
                                .then_with(|| compare_resident_draw_order(draws, a, b, vp))
                        });
                    }
                    record_resident_draws(
                        &mut pass,
                        draws,
                        base_offset,
                        &ordered,
                        is_main,
                        true,
                        is_main,
                        &mut refl_cull,
                    );
                }
            }
            Some((refl_color, planar_gen))
        } else {
            None
        };

        // 3. Update persistent uniform buffers for backdrop, main, near.
        self.queue.write_buffer(
            &resident_passes.backdrop.camera_buffer,
            0,
            bytemuck::cast_slice(&frame.backdrop.view_projection.to_cols_array()),
        );
        let backdrop_lab = self.lab_uniform(width, height, false, false, None, false);
        self.queue.write_buffer(
            &resident_passes.backdrop.lab_buffer,
            0,
            bytemuck::bytes_of(&backdrop_lab),
        );

        let use_planar = planar_view_for_main.is_some();
        self.queue.write_buffer(
            &resident_passes.main_camera_buffer,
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
            &resident_passes.main_lab_buffer,
            0,
            bytemuck::bytes_of(&main_lab),
        );

        let desired_planar_id = planar_view_for_main.as_ref().map(|(_, gen)| *gen);
        let desired_shadow_id = shadow_map_for_main.as_ref().map(|(_, gen, _)| *gen);
        let main_bind_group = {
            let mut cache = resident_passes.main_group_cache.borrow_mut();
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
                let inst_buf = self.resident_instances_buffer.borrow();
                let bone_buf = self.resident_bones_buffer.borrow();
                let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Resident Scene main pass camera"),
                    layout: &self.camera_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: resident_passes.main_camera_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: resident_passes.main_lab_buffer.as_entire_binding(),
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
                            resource: inst_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 8,
                            resource: bone_buf.as_entire_binding(),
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
            &resident_passes.near.camera_buffer,
            0,
            bytemuck::cast_slice(&frame.near.view_projection.to_cols_array()),
        );
        let near_lab = self.lab_uniform(width, height, true, false, None, false);
        self.queue.write_buffer(
            &resident_passes.near.lab_buffer,
            0,
            bytemuck::bytes_of(&near_lab),
        );

        let cameras = [
            &resident_passes.backdrop.bind_group,
            &main_bind_group,
            &resident_passes.near.bind_group,
        ];
        let base_offsets = [backdrop_base, main_base, near_base];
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
                label: Some(
                    [
                        "Resident scene backdrop",
                        "Resident scene main sectors",
                        "Resident scene near sector",
                    ][number],
                ),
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
                        load: wgpu::LoadOp::Clear(1.0),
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
                0.0,
                1.0,
            );
            pass.set_scissor_rect(left, top, right - left, bottom - top);
            pass.set_bind_group(0, cameras[number], &[]);
            if !layer.draws.is_empty() {
                let mut ordered: Vec<usize> = (0..layer.draws.len()).collect();
                if number == 0 {
                    let distance = |index: usize| match layer.draws[index].material {
                        RenderMaterial::Original(m) => {
                            Vec3::from_array(m.sort_center).length_squared()
                        }
                        RenderMaterial::Legacy => 0.0,
                        RenderMaterial::OriginalNull { sort_center, .. } => {
                            Vec3::from_array(sort_center).length_squared()
                        }
                    };
                    ordered.sort_by(|&a, &b| {
                        distance(b).total_cmp(&distance(a)).then_with(|| {
                            compare_resident_draw_order(&layer.draws, a, b, layer.view_projection)
                        })
                    });
                } else {
                    ordered.sort_by(|&a, &b| {
                        compare_resident_draw_order(&layer.draws, a, b, layer.view_projection)
                    });
                }
                record_resident_draws(
                    &mut pass,
                    &layer.draws,
                    base_offsets[number],
                    &ordered,
                    number != 0,
                    false,
                    false,
                    &mut current_cull,
                );
            }
            if number == 1 {
                self.world_fx.draw(&mut pass, cameras[1]);
            }
        }
        self.render_lab_precipitation(encoder, view, cameras[1], frame.viewport);
        Ok(())
    }

    /// Render a GPU-resident scene frame into a fresh command encoder.
    pub fn render_resident_scene_frame(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        frame: &ResidentSceneFrame,
    ) -> Result<wgpu::CommandEncoder, String> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.render_resident_scene_frame_to_encoder(&mut encoder, view, width, height, frame)?;
        Ok(encoder)
    }

    /// Render a GPU-resident scene frame followed by the trailing legacy overlay draw.
    pub fn render_resident_scene_frame_with_overlay(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        frame: &ResidentSceneFrame,
        design: [f32; 2],
    ) -> Result<wgpu::CommandEncoder, String> {
        let mut encoder = self.render_resident_scene_frame(view, width, height, frame)?;
        self.render_overlay(&mut encoder, view, width, height, design);
        Ok(encoder)
    }

    /// Render a GPU-resident scene frame followed by the uploaded batched 2D GPU HUD.
    pub fn render_resident_scene_frame_with_hud_batch(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        frame: &ResidentSceneFrame,
        canvas: [f32; 2],
    ) -> Result<wgpu::CommandEncoder, String> {
        let mut encoder = self.render_resident_scene_frame(view, width, height, frame)?;
        self.render_hud_batch_over(&mut encoder, view, width, height, canvas)?;
        Ok(encoder)
    }

    /// Offscreen RGBA8 readback of a GPU-resident scene frame.
    pub fn readback_resident_scene_frame(
        &self,
        width: u32,
        height: u32,
        frame: &ResidentSceneFrame,
    ) -> Result<Vec<u8>, String> {
        self.readback_using(width, height, |view| {
            self.render_resident_scene_frame(view, width, height, frame)
        })
    }

    /// Offscreen RGBA8 readback of a GPU-resident scene frame composited with the batched 2D HUD.
    pub fn readback_resident_scene_frame_with_hud_batch(
        &self,
        width: u32,
        height: u32,
        frame: &ResidentSceneFrame,
        canvas: [f32; 2],
    ) -> Result<Vec<u8>, String> {
        self.readback_using(width, height, |view| {
            self.render_resident_scene_frame_with_hud_batch(view, width, height, frame, canvas)
        })
    }

    /// Capture a PNG screenshot of a GPU-resident scene frame.
    pub fn capture_resident_scene_frame(
        &self,
        width: u32,
        height: u32,
        frame: &ResidentSceneFrame,
        path: &Path,
    ) -> Result<(), String> {
        let rgba = self.readback_resident_scene_frame(width, height, frame)?;
        write_capture(width, height, &rgba, path)
    }

    /// Capture a PNG screenshot of a GPU-resident scene frame composited with the batched 2D HUD.
    pub fn capture_resident_scene_frame_with_hud_batch(
        &self,
        width: u32,
        height: u32,
        frame: &ResidentSceneFrame,
        canvas: [f32; 2],
        path: &Path,
    ) -> Result<(), String> {
        let rgba =
            self.readback_resident_scene_frame_with_hud_batch(width, height, frame, canvas)?;
        write_capture(width, height, &rgba, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_struct_sizes_and_defaults_match_wgsl_layouts() {
        assert_eq!(std::mem::size_of::<GpuDrawInstance>(), 224);
        assert_eq!(std::mem::size_of::<SkinWeightVertex>(), 8);
        assert_eq!(std::mem::size_of::<GpuBoneMatrixPair>(), 128);
        assert_eq!(GpuDrawInstance::default(), GpuDrawInstance::IDENTITY);
        assert_eq!(GpuBoneMatrixPair::default(), GpuBoneMatrixPair::IDENTITY);
        assert_eq!(GpuDrawInstance::IDENTITY.skin_params, [0, 0, 0, 0]);
        assert_eq!(
            SkinWeightVertex::rigid(3),
            SkinWeightVertex {
                joints: [3, 3],
                weight: 1.0
            }
        );
        assert_eq!(
            SkinWeightVertex::weighted(1, 2, -0.25),
            SkinWeightVertex {
                joints: [1, 2],
                weight: -0.25
            }
        );
    }

    #[test]
    fn normal_matrix_and_bounding_sphere_transform_correctly() {
        let m = Mat4::from_translation(Vec3::new(10.0, -5.0, 2.0))
            * Mat4::from_scale(Vec3::new(2.0, 1.0, 4.0));
        let nm = compute_normal_matrix(m);
        let n = (nm * glam::Vec4::new(1.0, 0.0, 0.0, 0.0)).truncate();
        assert!((n.x - 0.5).abs() < 1e-5 && n.y.abs() < 1e-5 && n.z.abs() < 1e-5);

        let sphere = transform_bounding_sphere([1.0, 2.0, 3.0, 1.5], m);
        assert!((sphere[0] - 12.0).abs() < 1e-5);
        assert!((sphere[1] - (-3.0)).abs() < 1e-5);
        assert!((sphere[2] - 14.0).abs() < 1e-5);
        assert!((sphere[3] - 6.0).abs() < 1e-5);
    }

    #[test]
    fn pack_gpu_draw_instance_suppress_baked_lighting_zeros_envmap_and_reflection() {
        let slot_mat = ResidentSlotMaterial {
            lighting_parameters: [1.0, 2.0, 1.0],
            env_params: [
                1.0,
                f32::from(ENVMODE_REFLECT_Y),
                f32::from(ENVBLEND_FACTOR),
                1.0,
            ],
            env_alpha: 0.7,
            env_uv_offset: [0.1, -0.2],
        };
        let mat = RenderMaterial::Original(OriginalMaterial {
            color: [0.18, 0.17, 0.16, 1.0],
            alpha: AlphaMode::Opaque,
            queue: MaterialQueue::Opaque,
            has_texture: true,
            color_key_reference: 0,
            two_sided: false,
            front_face: FrontFace::CounterClockwise,
            visual_z_bias: false,
            sort_center: [0.0; 3],
        });

        // Charred wrecks (suppress_baked_lighting = true) must zero both 4DS envmap and reflection.
        let mut wreck = DrawInstance::new(ResidentMeshId(0), Mat4::IDENTITY, mat);
        wreck.suppress_baked_lighting = true;
        wreck.reflection = [1.0, 1.0, 1.0, 0.0];
        let packed_wreck = pack_gpu_draw_instance_from_material(&wreck, slot_mat);
        assert_eq!(packed_wreck.mat_env_params[0], 0.0);
        assert_eq!(packed_wreck.mat_reflection[3], 0.0);
        assert_eq!(packed_wreck.mat_cutoff[1], 0.0);
        assert_ne!(
            packed_wreck.skin_params[2] & DRAW_INSTANCE_FLAG_SUPPRESS_BAKED_LIGHTING,
            0
        );

        // Even non-zero instance reflection is suppressed when suppress_baked_lighting is true.
        wreck.reflection = [1.0, 1.0, 1.0, 0.5];
        let packed_wreck_nonzero = pack_gpu_draw_instance_from_material(&wreck, slot_mat);
        assert_eq!(packed_wreck_nonzero.mat_env_params[0], 0.0);
        assert_eq!(packed_wreck_nonzero.mat_reflection[3], 0.0);

        // Intact draw falls back to slot env_alpha when instance reflection[3] <= 0.
        let mut intact = DrawInstance::new(ResidentMeshId(0), Mat4::IDENTITY, mat);
        intact.reflection = [1.0, 1.0, 1.0, 0.0];
        let packed_intact = pack_gpu_draw_instance_from_material(&intact, slot_mat);
        assert_eq!(packed_intact.mat_env_params[0], 1.0);
        assert_eq!(packed_intact.mat_reflection[3], 0.7);
        assert_eq!(packed_intact.mat_cutoff[1], 1.0);

        // Explicit non-zero reflection on an intact draw is preserved over slot env_alpha.
        intact.reflection = [1.0, 1.0, 1.0, 0.35];
        let packed_explicit = pack_gpu_draw_instance_from_material(&intact, slot_mat);
        assert_eq!(packed_explicit.mat_env_params[0], 1.0);
        assert_eq!(packed_explicit.mat_reflection[3], 0.35);
    }
}

#[cfg(test)]
mod gpu_tests {
    use super::*;

    fn make_renderer(format: wgpu::TextureFormat) -> Renderer {
        let adapter = pollster::block_on(instance().request_adapter(&Default::default()))
            .expect("Resident GPU test requires a graphics adapter");
        pollster::block_on(Renderer::with_adapter(
            &adapter,
            &Scene { meshes: Vec::new() },
            format,
            false,
        ))
        .unwrap()
    }

    fn unit_quad_verts(half: f32) -> Vec<Vertex> {
        [
            ([-half, -half, 0.0], [0.0, 1.0]),
            ([half, -half, 0.0], [1.0, 1.0]),
            ([half, half, 0.0], [1.0, 0.0]),
            ([-half, half, 0.0], [0.0, 0.0]),
        ]
        .map(|(position, uv)| Vertex { position, uv })
        .to_vec()
    }

    fn opaque_material(color: [f32; 4]) -> RenderMaterial {
        RenderMaterial::Original(OriginalMaterial {
            color,
            alpha: AlphaMode::Opaque,
            queue: MaterialQueue::Opaque,
            has_texture: true,
            color_key_reference: 0,
            two_sided: true,
            front_face: FrontFace::CounterClockwise,
            visual_z_bias: false,
            sort_center: [0.0; 3],
        })
    }

    fn pixel_at(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let idx = (y * width + x) * 4;
        rgba[idx..idx + 4].try_into().unwrap()
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn resident_multi_draw_first_instance_transforms_tints_suppress_lighting_and_casts_shadows() {
        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = make_renderer(format);
            let verts = unit_quad_verts(0.35);
            let indices = vec![0u32, 1, 2, 0, 2, 3];
            let white_tex = Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: vec![255, 255, 255, 255],
                repeat: [false; 2],
            });
            let lighting = MeshLighting {
                uv2: vec![[0.5, 0.5]; 4],
                colors: vec![[0.2, 0.2, 0.2, 1.0]; 4],
                atlas: None,
                mode: LightingMode::VertexColors { modulate_2x: false },
            };
            let quad_id = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &verts,
                    indices: &indices,
                    normals: None,
                    lighting: Some(&lighting),
                    skin_weights: None,
                    texture: Some(Arc::clone(&white_tex)),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            assert_eq!(renderer.resident_mesh_count(), 1);

            // Issue 4 instances of the SAME resident mesh at distinct quadrants (first_instance = 0, 1, 2, 3):
            // 0: top-left (-0.5, +0.5), suppress_baked_lighting = true, pure red [1, 0, 0, 1]
            // 1: top-right (+0.5, +0.5), suppress_baked_lighting = true, pure green [0, 1, 0, 1]
            // 2: bottom-left (-0.5, -0.5), suppress_baked_lighting = true, pure blue [0, 0, 1, 1]
            // 3: bottom-right (+0.5, -0.5), suppress_baked_lighting = false -> baked dark vertex color [0.2, 0.2, 0.2] (~51)
            let mut d0 = DrawInstance::new(
                quad_id,
                Mat4::from_translation(Vec3::new(-0.5, 0.5, 0.5)),
                opaque_material([1.0, 0.0, 0.0, 1.0]),
            );
            d0.suppress_baked_lighting = true;
            let mut d1 = DrawInstance::new(
                quad_id,
                Mat4::from_translation(Vec3::new(0.5, 0.5, 0.5)),
                opaque_material([0.0, 1.0, 0.0, 1.0]),
            );
            d1.suppress_baked_lighting = true;
            let mut d2 = DrawInstance::new(
                quad_id,
                Mat4::from_translation(Vec3::new(-0.5, -0.5, 0.5)),
                opaque_material([0.0, 0.0, 1.0, 1.0]),
            );
            d2.suppress_baked_lighting = true;
            let d3 = DrawInstance::new(
                quad_id,
                Mat4::from_translation(Vec3::new(0.5, -0.5, 0.5)),
                opaque_material([1.0, 1.0, 0.0, 1.0]),
            );

            let frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![d0, d1, d2, d3],
                },
                near: ResidentScenePass::default(),
                bones: Vec::new(),
            };
            let rgba = renderer
                .readback_resident_scene_frame(64, 64, &frame)
                .unwrap();
            let p_tl = pixel_at(&rgba, 64, 16, 16);
            let p_tr = pixel_at(&rgba, 64, 48, 16);
            let p_bl = pixel_at(&rgba, 64, 16, 48);
            let p_br = pixel_at(&rgba, 64, 48, 48);

            assert!(
                p_tl[0] > 250 && p_tl[1] < 5 && p_tl[2] < 5,
                "inst 0 top-left should be red ({format:?}): {p_tl:?}"
            );
            assert!(
                p_tr[1] > 250 && p_tr[0] < 5 && p_tr[2] < 5,
                "inst 1 top-right should be green ({format:?}): {p_tr:?}"
            );
            assert!(
                p_bl[2] > 250 && p_bl[0] < 5 && p_bl[1] < 5,
                "inst 2 bottom-left should be blue ({format:?}): {p_bl:?}"
            );
            assert!(
                p_br[0].abs_diff(51) <= 3 && p_br[1].abs_diff(51) <= 3 && p_br[2].abs_diff(51) <= 3,
                "inst 3 bottom-right should keep baked 0.2 vertex lighting ({format:?}): {p_br:?}"
            );

            // Now test resident shadow casting using local mesh transformed by DrawInstance::model!
            let floor_verts = [
                ([-10.0, 0.0, 10.0], [0.0, 1.0]),
                ([10.0, 0.0, 10.0], [1.0, 1.0]),
                ([10.0, 0.0, -10.0], [1.0, 0.0]),
                ([-10.0, 0.0, -10.0], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec();
            let caster_local_verts = [
                ([-1.5, 0.0, 1.5], [0.0, 1.0]),
                ([1.5, 0.0, 1.5], [1.0, 1.0]),
                ([1.5, 0.0, -1.5], [1.0, 0.0]),
                ([-1.5, 0.0, -1.5], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec();
            let floor_id = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &floor_verts,
                    indices: &indices,
                    normals: None,
                    lighting: None,
                    skin_weights: None,
                    texture: Some(Arc::new(Texture {
                        width: 1,
                        height: 1,
                        rgba: vec![220, 220, 220, 255],
                        repeat: [false; 2],
                    })),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            let caster_id = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &caster_local_verts,
                    indices: &indices,
                    normals: None,
                    lighting: None,
                    skin_weights: None,
                    texture: Some(Arc::clone(&white_tex)),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            let eye = Vec3::new(0.0, 8.0, 8.0);
            let vp = Mat4::perspective_rh(50f32.to_radians(), 1.0, 0.1, 100.0)
                * Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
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
            renderer.set_shadow_map(ShadowMapConfig {
                enabled: true,
                resolution: 512,
                half_extent: 15.0,
                bias: 0.002,
                strength: 0.55,
                focus_center: [0.0, 0.0, 0.0],
            });
            // Place caster via model translation (3, 3, 0) so shadow falls right onto floor origin (0, 0, 0).
            let shadow_frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: vp,
                    draws: vec![
                        DrawInstance::new(floor_id, Mat4::IDENTITY, opaque_material([1.0; 4])),
                        DrawInstance::new(
                            caster_id,
                            Mat4::from_translation(Vec3::new(3.0, 3.0, 0.0)),
                            opaque_material([0.8, 0.3, 0.3, 1.0]),
                        ),
                    ],
                },
                near: ResidentScenePass::default(),
                bones: Vec::new(),
            };
            let shadowed = renderer
                .readback_resident_scene_frame(64, 64, &shadow_frame)
                .unwrap();
            let center_shadow = pixel_at(&shadowed, 64, 32, 32);
            let unoccluded = pixel_at(&shadowed, 64, 12, 36);
            assert!(
                unoccluded[0].abs_diff(220) <= 3 && center_shadow[0] < unoccluded[0] - 60,
                "resident model-translated caster did not shadow floor ({format:?}): shadow={center_shadow:?}, lit={unoccluded:?}"
            );

            // Exercise in-place vertex/normal/lighting updates and anisotropy rebuild on resident meshes.
            renderer.set_shadow_map(ShadowMapConfig::default());
            renderer.set_anisotropy_clamp(4);
            renderer.set_anisotropy_clamp(1);
            let shifted_verts = unit_quad_verts(0.45);
            renderer
                .update_resident_mesh_vertices(quad_id, &shifted_verts)
                .unwrap();
            renderer
                .update_resident_mesh_normals(quad_id, &[[0.0, 0.0, 1.0]; 4])
                .unwrap();
            renderer
                .update_resident_mesh_lighting(quad_id, None)
                .unwrap();

            // Exercise storage buffer auto-grow (> 8192 instances): 8192 offscreen + 1 magenta at index 8192.
            let mut grow_draws = vec![
                DrawInstance::new(
                    quad_id,
                    Mat4::from_translation(Vec3::new(100.0, 100.0, 0.5)),
                    opaque_material([0.0, 0.0, 0.0, 1.0]),
                );
                INITIAL_RESIDENT_INSTANCES_CAPACITY
            ];
            grow_draws.push(DrawInstance::new(
                quad_id,
                Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5)),
                opaque_material([1.0, 0.0, 1.0, 1.0]),
            ));
            let grow_frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: Mat4::IDENTITY,
                    draws: grow_draws,
                },
                near: ResidentScenePass::default(),
                bones: Vec::new(),
            };
            let grown_rgba = renderer
                .readback_resident_scene_frame(64, 64, &grow_frame)
                .unwrap();
            assert_eq!(
                renderer.resident_instances_capacity.get(),
                INITIAL_RESIDENT_INSTANCES_CAPACITY * 2
            );
            let grown_center = pixel_at(&grown_rgba, 64, 32, 32);
            assert!(
                grown_center[0] > 250 && grown_center[1] < 5 && grown_center[2] > 250,
                "auto-grown instance 8192 did not render magenta ({format:?}): {grown_center:?}"
            );

            // Free all meshes and verify slot recycling.
            renderer.free_resident_mesh(quad_id).unwrap();
            renderer.free_resident_mesh(floor_id).unwrap();
            renderer.free_resident_mesh(caster_id).unwrap();
            assert_eq!(renderer.resident_mesh_count(), 0);
            let recycled = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &verts,
                    indices: &indices,
                    normals: None,
                    lighting: None,
                    skin_weights: None,
                    texture: None,
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            assert_eq!(recycled, caster_id);
            assert_eq!(renderer.resident_mesh_count(), 1);
        }
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn gpu_skeletal_skinning_rigid_weighted_extrapolated_and_skinned_shadow() {
        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = make_renderer(format);
            let verts = unit_quad_verts(0.2);
            let indices = vec![0u32, 1, 2, 0, 2, 3];
            let normals = vec![[0.0, 0.0, 1.0]; 4];

            // Upload 3 skinned meshes testing:
            // (a) rigid joint 0: joints=[0, 0], weight=1.0
            // (b) 2-bone weighted 50/50 between joint 0 & joint 1: weight=0.5
            // (c) extrapolated negative weight (-0.5): p0 * (-0.5) + p1 * 1.5
            let upload_skinned = |renderer: &mut Renderer, sw: SkinWeightVertex| {
                renderer
                    .upload_resident_mesh(&ResidentMeshDesc {
                        vertices: &verts,
                        indices: &indices,
                        normals: Some(&normals),
                        lighting: None,
                        skin_weights: Some(&[sw; 4]),
                        texture: None,
                        env_map: None,
                        srgb_texture: false,
                        generate_mipmaps: false,
                    })
                    .unwrap()
            };
            let rigid_id = upload_skinned(&mut renderer, SkinWeightVertex::rigid(0));
            let blend_id = upload_skinned(&mut renderer, SkinWeightVertex::weighted(0, 1, 0.5));
            let extrap_id = upload_skinned(&mut renderer, SkinWeightVertex::weighted(0, 1, -0.5));

            // Bone 0 translates to x = -0.6; Bone 1 translates to x = +0.2.
            // Expected quad centers:
            //   rigid (j0):               x = -0.6
            //   weighted (0.5*j0+0.5*j1): x = -0.2
            //   extrapolated (-0.5*j0+1.5*j1): x = -0.5*(-0.6) + 1.5*(0.2) = +0.3 + 0.3 = +0.6!
            let bones = vec![
                GpuBoneMatrixPair::from_mat4(Mat4::from_translation(Vec3::new(-0.6, 0.0, 0.5))),
                GpuBoneMatrixPair::from_mat4(Mat4::from_translation(Vec3::new(0.2, 0.0, 0.5))),
            ];

            let make_skinned_draw = |mesh, color| {
                let mut d = DrawInstance::new(mesh, Mat4::IDENTITY, opaque_material(color));
                d.bone_offset = 0;
                d.bone_count = 2;
                d
            };
            let frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![
                        make_skinned_draw(rigid_id, [1.0, 0.0, 0.0, 1.0]),
                        make_skinned_draw(blend_id, [0.0, 1.0, 0.0, 1.0]),
                        make_skinned_draw(extrap_id, [0.0, 0.0, 1.0, 1.0]),
                    ],
                },
                near: ResidentScenePass::default(),
                bones,
            };
            let rgba = renderer
                .readback_resident_scene_frame(64, 64, &frame)
                .unwrap();
            // NDC x -> pixel col = (x * 0.5 + 0.5) * 64:
            //   x = -0.6 -> col 12..13
            //   x = -0.2 -> col 25..26
            //   x = +0.6 -> col 51
            let px_rigid = pixel_at(&rgba, 64, 13, 32);
            let px_blend = pixel_at(&rgba, 64, 26, 32);
            let px_extrap = pixel_at(&rgba, 64, 51, 32);
            assert!(
                px_rigid[0] > 250 && px_rigid[1] < 5 && px_rigid[2] < 5,
                "rigid skinned bone 0 missed x=-0.6 ({format:?}): {px_rigid:?}"
            );
            assert!(
                px_blend[1] > 250 && px_blend[0] < 5 && px_blend[2] < 5,
                "50/50 blended skinned quad missed x=-0.2 ({format:?}): {px_blend:?}"
            );
            assert!(
                px_extrap[2] > 250 && px_extrap[0] < 5 && px_extrap[1] < 5,
                "extrapolated (-0.5) skinned quad missed x=+0.6 ({format:?}): {px_extrap:?}"
            );

            // Now verify skinned shadow casting (`vs_shadow_skinned`):
            // Floor at y = 0; skinned caster starts at origin (0,0,0) in rest pose,
            // and bone 0 lifts & shifts it to (3, 3, 0) so its shadow falls on floor origin (0,0,0)!
            let floor_verts = [
                ([-10.0, 0.0, 10.0], [0.0, 1.0]),
                ([10.0, 0.0, 10.0], [1.0, 1.0]),
                ([10.0, 0.0, -10.0], [1.0, 0.0]),
                ([-10.0, 0.0, -10.0], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec();
            let caster_verts = [
                ([-1.5, 0.0, 1.5], [0.0, 1.0]),
                ([1.5, 0.0, 1.5], [1.0, 1.0]),
                ([1.5, 0.0, -1.5], [1.0, 0.0]),
                ([-1.5, 0.0, -1.5], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec();
            let floor_id = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &floor_verts,
                    indices: &indices,
                    normals: None,
                    lighting: None,
                    skin_weights: None,
                    texture: Some(Arc::new(Texture {
                        width: 1,
                        height: 1,
                        rgba: vec![220, 220, 220, 255],
                        repeat: [false; 2],
                    })),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            let skinned_caster_id = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &caster_verts,
                    indices: &indices,
                    normals: None,
                    lighting: None,
                    skin_weights: Some(&[SkinWeightVertex::rigid(0); 4]),
                    texture: None,
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();

            let eye = Vec3::new(0.0, 8.0, 8.0);
            let vp = Mat4::perspective_rh(50f32.to_radians(), 1.0, 0.1, 100.0)
                * Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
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
            renderer.set_shadow_map(ShadowMapConfig {
                enabled: true,
                resolution: 512,
                half_extent: 15.0,
                bias: 0.002,
                strength: 0.55,
                focus_center: [0.0, 0.0, 0.0],
            });
            let mut caster_draw =
                DrawInstance::new(skinned_caster_id, Mat4::IDENTITY, opaque_material([0.9; 4]));
            caster_draw.bone_offset = 0;
            caster_draw.bone_count = 1;
            caster_draw.world_bounding_sphere = Some([3.0, 3.0, 0.0, 2.5]);

            let shadow_frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: vp,
                    draws: vec![
                        DrawInstance::new(floor_id, Mat4::IDENTITY, opaque_material([1.0; 4])),
                        caster_draw,
                    ],
                },
                near: ResidentScenePass::default(),
                bones: vec![GpuBoneMatrixPair::from_mat4(Mat4::from_translation(
                    Vec3::new(3.0, 3.0, 0.0),
                ))],
            };
            let shadowed = renderer
                .readback_resident_scene_frame(64, 64, &shadow_frame)
                .unwrap();
            let center_shadow = pixel_at(&shadowed, 64, 32, 32);
            let unoccluded = pixel_at(&shadowed, 64, 12, 36);
            assert!(
                unoccluded[0].abs_diff(220) <= 3 && center_shadow[0] < unoccluded[0] - 60,
                "skinned caster did not cast shadow via vs_shadow_skinned ({format:?}): shadow={center_shadow:?}, lit={unoccluded:?}"
            );

            // Verify skinned ColorKey cutout shadow (`vs_shadow_cutout_skinned`) + MSAA 4x/1x pipeline rebuild.
            let mut cutout_rgba = Vec::with_capacity(4 * 2 * 4);
            for _ in 0..2 {
                cutout_rgba.extend_from_slice(&[255, 255, 255, 255]);
                cutout_rgba.extend_from_slice(&[255, 255, 255, 255]);
                cutout_rgba.extend_from_slice(&[0, 0, 0, 0]);
                cutout_rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
            let skinned_cutout_id = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &caster_verts,
                    indices: &indices,
                    normals: None,
                    lighting: None,
                    skin_weights: Some(&[SkinWeightVertex::rigid(0); 4]),
                    texture: Some(Arc::new(Texture {
                        width: 4,
                        height: 2,
                        rgba: cutout_rgba,
                        repeat: [false; 2],
                    })),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            let mut cutout_draw = DrawInstance::new(
                skinned_cutout_id,
                Mat4::IDENTITY,
                RenderMaterial::Original(OriginalMaterial {
                    color: [1.0; 4],
                    alpha: AlphaMode::ColorKey,
                    queue: MaterialQueue::ColorKey,
                    has_texture: true,
                    color_key_reference: 128,
                    two_sided: true,
                    front_face: FrontFace::CounterClockwise,
                    visual_z_bias: false,
                    sort_center: [0.0; 3],
                }),
            );
            cutout_draw.bone_offset = 0;
            cutout_draw.bone_count = 1;
            cutout_draw.world_bounding_sphere = Some([3.0, 3.0, 0.0, 2.5]);
            let cutout_shadow_frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: vp,
                    draws: vec![
                        DrawInstance::new(floor_id, Mat4::IDENTITY, opaque_material([1.0; 4])),
                        cutout_draw,
                    ],
                },
                near: ResidentScenePass::default(),
                bones: vec![GpuBoneMatrixPair::from_mat4(Mat4::from_translation(
                    Vec3::new(3.0, 3.0, 0.0),
                ))],
            };
            let _cutout_img = renderer
                .readback_resident_scene_frame(64, 64, &cutout_shadow_frame)
                .unwrap();

            // Switching MSAA 4x -> 1x clears and lazily rebuilds original_skinned_pipelines cleanly.
            renderer.set_shadow_map(ShadowMapConfig::default());
            assert!(!renderer.original_skinned_pipelines.borrow().is_empty());
            let _msaa = renderer.set_msaa_samples(4).unwrap();
            let rgba_msaa = renderer
                .readback_resident_scene_frame(64, 64, &frame)
                .unwrap();
            assert!(pixel_at(&rgba_msaa, 64, 13, 32)[0] > 240);
            assert_eq!(renderer.set_msaa_samples(1).unwrap(), 1);
            let rgba_1x = renderer
                .readback_resident_scene_frame(64, 64, &frame)
                .unwrap();
            assert!(pixel_at(&rgba_1x, 64, 13, 32)[0] > 250);
        }
    }
}
