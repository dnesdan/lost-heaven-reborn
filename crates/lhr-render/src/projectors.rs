//! Real projected light/shadow frustums (`FrameKind::Projector`), matching
//! LS3DF's `I3D_projector` modes (Add/Blend + Z-fade + ortho/perspective).
use super::*;

pub const MAX_PROJECTORS: usize = 8;
pub const PROJECTOR_ATLAS_SIZE: u32 = 256;

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProjectorMode {
    #[default]
    Add = 0,
    Blend = 1,
    AddFade = 4,
    BlendFade = 5,
    AddFadeMid = 8,
    BlendFadeMid = 9,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneProjector {
    /// Column-major world-to-projector-local transform mapping world coordinates
    /// into frustum space (`z in [0, 1]`, `x, y in [-scale, +scale]`).
    pub inv_world: [[f32; 4]; 4],
    /// Normalized world-space projection direction (beam travel direction).
    pub direction: [f32; 3],
    /// Normal-facing tolerance (`dot(normal, -direction) > -reverse`).
    pub reverse: f32,
    /// RGB tint / light color (`0.0..=4.0`).
    pub color: [f32; 3],
    /// Projector strength / opacity (`0.0..=4.0`).
    pub alpha: f32,
    pub mode: ProjectorMode,
    /// `true` for orthographic frustum (`scale = 1.0`), `false` for perspective (`scale = z`).
    pub orthogonal: bool,
    /// Optional layer index (`0..8`) into the `256x256x8` projector texture array.
    pub texture_layer: Option<u32>,
    /// Analytic fallback shape when `texture_layer` is `None`:
    /// `0` = dual-beam headlight, `1` = radial brake/glow, `2` = rounded-rect shadow.
    pub analytic_shape: u32,
}

impl Default for SceneProjector {
    fn default() -> Self {
        Self {
            inv_world: Mat4::IDENTITY.to_cols_array_2d(),
            direction: [0.0, 0.0, -1.0],
            reverse: 0.0,
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
            mode: ProjectorMode::Add,
            orthogonal: false,
            texture_layer: None,
            analytic_shape: 0,
        }
    }
}

impl SceneProjector {
    /// Build a perspective projector frustum (`scale = z`, `x/z in [-1, 1]`,
    /// `y/z in [-1, 1]`, `z in [0, 1]`) from origin, forward direction, up hint,
    /// horizontal/vertical half-angle tangents, and far range.
    #[allow(clippy::too_many_arguments)]
    pub fn perspective(
        origin: [f32; 3],
        direction: [f32; 3],
        up_hint: [f32; 3],
        half_tan_x: f32,
        half_tan_y: f32,
        range: f32,
        color: [f32; 3],
        alpha: f32,
        mode: ProjectorMode,
        texture_layer: Option<u32>,
        analytic_shape: u32,
    ) -> Self {
        let orig = Vec3::from_array(origin);
        let fwd = Vec3::from_array(direction)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        let up_ref = Vec3::from_array(up_hint).try_normalize().unwrap_or(Vec3::Y);
        let right = fwd
            .cross(up_ref)
            .try_normalize()
            .unwrap_or_else(|| fwd.any_orthogonal_vector().normalize());
        let up = right.cross(fwd).normalize();
        let r = range.max(1e-4);
        let inv_x = 1.0 / (r * half_tan_x.max(1e-4));
        let inv_y = 1.0 / (r * half_tan_y.max(1e-4));
        let inv_z = 1.0 / r;
        let rx = right * inv_x;
        let ry = up * inv_y;
        let rz = fwd * inv_z;
        let inv_world = Mat4::from_cols_array(&[
            rx.x,
            ry.x,
            rz.x,
            0.0,
            rx.y,
            ry.y,
            rz.y,
            0.0,
            rx.z,
            ry.z,
            rz.z,
            0.0,
            -rx.dot(orig),
            -ry.dot(orig),
            -rz.dot(orig),
            1.0,
        ]);
        Self {
            inv_world: inv_world.to_cols_array_2d(),
            direction: fwd.to_array(),
            reverse: 0.0,
            color,
            alpha,
            mode,
            orthogonal: false,
            texture_layer,
            analytic_shape,
        }
    }

    /// Build an orthographic projector box (`x in [-1, 1]`, `y in [-1, 1]`, `z in [0, 1]`).
    #[allow(clippy::too_many_arguments)]
    pub fn orthographic(
        origin: [f32; 3],
        direction: [f32; 3],
        up_hint: [f32; 3],
        half_width: f32,
        half_height: f32,
        range: f32,
        color: [f32; 3],
        alpha: f32,
        mode: ProjectorMode,
        texture_layer: Option<u32>,
        analytic_shape: u32,
    ) -> Self {
        let orig = Vec3::from_array(origin);
        let fwd = Vec3::from_array(direction)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Y);
        let up_ref = Vec3::from_array(up_hint).try_normalize().unwrap_or(Vec3::Z);
        let right = fwd
            .cross(up_ref)
            .try_normalize()
            .unwrap_or_else(|| fwd.any_orthogonal_vector().normalize());
        let up = right.cross(fwd).normalize();
        let rx = right / half_width.max(1e-4);
        let ry = up / half_height.max(1e-4);
        let rz = fwd / range.max(1e-4);
        let inv_world = Mat4::from_cols_array(&[
            rx.x,
            ry.x,
            rz.x,
            0.0,
            rx.y,
            ry.y,
            rz.y,
            0.0,
            rx.z,
            ry.z,
            rz.z,
            0.0,
            -rx.dot(orig),
            -ry.dot(orig),
            -rz.dot(orig),
            1.0,
        ]);
        Self {
            inv_world: inv_world.to_cols_array_2d(),
            direction: fwd.to_array(),
            reverse: 0.0,
            color,
            alpha,
            mode,
            orthogonal: true,
            texture_layer,
            analytic_shape,
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.inv_world.iter().flatten().any(|v| !v.is_finite())
            || self.direction.iter().any(|v| !v.is_finite())
            || !self.reverse.is_finite()
            || self.color.iter().any(|v| !v.is_finite())
            || !self.alpha.is_finite()
        {
            return Err("Scene projector contains nonfinite values".into());
        }
        if let Some(layer) = self.texture_layer {
            if layer as usize >= MAX_PROJECTORS {
                return Err(format!(
                    "Scene projector texture layer {layer} exceeds maximum {}",
                    MAX_PROJECTORS - 1
                ));
            }
        }
        Ok(())
    }
}

/// Per-projector GPU uniform record (112 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuProjector {
    pub inv_world: [[f32; 4]; 4],
    /// `[dir.x, dir.y, dir.z, reverse]`
    pub dir_reverse: [f32; 4],
    /// `[color.r, color.g, color.b, alpha]`
    pub color_alpha: [f32; 4],
    /// `[mode as f32, orthogonal (0/1), texture_layer (-1.0 if none), analytic_shape as f32]`
    pub params: [f32; 4],
}

/// Uniform buffer block uploaded to `@group(0) @binding(9)` (912 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct ProjectorsUniform {
    pub count: [u32; 4],
    pub projectors: [GpuProjector; MAX_PROJECTORS],
}

const _: () = assert!(std::mem::size_of::<GpuProjector>() == 112);
const _: () = assert!(std::mem::size_of::<ProjectorsUniform>() == 912);

impl Default for ProjectorsUniform {
    fn default() -> Self {
        Self::zeroed()
    }
}

impl ProjectorsUniform {
    pub fn from_slice(projectors: &[SceneProjector]) -> Result<Self, String> {
        for proj in projectors {
            proj.validate()?;
        }
        let mut uniform = Self::default();
        let mut count = 0usize;
        for proj in projectors {
            if count >= MAX_PROJECTORS {
                break;
            }
            if proj.alpha <= 0.0 {
                continue;
            }
            let dir = Vec3::from_array(proj.direction)
                .try_normalize()
                .unwrap_or(Vec3::NEG_Z);
            uniform.projectors[count] = GpuProjector {
                inv_world: proj.inv_world,
                dir_reverse: [dir.x, dir.y, dir.z, proj.reverse.clamp(-1.0, 1.0)],
                color_alpha: [
                    proj.color[0].clamp(0.0, 4.0),
                    proj.color[1].clamp(0.0, 4.0),
                    proj.color[2].clamp(0.0, 4.0),
                    proj.alpha.clamp(0.0, 4.0),
                ],
                params: [
                    proj.mode as u32 as f32,
                    if proj.orthogonal { 1.0 } else { 0.0 },
                    proj.texture_layer.map(|l| l as f32).unwrap_or(-1.0),
                    proj.analytic_shape as f32,
                ],
            };
            count += 1;
        }
        uniform.count[0] = count as u32;
        Ok(uniform)
    }
}

/// Bilinearly resample RGBA8 image into `PROJECTOR_ATLAS_SIZE x PROJECTOR_ATLAS_SIZE`.
fn resample_rgba_to_atlas(src: &Texture) -> Vec<u8> {
    let dst_w = PROJECTOR_ATLAS_SIZE as usize;
    let dst_h = PROJECTOR_ATLAS_SIZE as usize;
    let src_w = src.width as usize;
    let src_h = src.height as usize;
    let mut out = vec![0u8; dst_w * dst_h * 4];
    let max_x = (src_w - 1) as f32;
    let max_y = (src_h - 1) as f32;
    for dy in 0..dst_h {
        let sy = (((dy as f32 + 0.5) * src_h as f32 / dst_h as f32) - 0.5).clamp(0.0, max_y);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(src_h - 1);
        let fy = sy - y0 as f32;
        for dx in 0..dst_w {
            let sx = (((dx as f32 + 0.5) * src_w as f32 / dst_w as f32) - 0.5).clamp(0.0, max_x);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(src_w - 1);
            let fx = sx - x0 as f32;
            let i00 = (y0 * src_w + x0) * 4;
            let i10 = (y0 * src_w + x1) * 4;
            let i01 = (y1 * src_w + x0) * 4;
            let i11 = (y1 * src_w + x1) * 4;
            let dst_i = (dy * dst_w + dx) * 4;
            for c in 0..4 {
                let c00 = f32::from(src.rgba[i00 + c]);
                let c10 = f32::from(src.rgba[i10 + c]);
                let c01 = f32::from(src.rgba[i01 + c]);
                let c11 = f32::from(src.rgba[i11 + c]);
                let top = c00 + (c10 - c00) * fx;
                let bot = c01 + (c11 - c01) * fx;
                out[dst_i + c] = (top + (bot - top) * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

pub(super) fn create_projector_atlas(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::Sampler) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Projector texture 2D array 256x256x8"),
        size: wgpu::Extent3d {
            width: PROJECTOR_ATLAS_SIZE,
            height: PROJECTOR_ATLAS_SIZE,
            depth_or_array_layers: MAX_PROJECTORS as u32,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let white_layer = vec![255u8; (PROJECTOR_ATLAS_SIZE * PROJECTOR_ATLAS_SIZE * 4) as usize];
    for layer in 0..MAX_PROJECTORS as u32 {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &white_layer,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(PROJECTOR_ATLAS_SIZE * 4),
                rows_per_image: Some(PROJECTOR_ATLAS_SIZE),
            },
            wgpu::Extent3d {
                width: PROJECTOR_ATLAS_SIZE,
                height: PROJECTOR_ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("Projector texture 2D array view"),
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Projector atlas sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Nearest,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    (texture, view, sampler)
}

impl Renderer {
    /// Upload up to [`MAX_PROJECTORS`] active world-space projectors and optional
    /// per-layer textures into the `256x256x8` projector atlas.
    /// Rejects invalid or nonfinite inputs without mutating existing GPU projector state.
    pub fn set_projectors(
        &mut self,
        projectors: &[SceneProjector],
        textures: &[Option<Arc<Texture>>],
    ) -> Result<(), String> {
        let uniform = ProjectorsUniform::from_slice(projectors)?;
        for tex in textures.iter().flatten() {
            if tex.width == 0
                || tex.height == 0
                || tex.width > 8192
                || tex.height > 8192
                || tex.rgba.len() != tex.width as usize * tex.height as usize * 4
            {
                return Err("Projector texture dimensions or pixel buffer are invalid".into());
            }
        }
        for (layer, maybe_tex) in textures.iter().take(MAX_PROJECTORS).enumerate() {
            let Some(tex) = maybe_tex else {
                continue;
            };
            let unchanged = self.projector_atlas_sources[layer].strong_count() > 0
                && std::ptr::eq(
                    self.projector_atlas_sources[layer].as_ptr(),
                    Arc::as_ptr(tex),
                );
            if unchanged {
                continue;
            }
            let resampled;
            let bytes: &[u8] =
                if tex.width == PROJECTOR_ATLAS_SIZE && tex.height == PROJECTOR_ATLAS_SIZE {
                    &tex.rgba
                } else {
                    resampled = resample_rgba_to_atlas(tex);
                    &resampled
                };
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.projector_atlas_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(PROJECTOR_ATLAS_SIZE * 4),
                    rows_per_image: Some(PROJECTOR_ATLAS_SIZE),
                },
                wgpu::Extent3d {
                    width: PROJECTOR_ATLAS_SIZE,
                    height: PROJECTOR_ATLAS_SIZE,
                    depth_or_array_layers: 1,
                },
            );
            self.projector_atlas_sources[layer] = Arc::downgrade(tex);
        }
        self.queue
            .write_buffer(&self.projectors_buffer, 0, bytemuck::bytes_of(&uniform));
        Ok(())
    }

    /// Clear all active scene projectors so scene rendering runs untouched.
    pub fn clear_projectors(&mut self) {
        let zero_header = [0u32; 4];
        self.queue
            .write_buffer(&self.projectors_buffer, 0, bytemuck::bytes_of(&zero_header));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projector_structs_match_wgsl_sizes_and_validate_inputs() {
        assert_eq!(MAX_PROJECTORS, 8);
        assert_eq!(std::mem::size_of::<GpuProjector>(), 112);
        assert_eq!(std::mem::size_of::<ProjectorsUniform>(), 912);

        let p = SceneProjector::perspective(
            [0.0, 2.0, 5.0],
            [0.0, -0.2, -1.0],
            [0.0, 1.0, 0.0],
            0.5,
            0.4,
            10.0,
            [1.0, 0.95, 0.8],
            1.0,
            ProjectorMode::AddFade,
            None,
            0,
        );
        let u = ProjectorsUniform::from_slice(&[p]).unwrap();
        assert_eq!(u.count[0], 1);
        assert_eq!(
            u.projectors[0].params[0],
            ProjectorMode::AddFade as u32 as f32
        );
        assert_eq!(u.projectors[0].params[1], 0.0);
        assert_eq!(u.projectors[0].params[2], -1.0);
        assert_eq!(u.projectors[0].params[3], 0.0);

        let mut bad_layer = p;
        bad_layer.texture_layer = Some(MAX_PROJECTORS as u32);
        assert!(ProjectorsUniform::from_slice(&[bad_layer]).is_err());

        let mut bad_nan = p;
        bad_nan.alpha = f32::NAN;
        assert!(ProjectorsUniform::from_slice(&[bad_nan]).is_err());
    }

    #[test]
    fn perspective_and_ortho_projectors_map_frustum_center_and_edges() {
        let persp = SceneProjector::perspective(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [0.0, 1.0, 0.0],
            0.5,
            0.5,
            10.0,
            [1.0; 3],
            1.0,
            ProjectorMode::AddFade,
            None,
            0,
        );
        let inv = Mat4::from_cols_array_2d(&persp.inv_world);
        // Point at z = -5.0 (midway along range 10), x = +2.5 (= 5 * tan_x 0.5 -> right edge px = +1.0)
        let local = inv.transform_point3(Vec3::new(2.5, 0.0, -5.0));
        assert!((local.z - 0.5).abs() < 1e-5);
        assert!((local.x / local.z - 1.0).abs() < 1e-5);
        assert!(local.y.abs() < 1e-5);

        let ortho = SceneProjector::orthographic(
            [0.0, 4.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
            2.0,
            3.0,
            8.0,
            [0.0; 3],
            0.7,
            ProjectorMode::Blend,
            None,
            2,
        );
        let inv_o = Mat4::from_cols_array_2d(&ortho.inv_world);
        let local_o = inv_o.transform_point3(Vec3::new(0.0, 0.0, 0.0));
        assert!((local_o.z - 0.5).abs() < 1e-5);
        assert!(local_o.x.abs() < 1e-5 && local_o.y.abs() < 1e-5);
    }
}

#[cfg(test)]
mod gpu_tests {
    use super::*;

    fn sloped_ramp_mesh(color: [u8; 4]) -> Mesh {
        // Sloped ramp rising from (z=+1.5, y=-1.5) to (z=-1.5, y=+1.5), normal = normalize(0, 1, 1).
        Mesh {
            vertices: [
                ([-2.5, -1.5, 1.5], [0.0, 1.0]),
                ([2.5, -1.5, 1.5], [1.0, 1.0]),
                ([2.5, 1.5, -1.5], [1.0, 0.0]),
                ([-2.5, 1.5, -1.5], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: color.to_vec(),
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
                sort_center: [0.0; 3],
            }),
        }
    }

    fn backdrop_quad(color: [u8; 4]) -> Mesh {
        Mesh {
            vertices: [
                ([-1.0, -1.0, 0.5], [0.0, 1.0]),
                ([1.0, -1.0, 0.5], [1.0, 1.0]),
                ([1.0, 1.0, 0.5], [1.0, 0.0]),
                ([-1.0, 1.0, 0.5], [0.0, 0.0]),
            ]
            .map(|(position, uv)| Vertex { position, uv })
            .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 1,
                height: 1,
                rgba: color.to_vec(),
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
                sort_center: [0.0, 0.0, 0.5],
            }),
        }
    }

    fn pixel_at(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let idx = (y * width + x) * 4;
        rgba[idx..idx + 4].try_into().unwrap()
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn headlight_projector_lights_front_slope_leaves_underside_unlit_and_skips_backdrop() {
        let adapter = pollster::block_on(instance().request_adapter(&Default::default()))
            .expect("Projector GPU test requires an adapter");

        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let scene = Scene {
                meshes: vec![
                    sloped_ramp_mesh([24, 24, 28, 255]),
                    backdrop_quad([16, 22, 42, 255]),
                ],
            };
            let mut renderer =
                pollster::block_on(Renderer::with_adapter(&adapter, &scene, format, false))
                    .unwrap();

            // Front-facing smooth normal pointing up-forward (+Y, +Z).
            let front_n = Vec3::new(0.0, 1.0, 1.0).normalize().to_array();
            let back_n = Vec3::new(0.0, -1.0, -1.0).normalize().to_array();
            renderer.set_mesh_normals(0, &[front_n; 4]).unwrap();

            let front_eye = Vec3::new(0.0, 1.5, 4.5);
            let front_vp = Mat4::perspective_rh(55f32.to_radians(), 1.0, 0.1, 100.0)
                * Mat4::look_at_rh(front_eye, Vec3::ZERO, Vec3::Y);
            let front_frame = SceneRenderFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![1],
                },
                main: SceneRenderPass {
                    view_projection: front_vp,
                    draws: vec![0],
                },
                near: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![],
                },
            };

            let baseline = renderer.readback_scene_frame(64, 64, &front_frame).unwrap();
            let base_ramp = pixel_at(&baseline, 64, 32, 32);
            let base_sky = pixel_at(&baseline, 64, 4, 4);
            assert!(
                base_ramp[0].abs_diff(24) <= 2 && base_sky[2].abs_diff(42) <= 2,
                "unexpected baseline ({format:?}): ramp={base_ramp:?}, sky={base_sky:?}"
            );

            // Perspective AddFade headlight projector aimed straight at ramp center (0, 0, 0).
            let headlight = SceneProjector::perspective(
                [0.0, 0.8, 3.5],
                [0.0, -0.8, -3.5],
                [0.0, 1.0, 0.0],
                0.45,
                0.35,
                12.0,
                [1.0, 0.92, 0.72],
                1.2,
                ProjectorMode::AddFade,
                None,
                0,
            );
            renderer.set_projectors(&[headlight], &[]).unwrap();

            let lit = renderer.readback_scene_frame(64, 64, &front_frame).unwrap();
            let lit_ramp = pixel_at(&lit, 64, 32, 32);
            let lit_sky = pixel_at(&lit, 64, 4, 4);
            assert!(
                lit_ramp[0] > base_ramp[0] + 100
                    && lit_ramp[1] > base_ramp[1] + 90
                    && lit_ramp[0] > lit_ramp[2] + 20,
                "perspective headlight projector did not light front slope ({format:?}): base={base_ramp:?}, lit={lit_ramp:?}"
            );
            assert_eq!(
                lit_sky, base_sky,
                "backdrop skybox must NEVER receive headlight projection ({format:?})"
            );

            // Flip ramp normals to underside (-Y, -Z) and view from underneath: projector MUST NOT light underside!
            renderer.set_mesh_normals(0, &[back_n; 4]).unwrap();
            let under_eye = Vec3::new(0.0, -1.5, -4.5);
            let under_vp = Mat4::perspective_rh(55f32.to_radians(), 1.0, 0.1, 100.0)
                * Mat4::look_at_rh(under_eye, Vec3::ZERO, Vec3::Y);
            let under_frame = SceneRenderFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![1],
                },
                main: SceneRenderPass {
                    view_projection: under_vp,
                    draws: vec![0],
                },
                near: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![],
                },
            };
            let underside = renderer.readback_scene_frame(64, 64, &under_frame).unwrap();
            let under_px = pixel_at(&underside, 64, 32, 32);
            assert!(
                under_px[0].abs_diff(24) <= 2 && under_px[1].abs_diff(24) <= 2,
                "underside of ramp must stay unlit by front headlight projector ({format:?}): {under_px:?}"
            );

            // Also verify textured projector layer 0 (solid bright magenta 4x4 resampled into 256x256x8 atlas).
            renderer.set_mesh_normals(0, &[front_n; 4]).unwrap();
            let tex = Arc::new(Texture {
                width: 4,
                height: 4,
                rgba: [255u8, 0, 220, 255].repeat(16),
                repeat: [false; 2],
            });
            let mut textured_proj = headlight;
            textured_proj.color = [1.0, 1.0, 1.0];
            textured_proj.texture_layer = Some(0);
            renderer
                .set_projectors(&[textured_proj], &[Some(tex)])
                .unwrap();
            let tex_lit = renderer.readback_scene_frame(64, 64, &front_frame).unwrap();
            let tex_px = pixel_at(&tex_lit, 64, 32, 32);
            assert!(
                tex_px[0] > base_ramp[0] + 100
                    && tex_px[2] > base_ramp[2] + 90
                    && tex_px[1].abs_diff(base_ramp[1]) <= 3,
                "textured projector layer 0 did not project magenta ({format:?}): {tex_px:?}"
            );

            // Clearing projectors restores bit-identical baseline.
            renderer.clear_projectors();
            let cleared = renderer.readback_scene_frame(64, 64, &front_frame).unwrap();
            assert_eq!(cleared, baseline);
        }
    }
}
