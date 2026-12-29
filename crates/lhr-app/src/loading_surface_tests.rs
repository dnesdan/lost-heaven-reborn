use super::LoadingSwapchain;
use lhr_render::{Renderer, Scene};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::windows::EventLoopBuilderExtWindows;
use winit::window::{Window, WindowId};

pub(crate) fn with_swapchain(
    test: impl FnOnce(&Window, &LoadingSwapchain<'_>, &Renderer, &wgpu::SurfaceConfiguration),
) {
    struct App<Test> {
        test: Option<Test>,
    }
    impl<Test> ApplicationHandler for App<Test>
    where
        Test: FnOnce(&Window, &LoadingSwapchain<'_>, &Renderer, &wgpu::SurfaceConfiguration),
    {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            let test = self.test.take().unwrap();
            let window = event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Loading swapchain test")
                        .with_inner_size(PhysicalSize::new(320, 240)),
                )
                .unwrap();
            let size = window.inner_size();
            let instance = lhr_render::instance();
            let surface = instance.create_surface(&window).unwrap();
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    compatible_surface: Some(&surface),
                    ..Default::default()
                }))
                .unwrap_or_else(|| {
                    let adapters: Vec<_> = instance
                        .enumerate_adapters(wgpu::Backends::all())
                        .into_iter()
                        .map(|adapter| (adapter.get_info(), surface.get_capabilities(&adapter)))
                        .collect();
                    panic!("swapchain test requires a window-compatible GPU: {adapters:?}");
                });
            let config = surface
                .get_default_config(&adapter, size.width, size.height)
                .unwrap();
            println!(
                "loading swapchain adapter: {:?}, target: {:?}, size: {size:?}",
                adapter.get_info(),
                config.format
            );
            let renderer = pollster::block_on(Renderer::with_adapter(
                &adapter,
                &Scene { meshes: vec![] },
                config.format,
                false,
            ))
            .unwrap();
            renderer
                .device
                .push_error_scope(wgpu::ErrorFilter::Validation);
            let swapchain = LoadingSwapchain::new(surface, &renderer.device);
            swapchain.configure(&config).unwrap();
            test(&window, &swapchain, &renderer, &config);
            renderer.device.poll(wgpu::Maintain::Wait);
            if let Some(error) = pollster::block_on(renderer.device.pop_error_scope()) {
                panic!("loading swapchain GPU validation: {error}");
            }
            event_loop.exit();
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }
    let event_loop = EventLoop::builder().with_any_thread(true).build().unwrap();
    let mut app = App { test: Some(test) };
    event_loop.run_app(&mut app).unwrap();
    assert!(app.test.is_none());
}

#[test]
#[ignore = "requires a Windows desktop and a window-compatible GPU"]
fn managed_loading_open_and_init_dispatch_on_one_surface_with_explicit_recovery() {
    use super::{LoadingOpenSceneBackend, LoadingSurface, OpenLoadingSurface};
    use lhr_engine::driver_scene::DriverSceneScreen;
    use lhr_engine::game_camera_projection::GameCameraProjection;
    use lhr_engine::game_init_order::{InitAttempt, InitRunError, InitStep, PresentedFrame};
    use lhr_engine::game_loadsave_lifecycle::{
        profile_settings_after_load_save_init, ProfileFileIntake,
    };
    use lhr_engine::indicators::{IndicatorsState, TimerClock};
    use lhr_engine::load_scene_callback::{
        LoadingScreenDevice, LoadingScreenFrame, LoadingScreenSource,
    };
    use lhr_engine::main_menu::COMPONENT_VISIBLE;
    use lhr_engine::menu::{
        MenuComponentCreateContext, MenuComponentPrecision, LOADPROGRESS_BAR_ID,
    };
    use lhr_engine::menu_native_drawing::MenuNativeDrawState;
    use lhr_engine::menu_text_drawing::MenuTextPrecision;
    use lhr_engine::mission_load_session::{
        MissionDiscardPhase, MissionLoadSession, MissionOwnedCounts, EFFECTS_START_STOP,
    };
    use lhr_engine::mission_open_order::{OpenAttempt, OpenResult};
    use lhr_engine::model_loading::{ModelArena, ModelError};
    use lhr_engine::native_precision::Pc24PrecisionState;
    use lhr_engine::scene_ownership::SceneKey;
    use lhr_engine::scene_projection::SceneRenderBackend;
    use lhr_engine::scene_render::SceneSnapshotSequence;
    use lhr_engine::scene_resources::SceneScreen;
    use std::cell::RefCell;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
            payload,
        ]
        .concat()
    }

    fn english_managed_loading_fixture() -> Fixture {
        static FIXTURE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let seq = FIXTURE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("lhr-loading-surface-{}-{seq}", std::process::id(),));
        std::fs::create_dir_all(path.join("missions/synthetic")).unwrap();
        std::fs::create_dir_all(path.join("models")).unwrap();
        std::fs::create_dir_all(path.join("Sounds")).unwrap();
        std::fs::create_dir_all(path.join("tables/menu")).unwrap();
        std::fs::create_dir_all(path.join("maps")).unwrap();

        let mut world = b"4DS\0".to_vec();
        world.extend(29u16.to_le_bytes());
        world.extend([0; 8]);
        world.extend(0u16.to_le_bytes());
        world.extend(0u16.to_le_bytes());
        world.push(0);
        std::fs::write(path.join("missions/synthetic/scene.4ds"), world).unwrap();

        let scene2 = chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]));
        std::fs::write(path.join("missions/synthetic/scene2.bin"), scene2).unwrap();

        let mut definition = b"Menu".to_vec();
        for word in [1u32, 2, 0] {
            definition.extend(word.to_le_bytes());
        }
        for (id, kind) in [(1u32, *b"cniw"), (LOADPROGRESS_BAR_ID, *b"rabp")] {
            definition.extend(id.to_le_bytes());
            definition.extend(kind);
            for coordinate in [0.0_f32, 0.0, 20.0, 5.0] {
                definition.extend(coordinate.to_le_bytes());
            }
            definition.extend(0u32.to_le_bytes());
            definition.extend(COMPONENT_VISIBLE.to_le_bytes());
        }
        std::fs::write(path.join("tables/menu/loadprogress_en.mnu"), definition).unwrap();
        std::fs::write(path.join("tables/version.txt"), b"en").unwrap();
        let mut language = vec![0; 56 + 256 * 2];
        language[..6].copy_from_slice(b"Langen");
        std::fs::write(path.join("tables/lang_en.def"), language).unwrap();

        let mut tga = vec![0; 18];
        tga[2] = 2;
        tga[12] = 1;
        tga[14] = 1;
        tga[16] = 32;
        tga[17] = 0x20;
        tga.extend([3, 2, 1, 255]);
        std::fs::write(path.join("maps/kulicky.tga"), tga).unwrap();
        Fixture(path)
    }

    #[derive(Default)]
    struct Screen;
    impl SceneScreen for Screen {
        type Error = &'static str;
        fn screen_sy(&mut self) -> Result<i32, Self::Error> {
            Ok(600)
        }
        fn screen_sx(&mut self) -> Result<i32, Self::Error> {
            Ok(800)
        }
    }
    impl DriverSceneScreen for Screen {
        fn viewport_rectangle(&mut self) -> Result<[i32; 4], Self::Error> {
            Ok([0, 0, 800, 600])
        }
    }

    #[derive(Debug, PartialEq)]
    enum OpenLoadingEffect {
        Present(LoadingScreenSource, f32),
        Blend,
        RenderScene,
    }

    const FIXTURE_OPEN_LOADING_EFFECTS: [OpenLoadingEffect; 4] = [
        OpenLoadingEffect::Present(LoadingScreenSource::MafiaLoadSave, 0.0),
        OpenLoadingEffect::Blend,
        OpenLoadingEffect::Present(LoadingScreenSource::MafiaLoadSave, 0.35),
        OpenLoadingEffect::RenderScene,
    ];

    struct OpenScene;

    impl SceneRenderBackend for OpenScene {
        fn render_scene(&mut self, arena: &ModelArena, scene: SceneKey) -> Result<u32, ModelError> {
            assert_eq!(arena.scene_active_camera(scene).unwrap(), None);
            Ok(0x8000_0005)
        }
    }

    impl LoadingOpenSceneBackend for OpenScene {
        fn set_loading_step_alpha_blend(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    struct RecordedOpen<'adapter, 'host, 'window, 'cursor> {
        device: OpenLoadingSurface<'adapter, 'host, 'window, 'cursor>,
        effects: Vec<OpenLoadingEffect>,
    }

    impl SceneRenderBackend for RecordedOpen<'_, '_, '_, '_> {
        fn render_scene(&mut self, arena: &ModelArena, scene: SceneKey) -> Result<u32, ModelError> {
            let result = self.device.render_scene(arena, scene)?;
            self.effects.push(OpenLoadingEffect::RenderScene);
            Ok(result)
        }
    }

    impl LoadingScreenDevice for RecordedOpen<'_, '_, '_, '_> {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            self.device.set_alpha_blend_state()?;
            self.effects.push(OpenLoadingEffect::Blend);
            Ok(())
        }

        fn present_loading_screen(&mut self, frame: LoadingScreenFrame<'_>) -> Result<(), String> {
            let effect = OpenLoadingEffect::Present(frame.source, frame.raw_progress()?);
            self.device.present_loading_screen(frame)?;
            self.effects.push(effect);
            Ok(())
        }
    }

    fn cursor_mesh(cursor_x: f32, cursor_y: f32) -> lhr_render::Mesh {
        lhr_render::Mesh {
            vertices: [
                [cursor_x, cursor_y, 0.0],
                [cursor_x + 8.0, cursor_y, 0.0],
                [cursor_x, cursor_y + 8.0, 0.0],
            ]
            .into_iter()
            .map(|position| lhr_render::Vertex {
                position,
                uv: [0.0; 2],
            })
            .collect(),
            indices: vec![0, 1, 2],
            texture: None,
            material: lhr_render::RenderMaterial::OriginalNull {
                color: [1.; 4],
                sort_center: [0.; 3],
                visual_z_bias: false,
            },
        }
    }

    with_swapchain(|window, swapchain, renderer, config| {
        let fixture = english_managed_loading_fixture();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::new(false),
        )
        .unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 9,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        let settings =
            profile_settings_after_load_save_init(ProfileFileIntake::NoProfileFile).unwrap();
        session.adopt_profile_settings(settings).unwrap();
        session.select_loading_menu_startup_language().unwrap();
        session
            .configure_loading_menu_layout(MenuComponentCreateContext {
                screen_scale: [1.0, 1.0],
                left_margin_x: 0.0,
                precision: MenuComponentPrecision::Pc24Nearest,
            })
            .unwrap();
        let globals = MenuNativeDrawState::new(0, None, [9, 17]);
        let presenter = || {
            LoadingSurface::new(
                window,
                swapchain,
                renderer,
                &globals,
                MenuComponentPrecision::Pc24Nearest,
                MenuTextPrecision::Unestablished,
            )
        };
        let mut cursor_calls = vec![];
        let mut cursor = |x, y| {
            cursor_calls.push([x, y]);
            assert!(swapchain
                .configure(config)
                .unwrap_err()
                .contains("active operation"));
            Err("synthetic cursor failure".into())
        };
        let loading = presenter();
        let mut scene = OpenScene;
        let mut open = RecordedOpen {
            device: loading.for_open(&mut scene, Some(&mut cursor)),
            effects: Vec::new(),
        };
        let result = session.open_source_in_order(
            &mut OpenAttempt::default(),
            "synthetic",
            true,
            &[],
            GameCameraProjection {
                global_mode: 0,
                screen_flag_46f4: false,
            },
            &mut Screen,
            &mut open,
        );
        assert_eq!(result, Ok(OpenResult::Opened));
        assert_eq!(open.effects, FIXTURE_OPEN_LOADING_EFFECTS);
        assert_eq!(
            session
                .load_save_progress()
                .progress
                .as_ref()
                .unwrap()
                .component_count(),
            Ok(2)
        );

        let identity = session
            .load_save_progress()
            .progress
            .as_ref()
            .unwrap()
            .menu_identity();
        globals.set_active_menu_window(Some(identity));
        let init_effects = RefCell::new(Vec::new());
        let mut init_cursor = |cursor_x, cursor_y| {
            assert_eq!([cursor_x, cursor_y], [9., 17.]);
            init_effects.borrow_mut().push("Init cursor");
            Ok(cursor_mesh(cursor_x, cursor_y))
        };
        let mut sequence = SceneSnapshotSequence::default();
        let target = [config.width, config.height];
        let result = InitAttempt::default().run_with_presentation(
            &mut session,
            target,
            &mut sequence,
            |frame| {
                let loading = if let PresentedFrame::LoadingScreen(frame) = &frame {
                    assert_eq!(frame.source, LoadingScreenSource::MafiaLoadSave);
                    assert_eq!(frame.raw_progress(), Ok(0.7));
                    true
                } else {
                    false
                };
                presenter().present_init(frame, Some(&mut init_cursor), |snapshot| {
                    assert_eq!(snapshot.frame.viewport, [0, 0, target[0], target[1]]);
                    init_effects.borrow_mut().push("scene callback");
                    Ok(())
                })?;
                if loading {
                    init_effects.borrow_mut().push("loading present");
                }
                Ok(())
            },
        );
        let Err(InitRunError::Callback(failure)) = result else {
            panic!("the next unavailable owner must stop Init");
        };
        assert_eq!(failure.step, InitStep::EffectsStart, "{}", failure.error);
        assert_eq!(
            failure.error.0,
            format!("EffectsStart: {EFFECTS_START_STOP}")
        );
        assert_eq!(
            *init_effects.borrow(),
            ["scene callback", "Init cursor", "loading present"]
        );
        assert_eq!(sequence.next_number(), Ok(2));
        assert!(swapchain
            .present_redraw(window, renderer, config, |texture| {
                assert_eq!([texture.width(), texture.height()], target);
                let view = texture.create_view(&Default::default());
                let encoder = renderer.render_screen(
                    &view,
                    target[0],
                    target[1],
                    [target[0] as f32, target[1] as f32],
                );
                Ok(vec![encoder.finish()])
            })
            .unwrap());

        let error = session
            .player_navi_for_init_presented(&mut |frame| presenter().present(frame, None))
            .unwrap_err();
        assert!(
            error.contains("loading cursor mesh source is unavailable"),
            "{error}"
        );
        let mut unexpected_cursor = |_, _| panic!("blocked frame reached cursor");
        let mut assert_blocked = |session: &mut MissionLoadSession| {
            let error = session
                .player_navi_for_init_presented(&mut |frame| {
                    presenter().present(frame, Some(&mut unexpected_cursor))
                })
                .unwrap_err();
            assert!(
                error.contains(
                    "BeginScene: loading swapchain requires successful configuration before acquire"
                ),
                "{error}"
            );
        };
        assert_blocked(&mut session);
        let error = swapchain
            .present_redraw(window, renderer, config, |_| {
                panic!("aborted loading frame did not block redraw")
            })
            .unwrap_err();
        assert!(
            error.contains("requires successful configuration before acquire"),
            "{error}"
        );

        let mut invalid = config.clone();
        invalid.width = 0;
        let error = swapchain.configure(&invalid).unwrap_err();
        assert!(error.starts_with("configure loading swapchain:"), "{error}");
        assert_blocked(&mut session);
        swapchain.configure(config).unwrap();

        let error = session
            .player_navi_for_init_presented(&mut |frame| {
                presenter().present(frame, Some(&mut cursor))
            })
            .unwrap_err();
        assert!(error.contains("synthetic cursor failure"), "{error}");
        assert_eq!(cursor_calls, [[9., 17.]]);
        assert_blocked(&mut session);
        swapchain.configure(config).unwrap();

        let mut panicking_cursor = |x, y| {
            assert_eq!([x, y], [9., 17.]);
            panic!("synthetic cursor panic");
        };
        let payload = catch_unwind(AssertUnwindSafe(|| {
            session.player_navi_for_init_presented(&mut |frame| {
                presenter().present(frame, Some(&mut panicking_cursor))
            })
        }))
        .unwrap_err();
        assert_eq!(
            payload.downcast_ref::<&str>(),
            Some(&"synthetic cursor panic")
        );
        assert_blocked(&mut session);
        swapchain.configure(config).unwrap();

        let mut visible_cursor_calls = vec![];
        let mut visible_cursor = |x, y| {
            visible_cursor_calls.push([x, y]);
            Ok(cursor_mesh(x, y))
        };
        session
            .player_navi_for_init_presented(&mut |frame| {
                presenter().present(frame, Some(&mut visible_cursor))
            })
            .unwrap();
        assert_eq!(visible_cursor_calls, [[9., 17.]]);

        let discard_result = session.discard_terminal();
        assert!(
            discard_result.is_ok(),
            "{:?}; {:?}",
            session.discard_failure(),
            session.owned_counts().unwrap()
        );
        assert_eq!(
            session.discard_progress().phase,
            MissionDiscardPhase::Complete
        );
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
        let close = session.scene_close_report().unwrap();
        assert!(close.native_managed_residency_absent);
        assert!(!close.native_device_virtual14_executed);
        assert!(close.canonical_managed_unload_executed);
    });
}
