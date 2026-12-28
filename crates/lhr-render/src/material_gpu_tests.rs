//! Synthetic pixel readbacks through actual software/hardware GPU pipelines.
use super::*;
fn texture(rgba: [u8; 4]) -> Arc<Texture> {
    Arc::new(Texture {
        width: 1,
        height: 1,
        rgba: rgba.to_vec(),
        repeat: [false; 2],
    })
}
fn policy(alpha: AlphaMode, queue: MaterialQueue, depth: f32) -> RenderMaterial {
    RenderMaterial::Original(OriginalMaterial {
        color: [1.; 4],
        alpha,
        queue,
        has_texture: true,
        color_key_reference: 200,
        two_sided: false,
        front_face: FrontFace::CounterClockwise,
        visual_z_bias: false,
        sort_center: [0., 0., depth],
    })
}
fn triangle(image: Arc<Texture>, depth: f32, material: RenderMaterial) -> Mesh {
    Mesh {
        vertices: vec![
            Vertex {
                position: [-0.9, -0.9, depth],
                uv: [0.; 2],
            },
            Vertex {
                position: [0.9, -0.9, depth],
                uv: [0.; 2],
            },
            Vertex {
                position: [0., 0.9, depth],
                uv: [0.; 2],
            },
        ],
        indices: vec![0, 1, 2],
        texture: Some(image),
        material,
    }
}
fn renderer() -> Renderer {
    let instance = instance();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("material test needs Vulkan or Metal");
    pollster::block_on(Renderer::with_adapter(
        &adapter,
        &Scene { meshes: Vec::new() },
        wgpu::TextureFormat::Rgba8Unorm,
        false,
    ))
    .unwrap()
}
fn pixel(renderer: &Renderer) -> [u8; 4] {
    let rgba = renderer
        .readback_matrix(32, 32, Mat4::IDENTITY, None)
        .unwrap();
    rgba[(16 * 32 + 16) * 4..(16 * 32 + 16) * 4 + 4]
        .try_into()
        .unwrap()
}
fn replace(renderer: &mut Renderer, meshes: &[Mesh]) {
    renderer
        .replace_meshes(0..renderer.draws.len(), meshes)
        .unwrap();
}
fn approximately(got: [u8; 4], expected: [u8; 4]) {
    for (got, expected) in got.into_iter().zip(expected) {
        assert!(
            (i16::from(got) - i16::from(expected)).abs() <= 1,
            "pixel {got}, expected {expected}"
        );
    }
}
#[test]
#[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
fn alpha_reference_blend_factors_queue_sorting_and_depth_are_pixels() {
    let mut renderer = renderer();
    let opaque = |depth| policy(AlphaMode::Opaque, MaterialQueue::Opaque, depth);
    let blend = |depth| policy(AlphaMode::Blend, MaterialQueue::Transparent, depth);
    let cutout = policy(AlphaMode::ColorKey, MaterialQueue::ColorKey, 0.5);
    replace(
        &mut renderer,
        &[triangle(texture([255, 255, 255, 199]), 0.5, cutout)],
    );
    let clear = pixel(&renderer);
    replace(
        &mut renderer,
        &[triangle(texture([255, 255, 255, 200]), 0.5, cutout)],
    );
    assert_eq!(pixel(&renderer), [255, 255, 255, 200]); // >=200, not legacy 0.5
    assert!(clear[0] < 10);
    replace(
        &mut renderer,
        &[
            triangle(texture([255, 0, 0, 0]), 0.2, blend(0.9)),
            triangle(texture([0, 0, 255, 255]), 0.8, opaque(0.8)),
        ],
    );
    assert_eq!(pixel(&renderer), [0, 0, 255, 255]); // blend alpha test rejects zero
                                                    // Blended draw is intentionally supplied first: opaque queue must run first.
    replace(
        &mut renderer,
        &[
            triangle(texture([255, 0, 0, 128]), 0.2, blend(0.2)),
            triangle(texture([0, 0, 255, 255]), 0.8, opaque(0.8)),
        ],
    );
    approximately(pixel(&renderer), [128, 0, 127, 191]); // BOTH color and alpha use SrcAlpha/InvSrcAlpha
    replace(
        &mut renderer,
        &[
            triangle(
                texture([255, 0, 0, 128]),
                0.2,
                policy(AlphaMode::Additive, MaterialQueue::Transparent, 0.2),
            ),
            triangle(texture([0, 255, 0, 64]), 0.8, opaque(0.8)),
        ],
    );
    approximately(pixel(&renderer), [128, 255, 0, 128]); // SrcAlpha/One, including destination alpha
                                                         // Input near first, far last: draw transparent groups in reverse view depth.
    replace(
        &mut renderer,
        &[
            triangle(texture([255, 0, 0, 128]), 0.2, blend(0.2)),
            triangle(texture([0, 255, 0, 128]), 0.7, blend(0.7)),
            triangle(texture([0, 0, 255, 255]), 0.95, opaque(0.95)),
        ],
    );
    approximately(pixel(&renderer), [128, 64, 63, 159]);
    // AlphaMode::Blend disables Z-write so overlapping transparent surfaces
    // (glass, headlights, decals) blend instead of occluding one another,
    // while still testing against the opaque depth buffer.
    replace(
        &mut renderer,
        &[
            triangle(texture([255, 0, 0, 128]), 0.2, blend(0.9)),
            triangle(texture([0, 255, 0, 128]), 0.7, blend(0.1)),
            triangle(texture([0, 0, 255, 255]), 0.95, opaque(0.95)),
        ],
    );
    approximately(pixel(&renderer), [64, 128, 63, 159]);
    // Opaque depth still blocks transparent fragments behind it.
    replace(
        &mut renderer,
        &[
            triangle(texture([255, 0, 0, 128]), 0.9, blend(0.9)),
            triangle(texture([0, 0, 255, 255]), 0.5, opaque(0.5)),
        ],
    );
    assert_eq!(pixel(&renderer), [0, 0, 255, 255]);
    // Material parameters must not split the immutable GPU texture cache.
    let shared = texture([255; 4]);
    let first = triangle(Arc::clone(&shared), 0.2, opaque(0.2));
    let mut second = triangle(shared, 0.7, opaque(0.7));
    if let RenderMaterial::Original(ref mut m) = second.material {
        m.color = [0.25, 0.5, 1., 1.];
    }
    replace(&mut renderer, &[first, second]);
    assert!(Arc::ptr_eq(
        &renderer.draws[0].material,
        &renderer.draws[1].material
    ));
    renderer.set_inspection_alpha_cutout(true);
    replace(
        &mut renderer,
        &[triangle(texture([255, 255, 255, 199]), 0.5, cutout)],
    );
    assert!(pixel(&renderer)[0] < 10); // explicit original state ignores the host inspection cutoff
}
#[test]
#[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
fn source_front_camera_and_back_camera_obey_both_bridge_index_conversions() {
    let mut renderer = renderer();
    // Source triangle winding agrees with its -Z normal and a viewer at -Z.
    // Presentation reflects Z: the canonical bridge retains source indices,
    // while assembly reverses each triangle as well. Both show the same front.
    for swap in [false, true] {
        let mut material = policy(AlphaMode::Opaque, MaterialQueue::Opaque, 0.);
        if let RenderMaterial::Original(ref mut m) = material {
            m.front_face = if swap {
                FrontFace::CounterClockwise
            } else {
                FrontFace::Clockwise
            };
        }
        let mut mesh = triangle(texture([255, 0, 0, 255]), 0., material);
        // The helper triangle winds toward +Z; establish the actual source -Z face.
        mesh.indices.swap(1, 2);
        if swap {
            mesh.indices.swap(1, 2);
        }
        replace(&mut renderer, &[mesh]);
        let camera = |z| Camera {
            vertical_fov_radians: 50f32.to_radians(),
            eye: Vec3::new(0., 0., z),
            target: Vec3::ZERO,
            up: Vec3::Y,
            near: 0.1,
            far: 10.,
        };
        let read = |renderer: &Renderer, camera: Camera| -> [u8; 4] {
            let rgba = renderer.readback(32, 32, &camera).unwrap();
            rgba[(16 * 32 + 16) * 4..(16 * 32 + 16) * 4 + 4]
                .try_into()
                .unwrap()
        };
        assert_eq!(read(&renderer, camera(3.)), [255, 0, 0, 255]);
        assert!(read(&renderer, camera(-3.))[0] < 10);
        if let RenderMaterial::Original(ref mut m) = material {
            m.two_sided = true;
        }
        renderer.update_render_material(0, material).unwrap();
        assert_eq!(read(&renderer, camera(-3.)), [255, 0, 0, 255]);
    }
}

#[test]
#[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
fn visual_z_bias_portable_d32_policy_reorders_coplanar_pixels_and_resets_per_draw() {
    let mut renderer = renderer();
    let white = texture([255; 4]);
    for null_first in [false, true] {
        for reverse in [false, true] {
            let mut red = policy(AlphaMode::Opaque, MaterialQueue::Opaque, 0.5);
            if let RenderMaterial::Original(ref mut m) = red {
                m.color = [1., 0., 0., 1.];
                m.front_face = if reverse {
                    FrontFace::Clockwise
                } else {
                    FrontFace::CounterClockwise
                };
            }
            if null_first {
                red = RenderMaterial::OriginalNull {
                    color: [1., 0., 0., 1.],
                    sort_center: [0., 0., 0.5],
                    visual_z_bias: false,
                };
            }
            let mut green = policy(AlphaMode::Opaque, MaterialQueue::Opaque, 0.5);
            if let RenderMaterial::Original(ref mut m) = green {
                m.color = [0., 1., 0., 1.];
                m.front_face = if reverse {
                    FrontFace::Clockwise
                } else {
                    FrontFace::CounterClockwise
                };
            }
            let mut meshes = [
                triangle(white.clone(), 0.5, red),
                triangle(white.clone(), 0.5, green),
            ];
            if reverse {
                for mesh in &mut meshes {
                    mesh.indices.swap(1, 2);
                }
            }
            replace(&mut renderer, &meshes);
            assert_eq!(pixel(&renderer), [0, 255, 0, 255]); // Equal depth: later draw wins.
            match &mut red {
                RenderMaterial::Original(m) => m.visual_z_bias = true,
                RenderMaterial::OriginalNull { visual_z_bias, .. } => *visual_z_bias = true,
                RenderMaterial::Legacy => unreachable!(),
            }
            renderer.update_render_material(0, red).unwrap();
            // The first draw moves toward the viewer; the following unbiased
            // draw must reset bias instead of inheriting it from the first.
            assert_eq!(pixel(&renderer), [255, 0, 0, 255]);
            let frame = SceneRenderFrame {
                viewport: [0, 0, 32, 32],
                initial_cull: None,
                backdrop: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![0, 1],
                },
                main: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![],
                },
                near: SceneRenderPass {
                    view_projection: Mat4::IDENTITY,
                    draws: vec![],
                },
            };
            let rgba = renderer.readback_scene_frame(32, 32, &frame).unwrap();
            assert_eq!(
                &rgba[(16 * 32 + 16) * 4..(16 * 32 + 16) * 4 + 4],
                &[0, 255, 0, 255]
            );
            // Backdrop remains depth-disabled even when its visual has bias.
            let mut main = frame.clone();
            main.main.draws = std::mem::take(&mut main.backdrop.draws);
            let rgba = renderer.readback_scene_frame(32, 32, &main).unwrap();
            assert_eq!(
                &rgba[(16 * 32 + 16) * 4..(16 * 32 + 16) * 4 + 4],
                &[255, 0, 0, 255]
            );
            if !null_first {
                let RenderMaterial::Original(ref mut m) = red else {
                    unreachable!()
                };
                m.front_face = if reverse {
                    FrontFace::CounterClockwise
                } else {
                    FrontFace::Clockwise
                };
                renderer.update_render_material(0, red).unwrap();
                assert_eq!(pixel(&renderer), [0, 255, 0, 255]); // Bias never bypasses face culling.
            }
            renderer
                .update_render_material(0, meshes[0].material)
                .unwrap();
            assert_eq!(pixel(&renderer), [0, 255, 0, 255]);
        }
    }
}

#[test]
fn material_parameters_pack_48_byte_reflection_defaults() {
    let params = RenderMaterial::Legacy.parameters();
    assert_eq!(params.len(), 12);
    assert_eq!(std::mem::size_of_val(&params), 48);
    assert_eq!(&params[8..12], &[1.0, 1.0, 1.0, 0.0]);
}

#[test]
#[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
fn mesh_reflection_reflects_sky_and_sun_while_zero_strength_is_bit_identical() {
    let instance = instance();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("material reflection test needs Vulkan or Metal");

    let dark_quad = || Mesh {
        vertices: [
            ([-2.0, -2.0, 0.0], [0.0, 1.0]),
            ([2.0, -2.0, 0.0], [1.0, 1.0]),
            ([2.0, 2.0, 0.0], [1.0, 0.0]),
            ([-2.0, 2.0, 0.0], [0.0, 0.0]),
        ]
        .map(|(position, uv)| Vertex { position, uv })
        .to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: Some(texture([18, 18, 18, 255])),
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

    let head_on = Camera {
        eye: Vec3::new(0.0, 0.0, 3.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        near: 0.1,
        far: 100.0,
        vertical_fov_radians: 50f32.to_radians(),
    };
    let grazing = Camera {
        eye: Vec3::new(2.8, 0.0, 0.45),
        target: Vec3::ZERO,
        up: Vec3::Y,
        near: 0.1,
        far: 100.0,
        vertical_fov_radians: 50f32.to_radians(),
    };
    let center_of = |rgba: &[u8]| -> [u8; 4] {
        rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4]
            .try_into()
            .unwrap()
    };

    for format in [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ] {
        let mut renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &Scene {
                meshes: vec![dark_quad()],
            },
            format,
            false,
        ))
        .unwrap();

        let baseline = renderer.readback(64, 64, &head_on).unwrap();
        let base_px = center_of(&baseline);
        assert!(
            base_px[0].abs_diff(18) <= 2,
            "unexpected dark baseline ({format:?}): {base_px:?}"
        );

        // strength == 0.0 must remain 100% bit-identical to default.
        renderer
            .set_mesh_reflection(0, 0.0, [1.0, 1.0, 1.0])
            .unwrap();
        assert_eq!(renderer.readback(64, 64, &head_on).unwrap(), baseline);

        // Invalid reflection parameters are rejected without mutating state.
        assert!(renderer.set_mesh_reflection(0, -0.1, [1.0; 3]).is_err());
        assert!(renderer.set_mesh_reflection(0, 1.1, [1.0; 3]).is_err());
        assert!(renderer.set_mesh_reflection(0, f32::NAN, [1.0; 3]).is_err());
        assert!(renderer
            .set_mesh_reflection(0, 0.5, [2.1, 1.0, 1.0])
            .is_err());
        assert!(renderer
            .set_mesh_reflection(0, 0.5, [-0.1, 1.0, 1.0])
            .is_err());
        assert!(renderer
            .set_mesh_reflection(0, 0.5, [f32::INFINITY, 1.0, 1.0])
            .is_err());
        assert!(renderer.set_mesh_reflection(99, 0.5, [1.0; 3]).is_err());
        assert!(renderer.clear_mesh_reflection(99).is_err());
        assert_eq!(renderer.readback(64, 64, &head_on).unwrap(), baseline);

        // Reflective dark mirror picks up cool sky/horizon reflection even at normal incidence.
        renderer
            .set_mesh_reflection(0, 0.9, [1.0, 1.0, 1.0])
            .unwrap();
        let reflected = renderer.readback(64, 64, &head_on).unwrap();
        let refl_px = center_of(&reflected);
        assert!(
            refl_px[2] > base_px[2] + 15 && refl_px[2] >= refl_px[0],
            "mirror did not reflect cool horizon/sky ({format:?}): base={base_px:?}, refl={refl_px:?}"
        );

        // Fresnel grazing view reflects more strongly than head-on view (with sun disabled).
        renderer
            .set_lab_environment(
                LabEnvironment {
                    sun_intensity: 0.0,
                    ..LabEnvironment::default()
                },
                head_on.eye.to_array(),
                0.0,
            )
            .unwrap();
        let head_no_sun = center_of(&renderer.readback(64, 64, &head_on).unwrap());
        let grazing_no_sun = center_of(&renderer.readback(64, 64, &grazing).unwrap());
        assert!(
            grazing_no_sun[2] > head_no_sun[2] + 35,
            "grazing Fresnel reflection was not stronger ({format:?}): head={head_no_sun:?}, grazing={grazing_no_sun:?}"
        );

        // Sun aligned with reflection vector R = (0, 0, 1) produces crisp bright sun specular glint.
        renderer
            .set_lab_environment(
                LabEnvironment {
                    sun_azimuth_degrees: 0.0,
                    sun_elevation_degrees: 0.0,
                    sun_intensity: 2.0,
                    sun_color: [1.0, 0.95, 0.80],
                    ..LabEnvironment::default()
                },
                head_on.eye.to_array(),
                0.0,
            )
            .unwrap();
        let sun_px = center_of(&renderer.readback(64, 64, &head_on).unwrap());
        assert!(
            sun_px[0] > head_no_sun[0] + 120 && sun_px[1] > head_no_sun[1] + 110,
            "sun specular glint missing on mirror ({format:?}): no_sun={head_no_sun:?}, sun={sun_px:?}"
        );

        // Warm tint shifts reflection toward red/gold.
        renderer
            .set_mesh_reflection(0, 0.9, [1.6, 1.0, 0.3])
            .unwrap();
        let tinted_px = center_of(&renderer.readback(64, 64, &head_on).unwrap());
        assert!(
            tinted_px[0] > tinted_px[2] + 80,
            "reflection tint not applied ({format:?}): {tinted_px:?}"
        );

        // Reflection is preserved across update_render_material, set_mesh_lighting, and clear_mesh_lighting.
        let mat = dark_quad().material;
        renderer.update_render_material(0, mat).unwrap();
        assert_eq!(
            center_of(&renderer.readback(64, 64, &head_on).unwrap()),
            tinted_px
        );
        let lighting = MeshLighting {
            uv2: vec![[0.5; 2]; 4],
            colors: vec![[1.0; 4]; 4],
            atlas: None,
            mode: LightingMode::VertexColors { modulate_2x: false },
        };
        renderer.set_mesh_lighting(0, &lighting).unwrap();
        assert_eq!(
            center_of(&renderer.readback(64, 64, &head_on).unwrap()),
            tinted_px
        );
        renderer.clear_mesh_lighting(0).unwrap();
        assert_eq!(
            center_of(&renderer.readback(64, 64, &head_on).unwrap()),
            tinted_px
        );

        // Clearing reflection restores 100% bit-identical baseline.
        renderer.clear_mesh_reflection(0).unwrap();
        assert_eq!(renderer.readback(64, 64, &head_on).unwrap(), baseline);

        // replace_meshes resets reflection back to default.
        renderer.set_mesh_reflection(0, 0.9, [1.0; 3]).unwrap();
        assert_ne!(renderer.readback(64, 64, &head_on).unwrap(), baseline);
        renderer.replace_meshes(0..1, &[dark_quad()]).unwrap();
        assert_eq!(renderer.readback(64, 64, &head_on).unwrap(), baseline);
    }
}
