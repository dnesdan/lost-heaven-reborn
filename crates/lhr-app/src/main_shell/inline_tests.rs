//! Unit and state-machine tests extracted from `main.rs`.

mod lab_runtime_tests {
    use super::super::*;

    #[test]
    fn lab_keyboard_route_blocks_synthetic_legacy_actions_and_keeps_releases() {
        for code in [
            KeyCode::KeyR,
            KeyCode::Enter,
            KeyCode::NumpadEnter,
            KeyCode::Escape,
            KeyCode::ArrowDown,
            KeyCode::KeyW,
            KeyCode::F2,
        ] {
            let key = PhysicalKey::Code(code);
            assert_eq!(
                application_key(true, key, ElementState::Pressed, true),
                None
            );
            assert_eq!(
                application_key(true, key, ElementState::Pressed, false),
                Some(code)
            );
            assert_eq!(
                application_key(true, key, ElementState::Released, true),
                Some(code)
            );
            assert_eq!(
                application_key(false, key, ElementState::Pressed, true),
                Some(code)
            );
        }
    }

    #[derive(Default)]
    struct Clock {
        now: u32,
        samples: u32,
        slept: u32,
    }
    impl lhr_engine::clock::ClockBackend for Clock {
        fn sample_ms(&mut self) -> u32 {
            self.samples += 1;
            self.now
        }
        fn sleep_ms(&mut self, milliseconds: u32) {
            self.slept += milliseconds;
            self.now = self.now.wrapping_add(milliseconds);
        }
    }

    fn graph() -> lhr_engine::runtime::RetainedScene {
        let mut graph = lhr_engine::runtime::RetainedScene::default();
        let source = Arc::new(lhr_assets::Model {
            materials: Vec::new(),
            frames: vec![lhr_assets::Frame {
                kind: 7,
                visual: None,
                render_flags: 0,
                logic_flags: 0,
                culling: 0,
                name: "lab_clock_fixture".into(),
                name_bytes: b"lab_clock_fixture".to_vec(),
                properties: Vec::new(),
                dummy_bounds: None,
                light: None,
                joint: None,
                skin: None,
                morph: None,
                target: None,
                occluder: None,
                sector: None,
                lensflare: None,
                mirror: None,
                parent: None,
                position: [0.; 3],
                scale: [1.; 3],
                rotation_wxyz: [1., 0., 0., 0.],
                instance: None,
                lods: Vec::new(),
            }],
        });
        graph
            .retain(
                "lab_clock_fixture".into(),
                source,
                glam::Mat4::IDENTITY,
                None,
                Vec::new(),
            )
            .unwrap();
        graph
    }

    #[test]
    fn lab_pause_and_single_step_reach_the_actual_driver_once() {
        let mut engine = lhr_engine::runtime::RuntimeEngine::from_sample(0);
        let mut graph = graph();
        let mut animation = None;
        let mut clock = Clock::default();
        let mut playback = lab_playback::Playback::default();
        playback.set_paused(true);
        for _ in 0..80 {
            clock.now += 1000;
            assert!(advance_lab_frame(
                &mut engine,
                &mut graph,
                &mut animation,
                &mut clock,
                Some(&mut playback),
                true
            )
            .unwrap()
            .is_none());
        }
        assert_eq!(engine.driver_time(), 0);
        assert_eq!(clock.samples, 1);
        assert_eq!(clock.slept, 0);
        playback.request_step();
        playback.request_step();
        let frame = advance_lab_frame(
            &mut engine,
            &mut graph,
            &mut animation,
            &mut clock,
            Some(&mut playback),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(frame.raw_delta, 16);
        assert_eq!(frame.modified_delta, 16);
        assert_eq!(frame.driver_time, 16);
        assert_eq!(frame.models_dispatched, 1);
        assert!(playback.paused());
        assert!(advance_lab_frame(
            &mut engine,
            &mut graph,
            &mut animation,
            &mut clock,
            Some(&mut playback),
            true
        )
        .unwrap()
        .is_none());
        assert_eq!(engine.driver_time(), 16);
    }

    #[test]
    fn lab_resume_drops_paused_wall_time_and_default_path_keeps_platform_timing() {
        let mut engine = lhr_engine::runtime::RuntimeEngine::from_sample(0);
        let mut graph = graph();
        let mut animation = None;
        let mut clock = Clock {
            now: 50,
            ..Default::default()
        };
        let normal = advance_lab_frame(
            &mut engine,
            &mut graph,
            &mut animation,
            &mut clock,
            None,
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(normal.raw_delta, 50);
        let mut playback = lab_playback::Playback::default();
        playback.set_paused(true);
        assert!(advance_lab_frame(
            &mut engine,
            &mut graph,
            &mut animation,
            &mut clock,
            Some(&mut playback),
            true
        )
        .unwrap()
        .is_none());
        clock.now = 50_000;
        playback.set_paused(false);
        let resumed = advance_lab_frame(
            &mut engine,
            &mut graph,
            &mut animation,
            &mut clock,
            Some(&mut playback),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(resumed.raw_delta, 16);
        assert_eq!(resumed.driver_time, normal.driver_time + 16);
        assert_eq!(clock.slept, 16);
    }

    #[test]
    fn static_lab_has_no_dispatch_or_fake_simulation_updates() {
        let mut engine = lhr_engine::runtime::RuntimeEngine::from_sample(0);
        let mut graph = lhr_engine::runtime::RetainedScene::default();
        let mut animation = None;
        let mut clock = Clock::default();
        let mut playback = lab_playback::Playback::default();
        for _ in 0..100 {
            clock.now += 1000;
            assert!(advance_lab_frame(
                &mut engine,
                &mut graph,
                &mut animation,
                &mut clock,
                Some(&mut playback),
                false
            )
            .unwrap()
            .is_none());
        }
        assert_eq!(engine.driver_time(), 0);
        assert_eq!(clock.slept, 0);
    }
}

mod tests {
    use super::super::*;

    // Generated public triangle, not an original asset. This passes through the
    // same serialized 4DS source and CLI loader as an interactive Lab model.
    fn animated_cli_model(visual: u8, flags: u32, load_animation_count: u8) -> Vec<u8> {
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(flags.to_le_bytes());
        for value in [0f32, 0., 0., 1., 1., 1., 0., 0., 0., 1.] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(8);
        bytes.extend(b"fx00.bmp");
        if flags & 0x04000000 != 0 {
            bytes.extend([3, 0]);
            for value in [0i32, 10, 0, 0] {
                bytes.extend(value.to_le_bytes());
            }
        }
        bytes.extend(1u16.to_le_bytes());
        bytes.extend([1, visual, 0, 0]);
        bytes.extend(0u16.to_le_bytes());
        for value in [0f32, 0., 0., 1., 1., 1., 1., 0., 0., 0.] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([1, 4]);
        bytes.extend(b"mesh");
        bytes.push(0);
        bytes.extend(0u16.to_le_bytes());
        bytes.push(1);
        bytes.extend(0f32.to_le_bytes());
        bytes.extend(3u16.to_le_bytes());
        for position in [[-1f32, -1., 0.], [1., -1., 0.], [0., 1., 0.]] {
            for value in position.into_iter().chain([0., 0., 1., 0., 0.]) {
                bytes.extend(value.to_le_bytes());
            }
        }
        bytes.push(1);
        bytes.extend(1u16.to_le_bytes());
        for value in [0u16, 1, 2, 1] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(load_animation_count);
        bytes
    }

    #[test]
    fn cli_animated_model_source_reaches_owned_material_draws_and_preserves_guards() {
        // Reuse the established bitmap fixture and release its initial owner.
        let (path, _, mut initial_runtime) = assembly::tests::retained_animated_fixture();
        initial_runtime.close_owned_material_draws().unwrap();
        std::fs::create_dir_all(path.join("models")).unwrap();
        let model_path = path.join("models/animated.4ds");
        let mut args = vec![
            "--root".into(),
            path.to_string_lossy().into_owned(),
            "--model".into(),
            "models/animated.4ds".into(),
        ];
        if cfg!(feature = "engine-lab") {
            args.push("--lab".into());
        }
        let options = parse_options(args.into_iter()).unwrap();
        let patches = lhr_engine::program_patch::ProgramPatchStartup::default();
        let bytes = animated_cli_model(0, 0x14048000, 0);
        assert!(lhr_assets::parse_four_ds(&bytes).is_err());
        assert!(lhr_assets::parse_four_ds_skin(&bytes).is_err());
        assert!(lhr_assets::parse_four_ds_singlemorph(&bytes).is_err());
        std::fs::write(&model_path, &bytes).unwrap();
        let mut loaded = load(&options, [640, 480], 100, &patches).unwrap();
        assert!(loaded.runtime.has_owned_material_draws());
        assert_eq!(
            loaded.scene.meshes[0].texture.as_ref().unwrap().rgba,
            [255, 0, 0, 255]
        );
        let updates = loaded
            .runtime
            .snapshot_animated_material_draws(110)
            .unwrap();
        assert_eq!(
            updates[0].snapshot.scene.meshes[0]
                .texture
                .as_ref()
                .unwrap()
                .rgba,
            [0, 255, 0, 255]
        );
        loaded.runtime.close_owned_material_draws().unwrap();
        // Actual load/source admission must retain animation and lit guards.
        for (visual, flags, count, expected) in [
            (0, 0x14048000, 1, "animated model unsupported"),
            (0, 0x01000000, 0, "requires an animated material"),
            (
                1,
                0x14048000,
                0,
                "Static unconstructed lit animation unavailable",
            ),
            (0, 0x94048000, 0, "unsupported material effects"),
        ] {
            std::fs::write(&model_path, animated_cli_model(visual, flags, count)).unwrap();
            let error = match load(&options, [640, 480], 100, &patches) {
                Ok(_) => panic!("unexpected admission: {expected}"),
                Err(error) => error,
            };
            assert!(error.contains(expected), "{error}");
        }
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn post_admission_setup_error_drops_playback_before_closing_real_material_owner() {
        use std::{cell::Cell, rc::Rc};
        struct PlaybackObserver {
            source: Arc<lhr_assets::Model>,
            source_owners_at_drop: Rc<Cell<usize>>,
        }
        impl Drop for PlaybackObserver {
            fn drop(&mut self) {
                self.source_owners_at_drop
                    .set(Arc::strong_count(&self.source));
            }
        }
        let (path, scene, mut runtime) = assembly::tests::retained_animated_fixture();
        assert!(runtime.has_owned_material_draws());
        assert_eq!(
            scene.meshes[0].texture.as_ref().unwrap().rgba,
            [255, 0, 0, 255]
        );
        let observed = Rc::new(Cell::new(0));
        let source = Arc::clone(&runtime.models[0].source);
        let owners_before_cleanup = Arc::strong_count(&source);
        let mut playback = Some(PlaybackObserver {
            source,
            source_owners_at_drop: Rc::clone(&observed),
        });
        let error = setup_retained_scene(&mut runtime, &mut playback, |runtime, playback| {
            assert!(runtime.has_owned_material_draws());
            assert!(playback.is_some());
            Err::<(), _>("injected post-admission camera setup failure".into())
        })
        .unwrap_err();
        assert!(error.starts_with("injected post-admission camera setup failure;"));
        assert!(error.contains("retained material cleanup: Ok(())"));
        assert!(playback.is_none());
        // Close releases actual loaded frame/source ownership. Its references
        // must still exist when the controller observer is dropped.
        assert_eq!(observed.get(), owners_before_cleanup);
        assert!(Arc::strong_count(&runtime.models[0].source) < owners_before_cleanup - 1);
        assert!(!runtime.has_owned_material_draws());
        std::fs::remove_dir_all(path).unwrap();
    }

    struct AuthoredViewFixture(PathBuf);
    impl AuthoredViewFixture {
        fn new(position: [f32; 3], rotation: [f32; 4]) -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "lhr-authored-view-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(root.join("missions/synthetic")).unwrap();
            let chunk = |kind: u16, payload: &[u8]| {
                let mut bytes = kind.to_le_bytes().to_vec();
                bytes.extend((payload.len() as u32 + 6).to_le_bytes());
                bytes.extend(payload);
                bytes
            };
            let mut object = chunk(0x10, b"authored_view\0");
            object.extend(chunk(
                0x20,
                &position
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect::<Vec<_>>(),
            ));
            object.extend(chunk(
                0x22,
                &rotation
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect::<Vec<_>>(),
            ));
            std::fs::write(
                root.join("missions/synthetic/scene2.bin"),
                chunk(0x4c53, &chunk(0x4000, &chunk(0x4010, &object))),
            )
            .unwrap();
            Self(root)
        }
        fn load(
            &self,
            retained: &mut lhr_engine::runtime::RetainedScene,
        ) -> Result<Camera, String> {
            let scene = synthetic();
            authored_camera(
                &lhr_assets::Installation::open(&self.0).unwrap(),
                &scene,
                "synthetic",
                "AUTHORED_VIEW",
                retained,
            )
        }
    }
    impl Drop for AuthoredViewFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn close_vector(actual: Vec3, expected: Vec3) {
        assert!(
            (actual - expected).abs().max_element() < 1.0e-5,
            "{actual:?} != {expected:?}"
        );
    }
    #[test]
    fn authored_camera_preserves_roll_and_reflects_the_entire_source_basis() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        // Source SetRot3 rows for q=(cos45,0,0,sin45): up=+X, forward=+Z.
        let fixture = AuthoredViewFixture::new([2., 3., 4.], [half, 0., 0., half]);
        let mut retained = lhr_engine::runtime::RetainedScene::default();
        let camera = fixture.load(&mut retained).unwrap();
        close_vector(camera.eye, Vec3::new(2., 3., -4.));
        close_vector(camera.target - camera.eye, Vec3::NEG_Z);
        close_vector(camera.up, Vec3::X);
        // A world point along source camera up must appear above its center.
        let view = Mat4::look_at_rh(camera.eye, camera.target, camera.up);
        close_vector(view.transform_point3(camera.eye + Vec3::X), Vec3::Y);
        let metadata = retained.metadata().unwrap();
        assert_eq!(
            metadata.objects[0].rotation_wxyz,
            Some([half, 0., 0., half])
        );
        assert_eq!(metadata.objects[0].position, Some([2., 3., 4.]));
    }
    #[test]
    fn authored_camera_accepts_vertical_forward_with_its_authored_up() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        // Source rows: forward=+Y, up=-Z. Z reflection makes host up=+Z.
        let fixture = AuthoredViewFixture::new([0.; 3], [half, half, 0., 0.]);
        let mut retained = lhr_engine::runtime::RetainedScene::default();
        let camera = fixture.load(&mut retained).unwrap();
        close_vector(camera.target - camera.eye, Vec3::Y);
        close_vector(camera.up, Vec3::Z);
        camera.validate().unwrap();
        assert!(retained.metadata().is_some());
    }
    #[test]
    fn authored_camera_invalid_inputs_do_not_retain_metadata_or_supply_a_fallback() {
        for (position, rotation) in [
            ([0.; 3], [0.; 4]),
            ([0.; 3], [2., 0., 0., 0.]),
            ([0.; 3], [f32::NAN, 0., 0., 0.]),
            ([f32::INFINITY, 0., 0.], [1., 0., 0., 0.]),
            // Finite eye too large for the host renderer's supported basis.
            ([1.0e9, 0., 0.], [1., 0., 0., 0.]),
        ] {
            let fixture = AuthoredViewFixture::new(position, rotation);
            let mut retained = lhr_engine::runtime::RetainedScene::default();
            assert!(fixture.load(&mut retained).is_err());
            assert!(retained.metadata().is_none());
        }
    }
    #[test]
    fn effect_diagnostics_include_flag_only_materials_without_optional_payloads() {
        let mut material = lhr_assets::Material {
            flags: 0,
            ambient: [0.0; 3],
            diffuse: [1.0; 3],
            texture: String::new(),
            emission: [0.0; 3],
            opacity: 1.0,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: None,
        };
        assert!(!material_effects_omitted(&material));
        for flag in [
            0x80000, 0x01000000, 0x04000000, 0x20000000, 0x40000000, 0x80000000,
        ] {
            material.flags = flag;
            assert!(material_effects_omitted(&material), "flag {flag:08x}");
        }
        material.flags = 0x38000; // Clamp and keep-pixels flags are not omitted effects.
        assert!(!material_effects_omitted(&material));
        material.opacity = 0.5;
        assert!(material_effects_omitted(&material));
    }
    #[test]
    fn aggregate_budget_rejects_many_individually_small_allocations() {
        let mut total = 0;
        charge_scene(&mut total, 40, 100).unwrap();
        charge_scene(&mut total, 40, 100).unwrap();
        assert!(charge_scene(&mut total, 40, 100).is_err());
        assert_eq!(total, 80);
        assert!(charge_scene(&mut total, usize::MAX, usize::MAX).is_err());
    }
    #[test]
    fn source_quaternion_rejects_nonunit_and_zero_without_changing_valid_rotation() {
        assert!(source_rotation([0.0; 4]).is_err());
        assert!(source_rotation([2.0, 0.0, 0.0, 0.0]).is_err());
        assert_eq!(
            source_rotation([1.0, 0.0, 0.0, 0.0]).unwrap(),
            Quat::IDENTITY
        );
    }
    #[test]
    fn finite_inputs_that_overflow_transformed_vertex_are_rejected() {
        let transform = Mat4::from_scale(Vec3::splat(f32::MAX));
        assert!(
            lhr_engine::runtime::GeometryTransform::Inspection(transform)
                .render_point([2.0, 0.0, 0.0])
                .is_err()
        );
        assert_eq!(
            lhr_engine::runtime::GeometryTransform::Inspection(Mat4::IDENTITY)
                .render_point([1.0, 2.0, 3.0])
                .unwrap(),
            [1.0, 2.0, -3.0]
        );
    }
}

mod mission_probe_option_tests {
    use super::super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        parse_options(args.iter().map(|arg| (*arg).into()))
    }

    #[test]
    fn campaign_directory_names_are_accepted_by_cli_and_direct_probe_validation() {
        for name in [
            "mise02-saliery",
            "mise03-morello",
            "MISE01",
            "mission_02",
            "fmv konec",
            "fmv intermezzo05",
        ] {
            let args = ["--root", "/synthetic-installation", "--mission", name];
            assert_eq!(parse(&args).unwrap().mission.as_deref(), Some(name));
            let mut probe_args = args.to_vec();
            probe_args.push("--mission-load-probe");
            assert_eq!(parse(&probe_args).unwrap().mission.as_deref(), Some(name));
            assert!(mission_load_probe::validate_inputs(name, &[]).is_ok());
        }
        let longest = "a".repeat(64);
        assert!(parse(&["--root", "/synthetic-installation", "--mission", &longest]).is_ok());
        assert!(mission_load_probe::validate_inputs(&longest, &[]).is_ok());
    }

    #[test]
    fn cli_and_direct_probe_reject_unsafe_or_overlong_mission_names() {
        let overlong = "a".repeat(65);
        for name in [
            "",
            " ",
            " bad",
            "bad ",
            "/mise02-saliery",
            "mise02/morello",
            "mise02\\morello",
            ".",
            "..",
            "../mise02",
            "mise02..",
            "mise02\tmorello",
            "mise02\nmorello",
            "mise02\0morello",
            "mise02-č",
            &overlong,
        ] {
            let args = ["--root", "/synthetic-installation", "--mission", name];
            assert!(parse(&args).is_err(), "accepted mission name: {name:?}");
            let mut probe_args = args.to_vec();
            probe_args.push("--mission-load-probe");
            assert!(parse(&probe_args).is_err(), "accepted probe name: {name:?}");
            assert!(mission_load_probe::validate_inputs(name, &[]).is_err());
        }
    }

    #[test]
    fn freeride_probe_has_fixed_original_mission_and_rejects_sandbox_options() {
        let base = [
            "--freeride-start-probe",
            "--root",
            "/synthetic-installation",
        ];
        let options = parse(&base).unwrap();
        assert!(options.freeride_start_probe);
        assert!(options.mission.is_none());
        assert!(options.probe_model_directories.is_empty());
        assert!(parse(&["--freeride-start-probe"]).is_err());
        for extra in [
            vec!["--mission", "MISE01"],
            vec!["--mission", "freeride"],
            vec!["--mission-load-probe"],
            vec!["--car-driving"],
            vec!["--model", "taxi00.4ds"],
            vec!["--headless"],
            vec!["--frames", "0"],
            vec!["--probe-refuse-loading-present", "0"],
        ] {
            let mut args = base.to_vec();
            args.extend(extra);
            assert!(parse(&args).is_err(), "{args:?}");
        }
        let mut args = base.to_vec();
        args.extend([
            "--probe-model-dir",
            "models/first",
            "--probe-model-dir",
            "models/second",
        ]);
        assert_eq!(
            parse(&args).unwrap().probe_model_directories,
            ["models/first", "models/second"]
        );
        assert!(parse(&["--free-ride", "--root", "/synthetic-installation"]).is_err());
        let mut capture_args = base.to_vec();
        capture_args.extend(["--probe-render-capture", "frame.png"]);
        assert_eq!(
            parse(&capture_args).unwrap().probe_render_capture,
            Some(PathBuf::from("frame.png"))
        );
    }

    #[test]
    fn freeride_selection_is_explicit_complete_and_probe_only() {
        let base = [
            "--freeride-start-probe",
            "--root",
            "/synthetic-installation",
        ];
        assert!(parse(&base).unwrap().freeride_selection.is_none());
        let mut args = base.to_vec();
        args.extend([
            "--freeride-selection",
            "4278190081,256,4294967295,NaN,-0,2.5",
        ]);
        let state = parse(&args).unwrap().freeride_selection.unwrap();
        assert_eq!(state.car, 0xff00_0001);
        assert_eq!(state.flags, 0x100);
        assert_eq!(state.location, u32::MAX);
        assert!(state.traffic_density.is_nan());
        assert_eq!(state.pedestrian_density.to_bits(), (-0.0f32).to_bits());
        assert_eq!(state.police_density.to_bits(), 2.5f32.to_bits());
        assert!(!state.active);
        for invalid in [
            "1",
            "1,0,7,1,1",
            "1,0,7,1,1,1,0",
            "-1,0,7,1,1,1",
            "1,0,4294967296,1,1,1",
            "taxi00.i3d,0,7,1,1,1",
            "1,0,7,bad,1,1",
        ] {
            let mut args = base.to_vec();
            args.extend(["--freeride-selection", invalid]);
            assert!(parse(&args).is_err(), "{invalid}");
        }
        args.extend(["--freeride-selection", "1,0,7,1,1,1"]);
        assert!(parse(&args).is_err());
        assert!(parse(&["--freeride-selection", "1,0,7,1,1,1"]).is_err());
        assert!(parse(&[
            "--mission-load-probe",
            "--root",
            "/synthetic-installation",
            "--mission",
            "freeride",
            "--freeride-selection",
            "1,0,7,1,1,1"
        ])
        .is_err());
    }

    #[test]
    fn probe_window_layout_is_explicit_and_excludes_capture() {
        let base = [
            "--freeride-start-probe",
            "--root",
            "/synthetic-installation",
        ];
        assert!(parse(&base).unwrap().probe_window_layout.is_none());
        let mut valid = base.to_vec();
        valid.extend(["--probe-window-pc24-layout", "1.25,0.75,-2.5"]);
        let layout = parse(&valid).unwrap().probe_window_layout.unwrap();
        assert_eq!(layout.screen_scale, [1.25, 0.75]);
        assert_eq!(layout.left_margin_x, -2.5);
        assert_eq!(layout.precision, menu::MenuComponentPrecision::Pc24Nearest);
        assert!(parse(&valid[1..]).is_err());
        for invalid in [
            "", "1,2", "1,2,3,4", "0,1,0", "1,-1,0", "NaN,1,0", "1,1,inf",
        ] {
            let mut args = base.to_vec();
            args.extend(["--probe-window-pc24-layout", invalid]);
            assert!(parse(&args).is_err(), "{invalid:?}");
        }
        for additional in [
            ["--probe-window-pc24-layout", "1,1,0"],
            ["--probe-render-capture", "frame.png"],
        ] {
            let mut args = valid.clone();
            args.extend(additional);
            assert!(parse(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn mission_probe_window_excludes_capture_and_refusal() {
        let base = [
            "--mission-load-probe",
            "--root",
            "/synthetic-installation",
            "--mission",
            "mise01",
            "--probe-window-pc24-layout",
            "1,1,0",
        ];
        let layout = parse(&base).unwrap().probe_window_layout.unwrap();
        assert_eq!(layout.screen_scale, [1.0, 1.0]);
        for additional in [
            ["--probe-render-capture", "frame.png"],
            ["--probe-refuse-loading-present", "0"],
        ] {
            let mut args = base.to_vec();
            args.extend(additional);
            assert!(parse(&args).is_err(), "{args:?}");
        }
        assert!(parse(&["--probe-window-pc24-layout", "1,1,0"]).is_err());
    }

    #[test]
    fn probe_keeps_explicit_directory_order_and_has_no_implicit_directory() {
        let base = [
            "--mission-load-probe",
            "--root",
            "/synthetic-installation",
            "--mission",
            "MISE01",
        ];
        let options = parse(&base).unwrap();
        assert!(options.mission_load_probe);
        assert!(options.probe_model_directories.is_empty());
        assert!(options.probe_render_capture.is_none());
        let mut args = base.to_vec();
        args.extend([
            "--probe-model-dir",
            "models/first",
            "--probe-model-dir",
            "models/second",
        ]);
        assert_eq!(
            parse(&args).unwrap().probe_model_directories,
            ["models/first", "models/second"]
        );
        args.extend(["--probe-render-capture", "mission.png"]);
        assert_eq!(
            parse(&args).unwrap().probe_render_capture,
            Some(PathBuf::from("mission.png"))
        );
        assert!(parse(&["--probe-render-capture", "mission.png"]).is_err());
        args.extend(["--probe-post-init-capture", "post.png"]);
        assert_eq!(
            parse(&args).unwrap().probe_post_init_capture,
            Some(PathBuf::from("post.png"))
        );
        assert!(parse(&["--probe-post-init-capture", "post.png"]).is_err());

        // Gameplay mode option validation.
        let play = parse(&["--play-mission", "--root", "game", "--mission", "freeride"]).unwrap();
        assert!(play.play_mission);
        assert!(parse(&["--play-mission"]).is_err());
        assert!(parse(&["--play-mission", "--root", "game", "--model", "car.4ds"]).is_err());
        assert!(parse(&[
            "--play-mission",
            "--gameplay-capture",
            "out.png",
            "--root",
            "game"
        ])
        .is_err());
        assert!(parse(&["--gameplay-script", "walk-forward", "--root", "game"]).is_err());
        assert!(parse(&["--gameplay-ticks", "30", "--root", "game"]).is_err());
        let cap = parse(&[
            "--gameplay-capture",
            "out.png",
            "--root",
            "game",
            "--mission",
            "mise01",
            "--gameplay-script",
            "walk-forward",
            "--gameplay-ticks",
            "45",
        ])
        .unwrap();
        assert_eq!(cap.gameplay_capture, Some(PathBuf::from("out.png")));
        assert_eq!(cap.gameplay_audio_out, None);
        assert_eq!(cap.gameplay_ticks, 45);
        assert_eq!(cap.gameplay_sequence_dir, None);
        assert_eq!(cap.gameplay_sequence_stride, 3);
        let audio = parse(&[
            "--gameplay-capture",
            "out.png",
            "--root",
            "game",
            "--gameplay-audio-out",
            "soundtrack.wav",
        ])
        .unwrap();
        assert_eq!(
            audio.gameplay_audio_out,
            Some(PathBuf::from("soundtrack.wav"))
        );
        assert!(parse(&["--gameplay-audio-out", "soundtrack.wav", "--root", "game"]).is_err());
        assert!(parse(&[
            "--gameplay-capture",
            "out.png",
            "--root",
            "game",
            "--gameplay-audio-out",
        ])
        .is_err());
        assert!(parse(&[
            "--gameplay-capture",
            "out.png",
            "--root",
            "game",
            "--gameplay-audio-out",
            "",
        ])
        .is_err());
        let seq = parse(&[
            "--gameplay-capture",
            "out.png",
            "--root",
            "game",
            "--gameplay-ticks",
            "60",
            "--gameplay-sequence-dir",
            "frames",
            "--gameplay-sequence-stride",
            "2",
        ])
        .unwrap();
        assert_eq!(seq.gameplay_sequence_dir, Some(PathBuf::from("frames")));
        assert_eq!(seq.gameplay_sequence_stride, 2);
        assert!(parse(&[
            "--gameplay-capture",
            "out.png",
            "--root",
            "game",
            "--gameplay-sequence-stride",
            "2",
        ])
        .is_err());
        assert!(parse(&[
            "--gameplay-capture",
            "out.png",
            "--root",
            "game",
            "--gameplay-sequence-dir",
            "frames",
            "--gameplay-sequence-stride",
            "0",
        ])
        .is_err());
        assert!(parse(&[
            "--gameplay-capture",
            "out.png",
            "--root",
            "game",
            "--gameplay-ticks",
            "1000",
            "--gameplay-sequence-dir",
            "frames",
            "--gameplay-sequence-stride",
            "1",
        ])
        .is_err());
        assert!(parse(&["--gameplay-capture", "out.png", "--synthetic"]).is_err());
        args.extend(["--probe-refuse-loading-present", "19"]);
        assert_eq!(parse(&args).unwrap().probe_refuse_loading_present, Some(19));
        assert!(parse(&["--probe-refuse-loading-present", "19"]).is_err());
        let mut bad = base.to_vec();
        bad.extend(["--probe-refuse-loading-present", "x"]);
        assert!(parse(&bad).is_err());
    }

    #[test]
    fn probe_rejects_even_explicit_default_valued_presentation_flags() {
        for extra in [
            vec!["--lab"],
            vec!["--synthetic"],
            vec!["--headless"],
            vec!["--frames", "0"],
            vec!["--textures", "maps"],
            vec!["--linear"],
            vec!["--capture", "unused.png"],
            vec!["--model", "model.4ds"],
            vec!["--car-driving"],
            vec!["--car-inspection"],
            vec!["--animation", "animation.5ds"],
            vec!["--skeletal-animation"],
            vec!["--animation-steps", "0"],
            vec!["--sample-animation-ms", "0"],
            vec!["--steer", "0"],
            vec!["--steer-steps", "1"],
            vec!["--audio-capture", "unused.wav"],
        ] {
            let mut args = vec![
                "--mission-load-probe",
                "--root",
                "/synthetic-installation",
                "--mission",
                "MISE01",
            ];
            args.extend(extra);
            assert!(
                parse(&args).is_err(),
                "accepted incompatible flags: {args:?}"
            );
        }
    }

    #[test]
    fn probe_requires_its_inputs_and_does_not_change_existing_window_selection() {
        for args in [
            vec!["--mission-load-probe"],
            vec!["--mission-load-probe", "--root", "/synthetic-installation"],
            vec![
                "--mission-load-probe",
                "--root",
                "/synthetic-installation",
                "--mission",
                "../MISE01",
            ],
            vec![
                "--mission-load-probe",
                "--root",
                "/synthetic-installation",
                "--mission",
                "MISE01",
                "--probe-model-dir",
                "",
            ],
            vec!["--synthetic", "--probe-model-dir", "models"],
        ] {
            assert!(parse(&args).is_err(), "accepted invalid probe: {args:?}");
        }
        if cfg!(feature = "engine-lab") {
            let synthetic = parse(&["--synthetic", "--lab"]).unwrap();
            assert!(synthetic.synthetic && synthetic.lab && !synthetic.mission_load_probe);
        } else {
            assert!(parse(&["--synthetic", "--lab"])
                .err()
                .unwrap()
                .contains("--features engine-lab"));
        }
        let mission = parse(&["--root", "/synthetic-installation", "--mission", "MISE01"]).unwrap();
        assert!(!mission.mission_load_probe);
    }

    #[test]
    fn play_video_and_capture_option_parsing() {
        let direct = parse(&["--play-video", "logo1.avi"]).unwrap();
        assert_eq!(direct.play_video.as_deref(), Some("logo1.avi"));
        assert_eq!(direct.play_video_capture, None);
        assert_eq!(direct.root, None);

        let with_root_and_capture = parse(&[
            "--play-video",
            "logo2",
            "--root",
            "/synthetic-installation",
            "--play-video-capture",
            "logo2.png",
            "--linear",
        ])
        .unwrap();
        assert_eq!(with_root_and_capture.play_video.as_deref(), Some("logo2"));
        assert_eq!(
            with_root_and_capture.root,
            Some(PathBuf::from("/synthetic-installation"))
        );
        assert_eq!(
            with_root_and_capture.play_video_capture,
            Some(PathBuf::from("logo2.png"))
        );
        assert!(with_root_and_capture.linear);

        for invalid in [
            vec!["--play-video"],
            vec!["--play-video", ""],
            vec!["--play-video", "   "],
            vec!["--play-video-capture", "out.png"],
            vec!["--play-video", "logo1", "--play-video-capture"],
            vec!["--play-video", "logo1", "--play-video-capture", ""],
            vec!["--play-video", "logo1", "--mission", "MISE01"],
            vec!["--play-video", "logo1", "--play-mission"],
            vec!["--play-video", "logo1", "--synthetic"],
        ] {
            assert!(
                parse(&invalid).is_err(),
                "expected invalid play-video args: {invalid:?}"
            );
        }
    }
}

mod menu_live_gameplay_state_machine_tests {
    use super::super::*;
    use lhr_engine::{
        mission_load_session::{MissionLoadSession, MissionOwnedCounts, FREERIDE_MISSION},
        native_precision::Pc24PrecisionState,
        session_vehicle_audio_bridge::GameplayAudioBridge,
    };

    struct TestLiveSession {
        mission: String,
        ticks: u64,
        session: MissionLoadSession,
        audio_bridge: GameplayAudioBridge,
    }

    impl TestLiveSession {
        fn open(root: &std::path::Path, launch: &MenuGameplayLaunch) -> Result<Self, String> {
            let installation = lhr_assets::Installation::open(root)
                .map_err(|error| format!("open test installation: {error}"))?;
            let session = MissionLoadSession::new(installation, Pc24PrecisionState::new(false))
                .map_err(|error| format!("create test MissionLoadSession: {error:?}"))?;
            Ok(Self {
                mission: launch.mission_name().to_string(),
                ticks: 0,
                session,
                audio_bridge: GameplayAudioBridge::default(),
            })
        }

        fn shutdown(mut self) -> Result<live_gameplay_host::LiveGameplayShutdownReport, String> {
            let mut audio_output = None;
            let counts = live_gameplay_host::teardown_live_resources(
                &mut self.session,
                &mut self.audio_bridge,
                &mut audio_output,
            )?;
            Ok(live_gameplay_host::LiveGameplayShutdownReport {
                mission: self.mission,
                ticks_executed: self.ticks,
                owned_counts_after_disposal: counts,
                zero_leaks: counts == MissionOwnedCounts::default(),
            })
        }
    }

    #[test]
    fn menu_to_mise01_esc_menu_to_freeride_esc_roundtrip_has_zero_leaks() {
        let root =
            std::env::temp_dir().join(format!("lhr-menu-live-loop-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let mut sm: MenuGameplayStateMachine<TestLiveSession> = MenuGameplayStateMachine::default();
        assert_eq!(sm.phase(), MenuShellPhase::MainMenu);

        // 1. Czech Main Menu -> Nová hra (NewGame) -> live MISE01.
        let to_mise01 = resolve_menu_shell_transition(
            &sm.phase(),
            MenuShellInput::ActivateAction(menu::Action::NewGame),
        );
        assert_eq!(
            to_mise01,
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::NewGameMise01)
        );
        let mise01_cfg = MenuGameplayLaunch::NewGameMise01.build_config(
            root.clone(),
            live_gameplay_host::DEFAULT_WINDOW_VIEWPORT,
            false,
        );
        assert_eq!(mise01_cfg.mission, "MISE01");
        assert!(mise01_cfg.freeride_selection.is_none());
        assert!(mise01_cfg.validate().is_ok());

        sm.launch(MenuGameplayLaunch::NewGameMise01, |launch| {
            TestLiveSession::open(&root, launch)
        })
        .unwrap();
        assert_eq!(
            sm.phase(),
            MenuShellPhase::LiveGameplay {
                mission: "MISE01".into()
            }
        );
        sm.active_mut().unwrap().ticks = 120;

        // Launching a second mission while MISE01 is still active is rejected.
        assert!(sm
            .launch(MenuGameplayLaunch::FreeRide, |launch| {
                TestLiveSession::open(&root, launch)
            })
            .is_err());

        // 2. Esc inside MISE01 -> teardown (0 leaks) -> restore Czech Main Menu.
        let esc_from_mise01 =
            resolve_menu_shell_transition(&sm.phase(), MenuShellInput::GameplayEscape);
        assert_eq!(esc_from_mise01, MenuShellTransition::ReturnToMainMenu);
        let report_mise01 = sm
            .teardown_to_menu(TestLiveSession::shutdown)
            .unwrap()
            .expect("active MISE01 session must produce a teardown report");
        assert_eq!(report_mise01.mission, "MISE01");
        assert_eq!(report_mise01.ticks_executed, 120);
        assert!(report_mise01.zero_leaks);
        assert_eq!(
            report_mise01.owned_counts_after_disposal,
            MissionOwnedCounts::default()
        );
        assert_eq!(sm.phase(), MenuShellPhase::MainMenu);

        // 3. Czech Main Menu -> Volná jízda (click / FreeRide / F / 2) -> live freeride.
        for trigger in [
            MenuShellInput::ActivateAction(menu::Action::FreeRide),
            MenuShellInput::ClickFreeRideButton,
            MenuShellInput::ShortcutKey(KeyCode::KeyF),
            MenuShellInput::ShortcutKey(KeyCode::Digit2),
        ] {
            assert_eq!(
                resolve_menu_shell_transition(&sm.phase(), trigger),
                MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::FreeRide)
            );
        }
        let freeride_cfg =
            MenuGameplayLaunch::FreeRide.build_config(root.clone(), [1280, 720], true);
        assert_eq!(freeride_cfg.mission, FREERIDE_MISSION);
        assert!(freeride_cfg.linear_filtering);
        let sel = freeride_cfg
            .freeride_selection
            .expect("Freeride launch must supply default FreerideState selection");
        assert_eq!(sel.car, 1);
        assert_eq!(sel.location, 1);
        assert!(freeride_cfg.validate().is_ok());

        sm.launch(MenuGameplayLaunch::FreeRide, |launch| {
            TestLiveSession::open(&root, launch)
        })
        .unwrap();
        assert_eq!(
            sm.phase(),
            MenuShellPhase::LiveGameplay {
                mission: FREERIDE_MISSION.into()
            }
        );
        sm.active_mut().unwrap().ticks = 240;

        // 4. Esc inside freeride -> teardown (0 leaks) -> restore Czech Main Menu.
        let esc_from_freeride =
            resolve_menu_shell_transition(&sm.phase(), MenuShellInput::GameplayEscape);
        assert_eq!(esc_from_freeride, MenuShellTransition::ReturnToMainMenu);
        let report_freeride = sm
            .teardown_to_menu(TestLiveSession::shutdown)
            .unwrap()
            .expect("active freeride session must produce a teardown report");
        assert_eq!(report_freeride.mission, FREERIDE_MISSION);
        assert_eq!(report_freeride.ticks_executed, 240);
        assert!(report_freeride.zero_leaks);
        assert_eq!(
            report_freeride.owned_counts_after_disposal,
            MissionOwnedCounts::default()
        );
        assert_eq!(sm.phase(), MenuShellPhase::MainMenu);

        // 5. Czech Main Menu -> Nahrát hru (LoadGame / click / L / 5) -> LoadSavedGame.
        for trigger in [
            MenuShellInput::ActivateAction(menu::Action::LoadGame),
            MenuShellInput::ClickLoadGameButton,
            MenuShellInput::ShortcutKey(KeyCode::KeyL),
            MenuShellInput::ShortcutKey(KeyCode::Digit5),
        ] {
            assert_eq!(
                resolve_menu_shell_transition(&sm.phase(), trigger),
                MenuShellTransition::LoadSavedGame
            );
        }

        // 6. Failed launch keeps the shell cleanly on Main Menu; Esc on Main Menu exits.
        assert!(sm
            .launch(MenuGameplayLaunch::NewGameMise01, |_| Err(
                "simulated boot failure".into()
            ))
            .is_err());
        assert_eq!(sm.phase(), MenuShellPhase::MainMenu);
        assert_eq!(
            resolve_menu_shell_transition(
                &sm.phase(),
                MenuShellInput::ActivateAction(menu::Action::Quit)
            ),
            MenuShellTransition::ExitApp
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &sm.phase(),
                MenuShellInput::ShortcutKey(KeyCode::Escape)
            ),
            MenuShellTransition::ExitApp
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn next_mission_exit_reason_transitions_directly_with_zero_leaks() {
        let root = std::env::temp_dir().join(format!(
            "lhr-next-mission-transition-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let mut sm: MenuGameplayStateMachine<TestLiveSession> = MenuGameplayStateMachine::default();
        sm.launch(MenuGameplayLaunch::NewGameMise01, |launch| {
            TestLiveSession::open(&root, launch)
        })
        .unwrap();
        sm.active_mut().unwrap().ticks = 180;

        // Simulate InteractiveExitReason::NextMission("mise02a-taxi") after MISE01 completion.
        let exit_reason =
            live_gameplay_host::InteractiveExitReason::NextMission("mise02a-taxi".to_string());
        let next_scene = match exit_reason {
            live_gameplay_host::InteractiveExitReason::NextMission(scene) => scene,
            other => panic!("expected NextMission, got {other:?}"),
        };
        let mut observed_launch = None;
        let report = sm
            .transition_to_next_mission(next_scene, TestLiveSession::shutdown, |launch| {
                observed_launch = Some(launch.clone());
                TestLiveSession::open(&root, launch)
            })
            .unwrap()
            .expect("previous MISE01 session must produce zero-leak teardown report");

        assert_eq!(report.mission, "MISE01");
        assert_eq!(report.ticks_executed, 180);
        assert!(report.zero_leaks);
        assert_eq!(
            report.owned_counts_after_disposal,
            MissionOwnedCounts::default()
        );
        assert_eq!(
            observed_launch,
            Some(MenuGameplayLaunch::CustomMission(
                "mise02a-taxi".to_string()
            ))
        );
        assert_eq!(
            sm.phase(),
            MenuShellPhase::LiveGameplay {
                mission: "mise02a-taxi".to_string()
            }
        );

        // Chain seamlessly to Chapter 3 (mise03-morello) and dispose cleanly.
        let report2 = sm
            .transition_to_next_mission(
                "mise03-morello".to_string(),
                TestLiveSession::shutdown,
                |launch| TestLiveSession::open(&root, launch),
            )
            .unwrap()
            .expect("mise02a-taxi teardown report");
        assert_eq!(report2.mission, "mise02a-taxi");
        assert!(report2.zero_leaks);
        assert_eq!(
            sm.phase(),
            MenuShellPhase::LiveGameplay {
                mission: "mise03-morello".to_string()
            }
        );

        let final_report = sm
            .teardown_to_menu(TestLiveSession::shutdown)
            .unwrap()
            .expect("final mise03-morello teardown report");
        assert!(final_report.zero_leaks);
        assert_eq!(sm.phase(), MenuShellPhase::MainMenu);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn freeride_menu_design_rect_hit_test_respects_letterboxed_viewports() {
        let rect = Some([280.0, 220.0, 240.0, 28.0]);
        // In 1280x720, 800x600 scales by 1.2 (960x720) with 160 px horizontal letterbox.
        // Design center (400, 234) maps to physical (160 + 400*1.2, 234*1.2) = (640, 280.8).
        assert!(hit_menu_design_rect(
            rect,
            Some([640.0, 280.8]),
            [1280, 720]
        ));
        assert!(!hit_menu_design_rect(
            rect,
            Some([100.0, 280.8]),
            [1280, 720]
        ));
        assert!(!hit_menu_design_rect(rect, Some([640.0, 280.8]), [0, 720]));
        assert!(!hit_menu_design_rect(
            rect,
            Some([f32::NAN, 280.8]),
            [1280, 720]
        ));
    }

    #[test]
    fn scene_selector_and_freeride_presets_cover_all_verified_scenes() {
        assert_eq!(VERIFIED_SCENES.len(), 80);
        assert_eq!(VERIFIED_SCENES[0].0, "MISE01");
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "TUTORIAL"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "EXTREME"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "championship"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "02NORMANCELA"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "intermezzo4"));
        assert!(VERIFIED_SCENES
            .iter()
            .any(|(id, _)| *id == "mise06-autodrom"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "mise08-hotel"));
        assert!(VERIFIED_SCENES
            .iter()
            .any(|(id, _)| *id == "mise09-krajina"));
        assert!(VERIFIED_SCENES
            .iter()
            .any(|(id, _)| *id == "MISE10-LETISTE"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "MISE11-VILA"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "mise14-parnik"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "mise15-mesto"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "mise17-vezeni"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "mise19-banka"));
        assert!(VERIFIED_SCENES.iter().any(|(id, _)| *id == "MISE20-GALERY"));
        let unique: std::collections::HashSet<String> = VERIFIED_SCENES
            .iter()
            .map(|(id, _)| id.to_ascii_lowercase())
            .collect();
        assert_eq!(
            unique.len(),
            80,
            "all 80 verified scene/mode IDs must be unique"
        );
        for (scene_id, _) in VERIFIED_SCENES {
            let launch = MenuGameplayLaunch::CustomMission((*scene_id).to_string());
            let cfg = launch.build_config(PathBuf::from("game"), [1280, 720], false);
            assert!(
                cfg.validate().is_ok(),
                "verified scene '{scene_id}' must pass config validation"
            );
            if *scene_id == "championship" {
                assert_eq!(cfg.mission, "mise06-autodrom");
                assert!(cfg.championship_mode);
            }
        }

        // Scene selector toggle, navigation wrap, launch, and Esc close.
        let mut open = false;
        let mut idx = 0usize;
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::KeyA),
            SceneSelectorKeyOutcome::Ignored
        );
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::KeyS),
            SceneSelectorKeyOutcome::RefreshOverlay
        );
        assert!(open);
        assert_eq!(idx, 0);

        // ArrowUp wraps 0 -> last ("championship").
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::ArrowUp),
            SceneSelectorKeyOutcome::RefreshOverlay
        );
        assert_eq!(idx, VERIFIED_SCENES.len() - 1);
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::Enter),
            SceneSelectorKeyOutcome::Launch(MenuGameplayLaunch::RacingChampionship)
        );
        assert!(!open);
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::KeyS),
            SceneSelectorKeyOutcome::RefreshOverlay
        );

        // ArrowDown wraps back to 0 ("MISE01"), then 1 ("00menu").
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::ArrowDown),
            SceneSelectorKeyOutcome::RefreshOverlay
        );
        assert_eq!(idx, 0);
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::ArrowDown),
            SceneSelectorKeyOutcome::RefreshOverlay
        );
        assert_eq!(idx, 1);

        let overlay = build_scene_selector_overlay(idx);
        assert_eq!(overlay.title, "Výběr scény / mise");
        assert_eq!(overlay.items.len(), 80);
        assert_eq!(overlay.selected_index, 1);

        // Verify Tutorial, Freeride Extreme, Racing Championship, Intro, and Carcyclopedia Main Menu actions.
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::MainMenu,
                MenuShellInput::ActivateAction(menu::Action::Racing)
            ),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::RacingChampionship)
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::MainMenu,
                MenuShellInput::ShortcutKey(KeyCode::KeyG)
            ),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::RacingChampionship)
        );
        let champ_cfg = MenuGameplayLaunch::RacingChampionship.build_config(
            PathBuf::from("game"),
            [1280, 720],
            false,
        );
        assert_eq!(champ_cfg.mission, "mise06-autodrom");
        assert!(champ_cfg.championship_mode);
        assert!(champ_cfg.validate().is_ok());
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::MainMenu,
                MenuShellInput::ActivateAction(menu::Action::Tutorial)
            ),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "TUTORIAL".into()
            ))
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::MainMenu,
                MenuShellInput::ShortcutKey(KeyCode::KeyT)
            ),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "TUTORIAL".into()
            ))
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::MainMenu,
                MenuShellInput::ActivateAction(menu::Action::Extreme)
            ),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "EXTREME".into()
            ))
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::MainMenu,
                MenuShellInput::ShortcutKey(KeyCode::KeyX)
            ),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "EXTREME".into()
            ))
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::MainMenu,
                MenuShellInput::ActivateAction(menu::Action::Intro)
            ),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "intro".into()
            ))
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::MainMenu,
                MenuShellInput::ActivateAction(menu::Action::Carcyclopedia)
            ),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "autosalon".into()
            ))
        );

        // Enter launches CustomMission("00menu") and closes selector.
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::Enter),
            SceneSelectorKeyOutcome::Launch(MenuGameplayLaunch::CustomMission("00menu".into()))
        );
        assert!(!open);

        // Digit3 opens, Esc closes.
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::Digit3),
            SceneSelectorKeyOutcome::RefreshOverlay
        );
        assert!(open);
        assert_eq!(
            handle_scene_selector_key(&mut open, &mut idx, KeyCode::Escape),
            SceneSelectorKeyOutcome::RefreshOverlay
        );
        assert!(!open);

        // Freeride preset cycling covers all 5 presets and wraps cleanly.
        assert_eq!(FREERIDE_PRESETS.len(), 5);
        let mut preset_idx = 0usize;
        assert_eq!(
            MenuGameplayLaunch::FreeRide
                .resolved_with_freeride_preset(preset_idx)
                .mission_name(),
            "freeride"
        );
        let expected_presets = [
            "freeridenoc",
            "freeitaly",
            "freekrajina",
            "freekrajinanoc",
            "freeride",
        ];
        for expected in expected_presets {
            let (id, _label) = cycle_freeride_preset(&mut preset_idx);
            assert_eq!(id, expected);
            assert_eq!(
                MenuGameplayLaunch::FreeRide
                    .resolved_with_freeride_preset(preset_idx)
                    .mission_name(),
                expected
            );
        }
    }

    #[test]
    fn options_menu_key_navigation_toggle_and_close() {
        use lhr_engine::game_options::{
            BindableAction, OPTIONS_MENU_EXTENDED_ITEM_COUNT, OPTIONS_ROW_BACK,
            OPTIONS_ROW_CONTROLS_SUBMENU,
        };
        use live_gameplay_host::shared_bridge::{
            handle_options_modal_mouse, OptionsModalState, CONTROLS_ROW_BACK,
            CONTROLS_ROW_RESET_DEFAULTS,
        };

        // Main Menu triggers for Nastavení (Options).
        for trigger in [
            MenuShellInput::ActivateAction(menu::Action::Options),
            MenuShellInput::ClickOptionsButton,
            MenuShellInput::ShortcutKey(KeyCode::KeyO),
            MenuShellInput::ShortcutKey(KeyCode::Digit6),
        ] {
            assert_eq!(
                resolve_menu_shell_transition(&MenuShellPhase::MainMenu, trigger),
                MenuShellTransition::OpenOptions
            );
        }

        let mut state = OptionsModalState::default();
        let mut options = lhr_engine::game_options::GameOptions::default();

        // Ignored while closed unless KeyO / Digit6.
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::KeyA, false),
            OptionsMenuKeyOutcome::Ignored
        );
        assert!(!state.open);

        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::KeyO, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(state.open);
        assert_eq!(state.selected_index, 0);

        // ArrowRight increments music_volume (0.75 -> 0.85), ArrowLeft decrements back.
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::ArrowRight, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!((options.music_volume - 0.85).abs() < 1e-6);
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::ArrowLeft, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!((options.music_volume - 0.75).abs() < 1e-6);

        // ArrowDown twice selects row 2 (speedometer_mph), Enter toggles KM/H -> MPH without closing.
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::ArrowDown, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::ArrowDown, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(state.selected_index, 2);
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(state.open);
        assert!(options.speedometer_mph);

        let overlay = build_options_menu_overlay(&options, &state);
        assert_eq!(overlay.title, "NASTAVENÍ");
        assert_eq!(overlay.items.len(), options.menu_items_extended().len());
        assert_eq!(overlay.items.len(), OPTIONS_MENU_EXTENDED_ITEM_COUNT);
        assert_eq!(overlay.items.len(), 19);
        assert_eq!(overlay.selected_index, 2);
        assert_eq!(overlay.items[2], "Jednotky rychlosti: MPH");
        assert_eq!(
            overlay.items[OPTIONS_ROW_CONTROLS_SUBMENU],
            "Nastavení kláves..."
        );
        assert_eq!(overlay.items[OPTIONS_ROW_BACK], "Zpět");

        // Toggle row 11 (sun_shadows) and row 12 (planar_reflections) via KeyD / Enter.
        state.selected_index = 11;
        let shadows_before = options.sun_shadows;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::KeyD, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(options.sun_shadows, !shadows_before);
        assert!(state.open);
        state.selected_index = 12;
        let refl_before = options.planar_reflections;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(options.planar_reflections, !refl_before);
        assert!(state.open);

        // Adjust rows 13..=16 (display_mode, resolution_preset, vsync, key_bindings).
        state.selected_index = 13;
        let mode_before = options.display_mode;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::ArrowRight, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_ne!(options.display_mode, mode_before);
        state.selected_index = 14;
        let res_before = options.resolution_preset;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::ArrowRight, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_ne!(options.resolution_preset, res_before);
        state.selected_index = 15;
        let vsync_before = options.vsync;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(options.vsync, !vsync_before);
        state.selected_index = 16;
        let preset_before = options.key_bindings.preset_label();
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::ArrowRight, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_ne!(options.key_bindings.preset_label(), preset_before);

        // Row 17 ("Nastavení kláves...") opens Controls sub-screen for interactive rebind.
        state.selected_index = OPTIONS_ROW_CONTROLS_SUBMENU;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(state.controls_open && state.open);

        // Enter on row 0 -> press KeyQ -> saved; then bind Reload -> MouseMiddle -> saved.
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(state.is_capturing());
        // Pressing Digit6 / KeyO while capturing must NOT close Options.
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::KeyQ, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MoveForward),
            "KeyQ"
        );

        state.controls_selected_index = BindableAction::ALL
            .iter()
            .position(|&a| a == BindableAction::Reload)
            .expect("Reload action index");
        handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false);
        assert_eq!(
            handle_options_modal_mouse(&mut state, &mut options, MouseButton::Middle),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(
            options.key_bindings.key_for(BindableAction::Reload),
            "MouseMiddle"
        );

        // Reset defaults row 19 -> restores WASD defaults, then Back row 20 returns to root.
        state.controls_selected_index = CONTROLS_ROW_RESET_DEFAULTS;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MoveForward),
            "KeyW"
        );
        state.controls_selected_index = CONTROLS_ROW_BACK;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(!state.controls_open && state.open);

        // Wrap ArrowUp from 0 -> 18 ("Zpět"), then Enter closes modal.
        state.selected_index = 0;
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::ArrowUp, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(state.selected_index, OPTIONS_ROW_BACK);
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!state.open);

        // Reopen with Digit6 and close with Escape.
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Digit6, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(state.open);
        assert_eq!(
            handle_options_menu_key(&mut state, &mut options, KeyCode::Escape, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!state.open);
    }

    #[test]
    fn teardown_leak_tracker_flags_nonzero_leaks_and_resets_after_clean_teardown() {
        let mut tracker = TeardownLeakTracker::default();
        let clean = live_gameplay_host::LiveGameplayShutdownReport {
            mission: "MISE01".to_string(),
            ticks_executed: 120,
            owned_counts_after_disposal: Default::default(),
            zero_leaks: true,
        };
        assert!(!tracker.record_report("return_to_main_menu", &clean));
        assert!(!tracker.last_teardown_leaked);
        assert_eq!(tracker.teardown_leak_count, 0);

        let leaked = live_gameplay_host::LiveGameplayShutdownReport {
            mission: "freeride".to_string(),
            ticks_executed: 45,
            owned_counts_after_disposal: Default::default(),
            zero_leaks: false,
        };
        assert!(tracker.record_report("restart", &leaked));
        assert!(tracker.last_teardown_leaked);
        assert_eq!(tracker.teardown_leak_count, 1);

        tracker.record_error("exit", "simulated leak error");
        assert!(tracker.last_teardown_leaked);
        assert_eq!(tracker.teardown_leak_count, 2);

        assert!(!tracker.record_report("next_mission", &clean));
        assert!(!tracker.last_teardown_leaked);
        assert_eq!(tracker.teardown_leak_count, 2);
    }

    #[test]
    fn credits_loading_scrolling_profile_selector_and_native_sav_roundtrip() {
        use lhr_engine::load_save_ui::{
            CREDIT_ENTRY_BYTES, CREDIT_HEADING, CREDIT_TITLE_BESIDE, PROFILE_MAGIC, PROFILE_VERSION,
        };

        // 1. Main Menu transitions for Credits (Action::Credits / Click / C / 9) and Profile (Action::Profile / Click / P / 0).
        for trigger in [
            MenuShellInput::ActivateAction(menu::Action::Credits),
            MenuShellInput::ClickCreditsButton,
            MenuShellInput::ShortcutKey(KeyCode::KeyC),
            MenuShellInput::ShortcutKey(KeyCode::Digit9),
        ] {
            assert_eq!(
                resolve_menu_shell_transition(&MenuShellPhase::MainMenu, trigger),
                MenuShellTransition::OpenCredits
            );
        }
        for trigger in [
            MenuShellInput::ActivateAction(menu::Action::Profile),
            MenuShellInput::ClickProfileButton,
            MenuShellInput::ShortcutKey(KeyCode::KeyP),
            MenuShellInput::ShortcutKey(KeyCode::Digit0),
        ] {
            assert_eq!(
                resolve_menu_shell_transition(&MenuShellPhase::MainMenu, trigger),
                MenuShellTransition::OpenProfileSelect
            );
        }
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::Credits,
                MenuShellInput::ShortcutKey(KeyCode::Escape)
            ),
            MenuShellTransition::ReturnToMainMenu
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::Credits,
                MenuShellInput::ShortcutKey(KeyCode::Enter)
            ),
            MenuShellTransition::ReturnToMainMenu
        );
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::ProfileSelect,
                MenuShellInput::ShortcutKey(KeyCode::Escape)
            ),
            MenuShellTransition::ReturnToMainMenu
        );

        // 2. Credits binary table parsing via `parse_credits` + auto/manual scrolling.
        let mut raw_credits = vec![0u8; CREDIT_ENTRY_BYTES * 3];
        let write_entry = |buf: &mut [u8], idx: usize, kind: u32, text: &[u8], text2: &[u8]| {
            let base = idx * CREDIT_ENTRY_BYTES;
            buf[base..base + 4].copy_from_slice(&kind.to_le_bytes());
            buf[base + 0x0c..base + 0x0c + text.len()].copy_from_slice(text);
            buf[base + 0x4c..base + 0x4c + text2.len()].copy_from_slice(text2);
        };
        write_entry(
            &mut raw_credits,
            0,
            CREDIT_HEADING,
            b"ILLUSION SOFTWORKS",
            b"",
        );
        write_entry(
            &mut raw_credits,
            1,
            CREDIT_TITLE_BESIDE,
            b"Daniel Vavra",
            b"",
        );
        write_entry(
            &mut raw_credits,
            2,
            CREDIT_TITLE_BESIDE,
            b"Petr Vochozka",
            b"",
        );

        let mut credits = CreditsScreenState::from_raw_bytes(&raw_credits, None);
        assert_eq!(credits.lines.len(), 3);
        assert_eq!(credits.lines[0].y, 600.0);
        assert_eq!(credits.lines[1].y, 660.0);
        assert_eq!(credits.lines[2].y, 685.0);

        let initial_scroll = credits.scroll_y;
        credits.advance(1.0);
        assert!(credits.scroll_y > initial_scroll);
        assert_eq!(
            handle_credits_key(&mut credits, KeyCode::ArrowDown),
            CreditsKeyOutcome::Stay
        );
        let after_down = credits.scroll_y;
        assert_eq!(
            handle_credits_key(&mut credits, KeyCode::ArrowUp),
            CreditsKeyOutcome::Stay
        );
        assert!(credits.scroll_y < after_down);
        assert_eq!(
            handle_credits_key(&mut credits, KeyCode::Escape),
            CreditsKeyOutcome::CloseToMainMenu
        );
        let overlay = credits.to_overlay();
        assert_eq!(overlay.header, "AUTOŘI — MAFIA");
        assert_eq!(overlay.lines.len(), 3);

        // 3. Native encrypted `savegame/mafiaNNN.sav` binary round-trip + ProfileSelectState.
        let tmp_dir = std::env::temp_dir().join(format!(
            "lhr-native-profile-sav-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let sav_path = write_native_profile_sav(&tmp_dir, 0, "Tommy").unwrap();
        assert!(sav_path.exists());
        let raw_bytes = std::fs::read(&sav_path).unwrap();
        // Verify payload is actually encrypted (plain "Tommy" must not appear verbatim).
        assert!(!raw_bytes.windows(5).any(|w| w == b"Tommy"));

        let decoded = read_native_profile_sav(&tmp_dir, 0).expect("decrypt mafia000.sav");
        assert_eq!(decoded.magic, PROFILE_MAGIC);
        assert_eq!(decoded.version, PROFILE_VERSION);
        assert_eq!(decoded.number, 0);
        assert_eq!(decoded.name_str(), "Tommy");

        let mut selector = ProfileSelectState::open(&tmp_dir, None);
        assert!(selector.profiles.iter().any(|(_, n)| n == "Tommy"));
        assert!(selector.profiles.iter().any(|(_, n)| n == "Salieri"));
        assert!(selector.profiles.iter().any(|(_, n)| n == "Paulie"));

        // Move down to Salieri and press Enter -> persists `mafia001.sav` and returns Selected.
        assert_eq!(
            handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::ArrowDown),
            ProfileSelectKeyOutcome::RefreshOverlay
        );
        match handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Enter) {
            ProfileSelectKeyOutcome::Selected { number, name } => {
                assert_eq!(name, "Salieri");
                let persisted = read_native_profile_sav(&tmp_dir, number)
                    .expect("Salieri mafiaNNN.sav must round-trip");
                assert_eq!(persisted.name_str(), "Salieri");
            }
            other => panic!("expected Selected for Salieri, got {other:?}"),
        }

        // Select the "Nový profil..." row: first Enter enters text-input mode,
        // second Enter with blank buffer confirms default "Mafián N".
        selector.selected_index = selector.profiles.len();
        assert_eq!(
            handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Enter),
            ProfileSelectKeyOutcome::RefreshOverlay
        );
        assert!(selector.is_editing_name());
        assert_eq!(
            handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Enter),
            ProfileSelectKeyOutcome::RefreshOverlay
        );
        assert!(!selector.is_editing_name());
        assert_eq!(selector.profiles.len(), 4);
        assert!(discover_native_profiles(&tmp_dir).len() >= 3);
        assert_eq!(
            live_gameplay_host::load_active_profile(&tmp_dir),
            Some((
                selector.active_profile_number,
                selector.active_profile_name.clone()
            ))
        );

        // Creating profiles past MAX_PROFILES (32) must be cleanly rejected.
        while selector.profiles.len() < lhr_engine::load_save_ui::MAX_PROFILES {
            selector.create_new_profile(&tmp_dir).unwrap();
        }
        assert_eq!(
            selector.profiles.len(),
            lhr_engine::load_save_ui::MAX_PROFILES
        );
        assert!(selector.create_new_profile(&tmp_dir).is_err());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn profile_select_custom_czech_name_rename_and_safe_deletion_state_machine() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "lhr-profile-create-rename-delete-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let _ = write_native_profile_sav(&tmp_dir, 0, "Tommy").unwrap();
        let _ = live_gameplay_host::save_active_profile(&tmp_dir, 0, "Tommy").unwrap();

        let mut selector = ProfileSelectState::open(&tmp_dir, None);
        assert_eq!(selector.profiles.len(), 3);

        // Press 'N' -> enters text-input mode, type custom Czech name with Backspace edit, Esc cancels.
        assert_eq!(
            handle_profile_select_key_input(&mut selector, &tmp_dir, KeyCode::KeyN, Some("n")),
            ProfileSelectKeyOutcome::RefreshOverlay
        );
        assert!(selector.is_editing_name());
        let _ =
            handle_profile_select_key_input(&mut selector, &tmp_dir, KeyCode::KeyT, Some("Tomáš!"));
        let _ = handle_profile_select_key_input(&mut selector, &tmp_dir, KeyCode::Backspace, None);
        let _ = handle_profile_select_key_input(&mut selector, &tmp_dir, KeyCode::Escape, None);
        assert!(!selector.is_editing_name());
        assert_eq!(selector.profiles.len(), 3);

        // Enter create mode via 'N', type "Lukáš Říha", edit with Backspace + retype, Enter confirms.
        let _ = handle_profile_select_key_input(&mut selector, &tmp_dir, KeyCode::KeyN, Some("n"));
        assert!(selector.is_editing_name());
        let _ = handle_profile_select_key_input(
            &mut selector,
            &tmp_dir,
            KeyCode::KeyL,
            Some("Lukáš Říhx"),
        );
        let _ = handle_profile_select_key_input(&mut selector, &tmp_dir, KeyCode::Backspace, None);
        let _ = handle_profile_select_key_input(&mut selector, &tmp_dir, KeyCode::KeyA, Some("a"));
        let edit_overlay = selector.to_overlay();
        assert!(edit_overlay.items[0].contains("Lukáš Říha"));
        let _ = handle_profile_select_key_input(&mut selector, &tmp_dir, KeyCode::Enter, None);
        assert!(!selector.is_editing_name());
        assert_eq!(selector.profiles.len(), 4);
        let (created_num, created_name) = selector.profiles.last().cloned().unwrap();
        assert_eq!(created_name, "Lukáš Říha");
        let decoded = read_native_profile_sav(&tmp_dir, created_num).expect("created .sav");
        assert_eq!(decoded.name_str(), "Lukáš Říha");

        // Create another profile with blank input -> defaults to "Mafián N".
        selector.selected_index = selector.profiles.len(); // "Nový profil..."
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Enter);
        assert!(selector.is_editing_name());
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Enter);
        assert!(!selector.is_editing_name());
        assert_eq!(selector.profiles.len(), 5);
        assert!(selector.profiles[4].1.starts_with("Mafián "));

        // Rename the newly created default profile via F2.
        let rename_num = selector.profiles[4].0;
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::F2);
        assert!(selector.is_editing_name());
        for _ in 0..24 {
            let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Backspace);
        }
        let _ = handle_profile_select_key_input(
            &mut selector,
            &tmp_dir,
            KeyCode::KeyV,
            Some("Vincenzo"),
        );
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Enter);
        assert!(!selector.is_editing_name());
        assert_eq!(selector.profiles[4].1, "Vincenzo");
        let decoded_renamed = read_native_profile_sav(&tmp_dir, rename_num).expect("renamed .sav");
        assert_eq!(decoded_renamed.name_str(), "Vincenzo");

        // Attach a dummy binary save slot + .lhrsave mirror + legacy profile.txt to profile 4,
        // then delete it with Delete and verify all associated files are safely cleaned up.
        let slot0 = lhr_engine::binary_savegame::binary_slot_path(&tmp_dir, rename_num, 0).unwrap();
        std::fs::create_dir_all(slot0.parent().unwrap()).unwrap();
        std::fs::write(&slot0, b"slot0").unwrap();
        let mirror0 = slot0.with_added_extension("lhrsave");
        std::fs::write(&mirror0, b"mirror0").unwrap();
        let legacy_profile_txt = tmp_dir.join("profile.txt");
        std::fs::write(&legacy_profile_txt, format!("{rename_num}\nVincenzo\n")).unwrap();
        let sav_path =
            lhr_engine::binary_savegame::binary_profile_path(&tmp_dir, rename_num).unwrap();
        assert!(sav_path.exists());

        // Two-step deletion confirmation:
        // 1) First Delete arms confirmation prompt without deleting any files.
        selector.selected_index = 4;
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Delete);
        assert_eq!(selector.confirm_delete, Some(4));
        assert_eq!(selector.profiles.len(), 5);
        assert!(sav_path.exists());
        assert!(slot0.exists());
        let confirm_overlay = selector.to_overlay();
        assert_eq!(
            confirm_overlay.footer_hint,
            "Opravdu smazat profil 'Vincenzo'? [Enter/Y = Ano, Esc = Ne]"
        );

        // 2) Esc cancels without deleting profile or files.
        assert_eq!(
            handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Escape),
            ProfileSelectKeyOutcome::RefreshOverlay
        );
        assert_eq!(selector.confirm_delete, None);
        assert_eq!(selector.profiles.len(), 5);
        assert!(sav_path.exists());
        assert!(slot0.exists());

        // 3) Navigation (ArrowUp) also cancels pending confirmation cleanly.
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Delete);
        assert_eq!(selector.confirm_delete, Some(4));
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::ArrowUp);
        assert_eq!(selector.confirm_delete, None);
        assert_eq!(selector.selected_index, 3);
        assert_eq!(selector.profiles.len(), 5);

        // 4) Re-select Vincenzo, press Delete then confirm with KeyY -> deletes profile + files.
        selector.selected_index = 4;
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Delete);
        assert_eq!(selector.confirm_delete, Some(4));
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::KeyY);
        assert_eq!(selector.confirm_delete, None);
        assert_eq!(selector.profiles.len(), 4);
        assert!(!sav_path.exists());
        assert!(!slot0.exists());
        assert!(!mirror0.exists());
        assert!(!legacy_profile_txt.exists());

        // Verify safe deletion order: if a slot file cannot be removed (e.g. a directory
        // occupies its path), delete_native_profile_files fails BEFORE removing mafiaNNN.sav.
        let guard_num = selector.profiles[3].0;
        let guard_sav =
            lhr_engine::binary_savegame::binary_profile_path(&tmp_dir, guard_num).unwrap();
        assert!(guard_sav.exists());
        let blocking_slot =
            lhr_engine::binary_savegame::binary_slot_path(&tmp_dir, guard_num, 0).unwrap();
        let blocking_mirror = blocking_slot.with_added_extension("lhrsave");
        std::fs::create_dir_all(&blocking_mirror).unwrap();
        assert!(delete_native_profile_files(&tmp_dir, guard_num).is_err());
        assert!(
            guard_sav.exists(),
            "mafiaNNN.sav must remain intact if slot/mirror cleanup fails"
        );
        std::fs::remove_dir(&blocking_mirror).unwrap();

        // Delete down to the last remaining profile using Enter confirmation, then verify
        // deleting the last profile is refused immediately without arming confirmation.
        while selector.profiles.len() > 1 {
            selector.selected_index = selector.profiles.len() - 1;
            let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Delete);
            assert_eq!(selector.confirm_delete, Some(selector.selected_index));
            let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Enter);
            assert_eq!(selector.confirm_delete, None);
        }
        assert_eq!(selector.profiles.len(), 1);
        selector.selected_index = 0;
        let last_profile = selector.profiles[0].clone();
        let _ = handle_profile_select_key(&mut selector, &tmp_dir, KeyCode::Delete);
        assert_eq!(selector.confirm_delete, None);
        assert_eq!(selector.profiles.len(), 1);
        assert_eq!(selector.profiles[0], last_profile);
        let refused_overlay = selector.to_overlay();
        assert!(
            refused_overlay
                .footer_hint
                .contains("Poslední profil nelze smazat"),
            "expected Czech refusal status note, got: {}",
            refused_overlay.footer_hint
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn menu_camera_target_for_selection_produces_distinct_finite_poses() {
        let base_eye = [1.5, 1.65, -2.4];
        let base_dir = [0.0, -0.05, 1.0];

        let mut poses = Vec::new();
        for idx in 0..8 {
            let (eye, dir) = menu_camera_target_for_selection(base_eye, base_dir, idx, 0.0);
            assert!(
                eye.iter().all(|v| v.is_finite()),
                "eye non-finite for idx {idx}"
            );
            assert!(
                dir.iter().all(|v| v.is_finite()),
                "dir non-finite for idx {idx}"
            );
            let dir_len = Vec3::from_array(dir).length();
            assert!(
                (dir_len - 1.0).abs() < 1e-4,
                "dir must be unit-length for idx {idx}, got {dir_len}"
            );
            poses.push((eye, dir));
        }

        // Verify different menu indices produce distinct framing poses.
        for i in 0..poses.len() {
            for j in (i + 1)..poses.len() {
                let eye_diff =
                    (Vec3::from_array(poses[i].0) - Vec3::from_array(poses[j].0)).length();
                let dir_diff =
                    (Vec3::from_array(poses[i].1) - Vec3::from_array(poses[j].1)).length();
                assert!(
                    eye_diff > 1e-3 || dir_diff > 1e-3,
                    "menu indices {i} and {j} produced identical camera poses"
                );
            }
        }

        // Subtle ambient breathing moves the camera smoothly over time.
        let (eye_t0, dir_t0) = menu_camera_target_for_selection(base_eye, base_dir, 0, 0.0);
        let (eye_t1, dir_t1) = menu_camera_target_for_selection(base_eye, base_dir, 0, 3.5);
        assert!(
            (Vec3::from_array(eye_t1) - Vec3::from_array(eye_t0)).length() > 1e-4
                || (Vec3::from_array(dir_t1) - Vec3::from_array(dir_t0)).length() > 1e-4,
            "ambient breathing should subtly animate the camera over time"
        );

        // NaN / Infinity elapsed time and non-finite inputs must remain finite.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (eye, dir) = menu_camera_target_for_selection(base_eye, base_dir, 2, bad_t);
            assert!(eye.iter().all(|v| v.is_finite()));
            assert!(dir.iter().all(|v| v.is_finite()));
            assert!((Vec3::from_array(dir).length() - 1.0).abs() < 1e-4);
        }
        let (eye_bad, dir_bad) = menu_camera_target_for_selection(
            [f32::NAN, 0.0, f32::INFINITY],
            [0.0, 0.0, 0.0],
            3,
            f32::NAN,
        );
        assert!(eye_bad.iter().all(|v| v.is_finite()));
        assert!(dir_bad.iter().all(|v| v.is_finite()));
        assert!((Vec3::from_array(dir_bad).length() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn play_intro_logos_cli_and_fmv_menu_shell_transitions() {
        let menu_with_logos = parse_options(
            ["--root", "/synthetic-installation", "--play-intro-logos"]
                .into_iter()
                .map(str::to_string),
        )
        .unwrap();
        assert!(menu_with_logos.play_intro_logos);
        assert_eq!(
            menu_with_logos.root,
            Some(PathBuf::from("/synthetic-installation"))
        );

        for invalid in [
            vec!["--play-intro-logos"],
            vec!["--synthetic", "--play-intro-logos"],
            vec![
                "--root",
                "/synthetic-installation",
                "--mission",
                "MISE01",
                "--play-intro-logos",
            ],
            vec![
                "--root",
                "/synthetic-installation",
                "--headless",
                "--capture",
                "out.png",
                "--play-intro-logos",
            ],
        ] {
            assert!(
                parse_options(invalid.iter().map(|s| (*s).to_string())).is_err(),
                "expected invalid --play-intro-logos args: {invalid:?}"
            );
        }

        let phase = MenuShellPhase::PlayingFmv {
            video: "logo1".to_string(),
        };
        for skip_input in [
            MenuShellInput::ShortcutKey(KeyCode::Escape),
            MenuShellInput::ShortcutKey(KeyCode::Space),
            MenuShellInput::ShortcutKey(KeyCode::Enter),
            MenuShellInput::ShortcutKey(KeyCode::NumpadEnter),
            MenuShellInput::FmvMouseClick,
        ] {
            assert_eq!(
                resolve_menu_shell_transition(&phase, skip_input),
                MenuShellTransition::ReturnToMainMenu
            );
        }
        assert_eq!(
            resolve_menu_shell_transition(&phase, MenuShellInput::ShortcutKey(KeyCode::Digit1)),
            MenuShellTransition::NoOp
        );
    }

    #[test]
    fn m60c_main_menu_load_game_browser_navigation_delete_and_load_transitions() {
        use lhr_engine::binary_savegame::{
            BinaryDoorState, BinarySaveSnapshot, BinaryVmProgramFullState, BinaryWorldActorState,
        };
        use lhr_engine::save_profile::{
            save_binary_slot, AUTOSAVE_SLOT_INDEX, MANUAL_SAVE_SLOT_COUNT,
        };

        let dir =
            std::env::temp_dir().join(format!("lhr-m60c-main-load-browser-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let make_vm_save = |mission: &str, hp: i32, cash: i32| {
            let mut snap = BinarySaveSnapshot {
                mission_name: mission.to_string(),
                cash_usd: cash,
                ..Default::default()
            };
            snap.player.health = hp;
            snap.player.max_health = 100;
            snap.extensions
                .vm_programs_full
                .push(BinaryVmProgramFullState {
                    kind: 2,
                    owner_name: "main_vm".to_string(),
                    owner_id: 0,
                    pc: 11,
                    ai_priority: 50,
                    ..Default::default()
                });
            snap.extensions.world_state = Some(BinaryWorldActorState {
                doors: vec![BinaryDoorState {
                    frame_name: "salieri_door".to_string(),
                    open: true,
                    locked: false,
                    usable: true,
                    angle: 1.0,
                }],
                ..Default::default()
            });
            snap
        };

        let auto_snap = make_vm_save("MISE01", 95, 200);
        let slot2_snap = make_vm_save("mise04-mesto", 72, 850);
        save_binary_slot(&dir, 0, AUTOSAVE_SLOT_INDEX, &auto_snap).unwrap();
        save_binary_slot(&dir, 0, 2, &slot2_snap).unwrap();

        // Escape from MenuShellPhase::LoadGameBrowser returns to MainMenu.
        assert_eq!(
            resolve_menu_shell_transition(
                &MenuShellPhase::LoadGameBrowser,
                MenuShellInput::ShortcutKey(KeyCode::Escape)
            ),
            MenuShellTransition::ReturnToMainMenu
        );

        let mut browser = LoadGameBrowserState::open(&dir, 0, "Tommy".to_string());
        assert_eq!(browser.slots.len(), (MANUAL_SAVE_SLOT_COUNT as usize) + 1);
        assert_eq!(browser.selected_index, 0); // first occupied slot = Autosave (slot 0)
        let overlay = browser.to_overlay();
        assert_eq!(overlay.items.len(), (MANUAL_SAVE_SLOT_COUNT as usize) + 2);
        assert!(overlay.items[0].contains("Autosave"));
        assert!(overlay.items[0].contains("MISE01"));
        assert!(overlay.items[1].contains("Prázdný"));
        assert!(overlay.items[2].contains("mise04-mesto"));
        assert!(overlay.items[2].contains("$850"));
        assert_eq!(overlay.items.last().map(String::as_str), Some("Zpět"));

        // ArrowDown -> Slot 1 (empty); Enter stays in browser with empty-slot status.
        assert_eq!(
            handle_load_game_browser_key(&mut browser, &dir, KeyCode::ArrowDown),
            LoadGameBrowserKeyOutcome::RefreshOverlay
        );
        assert_eq!(browser.selected_index, 1);
        assert_eq!(
            handle_load_game_browser_key(&mut browser, &dir, KeyCode::Enter),
            LoadGameBrowserKeyOutcome::RefreshOverlay
        );
        assert_eq!(
            browser.status_message.as_deref(),
            Some("Vybraná pozice je prázdná")
        );

        // KeyS -> Slot 2 (occupied); Enter loads full VMS2+WRL1 snapshot!
        assert_eq!(
            handle_load_game_browser_key(&mut browser, &dir, KeyCode::KeyS),
            LoadGameBrowserKeyOutcome::RefreshOverlay
        );
        assert_eq!(browser.selected_index, 2);
        assert_eq!(
            handle_load_game_browser_key(&mut browser, &dir, KeyCode::Enter),
            LoadGameBrowserKeyOutcome::LoadSnapshot {
                slot_index: 2,
                snapshot: Box::new(slot2_snap),
            }
        );

        // Navigate back up to Autosave (slot 0) and press Delete -> removes slot 0 from disk!
        handle_load_game_browser_key(&mut browser, &dir, KeyCode::ArrowUp);
        handle_load_game_browser_key(&mut browser, &dir, KeyCode::KeyW);
        assert_eq!(browser.selected_index, 0);
        assert_eq!(
            handle_load_game_browser_key(&mut browser, &dir, KeyCode::Delete),
            LoadGameBrowserKeyOutcome::RefreshOverlay
        );
        assert!(!browser.slots[0].occupied);
        assert!(browser.slots[0].display_label.contains("Prázdný"));

        // ArrowUp wraps to "Zpět"; Enter closes to Main Menu.
        handle_load_game_browser_key(&mut browser, &dir, KeyCode::ArrowUp);
        assert_eq!(browser.selected_index, browser.slots.len());
        assert_eq!(
            handle_load_game_browser_key(&mut browser, &dir, KeyCode::Enter),
            LoadGameBrowserKeyOutcome::CloseToMainMenu
        );
        assert_eq!(
            handle_load_game_browser_key(&mut browser, &dir, KeyCode::Escape),
            LoadGameBrowserKeyOutcome::CloseToMainMenu
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
