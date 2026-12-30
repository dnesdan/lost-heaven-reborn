//! Opt-in host presentation controls. These previews do not reconstruct native
//! weather, source light ownership, smooth vertex normals or shadow rendering.
use super::*;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Weather {
    #[default]
    Clear,
    Rain,
    Snow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DebugView {
    /// Retain source materials and existing saved lighting.
    #[default]
    Source,
    /// Add a host directional-light preview using derivative face normals.
    Lit,
    Normals,
    Uv,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FogMode {
    #[default]
    Linear = 0,
    Exp = 1,
    Exp2 = 2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabEnvironment {
    pub enabled: bool,
    pub background: [f32; 3],
    pub ambient: f32,
    pub sun_intensity: f32,
    pub sun_azimuth_degrees: f32,
    pub sun_elevation_degrees: f32,
    pub sun_color: [f32; 3],
    pub exposure: f32,
    pub saturation: f32,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_color: [f32; 3],
    pub fog_enabled: bool,
    pub fog_mode: FogMode,
    pub fog_density: f32,
    pub weather: Weather,
    pub precipitation: f32,
    pub wind: f32,
    pub debug_view: DebugView,
    pub layered_fog_enabled: bool,
    pub layered_fog_color: [f32; 3],
    pub layered_fog_bottom_y: f32,
    pub layered_fog_top_y: f32,
    pub layered_fog_density: f32,
    pub water_uv_scroll: [f32; 2],
    pub dynamic_mesh_lighting: bool,
}
impl Default for LabEnvironment {
    fn default() -> Self {
        Self {
            enabled: false,
            background: [0.025, 0.035, 0.055],
            ambient: 0.65,
            sun_intensity: 0.7,
            sun_azimuth_degrees: -35.,
            sun_elevation_degrees: 45.,
            sun_color: [1., 0.95, 0.85],
            exposure: 1.,
            saturation: 1.,
            fog_start: 20.,
            fog_end: 150.,
            fog_color: [0.55, 0.62, 0.7],
            fog_enabled: false,
            fog_mode: FogMode::Linear,
            fog_density: 0.01,
            weather: Weather::Clear,
            precipitation: 0.5,
            wind: 0.15,
            debug_view: DebugView::Source,
            layered_fog_enabled: false,
            layered_fog_color: [0.45, 0.50, 0.56],
            layered_fog_bottom_y: -5.,
            layered_fog_top_y: 15.,
            layered_fog_density: 0.02,
            water_uv_scroll: [0.0, 0.0],
            dynamic_mesh_lighting: false,
        }
    }
}
impl LabEnvironment {
    /// Validate all fields, including disabled controls, before publication.
    pub fn validate(&self) -> Result<(), String> {
        let within =
            |value: f32, min: f32, max: f32| value.is_finite() && (min..=max).contains(&value);
        if self
            .background
            .iter()
            .chain(&self.sun_color)
            .chain(&self.fog_color)
            .chain(&self.layered_fog_color)
            .any(|&v| !within(v, 0., 1.))
            || !within(self.ambient, 0., 2.)
            || !within(self.sun_intensity, 0., 4.)
            || !within(self.sun_azimuth_degrees, -180., 180.)
            || !within(self.sun_elevation_degrees, -90., 90.)
            || !within(self.exposure, 0.1, 4.)
            || !within(self.saturation, 0., 2.)
            || !within(self.fog_start, 0., 100_000.)
            || !within(self.fog_end, 0., 100_000.)
            || self.fog_end <= self.fog_start
            || !within(self.fog_density, 0., 10.)
            || !within(self.precipitation, 0., 1.)
            || !within(self.wind, -2., 2.)
            || !within(self.layered_fog_bottom_y, -100_000., 100_000.)
            || !within(self.layered_fog_top_y, -100_000., 100_000.)
            || self.layered_fog_top_y <= self.layered_fog_bottom_y
            || !within(self.layered_fog_density, 0., 10.)
            || self.water_uv_scroll.iter().any(|v| !v.is_finite())
        {
            return Err("Engine Lab environment is outside its supported range".into());
        }
        Ok(())
    }
}

// Vec4 fields retain the WGSL uniform alignment on every supported host.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct LabUniform {
    model: [f32; 16],
    eye_time: [f32; 4],
    sun_direction_ambient: [f32; 4],
    sun_color_intensity: [f32; 4],
    controls: [f32; 4],
    fog_color_start: [f32; 4],
    fog: [f32; 4],
    viewport_wind: [f32; 4],
    /// `[enabled, is_water, ripple_strength, clip_active]`
    pub(super) planar_reflection: [f32; 4],
    layered_fog_color_density: [f32; 4],
    layered_fog_heights_enabled: [f32; 4],
    pub(super) sun_view_proj: [[f32; 4]; 4],
    pub(super) shadow_params: [f32; 4],
    water_uv_scroll: [f32; 4],
    /// Oriented reflection plane equation `[nx, ny, nz, d]` (`n·p + d >= 0` on camera side).
    pub(super) planar_plane: [f32; 4],
    /// `[fog_mode (0=Linear, 1=Exp, 2=Exp2), fog_density, 0, 0]`
    fog_mode_density: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<LabUniform>() == 352);

impl Renderer {
    /// Opt-in presentation only; does not mutate the original Scene or lights.
    /// The caller supplies the world-space inspection eye and preview time.
    /// Time is wrapped for GPU precision; it does not advance the native clock.
    pub fn set_lab_environment(
        &mut self,
        environment: LabEnvironment,
        eye: [f32; 3],
        seconds: f32,
    ) -> Result<(), String> {
        environment.validate()?;
        if eye.iter().any(|v| !v.is_finite() || v.abs() > 1.0e8)
            || !seconds.is_finite()
            || !(0. ..=1.0e8).contains(&seconds)
        {
            return Err("Engine Lab camera or preview time is invalid".into());
        }
        self.lab_environment = environment;
        self.lab_eye = eye;
        self.lab_seconds = seconds;
        Ok(())
    }

    /// Standalone host preview transform only. Canonical Scene passes and all
    /// screen-space overlays ignore it. The actual model owner is unchanged.
    pub fn set_lab_model_transform(&mut self, transform: Mat4) -> Result<(), String> {
        validate_transform(transform)?;
        self.lab_model_transform = transform;
        Ok(())
    }

    /// Standalone draw visibility only. Original cull-state transitions still
    /// occur for hidden draws. Successful mesh replacement clears this set,
    /// because material-group indices can change; canonical passes ignore it.
    pub fn set_lab_hidden_draws(&mut self, hidden: &[usize]) -> Result<(), String> {
        if hidden.iter().any(|&i| i >= self.draws.len()) {
            return Err("Engine Lab hidden draw is unavailable".into());
        }
        self.lab_hidden_draws = hidden.iter().copied().collect::<HashSet<_>>();
        Ok(())
    }

    pub(super) fn lab_uniform(
        &self,
        width: u32,
        height: u32,
        active: bool,
        transform: bool,
        eye_override: Option<[f32; 3]>,
        planar_reflection_active: bool,
    ) -> LabUniform {
        let e = self.lab_environment;
        let eye = eye_override.unwrap_or(self.lab_eye);
        let azimuth = e.sun_azimuth_degrees.to_radians();
        let elevation = e.sun_elevation_degrees.to_radians();
        let pr = self.planar_reflection;
        let (plane_n_raw, plane_d_raw) = pr.resolved_plane();
        let real_eye = Vec3::from_array(self.lab_eye);
        let (plane_n, plane_d) = if plane_n_raw.dot(real_eye) + plane_d_raw < -1e-6 {
            (-plane_n_raw, -plane_d_raw)
        } else {
            (plane_n_raw, plane_d_raw)
        };
        LabUniform {
            model: if transform {
                self.lab_model_transform
            } else {
                Mat4::IDENTITY
            }
            .to_cols_array(),
            eye_time: [eye[0], eye[1], eye[2], self.lab_seconds % 4096.],
            sun_direction_ambient: [
                elevation.cos() * azimuth.sin(),
                elevation.sin(),
                elevation.cos() * azimuth.cos(),
                e.ambient,
            ],
            sun_color_intensity: [
                e.sun_color[0],
                e.sun_color[1],
                e.sun_color[2],
                e.sun_intensity,
            ],
            controls: [
                u8::from(active && e.enabled) as f32,
                e.exposure,
                e.saturation,
                match e.debug_view {
                    DebugView::Source => 0.,
                    DebugView::Lit => 1.,
                    DebugView::Normals => 2.,
                    DebugView::Uv => 3.,
                },
            ],
            fog_color_start: [e.fog_color[0], e.fog_color[1], e.fog_color[2], e.fog_start],
            fog: [
                e.fog_end,
                u8::from(e.fog_enabled) as f32,
                match e.weather {
                    Weather::Clear => 0.,
                    Weather::Rain => 1.,
                    Weather::Snow => 2.,
                },
                e.precipitation,
            ],
            viewport_wind: [
                width as f32,
                height as f32,
                e.wind,
                u8::from(self.format.is_srgb()) as f32,
            ],
            planar_reflection: [
                u8::from(active && planar_reflection_active && pr.enabled) as f32,
                u8::from(pr.is_water) as f32,
                pr.ripple_strength,
                0.,
            ],
            layered_fog_color_density: [
                e.layered_fog_color[0],
                e.layered_fog_color[1],
                e.layered_fog_color[2],
                e.layered_fog_density,
            ],
            layered_fog_heights_enabled: [
                e.layered_fog_bottom_y,
                e.layered_fog_top_y,
                u8::from(active && e.enabled && e.layered_fog_enabled) as f32,
                0.,
            ],
            sun_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            shadow_params: [0.0; 4],
            water_uv_scroll: [
                e.water_uv_scroll[0],
                e.water_uv_scroll[1],
                u8::from(active && (e.water_uv_scroll[0] != 0.0 || e.water_uv_scroll[1] != 0.0))
                    as f32,
                u8::from(active && e.dynamic_mesh_lighting) as f32,
            ],
            planar_plane: [plane_n.x, plane_n.y, plane_n.z, plane_d],
            fog_mode_density: [
                match e.fog_mode {
                    FogMode::Linear => 0.,
                    FogMode::Exp => 1.,
                    FogMode::Exp2 => 2.,
                },
                e.fog_density,
                0.,
                0.,
            ],
        }
    }

    pub(super) fn lab_clear_color(&self, active: bool) -> wgpu::Color {
        let rgb = if active && self.lab_environment.enabled {
            self.lab_environment.background
        } else {
            LabEnvironment::default().background
        };
        let to_target = |c: f32| -> f64 {
            let c = c as f64;
            if self.format.is_srgb() {
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            } else {
                c
            }
        };
        wgpu::Color {
            r: to_target(rgb[0]),
            g: to_target(rgb[1]),
            b: to_target(rgb[2]),
            a: 1.,
        }
    }

    pub(super) fn render_lab_precipitation(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        group: &wgpu::BindGroup,
        viewport: [u32; 4],
    ) {
        let e = self.lab_environment;
        if !e.enabled || e.weather == Weather::Clear || e.precipitation == 0. {
            return;
        }
        let [left, top, right, bottom] = viewport;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Engine Lab screen-space precipitation preview"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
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
        pass.set_viewport(
            left as f32,
            top as f32,
            (right - left) as f32,
            (bottom - top) as f32,
            0.,
            1.,
        );
        pass.set_scissor_rect(left, top, right - left, bottom - top);
        pass.set_pipeline(&self.lab_weather_pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn validate_transform(transform: Mat4) -> Result<(), String> {
    let determinant = transform.determinant();
    if !transform.is_finite()
        || transform.to_cols_array().iter().any(|v| v.abs() > 1.0e8)
        || transform.x_axis.w != 0.
        || transform.y_axis.w != 0.
        || transform.z_axis.w != 0.
        || transform.w_axis.w != 1.
        || !determinant.is_finite()
        || determinant <= 1.0e-8
    {
        return Err("Engine Lab transform must be finite, affine and preserve orientation".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn environment_ranges_reject_nonfinite_and_invalid_disabled_values() {
        let defaults = LabEnvironment::default();
        defaults.validate().unwrap();
        assert!(!defaults.enabled);
        assert!(!defaults.dynamic_mesh_lighting);
        for value in [f32::NAN, f32::INFINITY, -1., 4.1] {
            assert!(LabEnvironment {
                exposure: value,
                ..defaults
            }
            .validate()
            .is_err());
        }
        assert!(LabEnvironment {
            fog_end: defaults.fog_start,
            ..defaults
        }
        .validate()
        .is_err());
        assert!(LabEnvironment {
            sun_color: [1.1, 0., 0.],
            ..defaults
        }
        .validate()
        .is_err());
        assert!(LabEnvironment {
            wind: -2.,
            ambient: 2.,
            sun_intensity: 4.,
            ..defaults
        }
        .validate()
        .is_ok());
        assert_eq!(defaults.fog_mode, FogMode::Linear);
        assert_eq!(defaults.fog_density, 0.01);
        assert_eq!(std::mem::size_of::<LabUniform>(), 352);
        for bad_density in [f32::NAN, f32::INFINITY, -0.01, 10.1] {
            assert!(LabEnvironment {
                fog_density: bad_density,
                ..defaults
            }
            .validate()
            .is_err());
        }
        assert!(LabEnvironment {
            fog_mode: FogMode::Exp2,
            fog_density: 10.0,
            ..defaults
        }
        .validate()
        .is_ok());
    }
    #[test]
    fn preview_transform_rejects_singular_mirrored_and_projective_matrices() {
        validate_transform(Mat4::IDENTITY).unwrap();
        validate_transform(Mat4::from_scale_rotation_translation(
            Vec3::splat(2.),
            glam::Quat::from_rotation_y(0.5),
            Vec3::X,
        ))
        .unwrap();
        for matrix in [
            Mat4::ZERO,
            Mat4::from_scale(Vec3::new(-1., 1., 1.)),
            Mat4::perspective_rh(1., 1., 0.1, 10.),
        ] {
            assert!(validate_transform(matrix).is_err());
        }
    }
}

#[cfg(test)]
mod gpu_tests {
    use super::*;
    fn quad(color: [u8; 4], size: f32) -> Mesh {
        Mesh {
            vertices: [
                ([-size, -size, 0.], [0., 1.]),
                ([size, -size, 0.], [1., 1.]),
                ([size, size, 0.], [1., 0.]),
                ([-size, size, 0.], [0., 0.]),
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
                color: [1.; 4],
                alpha: AlphaMode::Opaque,
                queue: MaterialQueue::Opaque,
                has_texture: true,
                color_key_reference: 0,
                two_sided: true,
                front_face: FrontFace::CounterClockwise,
                sort_center: [0.; 3],
                visual_z_bias: false,
            }),
        }
    }
    fn camera() -> Camera {
        Camera {
            eye: Vec3::new(0., 0., 3.),
            target: Vec3::ZERO,
            up: Vec3::Y,
            near: 0.1,
            far: 100.,
            vertical_fov_radians: 50f32.to_radians(),
        }
    }
    fn renderer(scene: &Scene, format: wgpu::TextureFormat) -> Renderer {
        let adapter = pollster::block_on(instance().request_adapter(&Default::default()))
            .expect("GPU preview test requires an adapter");
        pollster::block_on(Renderer::with_adapter(&adapter, scene, format, false)).unwrap()
    }
    fn center(bytes: &[u8]) -> &[u8] {
        &bytes[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4]
    }
    fn close(actual: &[u8], expected: [u8; 4]) {
        for (a, b) in actual.iter().zip(expected) {
            assert!(a.abs_diff(b) <= 2, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn opt_in_preview_preserves_source_and_exercises_light_fog_debug_and_weather() {
        let scene = Scene {
            meshes: vec![quad([128, 64, 32, 255], 1.)],
        };
        let view = camera();
        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = renderer(&scene, format);
            let original = renderer.readback(64, 64, &view).unwrap();
            close(center(&original), [128, 64, 32, 255]);
            let defaults = LabEnvironment::default();
            renderer
                .set_lab_environment(defaults, view.eye.to_array(), 0.)
                .unwrap();
            assert_eq!(renderer.readback(64, 64, &view).unwrap(), original);
            let source = LabEnvironment {
                enabled: true,
                ..defaults
            };
            renderer
                .set_lab_environment(source, view.eye.to_array(), 0.)
                .unwrap();
            assert_eq!(renderer.readback(64, 64, &view).unwrap(), original);
            renderer
                .set_lab_environment(
                    LabEnvironment {
                        debug_view: DebugView::Lit,
                        ambient: 0.25,
                        sun_intensity: 0.,
                        ..source
                    },
                    view.eye.to_array(),
                    0.,
                )
                .unwrap();
            close(
                center(&renderer.readback(64, 64, &view).unwrap()),
                [32, 16, 8, 255],
            );
            renderer
                .set_lab_environment(
                    LabEnvironment {
                        fog_enabled: true,
                        fog_start: 0.,
                        fog_end: 1.,
                        fog_color: [0.2, 0.4, 0.6],
                        ..source
                    },
                    view.eye.to_array(),
                    0.,
                )
                .unwrap();
            close(
                center(&renderer.readback(64, 64, &view).unwrap()),
                [51, 102, 153, 255],
            );
            renderer
                .set_lab_environment(
                    LabEnvironment {
                        debug_view: DebugView::Normals,
                        ..source
                    },
                    view.eye.to_array(),
                    0.,
                )
                .unwrap();
            close(
                center(&renderer.readback(64, 64, &view).unwrap()),
                [128, 128, 255, 255],
            );
            renderer
                .set_lab_environment(
                    LabEnvironment {
                        debug_view: DebugView::Uv,
                        ..source
                    },
                    view.eye.to_array(),
                    0.,
                )
                .unwrap();
            let uv = renderer.readback(64, 64, &view).unwrap();
            assert!(center(&uv)[0] > 100 && center(&uv)[0] < 155);
            assert!(center(&uv)[1] > 100 && center(&uv)[1] < 155);
            assert_eq!(&center(&uv)[2..], &[64, 255]);
            for weather in [Weather::Rain, Weather::Snow] {
                let e = LabEnvironment {
                    weather,
                    precipitation: 1.,
                    ..source
                };
                renderer
                    .set_lab_environment(e, view.eye.to_array(), 0.)
                    .unwrap();
                let first = renderer.readback(64, 64, &view).unwrap();
                renderer
                    .set_lab_environment(e, view.eye.to_array(), 0.75)
                    .unwrap();
                let second = renderer.readback(64, 64, &view).unwrap();
                assert_ne!(first, original);
                assert_ne!(first, second);
            }
        }
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn preview_visibility_transform_and_overlay_have_separate_ownership() {
        let scene = Scene {
            meshes: vec![quad([255, 0, 0, 255], 1.), quad([0, 255, 0, 255], 1.)],
        };
        let mut renderer = renderer(&scene, wgpu::TextureFormat::Rgba8Unorm);
        let view = camera();
        renderer.set_lab_hidden_draws(&[0, 1]).unwrap();
        let hidden = renderer.readback(64, 64, &view).unwrap();
        close(center(&hidden), [6, 9, 14, 255]);
        assert!(renderer.set_lab_hidden_draws(&[2]).is_err());
        assert_eq!(renderer.lab_hidden_draws.len(), 2);
        renderer
            .replace_meshes(0..1, &[quad([255, 0, 0, 255], 1.)])
            .unwrap();
        assert!(renderer.lab_hidden_draws.is_empty());
        renderer.set_lab_hidden_draws(&[1]).unwrap();
        close(
            center(&renderer.readback(64, 64, &view).unwrap()),
            [255, 0, 0, 255],
        );
        renderer
            .set_lab_model_transform(Mat4::from_translation(Vec3::new(10., 0., 0.)))
            .unwrap();
        close(
            center(&renderer.readback(64, 64, &view).unwrap()),
            [6, 9, 14, 255],
        );
        let environment = LabEnvironment {
            enabled: true,
            debug_view: DebugView::Normals,
            weather: Weather::Rain,
            precipitation: 1.,
            ..Default::default()
        };
        renderer
            .set_lab_environment(environment, view.eye.to_array(), 1.)
            .unwrap();
        let screen_with_preview = renderer.readback_screen(64, 64, [2., 2.]).unwrap();
        renderer
            .set_lab_environment(LabEnvironment::default(), view.eye.to_array(), 0.)
            .unwrap();
        let screen_without_preview = renderer.readback_screen(64, 64, [2., 2.]).unwrap();
        assert_eq!(screen_with_preview, screen_without_preview);
        // A final design-canvas mesh is painted after weather and is neither
        // transformed nor hidden by standalone object inspection.
        let overlay_scene = Scene {
            meshes: vec![
                quad([255, 0, 0, 255], 1.),
                Mesh {
                    vertices: [[0., 0., 0.], [2., 0., 0.], [2., 2., 0.], [0., 2., 0.]]
                        .map(|position| Vertex {
                            position,
                            uv: [0.; 2],
                        })
                        .to_vec(),
                    indices: vec![0, 1, 2, 0, 2, 3],
                    material: RenderMaterial::Legacy,
                    texture: Some(Arc::new(Texture {
                        width: 1,
                        height: 1,
                        rgba: vec![0, 255, 0, 255],
                        repeat: [false; 2],
                    })),
                },
            ],
        };
        renderer
            .replace_meshes(0..2, &overlay_scene.meshes)
            .unwrap();
        renderer
            .set_lab_environment(environment, view.eye.to_array(), 1.)
            .unwrap();
        let rgba = renderer
            .readback_matrix(64, 64, view.matrix(1.), Some([2., 2.]))
            .unwrap();
        close(center(&rgba), [0, 255, 0, 255]);
        let before = renderer.lab_environment;
        assert!(renderer
            .set_lab_environment(
                LabEnvironment {
                    exposure: f32::NAN,
                    ..environment
                },
                view.eye.to_array(),
                1.
            )
            .is_err());
        assert_eq!(renderer.lab_environment, before);
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn canonical_backdrop_and_membership_ignore_standalone_inspection_edits() {
        let scene = Scene {
            meshes: vec![quad([0, 0, 255, 255], 1.), quad([255, 0, 0, 255], 1.)],
        };
        let mut renderer = renderer(&scene, wgpu::TextureFormat::Rgba8Unorm);
        let frame = SceneRenderFrame {
            viewport: [8, 8, 56, 56],
            initial_cull: None,
            backdrop: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![0],
            },
            main: SceneRenderPass {
                view_projection: Mat4::from_translation(Vec3::new(0.5, 0., 0.))
                    * Mat4::from_scale(Vec3::new(0.4, 0.6, 1.)),
                draws: vec![1],
            },
            near: SceneRenderPass {
                view_projection: Mat4::IDENTITY,
                draws: vec![],
            },
        };
        let source = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        renderer
            .set_lab_model_transform(Mat4::from_translation(Vec3::new(10., 0., 0.)))
            .unwrap();
        renderer.set_lab_hidden_draws(&[0, 1]).unwrap();
        assert_eq!(
            renderer.readback_scene_frame(64, 64, &frame).unwrap(),
            source
        );
        renderer
            .set_lab_environment(
                LabEnvironment {
                    enabled: true,
                    fog_enabled: true,
                    fog_start: 0.,
                    fog_end: 1.,
                    fog_color: [1., 1., 0.],
                    background: [0.2, 0.3, 0.4],
                    ..Default::default()
                },
                [0., 0., 3.],
                0.,
            )
            .unwrap();
        let preview = renderer.readback_scene_frame(64, 64, &frame).unwrap();
        let pixel = |x: usize, y: usize| &preview[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        close(pixel(16, 32), [0, 0, 255, 255]);
        close(pixel(44, 32), [255, 255, 0, 255]);
        close(pixel(2, 32), [51, 77, 102, 255]);
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn srgb_and_unorm_clear_colors_match_for_default_and_custom_backgrounds() {
        let empty = Scene { meshes: vec![] };
        let view = camera();
        let mut unorm = renderer(&empty, wgpu::TextureFormat::Rgba8Unorm);
        let mut srgb = renderer(&empty, wgpu::TextureFormat::Rgba8UnormSrgb);

        let default_unorm = unorm.readback(64, 64, &view).unwrap();
        let default_srgb = srgb.readback(64, 64, &view).unwrap();
        let expected_default: [u8; 4] = center(&default_unorm).try_into().unwrap();
        close(center(&default_srgb), expected_default);

        let custom = LabEnvironment {
            enabled: true,
            background: [0.2, 0.4, 0.6],
            ..Default::default()
        };
        unorm
            .set_lab_environment(custom, view.eye.to_array(), 0.)
            .unwrap();
        srgb.set_lab_environment(custom, view.eye.to_array(), 0.)
            .unwrap();
        let custom_unorm = unorm.readback(64, 64, &view).unwrap();
        let custom_srgb = srgb.readback(64, 64, &view).unwrap();
        close(center(&custom_unorm), [51, 102, 153, 255]);
        close(center(&custom_srgb), [51, 102, 153, 255]);
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn smooth_normals_and_dynamic_mesh_lighting_shade_unlightmapped_meshes_and_preserve_defaults() {
        let scene = Scene {
            meshes: vec![quad([220, 220, 220, 255], 1.2)],
        };
        let view = camera();
        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = renderer(&scene, format);
            let baseline = renderer.readback(64, 64, &view).unwrap();
            close(center(&baseline), [220, 220, 220, 255]);

            // Validation rejects bad index, wrong length, and nonfinite normals.
            assert!(renderer.set_mesh_normals(99, &[[0., 0., 1.]; 4]).is_err());
            assert!(renderer.clear_mesh_normals(99).is_err());
            assert!(renderer.set_mesh_normals(0, &[[0., 0., 1.]; 3]).is_err());
            assert!(renderer
                .set_mesh_normals(0, &[[f32::NAN, 0., 1.]; 4])
                .is_err());
            assert!(renderer
                .set_mesh_normals(0, &[[0., f32::INFINITY, 1.]; 4])
                .is_err());
            assert_eq!(renderer.readback(64, 64, &view).unwrap(), baseline);

            // Setting smooth normals while dynamic_mesh_lighting is false keeps output bit-identical.
            let sunlit_n = [0.0, 0.707_106_77, 0.707_106_77];
            renderer.set_mesh_normals(0, &[sunlit_n; 4]).unwrap();
            assert_eq!(renderer.readback(64, 64, &view).unwrap(), baseline);
            // Calling set_mesh_normals again with identical bytes is a no-op dirty hit.
            renderer.set_mesh_normals(0, &[sunlit_n; 4]).unwrap();
            assert_eq!(renderer.readback(64, 64, &view).unwrap(), baseline);

            // Enabling dynamic_mesh_lighting shades the quad according to smooth normals + sun/hemisphere.
            let day_env = LabEnvironment {
                enabled: true,
                ambient: 0.6,
                sun_intensity: 1.2,
                sun_azimuth_degrees: 0.0,
                sun_elevation_degrees: 45.0,
                sun_color: [1.0, 0.92, 0.80],
                dynamic_mesh_lighting: true,
                ..Default::default()
            };
            renderer
                .set_lab_environment(day_env, view.eye.to_array(), 0.0)
                .unwrap();
            let sunlit = renderer.readback(64, 64, &view).unwrap();
            let sunlit_px = center(&sunlit);

            // Flip normal away from sun + downward: must become much darker than sunlit side.
            renderer
                .set_mesh_normals(0, &[[0.0, -0.707_106_77, -0.707_106_77]; 4])
                .unwrap();
            let shaded = renderer.readback(64, 64, &view).unwrap();
            let shaded_px = center(&shaded);
            assert!(
                sunlit_px[0] > shaded_px[0].saturating_add(90)
                    && sunlit_px[1] > shaded_px[1].saturating_add(80),
                "expected directional sun shading contrast ({format:?}): sunlit={sunlit_px:?}, shaded={shaded_px:?}"
            );

            // Pure hemisphere test (sun_intensity = 0): sky-facing normal brighter than ground-facing.
            renderer
                .set_lab_environment(
                    LabEnvironment {
                        sun_intensity: 0.0,
                        ..day_env
                    },
                    view.eye.to_array(),
                    0.0,
                )
                .unwrap();
            renderer.set_mesh_normals(0, &[[0.0, 1.0, 0.0]; 4]).unwrap();
            let sky_px: [u8; 4] = center(&renderer.readback(64, 64, &view).unwrap())
                .try_into()
                .unwrap();
            renderer
                .set_mesh_normals(0, &[[0.0, -1.0, 0.0]; 4])
                .unwrap();
            let ground_px: [u8; 4] = center(&renderer.readback(64, 64, &view).unwrap())
                .try_into()
                .unwrap();
            assert!(
                sky_px[2] > ground_px[2].saturating_add(45) && sky_px[2] > sky_px[0],
                "expected cool sky hemisphere brighter than warm ground ({format:?}): sky={sky_px:?}, ground={ground_px:?}"
            );

            // Nighttime dynamic mesh responds cleanly to dark ambient + dynamic point light.
            renderer
                .set_lab_environment(
                    LabEnvironment {
                        ambient: 0.18,
                        sun_intensity: 0.15,
                        sun_color: [0.5, 0.6, 0.75],
                        ..day_env
                    },
                    view.eye.to_array(),
                    0.0,
                )
                .unwrap();
            renderer.set_mesh_normals(0, &[[0.0, 0.0, 1.0]; 4]).unwrap();
            let night_dark: [u8; 4] = center(&renderer.readback(64, 64, &view).unwrap())
                .try_into()
                .unwrap();
            assert!(
                night_dark[0] < 75,
                "night dynamic mesh should not glow full-bright ({format:?}): {night_dark:?}"
            );
            renderer
                .set_dynamic_lights(&[DynamicLight::point(
                    [0.0, 0.0, 1.2],
                    6.0,
                    [1.0, 0.95, 0.85],
                    1.8,
                )])
                .unwrap();
            let night_headlight: [u8; 4] = center(&renderer.readback(64, 64, &view).unwrap())
                .try_into()
                .unwrap();
            assert!(
                night_headlight[0] > night_dark[0].saturating_add(50),
                "dynamic light should brighten night dynamic mesh ({format:?}): dark={night_dark:?}, lit={night_headlight:?}"
            );
            renderer.set_dynamic_lights(&[]).unwrap();

            // Baked VertexColors (lighting_mode == 2) bypasses dynamic_mesh_lighting.
            renderer
                .set_mesh_lighting(
                    0,
                    &MeshLighting {
                        uv2: vec![[0.5, 0.5]; 4],
                        colors: vec![[1.0, 1.0, 1.0, 1.0]; 4],
                        atlas: None,
                        mode: LightingMode::VertexColors { modulate_2x: false },
                    },
                )
                .unwrap();
            let vc_px: [u8; 4] = center(&renderer.readback(64, 64, &view).unwrap())
                .try_into()
                .unwrap();
            close(&vc_px, [220, 220, 220, 255]);
            renderer.clear_mesh_lighting(0).unwrap();

            // Clearing smooth normals skips dynamic_mesh_lighting and restores baseline.
            renderer.clear_mesh_normals(0).unwrap();
            close(
                center(&renderer.readback(64, 64, &view).unwrap()),
                [220, 220, 220, 255],
            );
        }
    }

    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn fog_modes_linear_exp_exp2_curves_and_no_fog_flag_exempts_beyond_fog_end() {
        let make_quad_at = |x_center: f32, z: f32, color: [u8; 4]| Mesh {
            vertices: [
                ([x_center - 4.0, -5.0, z], [0.0, 1.0]),
                ([x_center + 4.0, -5.0, z], [1.0, 1.0]),
                ([x_center + 4.0, 5.0, z], [1.0, 0.0]),
                ([x_center - 4.0, 5.0, z], [0.0, 0.0]),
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
                sort_center: [x_center, 0.0, z],
                visual_z_bias: false,
            }),
        };

        let pixel = |rgba: &[u8], x: usize, y: usize| -> [u8; 4] {
            rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4]
                .try_into()
                .unwrap()
        };

        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            // Part A: dist = 10.0 (density * dist = 0.5 < 1 -> Exp foggier than Exp2, Linear = 0)
            let scene_near = Scene {
                meshes: vec![make_quad_at(0.0, -10.0, [255, 0, 0, 255])],
            };
            let cam_near = Camera {
                eye: Vec3::ZERO,
                target: Vec3::new(0.0, 0.0, -10.0),
                up: Vec3::Y,
                near: 0.1,
                far: 200.0,
                vertical_fov_radians: 45f32.to_radians(),
            };
            let mut r_near = renderer(&scene_near, format);
            let base_env = LabEnvironment {
                enabled: true,
                fog_enabled: true,
                fog_start: 15.0,
                fog_end: 30.0,
                fog_color: [0.0, 0.0, 1.0],
                fog_density: 0.05,
                ..Default::default()
            };

            r_near
                .set_lab_environment(
                    LabEnvironment {
                        fog_mode: FogMode::Linear,
                        ..base_env
                    },
                    cam_near.eye.to_array(),
                    0.0,
                )
                .unwrap();
            let lin_near = pixel(&r_near.readback(64, 64, &cam_near).unwrap(), 32, 32);

            r_near
                .set_lab_environment(
                    LabEnvironment {
                        fog_mode: FogMode::Exp,
                        ..base_env
                    },
                    cam_near.eye.to_array(),
                    0.0,
                )
                .unwrap();
            let exp_near = pixel(&r_near.readback(64, 64, &cam_near).unwrap(), 32, 32);

            r_near
                .set_lab_environment(
                    LabEnvironment {
                        fog_mode: FogMode::Exp2,
                        ..base_env
                    },
                    cam_near.eye.to_array(),
                    0.0,
                )
                .unwrap();
            let exp2_near = pixel(&r_near.readback(64, 64, &cam_near).unwrap(), 32, 32);

            // At dist=10 < fog_start=15: Linear = 0% blue, Exp2 ~= 22% blue (~56), Exp ~= 39% blue (~100).
            assert!(
                lin_near[0] > 250 && lin_near[2] < 3,
                "Linear fog before fog_start should be clear ({format:?}): {lin_near:?}"
            );
            assert!(
                exp2_near[2] > 40 && exp_near[2] > exp2_near[2] + 30 && exp_near[2] < 120,
                "Exp should exceed Exp2 when density*dist < 1 ({format:?}): exp={exp_near:?}, exp2={exp2_near:?}"
            );

            // Part B: dist = 40.0 (beyond fog_end = 30.0, density * dist = 2.0 > 1 -> Exp2 > Exp).
            // Left quad has no_fog = false (fully fogged); right quad has no_fog = true (completely unfogged!).
            let scene_far = Scene {
                meshes: vec![
                    make_quad_at(-5.0, -40.0, [255, 0, 0, 255]),
                    make_quad_at(5.0, -40.0, [255, 0, 0, 255]),
                ],
            };
            let cam_far = Camera {
                eye: Vec3::ZERO,
                target: Vec3::new(0.0, 0.0, -40.0),
                up: Vec3::Y,
                near: 0.1,
                far: 200.0,
                vertical_fov_radians: 30f32.to_radians(),
            };
            let mut r_far = renderer(&scene_far, format);
            r_far.set_mesh_no_fog(1, true);

            // Even with BOTH distance fog AND layered fog enabled, no_fog quad stays pure red!
            let far_env = LabEnvironment {
                enabled: true,
                fog_enabled: true,
                fog_start: 15.0,
                fog_end: 30.0,
                fog_color: [0.0, 0.0, 1.0],
                fog_density: 0.05,
                layered_fog_enabled: true,
                layered_fog_color: [0.0, 1.0, 0.0],
                layered_fog_bottom_y: -10.0,
                layered_fog_top_y: 10.0,
                layered_fog_density: 0.25,
                ..Default::default()
            };
            r_far
                .set_lab_environment(
                    LabEnvironment {
                        fog_mode: FogMode::Linear,
                        ..far_env
                    },
                    cam_far.eye.to_array(),
                    0.0,
                )
                .unwrap();
            let far_lin = r_far.readback(64, 64, &cam_far).unwrap();
            let fogged_px = pixel(&far_lin, 18, 32);
            let no_fog_px = pixel(&far_lin, 46, 32);
            assert!(
                fogged_px[0] < 5 && (fogged_px[1] > 100 || fogged_px[2] > 100),
                "Normal quad beyond fog_end should be completely fogged ({format:?}): {fogged_px:?}"
            );
            assert!(
                no_fog_px[0] > 250 && no_fog_px[1] < 3 && no_fog_px[2] < 3,
                "no_fog=true quad must stay completely unfogged beyond fog_end ({format:?}): {no_fog_px:?}"
            );

            // Compare Exp vs Exp2 at dist = 40 (density*dist = 2.0 > 1 -> Exp2 foggier than Exp, layered off).
            let far_dist_only = LabEnvironment {
                layered_fog_enabled: false,
                ..far_env
            };
            r_far
                .set_lab_environment(
                    LabEnvironment {
                        fog_mode: FogMode::Exp,
                        ..far_dist_only
                    },
                    cam_far.eye.to_array(),
                    0.0,
                )
                .unwrap();
            let exp_far = pixel(&r_far.readback(64, 64, &cam_far).unwrap(), 18, 32);
            r_far
                .set_lab_environment(
                    LabEnvironment {
                        fog_mode: FogMode::Exp2,
                        ..far_dist_only
                    },
                    cam_far.eye.to_array(),
                    0.0,
                )
                .unwrap();
            let exp2_far = pixel(&r_far.readback(64, 64, &cam_far).unwrap(), 18, 32);
            assert!(
                exp2_far[2] > exp_far[2] + 15 && exp_far[0] > exp2_far[0] + 15,
                "Exp2 should exceed Exp when density*dist > 1 ({format:?}): exp={exp_far:?}, exp2={exp2_far:?}"
            );

            // Also verify DrawInstance::no_fog on resident path!
            let res_quad = r_far
                .upload_resident_mesh(&ResidentMeshDesc {
                    vertices: &scene_far.meshes[1].vertices,
                    indices: &scene_far.meshes[1].indices,
                    normals: None,
                    lighting: None,
                    skin_weights: None,
                    texture: scene_far.meshes[1].texture.clone(),
                    srgb_texture: false,
                    generate_mipmaps: false,
                    env_map: None,
                })
                .unwrap();
            r_far
                .set_lab_environment(
                    LabEnvironment {
                        fog_mode: FogMode::Linear,
                        ..far_env
                    },
                    cam_far.eye.to_array(),
                    0.0,
                )
                .unwrap();
            let mut inst_no_fog =
                DrawInstance::new(res_quad, Mat4::IDENTITY, scene_far.meshes[1].material);
            inst_no_fog.no_fog = true;
            let res_frame = ResidentSceneFrame {
                viewport: [0, 0, 64, 64],
                initial_cull: None,
                backdrop: ResidentScenePass::default(),
                main: ResidentScenePass {
                    view_projection: cam_far.matrix(1.0),
                    draws: vec![inst_no_fog],
                },
                near: ResidentScenePass::default(),
                bones: Vec::new(),
            };
            let res_img = r_far
                .readback_resident_scene_frame(64, 64, &res_frame)
                .unwrap();
            let res_px = pixel(&res_img, 46, 32);
            assert!(
                res_px[0] > 250 && res_px[1] < 3 && res_px[2] < 3,
                "Resident DrawInstance::no_fog must stay completely unfogged ({format:?}): {res_px:?}"
            );
        }
    }
}
