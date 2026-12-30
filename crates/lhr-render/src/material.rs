//! Explicit source-derived material decisions for the unlit presentation bridge.
//! Legacy host draws keep their existing menu/inspection policy.
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;

use crate::Texture;

/// LS3DF `ENVMODE_*` environment-map UV generation modes.
pub const ENVMODE_REFLECT_Z: u8 = 0;
pub const ENVMODE_REFLECT_Y: u8 = 1;
pub const ENVMODE_PROJECT_Y: u8 = 2;
pub const ENVMODE_PROJECT_X: u8 = 3;
pub const ENVMODE_PROJECT_Z: u8 = 4;

/// LS3DF `ENVBLEND_*` environment-map blending modes.
pub const ENVBLEND_FACTOR: u8 = 1;
pub const ENVBLEND_ALPHA: u8 = 2;
pub const ENVBLEND_MODULATE: u8 = 3;
pub const ENVBLEND_MODULATE2X: u8 = 4;
pub const ENVBLEND_ADD: u8 = 5;

/// Real 4DS environment map texture and LS3DF `EnvProcess` blending settings.
#[derive(Clone)]
pub struct MeshEnvMap {
    pub texture: Arc<Texture>,
    pub mode: u8,
    pub blend: u8,
    pub scale: f32,
    pub alpha: f32,
    pub uv_offset: [f32; 2],
}

impl std::fmt::Debug for MeshEnvMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MeshEnvMap")
            .field(
                "texture",
                &(
                    self.texture.width,
                    self.texture.height,
                    Arc::as_ptr(&self.texture),
                ),
            )
            .field("mode", &self.mode)
            .field("blend", &self.blend)
            .field("scale", &self.scale)
            .field("alpha", &self.alpha)
            .field("uv_offset", &self.uv_offset)
            .finish()
    }
}

impl MeshEnvMap {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.texture.width == 0
            || self.texture.height == 0
            || self.texture.width > 8192
            || self.texture.height > 8192
            || self.texture.rgba.len()
                != self.texture.width as usize * self.texture.height as usize * 4
        {
            return Err("Invalid mesh environment map texture dimensions or data".into());
        }
        if !self.scale.is_finite()
            || !self.alpha.is_finite()
            || !(0.0..=1.0).contains(&self.alpha)
            || self.uv_offset.iter().any(|v| !v.is_finite())
        {
            return Err("Invalid mesh environment map parameters".into());
        }
        Ok(())
    }

    pub(crate) fn packed_env_params(&self) -> [f32; 4] {
        let scale = if self.scale.abs() < 1e-5 {
            1.0
        } else {
            self.scale
        };
        [1.0, f32::from(self.mode), f32::from(self.blend), scale]
    }
}

/// GPU `@group(2) @binding(0)` uniform block for `MaterialParameters` (80 bytes = 5 x vec4).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct MaterialParametersUniform {
    pub color: [f32; 4],
    pub cutoff: [f32; 4],
    pub reflection: [f32; 4],
    /// `[has_env_tex (0/1), env_mode, env_blend, env_scale]`
    pub env_params: [f32; 4],
    /// `[no_fog (0/1), is_planar_reflector (0/1), env_u_ofs, env_v_ofs]`
    pub flags: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<MaterialParametersUniform>() == 80);

impl MaterialParametersUniform {
    pub(crate) fn from_material(material: RenderMaterial) -> Self {
        let base = material.parameters();
        Self {
            color: [base[0], base[1], base[2], base[3]],
            cutoff: [base[4], base[5], base[6], base[7]],
            reflection: [base[8], base[9], base[10], base[11]],
            env_params: [0.0; 4],
            flags: [0.0; 4],
        }
    }

    pub(crate) fn pack(
        material: RenderMaterial,
        lighting: [f32; 3],
        reflection: [f32; 4],
        env_params: [f32; 4],
        no_fog: bool,
        is_planar_reflector: bool,
        env_uv_offset: [f32; 2],
    ) -> Self {
        let mut base = material.parameters();
        base[5..8].copy_from_slice(&lighting);
        base[8..12].copy_from_slice(&reflection);
        Self {
            color: [base[0], base[1], base[2], base[3]],
            cutoff: [base[4], base[5], base[6], base[7]],
            reflection: [base[8], base[9], base[10], base[11]],
            env_params,
            flags: [
                if no_fog { 1.0 } else { 0.0 },
                if is_planar_reflector { 1.0 } else { 0.0 },
                env_uv_offset[0],
                env_uv_offset[1],
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RenderMaterial {
    #[default]
    Legacy,
    Original(OriginalMaterial),
    /// Native null face-group material: opaque, no texture, and the current
    /// driver cull state is inherited instead of being set by this draw.
    OriginalNull {
        color: [f32; 4],
        sort_center: [f32; 3],
        /// Effective VISF_ZBIAS belongs to the visual, including null groups.
        visual_z_bias: bool,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlphaMode {
    Opaque,
    ColorKey,
    Blend,
    Additive,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MaterialQueue {
    Opaque,
    ColorKey,
    Transparent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrontFace {
    CounterClockwise,
    Clockwise,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OriginalMaterial {
    /// Unlit diffuse multiplier and already packed/normalized vertex opacity.
    pub color: [f32; 4],
    pub alpha: AlphaMode,
    /// Queue classification is independent of the draw's blend state.
    pub queue: MaterialQueue,
    /// Effective source texture pointer is nonnull. Native opaque groups
    /// without one share radix key0 with NULL-material groups.
    pub has_texture: bool,
    pub color_key_reference: u8,
    pub two_sided: bool,
    pub front_face: FrontFace,
    /// Native render.cpp selects SetZBias(2) for VISF_ZBIAS (0x100).
    /// The backend uses a documented portable D32 mapping, not native numeric parity.
    pub visual_z_bias: bool,
    /// Presentation-space world bounds center, used for view-depth ordering.
    pub sort_center: [f32; 3],
}
/// Default reflection parameters: white tint, zero reflection strength.
pub(crate) const DEFAULT_REFLECTION_PARAMETERS: [f32; 4] = [1., 1., 1., 0.];

impl RenderMaterial {
    pub(crate) fn valid(self) -> bool {
        match self {
            Self::Legacy => true,
            Self::OriginalNull {
                color, sort_center, ..
            } => {
                color
                    .into_iter()
                    .all(|v| v.is_finite() && (0. ..=1.).contains(&v))
                    && sort_center.into_iter().all(f32::is_finite)
            }
            Self::Original(m) => {
                m.color
                    .into_iter()
                    .all(|v| v.is_finite() && (0. ..=1.).contains(&v))
                    && m.sort_center.into_iter().all(f32::is_finite)
            }
        }
    }
    pub(crate) fn opaque_sort_zero(self) -> bool {
        match self {
            Self::OriginalNull { .. } => true,
            Self::Original(m) => m.queue == MaterialQueue::Opaque && !m.has_texture,
            Self::Legacy => false,
        }
    }
    pub(crate) fn parameters(self) -> [f32; 12] {
        let r = DEFAULT_REFLECTION_PARAMETERS;
        match self {
            Self::Legacy => [1., 1., 1., 1., -1., 0., 0., 0., r[0], r[1], r[2], r[3]],
            Self::OriginalNull { color, .. } => [
                color[0], color[1], color[2], color[3], -1., 0., 0., 0., r[0], r[1], r[2], r[3],
            ],
            Self::Original(m) => {
                let cutoff = match m.alpha {
                    AlphaMode::Opaque => -1.,
                    AlphaMode::ColorKey => f32::from(m.color_key_reference) / 255.,
                    AlphaMode::Blend | AlphaMode::Additive => 1. / 255.,
                };
                [
                    m.color[0], m.color[1], m.color[2], m.color[3], cutoff, 0., 0., 0., r[0], r[1],
                    r[2], r[3],
                ]
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PipelineKey {
    pub alpha: AlphaMode,
    pub two_sided: bool,
    pub front_face: FrontFace,
    pub visual_z_bias: bool,
}
impl From<OriginalMaterial> for PipelineKey {
    fn from(m: OriginalMaterial) -> Self {
        Self {
            alpha: m.alpha,
            two_sided: m.two_sided,
            front_face: m.front_face,
            visual_z_bias: m.visual_z_bias,
        }
    }
}
/// This coefficient is specific to the renderer's D32 float attachment.
pub(crate) const ORIGINAL_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Portable adapter policy, NOT an assertion of original-driver numeric parity.
/// DXVK cbd2206d72d3d9dd9941d5d868bb03a858e85f9b:
/// - src/d3d8/d3d8_caps.h: ZBIAS_SCALE = -1 / 65535 (D16 convention).
/// - d3d8_device.cpp SetRenderState maps native integer bias to that float.
/// - src/d3d9/d3d9_util.h GetDepthBufferRValue: D32 fallback scale is 2^23.
///
/// Native VISF_ZBIAS selects 2. wgpu's integer constant therefore rounds
/// (-2 / 65535) * 2^23 to -256; slope and clamp remain zero. DXVK may use
/// extension/vendor-specific representations that wgpu does not expose here.
/// A format change must choose and validate its own mapping explicitly.
pub(crate) fn visual_depth_bias(
    format: wgpu::TextureFormat,
    enabled: bool,
) -> wgpu::DepthBiasState {
    assert_eq!(
        format,
        wgpu::TextureFormat::Depth32Float,
        "VISF_ZBIAS mapping requires Depth32Float"
    );
    wgpu::DepthBiasState {
        constant: if enabled { -256 } else { 0 },
        slope_scale: 0.,
        clamp: 0.,
    }
}

pub(crate) fn blend(alpha: AlphaMode) -> Option<wgpu::BlendState> {
    match alpha {
        AlphaMode::Opaque | AlphaMode::ColorKey => None,
        AlphaMode::Blend | AlphaMode::Additive => {
            let component = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: if alpha == AlphaMode::Blend {
                    wgpu::BlendFactor::OneMinusSrcAlpha
                } else {
                    wgpu::BlendFactor::One
                },
                operation: wgpu::BlendOperation::Add,
            };
            // D3D8 uses the same source/destination factors for color AND alpha.
            Some(wgpu::BlendState {
                color: component,
                alpha: component,
            })
        }
    }
}

#[cfg(test)]
mod depth_bias_tests {
    use super::*;
    #[test]
    fn portable_bias_uses_pinned_dxvk_d32_fallback() {
        let mapped = (-2_f64 / 65535. * f64::from(1 << 23)).round() as i32;
        assert_eq!(
            visual_depth_bias(ORIGINAL_DEPTH_FORMAT, true).constant,
            mapped
        );
        assert_eq!(visual_depth_bias(ORIGINAL_DEPTH_FORMAT, false).constant, 0);
    }
    #[test]
    #[should_panic(expected = "VISF_ZBIAS mapping requires Depth32Float")]
    fn another_depth_format_cannot_silently_reuse_the_d32_coefficient() {
        visual_depth_bias(wgpu::TextureFormat::Depth24Plus, true);
    }

    #[test]
    fn material_parameters_uniform_is_80_bytes_and_packs_env_and_flags() {
        assert_eq!(std::mem::size_of::<MaterialParametersUniform>(), 80);
        let u = MaterialParametersUniform::pack(
            RenderMaterial::Legacy,
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 0.75],
            [1.0, 1.0, 5.0, 1.5],
            true,
            true,
            [0.25, -0.5],
        );
        assert_eq!(u.reflection, [1.0, 1.0, 1.0, 0.75]);
        assert_eq!(u.env_params, [1.0, 1.0, 5.0, 1.5]);
        assert_eq!(u.flags, [1.0, 1.0, 0.25, -0.5]);
    }
}

#[cfg(test)]
mod env_map_gpu_tests {
    use super::*;
    use crate::{
        instance, Camera, DrawInstance, Mesh, Renderer, ResidentMeshDesc, ResidentSceneFrame,
        ResidentScenePass, Scene, Vertex,
    };
    use glam::{Mat4, Vec3};

    fn checker_env_texture() -> Arc<Texture> {
        // 4x4 high-contrast 2-quadrant checker:
        // left half (u < 0.5) = bright white [255, 255, 255, 255],
        // right half (u >= 0.5) = pure black [0, 0, 0, 255].
        let mut rgba = Vec::with_capacity(4 * 4 * 4);
        for _y in 0..4 {
            for x in 0..4 {
                let c = if x < 2 { 255u8 } else { 0u8 };
                rgba.extend_from_slice(&[c, c, c, 255]);
            }
        }
        Arc::new(Texture {
            width: 4,
            height: 4,
            rgba,
            repeat: [true; 2],
        })
    }

    fn pixel_at(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let idx = (y * width + x) * 4;
        rgba[idx..idx + 4].try_into().unwrap()
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn real_env_map_checker_samples_reflect_y_with_factor_and_add_blends_legacy_and_resident() {
        let adapter = pollster::block_on(instance().request_adapter(&Default::default()))
            .expect("Env map GPU test requires an adapter");

        let env_tex = checker_env_texture();
        // Two side-by-side quads with smooth normals tilted -X (left) and +X (right)
        // so ENVMODE_REFLECT_Y reflection ray R.x is negative on the left (u < 0.5 -> white)
        // and positive on the right (u > 0.5 -> black)!
        let left_verts = [
            ([-1.0, -1.0, 0.0], [0.0, 1.0]),
            ([0.0, -1.0, 0.0], [1.0, 1.0]),
            ([0.0, 1.0, 0.0], [1.0, 0.0]),
            ([-1.0, 1.0, 0.0], [0.0, 0.0]),
        ]
        .map(|(position, uv)| Vertex { position, uv })
        .to_vec();
        let right_verts = [
            ([0.0, -1.0, 0.0], [0.0, 1.0]),
            ([1.0, -1.0, 0.0], [1.0, 1.0]),
            ([1.0, 1.0, 0.0], [1.0, 0.0]),
            ([0.0, 1.0, 0.0], [0.0, 0.0]),
        ]
        .map(|(position, uv)| Vertex { position, uv })
        .to_vec();
        let left_n = Vec3::new(-0.22, 0.0, 0.975).normalize().to_array();
        let right_n = Vec3::new(0.22, 0.0, 0.975).normalize().to_array();
        let base_tex = Arc::new(Texture {
            width: 1,
            height: 1,
            rgba: vec![64, 64, 64, 255],
            repeat: [false; 2],
        });
        let mat = RenderMaterial::Original(OriginalMaterial {
            color: [1.0; 4],
            alpha: AlphaMode::Opaque,
            queue: MaterialQueue::Opaque,
            has_texture: true,
            color_key_reference: 0,
            two_sided: true,
            front_face: FrontFace::CounterClockwise,
            visual_z_bias: false,
            sort_center: [0.0; 3],
        });
        let camera = Camera {
            eye: Vec3::new(0.0, 0.0, 2.5),
            target: Vec3::ZERO,
            up: Vec3::Y,
            near: 0.1,
            far: 50.0,
            vertical_fov_radians: 50f32.to_radians(),
        };

        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let scene = Scene {
                meshes: vec![
                    Mesh {
                        vertices: left_verts.clone(),
                        indices: vec![0, 1, 2, 0, 2, 3],
                        texture: Some(Arc::clone(&base_tex)),
                        material: mat,
                    },
                    Mesh {
                        vertices: right_verts.clone(),
                        indices: vec![0, 1, 2, 0, 2, 3],
                        texture: Some(Arc::clone(&base_tex)),
                        material: mat,
                    },
                ],
            };
            let mut renderer =
                pollster::block_on(Renderer::with_adapter(&adapter, &scene, format, false))
                    .unwrap();
            renderer.set_mesh_normals(0, &[left_n; 4]).unwrap();
            renderer.set_mesh_normals(1, &[right_n; 4]).unwrap();

            let baseline = renderer.readback(64, 64, &camera).unwrap();
            assert!(pixel_at(&baseline, 64, 20, 32)[0].abs_diff(64) <= 2);
            assert!(pixel_at(&baseline, 64, 44, 32)[0].abs_diff(64) <= 2);

            // 1) ENVMODE_REFLECT_Y + ENVBLEND_FACTOR (alpha = 0.75):
            //    Left hits white (mix(64, 255, 0.75) ~= 207); right hits black (mix(64, 0, 0.75) ~= 16).
            let env_factor = MeshEnvMap {
                texture: Arc::clone(&env_tex),
                mode: ENVMODE_REFLECT_Y,
                blend: ENVBLEND_FACTOR,
                scale: 1.0,
                alpha: 0.75,
                uv_offset: [0.0, 0.0],
            };
            renderer.set_mesh_env_map(0, Some(&env_factor)).unwrap();
            renderer.set_mesh_env_map(1, Some(&env_factor)).unwrap();
            let factor_img = renderer.readback(64, 64, &camera).unwrap();
            let f_left = pixel_at(&factor_img, 64, 20, 32);
            let f_right = pixel_at(&factor_img, 64, 44, 32);
            assert!(
                f_left[0] > 180 && f_right[0] < 28,
                "ENVBLEND_FACTOR checker failed ({format:?}): left={f_left:?}, right={f_right:?}"
            );

            // set_mesh_lighting / clear_mesh_lighting must preserve 4DS env_alpha on legacy draws.
            let white_vcol = crate::MeshLighting {
                uv2: vec![[0.5; 2]; 4],
                colors: vec![[1.0; 4]; 4],
                atlas: None,
                mode: crate::LightingMode::VertexColors { modulate_2x: false },
            };
            renderer.set_mesh_lighting(0, &white_vcol).unwrap();
            renderer.set_mesh_lighting(1, &white_vcol).unwrap();
            let lit_img = renderer.readback(64, 64, &camera).unwrap();
            let sl = pixel_at(&lit_img, 64, 20, 32);
            let sr = pixel_at(&lit_img, 64, 44, 32);
            assert!(
                sl[0].abs_diff(f_left[0]) <= 1 && sr[0].abs_diff(f_right[0]) <= 1,
                "set_mesh_lighting overwrote 4DS env_alpha ({format:?}): left={sl:?} vs {f_left:?}, right={sr:?} vs {f_right:?}"
            );
            renderer.clear_mesh_lighting(0).unwrap();
            renderer.clear_mesh_lighting(1).unwrap();
            assert_eq!(renderer.readback(64, 64, &camera).unwrap(), factor_img);

            // 2) ENVMODE_REFLECT_Y + ENVBLEND_ADD (alpha = 0.75):
            //    Left hits white (64 + 191 = 255); right hits black (64 + 0 = 64, never darker than base!).
            let env_add = MeshEnvMap {
                blend: ENVBLEND_ADD,
                ..env_factor.clone()
            };
            renderer.set_mesh_env_map(0, Some(&env_add)).unwrap();
            renderer.set_mesh_env_map(1, Some(&env_add)).unwrap();
            let add_img = renderer.readback(64, 64, &camera).unwrap();
            let a_left = pixel_at(&add_img, 64, 20, 32);
            let a_right = pixel_at(&add_img, 64, 44, 32);
            assert!(
                a_left[0] > 235 && a_right[0].abs_diff(64) <= 3,
                "ENVBLEND_ADD checker failed ({format:?}): left={a_left:?}, right={a_right:?}"
            );

            // Clearing env map restores exact baseline.
            renderer.set_mesh_env_map(0, None).unwrap();
            renderer.set_mesh_env_map(1, None).unwrap();
            assert_eq!(renderer.readback(64, 64, &camera).unwrap(), baseline);

            // 3) Resident mesh path with ResidentMeshDesc::env_map!
            let res_left = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &left_verts,
                    indices: &[0, 1, 2, 0, 2, 3],
                    normals: Some(&[left_n; 4]),
                    lighting: None,
                    skin_weights: None,
                    texture: Some(Arc::clone(&base_tex)),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: Some(&env_factor),
                })
                .unwrap();
            let res_right = renderer
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &right_verts,
                    indices: &[0, 1, 2, 0, 2, 3],
                    normals: Some(&[right_n; 4]),
                    lighting: None,
                    skin_weights: None,
                    texture: Some(Arc::clone(&base_tex)),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: Some(&env_factor),
                })
                .unwrap();
            renderer
                .set_lab_environment(crate::LabEnvironment::default(), camera.eye.to_array(), 0.0)
                .unwrap();
            let vp = Mat4::perspective_rh(50f32.to_radians(), 1.0, 0.1, 50.0)
                * Mat4::look_at_rh(camera.eye, camera.target, camera.up);
            let res_frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: vp,
                    draws: vec![
                        DrawInstance::new(res_left, Mat4::IDENTITY, mat),
                        DrawInstance::new(res_right, Mat4::IDENTITY, mat),
                    ],
                },
                near: ResidentScenePass::default(),
                bones: Vec::new(),
            };
            let res_img = renderer
                .readback_resident_scene_frame(64, 64, &res_frame)
                .unwrap();
            let rl = pixel_at(&res_img, 64, 20, 32);
            let rr = pixel_at(&res_img, 64, 44, 32);
            assert!(
                rl[0] > 180 && rr[0] < 28,
                "resident ENVBLEND_FACTOR checker failed ({format:?}): left={rl:?}, right={rr:?}"
            );
        }
    }
}
