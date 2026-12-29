//! Standalone CLI video capture and interactive DX12 video player (`--play-video`).

use crate::live_gameplay_host;
use lhr_engine::loading_surface::LoadingSwapchain;
use lhr_render::{Mesh, Renderer, Scene, Texture, Vertex};
use std::{path::PathBuf, sync::Arc};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const VIDEO_CAPTURE_SIZE: [u32; 2] = [1280, 720];

fn resolve_cli_video_path(root: Option<&std::path::Path>, target: &str) -> Result<PathBuf, String> {
    let base = root.unwrap_or_else(|| std::path::Path::new("."));
    lhr_engine::video_player::resolve_video_path(base, target).ok_or_else(|| {
        format!(
            "Could not resolve video {target:?} under {}",
            base.display()
        )
    })
}

fn video_fullscreen_quad(texture: Texture) -> Mesh {
    let w = VIDEO_CAPTURE_SIZE[0] as f32;
    let h = VIDEO_CAPTURE_SIZE[1] as f32;
    Mesh {
        material: Default::default(),
        vertices: vec![
            Vertex {
                position: [0.0, 0.0, 0.0],
                uv: [0.0, 0.0],
            },
            Vertex {
                position: [w, 0.0, 0.0],
                uv: [1.0, 0.0],
            },
            Vertex {
                position: [w, h, 0.0],
                uv: [1.0, 1.0],
            },
            Vertex {
                position: [0.0, h, 0.0],
                uv: [0.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: Some(Arc::new(texture)),
    }
}

pub(crate) fn run_play_video_capture(
    root: Option<&std::path::Path>,
    target: &str,
    output_path: &std::path::Path,
) -> Result<(), String> {
    let resolved = resolve_cli_video_path(root, target)?;
    let decoded = lhr_engine::video_player::decode_video_file(&resolved, 1)?;
    let frame = decoded
        .frames_rgba
        .first()
        .ok_or_else(|| format!("Decoded video {} contained no frames", resolved.display()))?;
    let [dst_w, dst_h] = VIDEO_CAPTURE_SIZE;
    let rect = lhr_engine::video_player::compute_play_logo_rect(
        dst_w,
        dst_h,
        decoded.width as f32,
        decoded.height as f32,
    );
    let canvas = lhr_engine::video_player::blit_video_frame_letterboxed(
        frame,
        decoded.width,
        decoded.height,
        dst_w,
        dst_h,
        rect,
    );
    let png_bytes =
        lhr_engine::session_hud_overlay::encode_rgba8_to_png_bytes(dst_w, dst_h, &canvas)?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Failed to create video capture directory {}: {err}",
                    parent.display()
                )
            })?;
        }
    }
    std::fs::write(output_path, &png_bytes).map_err(|err| {
        format!(
            "Failed to write video capture {}: {err}",
            output_path.display()
        )
    })?;
    println!(
        "Video capture complete: source={} {}x{} @{:.2}fps rect=({},{},{},{}) output={} ({}x{})",
        resolved.display(),
        decoded.width,
        decoded.height,
        decoded.fps,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        output_path.display(),
        dst_w,
        dst_h,
    );
    Ok(())
}

struct VideoPlayerApp {
    playback: lhr_engine::video_player::InteractiveVideoPlayback,
    rect: lhr_engine::video_player::VideoRect,
    linear: bool,
    initial_scene: Option<Scene>,
    canvas_rgba: Vec<u8>,
    uploaded_frame_index: Option<usize>,
    last_tick: Option<std::time::Instant>,
    next_frame_at: std::time::Instant,
    window: Option<Arc<Window>>,
    swapchain: Option<LoadingSwapchain<'static>>,
    renderer: Option<Renderer>,
    config: Option<wgpu::SurfaceConfiguration>,
    error: Option<String>,
}

impl VideoPlayerApp {
    fn fail(&mut self, event_loop: &ActiveEventLoop, message: impl Into<String>) {
        if self.error.is_none() {
            self.error = Some(message.into());
        }
        self.playback.skip();
        event_loop.exit();
    }
}

impl ApplicationHandler for VideoPlayerApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Ok(window) = event_loop.create_window(
            Window::default_attributes()
                .with_title("Lost Heaven Reborn — video playback")
                .with_inner_size(winit::dpi::LogicalSize::new(
                    VIDEO_CAPTURE_SIZE[0],
                    VIDEO_CAPTURE_SIZE[1],
                )),
        ) else {
            self.fail(event_loop, "Cannot create video playback window");
            return;
        };
        let window = Arc::new(window);
        let instance = lhr_render::instance();
        let Ok(surface) = instance.create_surface(window.clone()) else {
            self.fail(event_loop, "Cannot create video presentation surface");
            return;
        };
        let Some(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            }))
        else {
            self.fail(event_loop, "No presentation adapter for video playback");
            return;
        };
        let size = window.inner_size();
        let Some(config) =
            surface.get_default_config(&adapter, size.width.max(1), size.height.max(1))
        else {
            self.fail(
                event_loop,
                "No presentation configuration for video playback",
            );
            return;
        };
        let Some(scene) = self.initial_scene.take() else {
            self.fail(event_loop, "Video playback scene unavailable");
            return;
        };
        let renderer = match pollster::block_on(Renderer::with_adapter(
            &adapter,
            &scene,
            config.format,
            self.linear,
        )) {
            Ok(renderer) => renderer,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        let swapchain = LoadingSwapchain::new(surface, &renderer.device);
        if let Err(error) = swapchain.configure(&config) {
            self.fail(event_loop, error);
            return;
        }
        let now = std::time::Instant::now();
        self.last_tick = Some(now);
        self.next_frame_at = now;
        window.request_redraw();
        self.window = Some(window);
        self.swapchain = Some(swapchain);
        self.renderer = Some(renderer);
        self.config = Some(config);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.playback.skip();
                event_loop.exit();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && matches!(
                        event.physical_key,
                        PhysicalKey::Code(
                            KeyCode::Escape
                                | KeyCode::Space
                                | KeyCode::Enter
                                | KeyCode::NumpadEnter
                        )
                    ) =>
            {
                self.playback.skip();
                event_loop.exit();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } => {
                self.playback.skip();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    if let (Some(swapchain), Some(config)) = (&self.swapchain, &mut self.config) {
                        config.width = size.width;
                        config.height = size.height;
                        if let Err(error) = swapchain.configure(config) {
                            self.fail(event_loop, error);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let dt_ms = live_gameplay_host::advance_fmv_clock_ms(
                    &mut self.last_tick,
                    std::time::Instant::now(),
                );

                let src_w = self.playback.width();
                let src_h = self.playback.height();
                let rect = self.rect;
                let frame_to_upload = {
                    if self.playback.advance(dt_ms).is_none() {
                        event_loop.exit();
                        return;
                    }
                    let idx = self.playback.current_frame_index();
                    if self.uploaded_frame_index != Some(idx) {
                        if let Some(frame) = self.playback.current_frame() {
                            live_gameplay_host::blit_video_frame_letterboxed_into(
                                frame,
                                src_w,
                                src_h,
                                VIDEO_CAPTURE_SIZE[0],
                                VIDEO_CAPTURE_SIZE[1],
                                rect,
                                &mut self.canvas_rgba,
                            );
                            Some(idx)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                if let (Some(idx), Some(renderer)) = (frame_to_upload, &self.renderer) {
                    let rgba = std::mem::take(&mut self.canvas_rgba);
                    let texture = Texture {
                        width: VIDEO_CAPTURE_SIZE[0],
                        height: VIDEO_CAPTURE_SIZE[1],
                        rgba,
                        repeat: [false; 2],
                    };
                    let upload_res = renderer.update_texture(0, &texture);
                    self.canvas_rgba = texture.rgba;
                    if let Err(error) = upload_res {
                        self.fail(event_loop, error);
                        return;
                    }
                    self.uploaded_frame_index = Some(idx);
                }
                if let (Some(window), Some(swapchain), Some(renderer), Some(config)) =
                    (&self.window, &self.swapchain, &self.renderer, &self.config)
                {
                    let design = [VIDEO_CAPTURE_SIZE[0] as f32, VIDEO_CAPTURE_SIZE[1] as f32];
                    let result = swapchain.present_redraw(window, renderer, config, |texture| {
                        let view = texture.create_view(&Default::default());
                        let encoder =
                            renderer.render_screen(&view, config.width, config.height, design);
                        Ok(vec![encoder.finish()])
                    });
                    if let Err(error) = result {
                        self.fail(event_loop, error);
                        return;
                    }
                    self.next_frame_at = std::time::Instant::now()
                        + live_gameplay_host::fmv_frame_interval(self.playback.fps());
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.playback.finished {
            if std::time::Instant::now() >= self.next_frame_at {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            } else {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                    self.next_frame_at,
                ));
            }
        }
    }
}

pub(crate) fn run_play_video_interactive(
    root: Option<&std::path::Path>,
    target: &str,
    linear: bool,
) -> Result<(), String> {
    let resolved = resolve_cli_video_path(root, target)?;
    let playback = lhr_engine::video_player::InteractiveVideoPlayback::open(&resolved)?;
    let width = playback.width();
    let height = playback.height();
    let fps = playback.fps();
    let streaming = playback.is_streaming();
    let [dst_w, dst_h] = VIDEO_CAPTURE_SIZE;
    let rect =
        lhr_engine::video_player::compute_play_logo_rect(dst_w, dst_h, width as f32, height as f32);
    let mut canvas_rgba = Vec::new();
    live_gameplay_host::clear_fmv_canvas_opaque_black(&mut canvas_rgba, dst_w, dst_h);
    live_gameplay_host::blit_video_frame_letterboxed_into(
        playback
            .current_frame()
            .ok_or_else(|| format!("Decoded video {} contained no frames", resolved.display()))?,
        width,
        height,
        dst_w,
        dst_h,
        rect,
        &mut canvas_rgba,
    );
    let initial_scene = Scene {
        meshes: vec![video_fullscreen_quad(Texture {
            width: dst_w,
            height: dst_h,
            rgba: canvas_rgba.clone(),
            repeat: [false; 2],
        })],
    };
    let event_loop = EventLoop::new().map_err(|_| "Cannot initialize video playback event loop")?;
    let mut app = VideoPlayerApp {
        playback,
        rect,
        linear,
        initial_scene: Some(initial_scene),
        canvas_rgba,
        uploaded_frame_index: Some(0),
        last_tick: None,
        next_frame_at: std::time::Instant::now(),
        window: None,
        swapchain: None,
        renderer: None,
        config: None,
        error: None,
    };
    let event_result = event_loop
        .run_app(&mut app)
        .map_err(|_| "Video playback event loop failed");
    if !app.playback.finished && !app.playback.skipped {
        app.playback.skip();
    }
    if let Some(renderer) = &app.renderer {
        renderer.device.poll(wgpu::Maintain::Wait);
    }
    event_result?;
    if let Some(error) = app.error {
        return Err(error);
    }
    println!(
        "Video playback complete: source={} {}x{} @{:.2}fps streaming={} frame={} skipped={}",
        resolved.display(),
        width,
        height,
        fps,
        streaming,
        app.playback.current_frame_index(),
        app.playback.skipped,
    );
    Ok(())
}
