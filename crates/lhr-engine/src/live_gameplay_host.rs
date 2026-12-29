//! Interactive gameplay and scripted capture share MissionLoadSession,
//! its fixed 16 ms ticks, audio bridge, streamed world, HUD and disposal.
//! The window handles keyboard and mouse input, script menus, scene
//! changes and retries. F12 captures the current frame with its HUD.
#![forbid(unsafe_code)]

#[cfg(test)]
#[path = "live_gameplay_host/campaign_tests.rs"]
mod campaign_tests;
#[path = "live_gameplay_host/first_mission_capture.rs"]
mod first_mission_capture;
#[path = "live_gameplay_host/playback.rs"]
mod playback;
#[path = "live_gameplay_host/race_capture.rs"]
mod race_capture;
#[path = "live_gameplay_host/script_menu.rs"]
mod script_menu;
#[path = "session_visual_environment.rs"]
pub(crate) mod session_visual_environment;
#[cfg(all(test, target_os = "windows"))]
#[path = "live_gameplay_host/window_tests.rs"]
mod window_tests;

use self::session_visual_environment::{
    apply_session_visual_environment, apply_session_visual_environment_with_draw_distance,
};
use lhr_engine::binary_savegame::profile::ProfileProgress;
#[cfg(test)]
use lhr_engine::load_save_ui::{ProfileFileHead, PROFILE_MAGIC, PROFILE_VERSION};
use lhr_engine::{
    car_database::CarDatabase,
    city_services::{
        is_near_salieri_garage, is_near_yellow_pete, SalieriGarageEntryKind,
        GARAGE_REPAIR_COST_USD, SALIERI_GARAGE_ANCHOR, YELLOW_PETE_ANCHOR,
    },
    cutscene_camera::CutsceneTimelineState,
    frame_transform::FrameKind,
    game_camera_projection::GameCameraProjection,
    game_init_order::{InitStep, PresentedFrame},
    game_loadsave_controls::profile_bindings_after_load_save_init,
    game_loadsave_lifecycle::{FreerideProfile, FreerideState, ProfileFileIntake},
    game_options::{BindableAction, DisplayMode, GameOptions, KeyBindings, ResolutionPreset},
    host_message_pump::HostMessagePumpMode,
    host_scene_adapters::InspectionScreen,
    indicators::IndicatorsState,
    load_save_ui::{GStream, SaveGameFileHead, SaveGameInfo, SAVEGAME_MAGIC, SAVEGAME_VERSION},
    load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame},
    loading_surface::LoadingSwapchain,
    mafia_hud_assets::MafiaHudAssets,
    mise01_mission::{Mise01MissionState, Mise01Phase},
    mission_load_session::{
        FreerideAttempt, FreeridePresentation, FreerideRequest, FreerideResult, FreerideRunError,
        FreerideStep, GameTickReport, GameplayInputState, MissionDestination, MissionLoadSession,
        MissionOwnedCounts, MissionTransition, FREERIDE_MISSION,
    },
    mission_new_game_order::{NewMissionAttempt, NewMissionRequest, NewMissionResult},
    model_loading::{ModelArena, ModelError},
    native_precision::Pc24PrecisionState,
    runtime_audio::DeviceAudioOutput,
    save_profile::{self, GameSaveProfile, ACTIVE_PROFILE_FILE, SAVE_PROFILE_VERSION},
    scene_ownership::SceneKey,
    scene_projection::SceneRenderBackend,
    scene_render::SceneSnapshotSequence,
    session_cutscene_host::CutsceneCameraPose as HostCutsceneCameraPose,
    session_hud_overlay::{
        build_hud_overlay_mesh, build_hud_overlay_texture_with_assets_into,
        composite_hud_on_png_with_assets, hud_overlay_fingerprint, load_localized_text_db,
        project_world_fx_with_camera, telemetry_from_session_with_text, CarcyclopediaHudCard,
        HudTextLookup, LiveHudTelemetry, PauseMenuOverlay,
    },
    session_input::KeyboardMouseInput,
    session_vehicle_audio_bridge::{
        mafia_music, release_gameplay_audio_bridge, sync_gameplay_audio, FootstepSurface,
        GameplayAudioBridge, SpatialAudioSources,
    },
    session_world_fx,
};
use lhr_render::{
    Mesh, MeshLighting, PlanarReflectionConfig, RenderMaterial, Renderer, Scene, ShadowMapConfig,
    Vertex,
};
use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

/// Default offscreen capture resolution for scripted gameplay captures.
pub const DEFAULT_CAPTURE_VIEWPORT: [u32; 2] = [1024, 768];
/// Default interactive DX12 window resolution.
pub const DEFAULT_WINDOW_VIEWPORT: [u32; 2] = [1280, 720];
/// Fixed gameplay simulation tick in milliseconds (~60 Hz).
pub const FIXED_TICK_MS: u32 = 16;
/// Live CPAL speaker output sample rate in Hz for the interactive gameplay window.
const INTERACTIVE_AUDIO_SAMPLE_RATE: u32 = 44_100;
/// Maximum queued live audio latency (~200 ms) before dropping catch-up PCM so
/// window stalls or drags never hit `DeviceAudioOutput`'s 2-second overflow cap.
const MAX_QUEUED_AUDIO_FRAMES: usize = (INTERACTIVE_AUDIO_SAMPLE_RATE as usize) / 5;
/// Pre-streaming radius around the player after mission boot.
const INITIAL_STREAM_RADIUS: f32 = 170.0;
/// Maximum initial `cache.bin` base blocks streamed right after mission boot.
const INITIAL_STREAM_MAX_BLOCKS: usize = 20;
/// Cap on per-frame wall-clock delta (matching Mafia's native 83 ms cap).
const MAX_FRAME_ELAPSED_MS: u32 = 83;
/// Maximum catch-up simulation ticks executed in a single window redraw.
const MAX_CATCHUP_TICKS_PER_FRAME: u32 = 5;
/// Maximum ticks accepted by [`ScriptedCaptureConfig::validate`].
const MAX_SCRIPTED_TICKS: u32 = 60_000;
/// Orbit camera yaw step per 16 ms tick when Left/Right arrow is held.
const CAMERA_ORBIT_YAW_STEP_RAD: f32 = 0.035;
/// Orbit camera pitch step per 16 ms tick when Up/Down arrow is held.
const CAMERA_ORBIT_PITCH_STEP_RAD: f32 = 0.025;
/// Mouse-look angular sensitivity in radians per pixel of pointer motion.
pub const MOUSE_LOOK_RAD_PER_PX: f32 = 0.0032;
/// Maximum mouse-look angular delta applied in a single 16 ms tick (radians).
pub const MAX_MOUSE_LOOK_DELTA_RAD: f32 = 0.25;
/// Native `I3DERR_GENERIC` returned by camera-less `Open` scene render.
const I3DERR_GENERIC: u32 = 0x8000_0005;

const DEFAULT_PROJECTION: GameCameraProjection = GameCameraProjection {
    global_mode: 0,
    screen_flag_46f4: false,
};

const CAMERA_MODE_LABELS: [&str; 3] = ["FOLLOW", "FAR", "HOOD"];

fn camera_mode_label_for(mode: u8) -> &'static str {
    CAMERA_MODE_LABELS[(mode as usize) % CAMERA_MODE_LABELS.len()]
}

/// Returns `true` for the interactive Carcyclopedia showroom (`autosalon`).
pub fn is_carcyclopedia_mission(mission: &str) -> bool {
    mission.trim().eq_ignore_ascii_case("autosalon")
}

/// Canonical 16:9 letterboxed presentation canvas for in-window FMV playback.
pub(crate) const FMV_CANVAS_SIZE: [u32; 2] = [1280, 720];

/// Returns candidate video stems (resolved via `.avi -> .bik -> .mp4`) for FMV
/// mission scenes such as `"fmv konec"` and `"fmv intermezzo05"`.
pub(crate) fn fmv_video_candidates_for_mission(mission: &str) -> Vec<String> {
    let lower = mission.trim().to_ascii_lowercase();
    if !lower.starts_with("fmv") {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    let mut push_unique = |name: &str| {
        let trimmed = name.trim();
        if !trimmed.is_empty()
            && !candidates
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
        {
            candidates.push(trimmed.to_string());
        }
    };
    match lower.as_str() {
        "fmv konec" => {
            push_unique("konec");
            push_unique("fmv konec");
            push_unique("fmv_konec");
            push_unique("outro");
            push_unique("ending");
        }
        "fmv intermezzo05" => {
            push_unique("intermezzo05");
            push_unique("intermezzo5");
            push_unique("fmv intermezzo05");
            push_unique("fmv_intermezzo05");
        }
        _ => {
            if let Some(rest) = lower.strip_prefix("fmv ") {
                push_unique(rest);
            } else if let Some(rest) = lower.strip_prefix("fmv_") {
                push_unique(rest);
            }
            push_unique(&lower);
            push_unique(&lower.replace(' ', "_"));
        }
    }
    candidates
}

/// Resolves the first existing video file under `root` for an FMV mission scene.
/// Returns `None` gracefully when no matching `.avi`/`.bik`/`.mp4` exists on disk.
pub(crate) fn resolve_mission_fmv_video(root: &Path, mission: &str) -> Option<(String, PathBuf)> {
    for candidate in fmv_video_candidates_for_mission(mission) {
        if let Some(path) = lhr_engine::video_player::resolve_video_path(root, &candidate) {
            return Some((candidate, path));
        }
    }
    None
}

/// Fills `canvas` with opaque black (`[0, 0, 0, 255]`) at `dst_w x dst_h`,
/// resizing in-place without reallocating when capacity is already sufficient.
pub(crate) fn clear_fmv_canvas_opaque_black(canvas: &mut Vec<u8>, dst_w: u32, dst_h: u32) {
    let Some(dst_len) = (dst_w as usize)
        .checked_mul(dst_h as usize)
        .and_then(|v| v.checked_mul(4))
    else {
        canvas.clear();
        return;
    };
    canvas.resize(dst_len, 0);
    for px in canvas.as_chunks_mut::<4>().0 {
        px[0] = 0;
        px[1] = 0;
        px[2] = 0;
        px[3] = 255;
    }
}

/// Blits an RGBA8 video frame (`src_w x src_h`) into a caller-reused RGBA8
/// canvas buffer of `dst_w x dst_h` within `rect` using bilinear filtering,
/// avoiding per-frame heap allocations during steady-state playback.
pub(crate) fn blit_video_frame_letterboxed_into(
    frame_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    rect: lhr_engine::video_player::VideoRect,
    canvas: &mut Vec<u8>,
) {
    if dst_w == 0 || dst_h == 0 {
        canvas.clear();
        return;
    }
    let dst_w_usize = dst_w as usize;
    let dst_h_usize = dst_h as usize;
    let Some(dst_len) = dst_w_usize
        .checked_mul(dst_h_usize)
        .and_then(|v| v.checked_mul(4))
    else {
        canvas.clear();
        return;
    };
    if canvas.len() != dst_len {
        clear_fmv_canvas_opaque_black(canvas, dst_w, dst_h);
    }
    if src_w == 0 || src_h == 0 || rect.is_empty() {
        return;
    }
    let src_w_usize = src_w as usize;
    let src_h_usize = src_h as usize;
    let Some(src_len) = src_w_usize
        .checked_mul(src_h_usize)
        .and_then(|v| v.checked_mul(4))
    else {
        return;
    };
    if frame_rgba.len() < src_len {
        return;
    }

    let dst_w_i32 = dst_w.min(i32::MAX as u32) as i32;
    let dst_h_i32 = dst_h.min(i32::MAX as u32) as i32;
    let x_start = rect.left.clamp(0, dst_w_i32);
    let x_end = rect.left.saturating_add(rect.right).clamp(0, dst_w_i32);
    let y_start = rect.top.clamp(0, dst_h_i32);
    let y_end = rect.top.saturating_add(rect.bottom).clamp(0, dst_h_i32);
    if x_start >= x_end || y_start >= y_end {
        return;
    }

    let rect_w_f = rect.right as f32;
    let rect_h_f = rect.bottom as f32;
    let src_w_f = src_w as f32;
    let src_h_f = src_h as f32;
    let max_sx = (src_w - 1) as f32;
    let max_sy = (src_h - 1) as f32;

    for dy in y_start..y_end {
        let v = ((((dy - rect.top) as f32 + 0.5) * src_h_f / rect_h_f) - 0.5).clamp(0.0, max_sy);
        let y0 = v.floor() as usize;
        let y1 = (y0 + 1).min(src_h_usize - 1);
        let wy = v - (y0 as f32);
        let inv_wy = 1.0 - wy;

        let dst_row_offset = (dy as usize) * dst_w_usize * 4;
        for dx in x_start..x_end {
            let u =
                ((((dx - rect.left) as f32 + 0.5) * src_w_f / rect_w_f) - 0.5).clamp(0.0, max_sx);
            let x0 = u.floor() as usize;
            let x1 = (x0 + 1).min(src_w_usize - 1);
            let wx = u - (x0 as f32);
            let inv_wx = 1.0 - wx;

            let i00 = (y0 * src_w_usize + x0) * 4;
            let i10 = (y0 * src_w_usize + x1) * 4;
            let i01 = (y1 * src_w_usize + x0) * 4;
            let i11 = (y1 * src_w_usize + x1) * 4;

            let w00 = inv_wx * inv_wy;
            let w10 = wx * inv_wy;
            let w01 = inv_wx * wy;
            let w11 = wx * wy;

            let dst_idx = dst_row_offset + (dx as usize) * 4;
            for c in 0..4 {
                let sample = f32::from(frame_rgba[i00 + c]) * w00
                    + f32::from(frame_rgba[i10 + c]) * w10
                    + f32::from(frame_rgba[i01 + c]) * w01
                    + f32::from(frame_rgba[i11 + c]) * w11;
                canvas[dst_idx + c] = sample.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn build_fmv_fullscreen_quad(texture: lhr_render::Texture) -> Mesh {
    let w = FMV_CANVAS_SIZE[0] as f32;
    let h = FMV_CANVAS_SIZE[1] as f32;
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

/// Input events routed to an active in-window skippable FMV player.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FmvSkipInput {
    Key(KeyCode),
    MouseClick,
}

impl FmvSkipInput {
    pub(crate) fn is_skip_trigger(self) -> bool {
        matches!(
            self,
            Self::Key(KeyCode::Escape | KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter)
                | Self::MouseClick
        )
    }
}

/// Observable playback phase of [`InWindowFmvStateMachine`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum InWindowFmvPhase {
    Idle,
    Playing { name: String },
}

/// One queued video item for in-window playback.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct QueuedFmvEntry {
    pub(crate) name: String,
    pub(crate) aspect_hint: Option<(f32, f32)>,
}

/// Skippable in-window FMV queue and lifecycle state machine shared by
/// [`LiveGameplaySessionController`] and `MainShellApp`.
pub(crate) struct InWindowFmvStateMachine<P> {
    active: Option<(String, P)>,
    queue: std::collections::VecDeque<QueuedFmvEntry>,
}

impl<P> Default for InWindowFmvStateMachine<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P> InWindowFmvStateMachine<P> {
    pub(crate) fn new() -> Self {
        Self {
            active: None,
            queue: std::collections::VecDeque::new(),
        }
    }

    pub(crate) fn phase(&self) -> InWindowFmvPhase {
        match &self.active {
            Some((name, _)) => InWindowFmvPhase::Playing { name: name.clone() },
            None => InWindowFmvPhase::Idle,
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub(crate) fn active(&self) -> Option<&P> {
        self.active.as_ref().map(|(_, player)| player)
    }

    pub(crate) fn active_mut(&mut self) -> Option<&mut P> {
        self.active.as_mut().map(|(_, player)| player)
    }

    pub(crate) fn enqueue(&mut self, name: impl Into<String>, aspect_hint: Option<(f32, f32)>) {
        let name = name.into();
        if !name.trim().is_empty() {
            self.queue.push_back(QueuedFmvEntry { name, aspect_hint });
        }
    }

    /// Pops entries from the queue until one opens cleanly, gracefully skipping
    /// any missing video files or unavailable decoders.
    pub(crate) fn start_next_available(
        &mut self,
        mut open: impl FnMut(&QueuedFmvEntry) -> Option<P>,
    ) -> bool {
        if self.active.is_some() {
            return true;
        }
        while let Some(entry) = self.queue.pop_front() {
            if let Some(player) = open(&entry) {
                self.active = Some((entry.name, player));
                return true;
            }
        }
        false
    }

    /// Handles a skip key (`Esc`/`Space`/`Enter`) or mouse click while an FMV
    /// is playing. Returns `true` when input was consumed by the active FMV.
    pub(crate) fn handle_skip_input(
        &mut self,
        input: FmvSkipInput,
        on_skip: impl FnOnce(&mut P),
    ) -> bool {
        if self.active.is_none() {
            return false;
        }
        if input.is_skip_trigger() {
            if let Some((_, mut player)) = self.active.take() {
                on_skip(&mut player);
            }
            self.queue.clear();
        }
        true
    }

    /// Finishes the current video cleanly at natural end-of-stream and starts
    /// the next queued video if any exists.
    pub(crate) fn finish_current_and_advance(
        &mut self,
        on_finish: impl FnOnce(&mut P),
        open: impl FnMut(&QueuedFmvEntry) -> Option<P>,
    ) -> bool {
        if let Some((_, mut player)) = self.active.take() {
            on_finish(&mut player);
        }
        self.start_next_available(open)
    }

    /// Stops any active FMV cleanly and drops all queued entries.
    pub(crate) fn shutdown(&mut self, on_stop: impl FnOnce(&mut P)) {
        if let Some((_, mut player)) = self.active.take() {
            on_stop(&mut player);
        }
        self.queue.clear();
    }
}

/// Maximum wall-clock delta (ms) applied to a single FMV playback step before
/// snapping the clock forward so OS hitches or window drags never backlog playback.
const MAX_FMV_STEP_DELTA_MS: u32 = 250;

/// Compute whole elapsed milliseconds since `*last_tick` while retaining any
/// sub-millisecond remainder across high-FPS redraws (e.g. VSync OFF where each
/// tick is `< 1 ms`, preventing a permanent frame-0 freeze).
///
/// When `elapsed > 250 ms`, caps the returned delta at `250 ms` and snaps
/// `*last_tick = Some(now)` so hitches do not accumulate catch-up backlog.
pub(crate) fn advance_fmv_clock_ms(last_tick: &mut Option<Instant>, now: Instant) -> u32 {
    let Some(prev) = *last_tick else {
        *last_tick = Some(now);
        return 0;
    };
    let elapsed = now.saturating_duration_since(prev);
    let max_step = Duration::from_millis(u64::from(MAX_FMV_STEP_DELTA_MS));
    if elapsed > max_step {
        *last_tick = Some(now);
        return MAX_FMV_STEP_DELTA_MS;
    }
    let dt_ms = elapsed.as_millis() as u32;
    if dt_ms > 0 {
        *last_tick = Some(prev + Duration::from_millis(u64::from(dt_ms)));
    }
    dt_ms
}

/// Pacing deadline interval (~16 ms or tighter for >60 FPS videos, clamped to
/// `8..=16 ms`) used to throttle FMV redraws in `about_to_wait`.
pub(crate) fn fmv_frame_interval(fps: f32) -> Duration {
    let default_ms = u64::from(FIXED_TICK_MS);
    if !fps.is_finite() || fps <= 0.0 {
        return Duration::from_millis(default_ms);
    }
    let period_ms = (1000.0 / fps).round() as u64;
    Duration::from_millis(period_ms.clamp(8, default_ms))
}

/// Active DX12 fullscreen letterboxed FMV player backed by
/// [`lhr_engine::video_player::InteractiveVideoPlayback`] sharing the host
/// window's `RenderDevice` without disturbing the 3D scene renderer.
pub(crate) struct InWindowFmvPlayer {
    playback: lhr_engine::video_player::InteractiveVideoPlayback,
    rect: lhr_engine::video_player::VideoRect,
    renderer: Renderer,
    canvas_rgba: Vec<u8>,
    uploaded_frame_index: Option<usize>,
    last_tick: Option<Instant>,
}

impl InWindowFmvPlayer {
    /// Resolves `entry.name` under `root` and opens a streaming/buffered
    /// [`lhr_engine::video_player::InteractiveVideoPlayback`]. Returns `None`
    /// gracefully if the video file is absent or cannot be decoded (e.g. when
    /// `ffmpeg` is not installed).
    pub(crate) fn try_open(
        root: &Path,
        entry: &QueuedFmvEntry,
        gpu: lhr_render::RenderDevice,
        format: wgpu::TextureFormat,
        linear: bool,
    ) -> Option<Self> {
        let resolved = lhr_engine::video_player::resolve_video_path(root, &entry.name)?;
        let mut playback = match lhr_engine::video_player::InteractiveVideoPlayback::open(&resolved)
        {
            Ok(playback) => playback,
            Err(error) => {
                eprintln!(
                    "In-window FMV '{}' skipped ({error}); resuming scene",
                    entry.name
                );
                return None;
            }
        };
        let src_w = playback.width();
        let src_h = playback.height();
        let (sx, sy) = entry.aspect_hint.unwrap_or((src_w as f32, src_h as f32));
        let [dst_w, dst_h] = FMV_CANVAS_SIZE;
        let rect = lhr_engine::video_player::compute_play_logo_rect(dst_w, dst_h, sx, sy);
        let Some(first_frame) = playback.current_frame() else {
            playback.skip();
            return None;
        };
        let mut canvas_rgba = Vec::new();
        clear_fmv_canvas_opaque_black(&mut canvas_rgba, dst_w, dst_h);
        blit_video_frame_letterboxed_into(
            first_frame,
            src_w,
            src_h,
            dst_w,
            dst_h,
            rect,
            &mut canvas_rgba,
        );
        let scene = Scene {
            meshes: vec![build_fmv_fullscreen_quad(lhr_render::Texture {
                width: dst_w,
                height: dst_h,
                rgba: canvas_rgba.clone(),
                repeat: [false; 2],
            })],
        };
        let renderer = match Renderer::with_device(gpu, &scene, format, linear) {
            Ok(renderer) => renderer,
            Err(error) => {
                eprintln!(
                    "In-window FMV '{}' GPU setup skipped ({error}); resuming scene",
                    entry.name
                );
                playback.skip();
                return None;
            }
        };
        println!(
            "Playing in-window FMV: {} ({}x{} @{:.2}fps streaming={})",
            resolved.display(),
            src_w,
            src_h,
            playback.fps(),
            playback.is_streaming()
        );
        Some(Self {
            playback,
            rect,
            renderer,
            canvas_rgba,
            uploaded_frame_index: Some(0),
            last_tick: None,
        })
    }

    /// Pacing interval for scheduling the next FMV redraw deadline.
    pub(crate) fn frame_interval(&self) -> Duration {
        fmv_frame_interval(self.playback.fps())
    }

    /// Advances playback, uploads any new frame reusing `self.canvas_rgba` with
    /// zero per-frame heap allocations, and presents to `swapchain`.
    /// Returns `Ok(true)` while playing, or `Ok(false)` at natural end-of-stream.
    pub(crate) fn step_and_present(
        &mut self,
        window: &Window,
        swapchain: &LoadingSwapchain<'static>,
        surface_config: &wgpu::SurfaceConfiguration,
    ) -> Result<bool, String> {
        let dt_ms = advance_fmv_clock_ms(&mut self.last_tick, Instant::now());

        let src_w = self.playback.width();
        let src_h = self.playback.height();
        if self.playback.advance(dt_ms).is_none() {
            return Ok(false);
        }
        let idx = self.playback.current_frame_index();
        if self.uploaded_frame_index != Some(idx) {
            if let Some(frame) = self.playback.current_frame() {
                let [dst_w, dst_h] = FMV_CANVAS_SIZE;
                blit_video_frame_letterboxed_into(
                    frame,
                    src_w,
                    src_h,
                    dst_w,
                    dst_h,
                    self.rect,
                    &mut self.canvas_rgba,
                );
                let rgba = std::mem::take(&mut self.canvas_rgba);
                let texture = lhr_render::Texture {
                    width: dst_w,
                    height: dst_h,
                    rgba,
                    repeat: [false; 2],
                };
                let upload = self.renderer.update_texture(0, &texture);
                self.canvas_rgba = texture.rgba;
                upload?;
                self.uploaded_frame_index = Some(idx);
            }
        }
        let design = [FMV_CANVAS_SIZE[0] as f32, FMV_CANVAS_SIZE[1] as f32];
        let renderer = &self.renderer;
        swapchain.present_redraw(window, renderer, surface_config, |texture| {
            let view = texture.create_view(&Default::default());
            let encoder =
                renderer.render_screen(&view, surface_config.width, surface_config.height, design);
            Ok(vec![encoder.finish()])
        })?;
        Ok(true)
    }

    /// Immediately stops video + audio decoding and flushes pending GPU work.
    pub(crate) fn stop(&mut self) {
        self.playback.skip();
        self.renderer.device.poll(wgpu::Maintain::Wait);
    }
}

/// Single car entry loaded from `tables/carindex.def` + `tables/carcyclopedia.def`.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarcyclopediaCard {
    pub car_index: u32,
    pub model_id: String,
    pub car_name: String,
    pub manufacturer_class: String,
    pub color_count: u32,
    pub description: String,
}

/// Interactive showroom state for `autosalon` / `GM_Carcyclopedia`.
#[derive(Clone, Debug)]
pub struct CarcyclopediaHostState {
    pub selected_index: usize,
    pub turntable_yaw: f32,
    pub zoom: f32,
    pub auto_rotate: bool,
    pub entries: Vec<CarcyclopediaCard>,
}

/// Outcome of handling a keyboard press inside the Carcyclopedia showroom.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CarcyclopediaKeyOutcome {
    Consumed,
    ExitToMainMenu,
}

fn czech_manufacturer_label(mask: u32) -> &'static str {
    let idx = if mask == 0 { 0 } else { mask.trailing_zeros() };
    match idx {
        0 => "Bolt",
        1 => "Schubert",
        2 => "Lassiter",
        3 => "Falconer",
        4 => "Silver Fletcher",
        5 => "Bruno",
        6 => "Celeste",
        7 => "Thor",
        8 => "Trautenberg",
        9 => "Ulver",
        10 => "Wright",
        11 => "Guardian",
        12 => "Crusader",
        13 => "Brubaker",
        14 => "Carrozella",
        _ => "Lost Heaven Motorworks",
    }
}

fn czech_car_class_label(class_mask: u32) -> &'static str {
    if class_mask == 0 {
        return "Klasický automobil";
    }
    if (class_mask & 0x01) != 0 {
        "Lidový vůz"
    } else if (class_mask & 0x02) != 0 {
        "Rodinný sedan"
    } else if (class_mask & 0x04) != 0 {
        "Luxusní limuzína"
    } else if (class_mask & 0x08) != 0 {
        "Sportovní kupé"
    } else if (class_mask & 0x10) != 0 {
        "Závodní speciál"
    } else if (class_mask & 0x20) != 0 {
        "Užitkový vůz"
    } else if (class_mask & 0x40) != 0 {
        "Služební vůz"
    } else {
        "Speciální prototyp"
    }
}

impl CarcyclopediaHostState {
    fn decode_car_text(bytes: &[u8]) -> String {
        lhr_assets::decode_windows1250(bytes)
            .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
            .trim()
            .to_string()
    }

    pub fn load_for_installation(
        installation: Option<&lhr_assets::Installation>,
        text_db: Option<&lhr_assets::TextDb>,
    ) -> Self {
        let mut entries = Vec::new();
        if let Some(inst) = installation {
            let mut db = CarDatabase::new();
            let _ = db.init(|rel| {
                let normalized = rel.replace('\\', "/");
                inst.read_optional(&normalized).map_err(|e| format!("{e}"))
            });
            let _ = db.load_details(|rel| {
                let normalized = rel.replace('\\', "/");
                inst.read_optional(&normalized).map_err(|e| format!("{e}"))
            });

            let total = db.car_count();
            for idx in 0..total {
                let rec = db.get_car(idx);
                let id_str = String::from_utf8_lossy(rec.id_bytes()).trim().to_string();
                let raw_name = Self::decode_car_text(rec.name_bytes());
                if id_str.is_empty()
                    || id_str.eq_ignore_ascii_case("none")
                    || raw_name.starts_with("Spatny")
                {
                    continue;
                }
                let car_name = if raw_name.is_empty() {
                    id_str.clone()
                } else {
                    raw_name
                };
                let details = db.get_car_details(idx);
                let color_count = details.map_or(1, |d| d.num_colors.max(1));
                let mfg = czech_manufacturer_label(rec.manufacturer);
                let class_name = czech_car_class_label(rec.car_class);
                let manufacturer_class = format!("{mfg}  |  {class_name}");
                let description = details
                    .and_then(|d| (d.text_id != 0).then_some(d.text_id))
                    .and_then(|text_id| text_db.and_then(|t| t.lookup_hud_text(text_id)))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        let doors = rec.doors.max(2);
                        format!(
                            "Klasický vůz značky {mfg} z ulic Lost Heaven 30. let ({class_name}, {doors} dveře, {color_count} barevné varianty)."
                        )
                    });
                entries.push(CarcyclopediaCard {
                    car_index: idx,
                    model_id: id_str,
                    car_name,
                    manufacturer_class,
                    color_count,
                    description,
                });
            }
        }

        if entries.is_empty() {
            entries = vec![
                CarcyclopediaCard {
                    car_index: 1,
                    model_id: "fordttud".into(),
                    car_name: "Bolt Ace Tudor".into(),
                    manufacturer_class: "Bolt  |  Lidový vůz".into(),
                    color_count: 5,
                    description: "Kultovní dvoudveřový vůz konce dvacátých let. Jednoduchý, spolehlivý a všudypřítomný v ulicích Lost Heaven.".into(),
                },
                CarcyclopediaCard {
                    car_index: 2,
                    model_id: "schubert".into(),
                    car_name: "Schubert Six".into(),
                    manufacturer_class: "Schubert  |  Rodinný sedan".into(),
                    color_count: 4,
                    description: "Elegantní šestiválcový sedan oblíbený mezi taxikáři i obchodníky na Central Islandu.".into(),
                },
                CarcyclopediaCard {
                    car_index: 3,
                    model_id: "lassiter".into(),
                    car_name: "Lassiter V16 Phaeton".into(),
                    manufacturer_class: "Lassiter  |  Luxusní limuzína".into(),
                    color_count: 3,
                    description: "Prestižní šestnáctiválcový křižník s mohutným výkonem a ručně zpracovanou karoserií.".into(),
                },
            ];
        }

        Self {
            selected_index: 0,
            turntable_yaw: 0.55,
            zoom: 1.0,
            auto_rotate: true,
            entries,
        }
    }

    pub fn next_car(&mut self) {
        if !self.entries.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.entries.len();
        }
    }

    pub fn prev_car(&mut self) {
        if !self.entries.is_empty() {
            self.selected_index =
                (self.selected_index + self.entries.len() - 1) % self.entries.len();
        }
    }

    pub fn adjust_zoom(&mut self, delta: f32) {
        if delta.is_finite() {
            self.zoom = (self.zoom + delta).clamp(0.55, 1.85);
        }
    }

    pub fn toggle_auto_rotate(&mut self) {
        self.auto_rotate = !self.auto_rotate;
    }

    pub fn tick(&mut self, dt_ms: u32) {
        if self.auto_rotate {
            let dt_s = (dt_ms as f32 * 0.001).clamp(0.0, 0.1);
            self.turntable_yaw =
                (self.turntable_yaw + dt_s * 0.42).rem_euclid(std::f32::consts::TAU);
        }
    }

    fn handle_key(&mut self, code: KeyCode) -> Option<CarcyclopediaKeyOutcome> {
        match code {
            KeyCode::ArrowLeft | KeyCode::KeyA => {
                self.prev_car();
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::ArrowRight | KeyCode::KeyD => {
                self.next_car();
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::ArrowUp => {
                self.adjust_zoom(-0.12);
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::ArrowDown => {
                self.adjust_zoom(0.12);
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::KeyR => {
                self.toggle_auto_rotate();
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::Escape => Some(CarcyclopediaKeyOutcome::ExitToMainMenu),
            _ => None,
        }
    }

    pub fn selected_card(&self) -> Option<&CarcyclopediaCard> {
        self.entries.get(
            self.selected_index
                .min(self.entries.len().saturating_sub(1)),
        )
    }

    pub fn to_hud_card(&self) -> CarcyclopediaHudCard {
        let total = self.entries.len().max(1);
        let idx = self.selected_index.min(total - 1);
        let entry = &self.entries[idx];
        let description_lines = entry
            .description
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        CarcyclopediaHudCard {
            car_name: entry.car_name.clone(),
            manufacturer_class: entry.manufacturer_class.clone(),
            index_label: format!("{} / {}", idx + 1, total),
            color_count: entry.color_count,
            description_lines,
            auto_rotate: self.auto_rotate,
            footer_hint: CarcyclopediaHudCard::DEFAULT_FOOTER_HINT.to_string(),
        }
    }

    /// Compute a smooth finite showroom camera pose strictly inside the
    /// `autosalon` showroom walls, anchored to `"NGon02"` + `[0.0, 0.85, 0.0]`
    /// and derived from `"autosalon2"` / `"autosalon"` camera height & radius,
    /// with a slight rightward look-at shift so the 3D car centers cleanly in
    /// the left 62% of the viewport next to the parchment Carcyclopedia plate.
    fn compute_orbit_camera_pose(
        &self,
        turntable_anchor_pc: Option<[f32; 3]>,
        showroom_camera_pc: Option<[f32; 3]>,
        fallback_camera: Option<&SceneCameraPose>,
    ) -> SceneCameraPose {
        let turntable_pc = turntable_anchor_pc
            .filter(|p| vec3_is_finite(*p))
            .unwrap_or([0.0, 0.0, 0.0]);
        let car_target_pc =
            glam::Vec3::new(turntable_pc[0], turntable_pc[1] + 0.85, turntable_pc[2]);

        let zoom = if self.zoom.is_finite() {
            self.zoom.clamp(0.55, 1.85)
        } else {
            1.0
        };

        let ref_cam_pc = showroom_camera_pc
            .filter(|p| vec3_is_finite(*p))
            .or_else(|| {
                fallback_camera
                    .map(|cam| cam.eye_pc)
                    .filter(|p| vec3_is_finite(*p))
            });

        let (base_azimuth, base_radius, base_height) = if let Some(cam) = ref_cam_pc {
            let dx = cam[0] - turntable_pc[0];
            let dz = cam[2] - turntable_pc[2];
            let horiz = dx.hypot(dz);
            let az = if horiz.is_finite() && horiz > 0.25 {
                dx.atan2(dz)
            } else {
                0.55
            };
            let radius = if horiz.is_finite() && horiz > 1.0 {
                horiz.clamp(6.5, 7.6)
            } else {
                7.0
            };
            let rel_y = cam[1] - turntable_pc[1];
            let height = if rel_y.is_finite() && rel_y > 0.5 {
                rel_y.clamp(2.2, 3.4)
            } else {
                2.55
            };
            (az, radius, height)
        } else {
            (0.55_f32, 7.0_f32, 2.55_f32)
        };

        let (sin_az, cos_az) = base_azimuth.sin_cos();
        let horiz_r = (base_radius * zoom).clamp(3.8, 7.8);
        let eye_rel_y = (base_height * (0.78 + 0.22 * zoom)).clamp(1.8, 3.4);
        let mut offset = glam::Vec3::new(sin_az * horiz_r, eye_rel_y, cos_az * horiz_r);
        let dist = offset.length();
        if dist > 8.2 {
            offset *= 8.2 / dist;
        } else if dist < 3.8 {
            offset *= 3.8 / dist.max(1e-4);
        }

        let eye_pc_vec = glam::Vec3::from_array(turntable_pc) + offset;
        let raw_fwd_pc = (car_target_pc - eye_pc_vec)
            .try_normalize()
            .unwrap_or(glam::Vec3::Z);
        // PC LH space (+Y up, +Z forward; GPU negates Z): screen-right in PC space is Y.cross(fwd).
        let right_pc = glam::Vec3::Y
            .cross(raw_fwd_pc)
            .try_normalize()
            .unwrap_or(glam::Vec3::X);
        let right_shift_m = (offset.length() * 0.20).clamp(0.75, 1.55);
        let framed_target_pc = car_target_pc + right_pc * right_shift_m;
        let fwd_pc = (framed_target_pc - eye_pc_vec)
            .try_normalize()
            .unwrap_or(raw_fwd_pc);

        SceneCameraPose {
            frame_name: if ref_cam_pc.is_some() {
                "carcyclopedia_turntable".into()
            } else {
                "carcyclopedia_turntable_fallback".into()
            },
            eye_pc: eye_pc_vec.to_array(),
            forward_pc: fwd_pc.to_array(),
            up_pc: [0.0, 1.0, 0.0],
            vertical_fov_radians: 46.0_f32.to_radians(),
            near: 0.1,
            far: 400.0,
        }
    }
}

/// Returns `true` for menu and cutscene scenes (`00menu`, `intro`,
/// `intermezzo*`, `fmv*`, case-insensitive) that should use their authored
/// scene camera and suppress the in-game combat HUD.
pub fn is_menu_or_cutscene_mission(mission: &str) -> bool {
    let lower = mission.trim().to_ascii_lowercase();
    lower == "00menu"
        || lower == "intro"
        || lower.starts_with("intermezzo")
        || lower.starts_with("fmv")
}

/// Returns `true` for night missions (`mise01`, `freeridenoc`, `freekrajinanoc`,
/// or any mission name containing `"noc"`, case-insensitive) that should render
/// the illuminated night speedometer (`2intnoc.tga`).
pub fn is_night_mission(mission: &str) -> bool {
    let lower = mission.trim().to_ascii_lowercase();
    lower == "mise01"
        || lower == "freeridenoc"
        || lower == "freekrajinanoc"
        || lower.contains("noc")
}

/// Resolved authored or interior-framed scene camera pose in PC source space
/// (`+Y` up, `+Z` forward; reflected to `[x, y, -z]` for GPU presentation).
#[derive(Clone, Debug, PartialEq)]
struct SceneCameraPose {
    frame_name: String,
    eye_pc: [f32; 3],
    forward_pc: [f32; 3],
    up_pc: [f32; 3],
    vertical_fov_radians: f32,
    near: f32,
    far: f32,
}

fn is_named_scene_camera(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "camera" | "kamera" | "cam01" | "menu_cam" | "intro_pos" | "autosalon" | "autosalon2"
    )
}

fn vec3_is_finite(v: [f32; 3]) -> bool {
    v.iter().all(|c| c.is_finite())
}

fn vec3_is_nonzero(v: [f32; 3]) -> bool {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2] > 1e-8
}

fn extract_pose_from_matrix(
    elements: [f32; 16],
    frame_name: String,
    vertical_fov_radians: f32,
    near: f32,
    far: f32,
) -> Option<SceneCameraPose> {
    let eye_pc = [elements[12], elements[13], elements[14]];
    let raw_fwd = [elements[8], elements[9], elements[10]];
    let raw_up = [elements[4], elements[5], elements[6]];
    if !vec3_is_finite(eye_pc) || !vec3_is_finite(raw_fwd) || !vec3_is_finite(raw_up) {
        return None;
    }
    let fwd_vec = glam::Vec3::from_array(raw_fwd);
    if fwd_vec.length_squared() < 1e-8 {
        return None;
    }
    let fwd_norm = fwd_vec.normalize();
    let up_vec = glam::Vec3::from_array(raw_up);
    let up_norm = if up_vec.length_squared() >= 1e-8
        && fwd_norm.cross(up_vec.normalize()).length_squared() >= 1e-6
    {
        up_vec.normalize()
    } else if fwd_norm.y.abs() < 0.99 {
        glam::Vec3::Y
    } else {
        glam::Vec3::Z
    };
    Some(SceneCameraPose {
        frame_name,
        eye_pc,
        forward_pc: fwd_norm.to_array(),
        up_pc: up_norm.to_array(),
        vertical_fov_radians,
        near,
        far,
    })
}

/// Inspect `session.arena()` for a live `FrameKind::Camera` (or frame named
/// `"Camera"` / `"kamera"` / `"cam01"` / `"menu_cam"` / `"intro_pos"`) and
/// extract its world position, forward look direction, and up vector.
fn extract_scene_camera_pose(session: &MissionLoadSession) -> Option<SceneCameraPose> {
    let scene_key = session.scene().ok().flatten()?;
    let arena = session.arena();
    let active_camera_frame = arena
        .scene_active_camera(scene_key)
        .ok()
        .flatten()
        .map(|cam| cam.frame());

    let mut stack = vec![scene_key.root()];
    if let Ok(scene) = arena.scene(scene_key) {
        for &sector in &scene.sectors {
            stack.push(sector.frame());
        }
    }
    if let Some(cam_frame) = active_camera_frame {
        stack.push(cam_frame);
    }

    let mut visited = Vec::new();
    let mut best: Option<(u8, SceneCameraPose)> = None;

    while let Some(key) = stack.pop() {
        if visited.contains(&key) {
            continue;
        }
        visited.push(key);
        if let Ok(links) = arena.links(key) {
            if let Some(child) = links.child {
                stack.push(child);
            }
            if let Some(next) = links.next {
                stack.push(next);
            }
        }
        let Ok(state) = arena.state(key) else {
            continue;
        };
        let raw_name = arena.frame_name_or_empty(key).unwrap_or(&[]);
        let frame_name = String::from_utf8_lossy(raw_name).trim().to_string();
        let is_camera_kind = state.kind == FrameKind::Camera;
        let is_named_cam = is_named_scene_camera(&frame_name);
        if !is_camera_kind && !is_named_cam {
            continue;
        }

        // Prefer world matrix; fall back to local matrix if world has not yet
        // been propagated from a non-zero local transform.
        let world_pos = [
            state.world.elements[12],
            state.world.elements[13],
            state.world.elements[14],
        ];
        let local_pos = [
            state.local.elements[12],
            state.local.elements[13],
            state.local.elements[14],
        ];
        let elements = if vec3_is_finite(world_pos)
            && (vec3_is_nonzero(world_pos) || !vec3_is_nonzero(local_pos))
        {
            state.world.elements
        } else {
            state.local.elements
        };

        let mut vfov = 50.0_f32.to_radians();
        let mut near = 0.1_f32;
        let mut far = 500.0_f32;
        if is_camera_kind {
            if let Ok(cam_key) = arena.camera_key(key) {
                if let Ok(Some(hfov)) = arena.camera_fov(cam_key) {
                    if hfov.is_finite() && (0.2..2.8).contains(&hfov) {
                        // Convert horizontal FOV at 4:3 nominal aspect to vertical FOV.
                        vfov = (2.0 * ((hfov * 0.5).tan() * 0.75).atan()).clamp(0.35, 1.8);
                    }
                }
                if let Ok(Some([cam_near, cam_far])) = arena.camera_clip_range(cam_key) {
                    if cam_near.is_finite() && cam_near > 0.01 {
                        near = cam_near.clamp(0.05, 2.0);
                    }
                    if cam_far.is_finite() && cam_far > near + 10.0 {
                        far = cam_far.clamp(50.0, 10_000.0);
                    }
                }
            }
        }

        let display_name = if frame_name.is_empty() {
            format!("Camera#{:?}", key)
        } else {
            frame_name.clone()
        };
        let Some(pose) = extract_pose_from_matrix(elements, display_name, vfov, near, far) else {
            continue;
        };

        let has_nonzero_pos = vec3_is_nonzero(pose.eye_pc);
        let is_active = active_camera_frame == Some(key);
        let priority: u8 = match (is_camera_kind, is_named_cam, has_nonzero_pos, is_active) {
            (true, true, true, _) => 0,
            (false, true, true, _) => 1,
            (true, false, true, false) => 2,
            (true, false, true, true) => 3,
            (true, true, false, _) => 4,
            (false, true, false, _) => 5,
            (true, false, false, false) => 6,
            _ => 7,
        };

        if best
            .as_ref()
            .is_none_or(|(best_prio, _)| priority < *best_prio)
        {
            best = Some((priority, pose));
        }
    }

    best.map(|(_, pose)| pose)
}

fn accumulate_mesh_bounds(mesh: &Mesh, min: &mut glam::Vec3, max: &mut glam::Vec3) {
    for vertex in &mesh.vertices {
        let p = glam::Vec3::from_array(vertex.position);
        if p.is_finite() {
            *min = min.min(p);
            *max = max.max(p);
        }
    }
}

fn static_mesh_bounds_gpu(
    meshes: &[Mesh],
    main_draws: &[usize],
) -> Option<(glam::Vec3, glam::Vec3)> {
    let mut min = glam::Vec3::splat(f32::INFINITY);
    let mut max = glam::Vec3::splat(f32::NEG_INFINITY);

    if !main_draws.is_empty() {
        for &idx in main_draws {
            if let Some(mesh) = meshes.get(idx) {
                accumulate_mesh_bounds(mesh, &mut min, &mut max);
            }
        }
    }
    if !min.is_finite() || !max.is_finite() {
        for mesh in meshes {
            accumulate_mesh_bounds(mesh, &mut min, &mut max);
        }
    }
    if min.is_finite() && max.is_finite() && min.cmple(max).all() {
        Some((min, max))
    } else {
        None
    }
}

fn pose_eye_is_near_room_bounds(
    pose: &SceneCameraPose,
    meshes: &[Mesh],
    main_draws: &[usize],
) -> bool {
    let Some((min_gpu, max_gpu)) = static_mesh_bounds_gpu(meshes, main_draws) else {
        return true;
    };
    let extent = (max_gpu - min_gpu).max(glam::Vec3::splat(2.0));
    let margin = extent * 0.5;
    let eye_gpu = glam::Vec3::new(pose.eye_pc[0], pose.eye_pc[1], -pose.eye_pc[2]);
    eye_gpu.cmpge(min_gpu - margin).all() && eye_gpu.cmple(max_gpu + margin).all()
}

/// Compute a clean interior camera pose strictly inside the room's static-mesh
/// bounding box, looking toward the desk/room center (never floating outside at
/// `[10.0, 5.0, 10.0]`).
fn compute_interior_room_camera(meshes: &[Mesh], main_draws: &[usize]) -> Option<SceneCameraPose> {
    let (min_gpu, max_gpu) = static_mesh_bounds_gpu(meshes, main_draws)?;
    let extent = max_gpu - min_gpu;
    if extent.length_squared() < 1e-4 {
        return None;
    }
    let center_gpu = (min_gpu + max_gpu) * 0.5;
    let margin = extent * 0.12;
    let raw_eye = center_gpu + glam::Vec3::new(-extent.x * 0.25, extent.y * 0.06, extent.z * 0.25);
    let eye_gpu = raw_eye.clamp(min_gpu + margin, max_gpu - margin);
    let target_gpu = center_gpu - glam::Vec3::new(0.0, extent.y * 0.08, 0.0);
    let fwd_gpu = (target_gpu - eye_gpu)
        .try_normalize()
        .unwrap_or(glam::Vec3::NEG_Z);
    let radius = extent.length().max(1.0) * 0.5;

    Some(SceneCameraPose {
        frame_name: "interior_room_bounds".into(),
        eye_pc: [eye_gpu.x, eye_gpu.y, -eye_gpu.z],
        forward_pc: [fwd_gpu.x, fwd_gpu.y, -fwd_gpu.z],
        up_pc: [0.0, 1.0, 0.0],
        vertical_fov_radians: 50.0_f32.to_radians(),
        near: (radius / 500.0).clamp(0.05, 0.5),
        far: (radius * 20.0).clamp(100.0, 5000.0),
    })
}

fn apply_scene_camera_to_frame(
    pose: &SceneCameraPose,
    viewport: [u32; 2],
    frame: &mut lhr_render::SceneRenderFrame,
) {
    let aspect = (viewport[0].max(1) as f32) / (viewport[1].max(1) as f32);
    let eye_gpu = glam::Vec3::new(pose.eye_pc[0], pose.eye_pc[1], -pose.eye_pc[2]);
    let fwd_gpu = glam::Vec3::new(pose.forward_pc[0], pose.forward_pc[1], -pose.forward_pc[2])
        .normalize_or_zero();
    if fwd_gpu.length_squared() < 1e-6 {
        return;
    }
    let mut up_gpu =
        glam::Vec3::new(pose.up_pc[0], pose.up_pc[1], -pose.up_pc[2]).normalize_or_zero();
    if up_gpu.length_squared() < 1e-6 || fwd_gpu.cross(up_gpu).length_squared() < 1e-6 {
        up_gpu = if fwd_gpu.y.abs() < 0.99 {
            glam::Vec3::Y
        } else {
            glam::Vec3::Z
        };
    }
    let target_gpu = eye_gpu + fwd_gpu * 10.0;
    let proj = glam::Mat4::perspective_rh(
        pose.vertical_fov_radians
            .clamp(0.1, std::f32::consts::PI - 0.1),
        aspect,
        pose.near.max(0.05),
        pose.far.max(pose.near + 10.0),
    );
    let view = glam::Mat4::look_at_rh(eye_gpu, target_gpu, up_gpu);
    let vp = proj * view;
    if vp.is_finite() {
        frame.main.view_projection = vp;
        frame.near.view_projection = vp;
    }
    let backdrop_view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, fwd_gpu, up_gpu);
    let backdrop_vp = proj * backdrop_view;
    if backdrop_vp.is_finite() {
        frame.backdrop.view_projection = backdrop_vp;
    }
}

fn scene_camera_from_cutscene_pose(
    frame_name: &str,
    pose: HostCutsceneCameraPose,
) -> SceneCameraPose {
    let fwd = glam::Vec3::from_array(pose.forward)
        .try_normalize()
        .unwrap_or(glam::Vec3::Z);
    let base_up = if fwd.y.abs() < 0.99 {
        glam::Vec3::Y
    } else {
        glam::Vec3::Z
    };
    let right = base_up.cross(fwd).try_normalize().unwrap_or(glam::Vec3::X);
    let ortho_up = fwd.cross(right).try_normalize().unwrap_or(glam::Vec3::Y);
    let (sin_r, cos_r) = if pose.roll_rad.is_finite() {
        pose.roll_rad.sin_cos()
    } else {
        (0.0, 1.0)
    };
    let up = (ortho_up * cos_r + right * sin_r)
        .try_normalize()
        .unwrap_or(ortho_up);
    let vfov = if pose.fov_rad.is_finite() && pose.fov_rad > 0.05 {
        pose.fov_rad.clamp(0.2, 2.3)
    } else {
        50.0_f32.to_radians()
    };
    SceneCameraPose {
        frame_name: frame_name.to_string(),
        eye_pc: pose.eye,
        forward_pc: fwd.to_array(),
        up_pc: up.to_array(),
        vertical_fov_radians: vfov,
        near: 0.1,
        far: 500.0,
    }
}

fn resolve_scene_camera_for_snapshot(
    boot_camera: Option<&SceneCameraPose>,
    session: &MissionLoadSession,
    snapshot: &mut lhr_engine::scene_render::CanonicalSceneSnapshot,
    viewport: [u32; 2],
    summary: &mut TickSummary,
) {
    let cutscene_host = &session.gameplay_tick_state().cutscene_host;
    if let Some(pose) = cutscene_host.active_camera_pose {
        let mut scene_pose = scene_camera_from_cutscene_pose("cutscene_rep_camera", pose);
        // A timed global may have changed the active camera's range after
        // this frame's spline sample. Read the actual selection at render.
        let arena = session.arena();
        if let Some([near, far]) = session
            .scene()
            .ok()
            .flatten()
            .and_then(|scene| arena.scene_active_camera(scene).ok().flatten())
            .and_then(|camera| arena.camera_clip_range(camera).ok().flatten())
        {
            scene_pose.near = near;
            scene_pose.far = far;
        }
        apply_scene_camera_to_frame(&scene_pose, viewport, &mut snapshot.frame);
        summary.camera_pos = scene_pose.eye_pc;
        summary.camera_target = [
            scene_pose.eye_pc[0] + scene_pose.forward_pc[0] * 10.0,
            scene_pose.eye_pc[1] + scene_pose.forward_pc[1] * 10.0,
            scene_pose.eye_pc[2] + scene_pose.forward_pc[2] * 10.0,
        ];
        return;
    }
    if let Some(pose) = cutscene_host.dialog_camera_pose {
        let scene_pose = scene_camera_from_cutscene_pose("cutscene_dialog_camera", pose);
        apply_scene_camera_to_frame(&scene_pose, viewport, &mut snapshot.frame);
        summary.camera_pos = scene_pose.eye_pc;
        summary.camera_target = [
            scene_pose.eye_pc[0] + scene_pose.forward_pc[0] * 10.0,
            scene_pose.eye_pc[1] + scene_pose.forward_pc[1] * 10.0,
            scene_pose.eye_pc[2] + scene_pose.forward_pc[2] * 10.0,
        ];
        return;
    }

    let chosen = boot_camera
        .filter(|pose| {
            pose_eye_is_near_room_bounds(pose, &snapshot.scene.meshes, &snapshot.frame.main.draws)
        })
        .cloned()
        .or_else(|| {
            compute_interior_room_camera(&snapshot.scene.meshes, &snapshot.frame.main.draws)
        })
        .or_else(|| boot_camera.cloned());

    if let Some(pose) = chosen {
        apply_scene_camera_to_frame(&pose, viewport, &mut snapshot.frame);
        summary.camera_pos = pose.eye_pc;
        summary.camera_target = [
            pose.eye_pc[0] + pose.forward_pc[0] * 10.0,
            pose.eye_pc[1] + pose.forward_pc[1] * 10.0,
            pose.eye_pc[2] + pose.forward_pc[2] * 10.0,
        ];
    }
}

/// Default Freeride selection (`CAR=1, FLAGS=0, LOCATION=1, TRAFFIC=1.0, PEDESTRIANS=1.0, POLICE=1.0`).
pub fn default_freeride_selection() -> FreerideState {
    let mut state = FreerideState::default();
    state.store_a(1, 0, 1.0, 1.0, 1.0);
    state.store_b(1);
    state
}

/// Deterministic gameplay input script executed by [`run_scripted_gameplay_capture`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScriptedAction {
    #[default]
    Idle,
    WalkForward,
    DriveForward,
    DriveTurnRight,
    BoardAndDrive,
    CityShowcase,
    Mise01Playthrough,
    FreerideTaxi,
    CombatShowcase,
    LocomotionShowcase,
    AutodromRace,
    TaxiShift,
    WeaponShowcase,
    MorelloParty,
    ParnikMission,
    MolotovShowcase,
    GalleryFinale,
    CombatMechanicsShowcase,
    CarcyclopediaShowcase,
    ChampionshipShowcase,
    PoliceShowcase,
}

impl ScriptedAction {
    /// Parse a CLI script selector into a [`ScriptedAction`].
    #[allow(dead_code)]
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "idle" => Ok(Self::Idle),
            "walk" | "walk-forward" | "walk_forward" => Ok(Self::WalkForward),
            "drive" | "drive-forward" | "drive_forward" => Ok(Self::DriveForward),
            "turn-right" | "drive-turn-right" | "drive_turn_right" => Ok(Self::DriveTurnRight),
            "board" | "board-and-drive" | "board_and_drive" => Ok(Self::BoardAndDrive),
            "city-showcase" | "city_showcase" | "showcase" => Ok(Self::CityShowcase),
            "mise01-playthrough" | "mise01_playthrough" | "mise01" | "mission1" => {
                Ok(Self::Mise01Playthrough)
            }
            "freeride-taxi" | "freeride_taxi" | "taxi" => Ok(Self::FreerideTaxi),
            "combat-showcase" | "combat_showcase" | "combat" => Ok(Self::CombatShowcase),
            "locomotion-showcase" | "locomotion_showcase" | "anim-showcase" | "locomotion" => {
                Ok(Self::LocomotionShowcase)
            }
            "autodrom-race" | "autodrom_race" | "autodrom" | "fairplay" => Ok(Self::AutodromRace),
            "taxi-shift" | "taxi_shift" | "mise02a-taxi" => Ok(Self::TaxiShift),
            "weapon-showcase" | "weapon_showcase" | "weapons" => Ok(Self::WeaponShowcase),
            "morello-party" | "morello_party" | "mise03-morello" => Ok(Self::MorelloParty),
            "parnik-mission" | "parnik_mission" | "mise14-parnik" => Ok(Self::ParnikMission),
            "molotov-showcase" | "molotov_showcase" | "molotov" | "grenades" => {
                Ok(Self::MolotovShowcase)
            }
            "gallery-finale" | "gallery_finale" | "gallery" | "mise20-galery" => {
                Ok(Self::GalleryFinale)
            }
            "combat-mechanics-showcase"
            | "combat_mechanics_showcase"
            | "combat-mechanics"
            | "combat_mechanics" => Ok(Self::CombatMechanicsShowcase),
            "carcyclopedia-showcase"
            | "carcyclopedia_showcase"
            | "carcyclopedia"
            | "autosalon" => Ok(Self::CarcyclopediaShowcase),
            "championship-showcase"
            | "championship_showcase"
            | "championship"
            | "grand-prix"
            | "grand_prix" => Ok(Self::ChampionshipShowcase),
            "police-showcase"
            | "police_showcase"
            | "police"
            | "police-pursuit"
            | "police_pursuit" => Ok(Self::PoliceShowcase),
            _ => Err(format!(
                "Unknown gameplay script '{raw}'; expected idle, walk-forward, drive-forward, drive-turn-right, board-and-drive, city-showcase, mise01-playthrough, freeride-taxi, combat-showcase, locomotion-showcase, autodrom-race, taxi-shift, weapon-showcase, morello-party, parnik-mission, molotov-showcase, gallery-finale, combat-mechanics-showcase, carcyclopedia-showcase, championship-showcase or police-showcase"
            )),
        }
    }

    /// Generate the [`GameplayInputState`] for zero-based `tick_index`, taking
    /// into account whether the player is currently inside a vehicle.
    pub fn input_for_tick(self, tick_index: u32, in_car: bool) -> GameplayInputState {
        match self {
            Self::Idle => GameplayInputState::default(),
            Self::WalkForward => GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
            Self::DriveForward => {
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::DriveTurnRight => {
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        right: 1.0,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::BoardAndDrive => {
                if in_car {
                    GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    }
                } else if tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        enter_exit_car_pressed: tick_index.is_multiple_of(15),
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::CityShowcase => {
                // Ticks 1..=10 (0-based 0..=9): briefly draw Colt 1911 (`1`),
                // holster (`Q`), board nearby car (`E`) if not yet in car, and
                // toggle headlights ON (`L`) when daytime.
                if tick_index < 10 {
                    return GameplayInputState {
                        select_weapon_slot: (tick_index == 0).then_some(1),
                        toggle_holster: tick_index == 3,
                        enter_exit_car_pressed: !in_car && (tick_index == 5 || tick_index == 8),
                        toggle_headlights: tick_index == 6,
                        ..GameplayInputState::default()
                    };
                }
                // Ticks 11..=180+: accelerate smoothly through Lost Heaven
                // streets with gentle curves so city speeding & radar blips shine.
                if !in_car {
                    GameplayInputState {
                        forward: 1.0,
                        enter_exit_car_pressed: tick_index.is_multiple_of(15),
                        ..GameplayInputState::default()
                    }
                } else {
                    let (left, right) = if (110..125).contains(&tick_index) {
                        (0.0, 0.15)
                    } else if (140..155).contains(&tick_index) {
                        (0.15, 0.0)
                    } else {
                        (0.0, 0.0)
                    };
                    GameplayInputState {
                        forward: 1.0,
                        left,
                        right,
                        ..GameplayInputState::default()
                    }
                }
            }
            // The VM handles boarding. Street steering needs the live
            // network and cab, so it is supplied by the capture loop.
            Self::Mise01Playthrough => GameplayInputState::default(),
            Self::FreerideTaxi => {
                // Drive smoothly forward in the Freeride taxi to pick up the
                // passenger waypoint and head toward dropoff, exercising the
                // `$500` cash HUD, vehicle health/fuel gauges, and fare loop.
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::CombatShowcase => {
                let select_weapon_slot = match tick_index {
                    0 => Some(1),
                    115 => Some(2),
                    _ => None,
                };
                let fire_weapon = matches!(tick_index, 4 | 24 | 44)
                    || ((120..=140).contains(&tick_index) && (tick_index - 120).is_multiple_of(6));
                let reload_weapon = tick_index == 50;
                GameplayInputState {
                    select_weapon_slot,
                    fire_weapon,
                    reload_weapon,
                    ..GameplayInputState::default()
                }
            }
            Self::LocomotionShowcase => match tick_index {
                0..=24 => GameplayInputState::default(),
                25..=84 => GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
                85..=139 => GameplayInputState {
                    forward: 1.0,
                    sprint_or_handbrake: true,
                    ..GameplayInputState::default()
                },
                140..=174 => GameplayInputState {
                    backward: 1.0,
                    ..GameplayInputState::default()
                },
                175..=214 => GameplayInputState {
                    right: 1.0,
                    select_weapon_slot: (tick_index == 175).then_some(1),
                    fire_weapon: matches!(tick_index, 185 | 200),
                    ..GameplayInputState::default()
                },
                215..=259 => GameplayInputState {
                    forward: 1.0,
                    select_weapon_slot: (tick_index == 215).then_some(2),
                    fire_weapon: matches!(tick_index, 225 | 232 | 239),
                    ..GameplayInputState::default()
                },
                _ => GameplayInputState::default(),
            },
            Self::AutodromRace => {
                // Drive forward on the Fairplay circuit (boarding on tick 0 if
                // on foot) with gentle right-hand steering through the oval
                // bends to exercise `mise06-autodrom` race HUD/telemetry.
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    let (left, right) = if (120..155).contains(&tick_index) {
                        (0.0, 0.25)
                    } else if (210..245).contains(&tick_index) {
                        (0.0, 0.2)
                    } else {
                        (0.0, 0.0)
                    };
                    GameplayInputState {
                        forward: 1.0,
                        left,
                        right,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::TaxiShift => {
                // Drive forward through Lost Heaven (boarding on tick 0 if on
                // foot) to exercise `mise02a-taxi` 5-passenger shift HUD/telemetry.
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::WeaponShowcase => {
                // Deterministic 175-tick showcase exercising all 4 3D weapons in
                // Tommy's hand: Colt 1911 (1), Thompson 1928 (2), Pump Shotgun
                // (3), and Baseball Bat (4).
                let select_weapon_slot = match tick_index {
                    0 => Some(1),
                    45 => Some(2),
                    95 => Some(3),
                    140 => Some(4),
                    _ => None,
                };
                let fire_weapon = matches!(tick_index, 12 | 30 | 55 | 62 | 69 | 110 | 155);
                GameplayInputState {
                    select_weapon_slot,
                    fire_weapon,
                    ..GameplayInputState::default()
                }
            }
            Self::MorelloParty => {
                // Draw Baseball Bat (4) on tick 0, sprint toward Morello's cars,
                // and swing periodically every 30 ticks to exercise `mise03-morello`.
                GameplayInputState {
                    select_weapon_slot: (tick_index == 0).then_some(4),
                    forward: 1.0,
                    sprint_or_handbrake: true,
                    fire_weapon: tick_index > 0 && tick_index.is_multiple_of(30),
                    ..GameplayInputState::default()
                }
            }
            Self::ParnikMission => {
                // Draw Colt 1911 (1) on tick 0, walk forward along the steamboat
                // deck, and fire on tick 70 to exercise `mise14-parnik`.
                GameplayInputState {
                    select_weapon_slot: (tick_index == 0).then_some(1),
                    forward: 1.0,
                    fire_weapon: tick_index == 70,
                    ..GameplayInputState::default()
                }
            }
            Self::MolotovShowcase => {
                // Ticks 0..=5 select Molotov (5), tick 8 throws Molotov,
                // ticks 10..=45 watch impact & burning fire pool,
                // tick 50 selects Frag Grenade (6), tick 54 throws Frag Grenade,
                // ticks 55..=145+ watch bounce & 5s explosion.
                let select_weapon_slot = match tick_index {
                    0..=5 => Some(5),
                    50 => Some(6),
                    _ => None,
                };
                let fire_weapon = matches!(tick_index, 8 | 54);
                GameplayInputState {
                    select_weapon_slot,
                    fire_weapon,
                    ..GameplayInputState::default()
                }
            }
            Self::GalleryFinale => {
                // Art Gallery ("Smrt umění") combat showcase:
                // tick 0 selects Thompson 1928 (2), advances & fires bursts at
                // hostile enemies, tick 56 selects Molotov (5) & tick 62 throws it,
                // ticks 72 / 110 press G Medkit, tick 80 re-equips Thompson (2)
                // and engages in sustained return-fire combat.
                let select_weapon_slot = match tick_index {
                    0 | 80 => Some(2),
                    56 => Some(5),
                    _ => None,
                };
                let forward = if (1..=55).contains(&tick_index) || (85..=120).contains(&tick_index)
                {
                    1.0
                } else if (68..=78).contains(&tick_index) {
                    0.5
                } else {
                    0.0
                };
                let fire_weapon = matches!(tick_index, 20 | 26 | 32 | 38 | 44 | 50 | 62)
                    || ((85..=170).contains(&tick_index) && (tick_index - 85).is_multiple_of(8));
                let use_medkit_pressed = matches!(tick_index, 72 | 110);
                GameplayInputState {
                    forward,
                    select_weapon_slot,
                    fire_weapon,
                    use_medkit_pressed,
                    ..GameplayInputState::default()
                }
            }
            Self::CombatMechanicsShowcase => match tick_index {
                // Ticks 1..=30: crouch walk forward.
                1..=30 => GameplayInputState {
                    forward: 1.0,
                    crouch: true,
                    ..GameplayInputState::default()
                },
                // Tick 35: jump.
                35 => GameplayInputState {
                    jump_pressed: true,
                    ..GameplayInputState::default()
                },
                // Ticks 50..=120: select Colt 1911 (Digit1), aim & fire at hostile targets.
                50..=120 => GameplayInputState {
                    select_weapon_slot: (tick_index == 50).then_some(1),
                    fire_weapon: tick_index >= 54 && (tick_index - 54).is_multiple_of(8),
                    ..GameplayInputState::default()
                },
                // Ticks 121..=160: approach and trigger interact (`E`) to collect pickups/interact.
                121..=160 => GameplayInputState {
                    forward: 1.0,
                    enter_exit_car_pressed: (tick_index - 121).is_multiple_of(10),
                    ..GameplayInputState::default()
                },
                _ => GameplayInputState::default(),
            },
            Self::CarcyclopediaShowcase => GameplayInputState::default(),
            Self::ChampionshipShowcase => {
                // Racing Championship showcase: board car if not already seated, then
                // accelerate hard down the first stretch of Autodrom Round 1.
                if !in_car && tick_index.is_multiple_of(10) {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    let (left, right) = if (90..112).contains(&tick_index) {
                        (0.0, 0.22)
                    } else if (130..150).contains(&tick_index) {
                        (0.15, 0.0)
                    } else {
                        (0.0, 0.0)
                    };
                    GameplayInputState {
                        forward: 1.0,
                        left,
                        right,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::PoliceShowcase => {
                // Police pursuit showcase in freeride: exit car if seated, draw Thompson 1928,
                // and fire bursts to trigger Tier 3 Shootout & 3D police roadblock!
                if in_car && tick_index < 6 {
                    GameplayInputState {
                        enter_exit_car_pressed: tick_index == 0 || tick_index == 3,
                        ..GameplayInputState::default()
                    }
                } else if tick_index < 10 {
                    GameplayInputState {
                        select_weapon_slot: (tick_index == 6).then_some(2),
                        ..GameplayInputState::default()
                    }
                } else {
                    let fire_weapon = matches!(tick_index, 12 | 16 | 20 | 24)
                        || (tick_index >= 32 && tick_index.is_multiple_of(18));
                    let forward = if (30..80).contains(&tick_index) {
                        0.85
                    } else {
                        0.0
                    };
                    GameplayInputState {
                        forward,
                        fire_weapon,
                        ..GameplayInputState::default()
                    }
                }
            }
        }
    }
}

/// Configuration for [`run_scripted_gameplay_capture`].
#[derive(Clone, Debug)]
pub struct ScriptedCaptureConfig {
    pub root: PathBuf,
    pub mission: String,
    pub model_directories: Vec<String>,
    pub freeride_selection: Option<FreerideState>,
    pub script: ScriptedAction,
    pub ticks: u32,
    pub output_path: PathBuf,
    /// Optional 44.1 kHz stereo WAV of the audio mixed on executed ticks.
    pub audio_out_path: Option<PathBuf>,
    /// Optional intermediate captures `(tick_1_based, path)` recorded during the run.
    /// The final frame is always written to [`Self::output_path`] after all ticks complete.
    pub extra_captures: Vec<(u32, PathBuf)>,
    pub viewport: [u32; 2],
    pub linear_filtering: bool,
}

impl ScriptedCaptureConfig {
    #[allow(dead_code)]
    pub fn new(
        root: PathBuf,
        mission: impl Into<String>,
        script: ScriptedAction,
        ticks: u32,
        output_path: PathBuf,
    ) -> Self {
        Self {
            root,
            mission: mission.into(),
            model_directories: vec!["Models".into()],
            freeride_selection: None,
            script,
            ticks,
            output_path,
            audio_out_path: None,
            extra_captures: Vec::new(),
            viewport: DEFAULT_CAPTURE_VIEWPORT,
            linear_filtering: false,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_root_path(&self.root)?;
        validate_mission_name(&self.mission)?;
        validate_model_directories(&self.model_directories)?;
        validate_viewport(self.viewport)?;
        if self.ticks > MAX_SCRIPTED_TICKS {
            return Err(format!(
                "Scripted gameplay tick count {} exceeds maximum {MAX_SCRIPTED_TICKS}",
                self.ticks
            ));
        }
        if self.output_path.as_os_str().is_empty() {
            return Err("Scripted gameplay capture requires a non-empty output path".into());
        }
        if let Some(ref audio_path) = self.audio_out_path {
            if audio_path.as_os_str().is_empty() {
                return Err("Scripted gameplay audio output path must not be empty".into());
            }
        }
        for (tick, path) in &self.extra_captures {
            if *tick == 0 || *tick > self.ticks {
                return Err(format!(
                    "Extra capture tick {tick} must be within 1..={}",
                    self.ticks
                ));
            }
            if path.as_os_str().is_empty() {
                return Err("Extra capture path must not be empty".into());
            }
        }
        Ok(())
    }
}

/// Summary returned by [`run_scripted_gameplay_capture`].
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ScriptedCaptureReport {
    pub mission: String,
    pub script: ScriptedAction,
    pub ticks_executed: u64,
    pub initial_streamed_blocks: usize,
    pub initial_streamed_models: usize,
    pub total_streamed_blocks_activated: usize,
    pub total_streamed_models_spawned: usize,
    pub player_anim_ticked_frames: u64,
    pub final_player_pos: [f32; 3],
    pub final_player_yaw: f32,
    pub final_in_car: bool,
    pub final_car_speed_kmh: f32,
    pub final_car_gear: i32,
    pub final_camera_pos: [f32; 3],
    pub final_camera_target: [f32; 3],
    pub final_traffic_cars_active: usize,
    pub final_traffic_cars_moved: usize,
    pub final_pedestrians_moved: usize,
    pub final_pedestrians_animated: usize,
    pub final_mission_humans_animated: usize,
    pub final_headlights_lit: usize,
    pub final_railways_moved: usize,
    pub final_bridges_updated: usize,
    pub final_mise01: Mise01MissionState,
    pub shots_fired: u32,
    pub hits_landed: u32,
    pub enemies_defeated: u32,
    pub hostile_visuals: usize,
    pub dropped_weapons: usize,
    pub cash_usd: i32,
    pub fares_completed: u32,
    pub fines_paid: u32,
    pub game_over: bool,
    pub captured_paths: Vec<PathBuf>,
    pub owned_counts_after_disposal: MissionOwnedCounts,
    pub zero_leaks: bool,
}

/// Value-only state passed between two mission sessions. A host chapter
/// completion carries garage progress even if no VM entry frame is involved.
#[derive(Clone, Debug, Default)]
pub struct CampaignArrival {
    change: Option<MissionTransition>,
    garage: lhr_engine::mission_load_session::garage::GarageRoster,
}

impl CampaignArrival {
    fn from_session(session: &MissionLoadSession) -> Result<Self, String> {
        Ok(Self {
            change: session.capture_mission_change()?,
            garage: session.garage_roster(),
        })
    }

    // A retry reuses the incoming story slots, while unlocks belong to the
    // selected profile and may have changed during the outgoing mission.
    fn stage(
        arrival: Option<&Self>,
        profile: Option<FreerideProfile>,
        session: &mut MissionLoadSession,
        mission: &str,
    ) -> Result<(), String> {
        if let Some(change) = arrival.and_then(|a| a.change.as_ref()) {
            session.stage_mission_change(mission, change.clone())?;
        }
        if arrival.is_some() || profile.is_some() {
            let mut garage = arrival.map(|a| a.garage).unwrap_or_default();
            if let Some(unlocks) = profile {
                garage.set_profile(unlocks);
            }
            session.stage_garage_roster(garage)?;
        }
        Ok(())
    }
}

/// Configuration for [`run_interactive_gameplay_window`].
#[derive(Clone, Debug)]
pub struct InteractiveGameplayConfig {
    pub root: PathBuf,
    pub mission: String,
    pub model_directories: Vec<String>,
    pub freeride_selection: Option<FreerideState>,
    pub viewport: [u32; 2],
    pub screenshot_dir: PathBuf,
    pub linear_filtering: bool,
    pub active_profile_number: u32,
    pub active_profile_name: String,
    pub championship_mode: bool,
    pub pending_binary_save: Option<lhr_engine::binary_savegame::BinarySaveSnapshot>,
    pub incoming_change: Option<CampaignArrival>,
}

impl InteractiveGameplayConfig {
    #[allow(dead_code)]
    pub fn new(root: PathBuf, mission: impl Into<String>) -> Self {
        let (active_profile_number, active_profile_name) =
            load_active_profile(&save_profile::default_save_dir())
                .unwrap_or_else(|| (0, "Tommy".to_string()));
        Self {
            root,
            mission: mission.into(),
            model_directories: vec!["Models".into()],
            freeride_selection: None,
            viewport: DEFAULT_WINDOW_VIEWPORT,
            screenshot_dir: PathBuf::from("."),
            linear_filtering: false,
            active_profile_number,
            active_profile_name,
            championship_mode: false,
            pending_binary_save: None,
            incoming_change: None,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_root_path(&self.root)?;
        validate_mission_name(&self.mission)?;
        validate_model_directories(&self.model_directories)?;
        validate_viewport(self.viewport)?;
        if self.screenshot_dir.as_os_str().is_empty() {
            return Err("Interactive gameplay screenshot directory must not be empty".into());
        }
        Ok(())
    }
}

/// Map a `winit::keyboard::KeyCode` onto its deterministic `KeyBindings` token string.
#[must_use]
pub(crate) fn key_code_to_token(code: KeyCode) -> Option<&'static str> {
    match code {
        KeyCode::KeyA => Some("KeyA"),
        KeyCode::KeyB => Some("KeyB"),
        KeyCode::KeyC => Some("KeyC"),
        KeyCode::KeyD => Some("KeyD"),
        KeyCode::KeyE => Some("KeyE"),
        KeyCode::KeyF => Some("KeyF"),
        KeyCode::KeyG => Some("KeyG"),
        KeyCode::KeyH => Some("KeyH"),
        KeyCode::KeyI => Some("KeyI"),
        KeyCode::KeyJ => Some("KeyJ"),
        KeyCode::KeyK => Some("KeyK"),
        KeyCode::KeyL => Some("KeyL"),
        KeyCode::KeyM => Some("KeyM"),
        KeyCode::KeyN => Some("KeyN"),
        KeyCode::KeyO => Some("KeyO"),
        KeyCode::KeyP => Some("KeyP"),
        KeyCode::KeyQ => Some("KeyQ"),
        KeyCode::KeyR => Some("KeyR"),
        KeyCode::KeyS => Some("KeyS"),
        KeyCode::KeyT => Some("KeyT"),
        KeyCode::KeyU => Some("KeyU"),
        KeyCode::KeyV => Some("KeyV"),
        KeyCode::KeyW => Some("KeyW"),
        KeyCode::KeyX => Some("KeyX"),
        KeyCode::KeyY => Some("KeyY"),
        KeyCode::KeyZ => Some("KeyZ"),
        KeyCode::Digit0 => Some("Digit0"),
        KeyCode::Digit1 => Some("Digit1"),
        KeyCode::Digit2 => Some("Digit2"),
        KeyCode::Digit3 => Some("Digit3"),
        KeyCode::Digit4 => Some("Digit4"),
        KeyCode::Digit5 => Some("Digit5"),
        KeyCode::Digit6 => Some("Digit6"),
        KeyCode::Digit7 => Some("Digit7"),
        KeyCode::Digit8 => Some("Digit8"),
        KeyCode::Digit9 => Some("Digit9"),
        KeyCode::Numpad0 => Some("Numpad0"),
        KeyCode::Numpad1 => Some("Numpad1"),
        KeyCode::Numpad2 => Some("Numpad2"),
        KeyCode::Numpad3 => Some("Numpad3"),
        KeyCode::Numpad4 => Some("Numpad4"),
        KeyCode::Numpad5 => Some("Numpad5"),
        KeyCode::Numpad6 => Some("Numpad6"),
        KeyCode::Numpad7 => Some("Numpad7"),
        KeyCode::Numpad8 => Some("Numpad8"),
        KeyCode::Numpad9 => Some("Numpad9"),
        KeyCode::Space => Some("Space"),
        KeyCode::ControlLeft => Some("ControlLeft"),
        KeyCode::ControlRight => Some("ControlRight"),
        KeyCode::ShiftLeft => Some("ShiftLeft"),
        KeyCode::ShiftRight => Some("ShiftRight"),
        KeyCode::AltLeft => Some("AltLeft"),
        KeyCode::AltRight => Some("AltRight"),
        KeyCode::PageUp => Some("PageUp"),
        KeyCode::PageDown => Some("PageDown"),
        KeyCode::F1 => Some("F1"),
        KeyCode::F2 => Some("F2"),
        KeyCode::F3 => Some("F3"),
        KeyCode::F4 => Some("F4"),
        KeyCode::F5 => Some("F5"),
        KeyCode::F6 => Some("F6"),
        KeyCode::F7 => Some("F7"),
        KeyCode::F8 => Some("F8"),
        KeyCode::F9 => Some("F9"),
        KeyCode::F10 => Some("F10"),
        KeyCode::F11 => Some("F11"),
        KeyCode::F12 => Some("F12"),
        KeyCode::Tab => Some("Tab"),
        KeyCode::Comma => Some("Comma"),
        KeyCode::Period => Some("Period"),
        KeyCode::BracketLeft => Some("BracketLeft"),
        KeyCode::BracketRight => Some("BracketRight"),
        KeyCode::ArrowUp => Some("ArrowUp"),
        KeyCode::ArrowDown => Some("ArrowDown"),
        KeyCode::ArrowLeft => Some("ArrowLeft"),
        KeyCode::ArrowRight => Some("ArrowRight"),
        KeyCode::Backspace => Some("Backspace"),
        KeyCode::Delete => Some("Delete"),
        KeyCode::Insert => Some("Insert"),
        KeyCode::Home => Some("Home"),
        KeyCode::End => Some("End"),
        KeyCode::Slash => Some("Slash"),
        KeyCode::Backslash => Some("Backslash"),
        KeyCode::Semicolon => Some("Semicolon"),
        KeyCode::Quote => Some("Quote"),
        KeyCode::Minus => Some("Minus"),
        KeyCode::Equal => Some("Equal"),
        KeyCode::Backquote => Some("Backquote"),
        KeyCode::Enter => Some("Enter"),
        KeyCode::NumpadEnter => Some("NumpadEnter"),
        KeyCode::Escape => Some("Escape"),
        _ => None,
    }
}

/// Returns `true` when `code` matches the configured binding for `action`.
#[must_use]
pub(crate) fn matches_key_binding(
    bindings: &KeyBindings,
    action: BindableAction,
    code: KeyCode,
) -> bool {
    key_code_to_token(code).is_some_and(|token| bindings.matches_token(action, token))
}

/// Map the persisted `vsync` preference onto a safe `wgpu::PresentMode`.
#[must_use]
pub(crate) fn present_mode_for_vsync(vsync: bool) -> wgpu::PresentMode {
    if vsync {
        wgpu::PresentMode::AutoVsync
    } else {
        wgpu::PresentMode::AutoNoVsync
    }
}

/// Apply `DisplayMode` and `ResolutionPreset` from `options` to an active `winit::window::Window`.
pub(crate) fn apply_window_display_options(window: &Window, options: &GameOptions) {
    match options.display_mode {
        DisplayMode::Windowed => {
            window.set_fullscreen(None);
            let [w, h] = options.resolution_preset.dimensions();
            let _ = window.request_inner_size(PhysicalSize::new(w, h));
        }
        DisplayMode::Borderless => {
            window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        }
        DisplayMode::Fullscreen => {
            let [target_w, target_h] = options.resolution_preset.dimensions();
            let monitor = window.current_monitor();
            let matching_mode = monitor.as_ref().and_then(|m| {
                m.video_modes()
                    .filter(|mode| {
                        let size = mode.size();
                        size.width == target_w && size.height == target_h
                    })
                    .max_by_key(|mode| (mode.bit_depth(), mode.refresh_rate_millihertz()))
            });
            let fullscreen = match matching_mode {
                Some(mode) => winit::window::Fullscreen::Exclusive(mode),
                None => winit::window::Fullscreen::Borderless(monitor),
            };
            window.set_fullscreen(Some(fullscreen));
        }
    }
}

/// Tracks held movement/orbit/crouch keys, mouse-look camera deltas, and single-tick
/// edge-triggered actions (`Space` jump, `E` enter/exit car, `C` cycle camera, `L` headlights,
/// `F4` mouse-look lock, `F5` speed limiter, `1`..`6`/`Q`/`F`/LMB/`R`/`G`
/// weapons, throwables, medkit & retry, `F12` screenshot) for the interactive DX12 window loop.
#[derive(Clone, Debug, Default)]
pub struct InteractiveInputTracker {
    held: HashSet<KeyCode>,
    pending_jump: bool,
    pending_enter_exit_car: bool,
    pending_camera_cycle: bool,
    pending_toggle_headlights: bool,
    pending_toggle_speed_limiter: bool,
    pending_select_weapon: Option<u8>,
    pending_cycle_weapon_delta: i8,
    pending_toggle_holster: bool,
    pending_toggle_sniper_scope: bool,
    pending_radio_delta: i8,
    pending_fire_weapon: bool,
    pending_reload: bool,
    pending_use_medkit: bool,
    pending_retry: bool,
    pending_manual_shift_delta: i8,
    pending_siren_toggle: bool,
    pending_turn_signal_delta: i8,
    pending_screenshot: bool,
    pending_mouse_yaw_delta: f32,
    pending_mouse_pitch_delta: f32,
    right_mouse_held: bool,
    mouse_look_locked: bool,
    last_cursor_pos: Option<[f64; 2]>,
}

impl InteractiveInputTracker {
    fn accumulate_mouse_delta(&mut self, dx: f64, dy: f64) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let yaw_delta = (dx as f32) * MOUSE_LOOK_RAD_PER_PX;
        let pitch_delta = (dy as f32) * MOUSE_LOOK_RAD_PER_PX;
        if yaw_delta.is_finite() {
            self.pending_mouse_yaw_delta = (self.pending_mouse_yaw_delta + yaw_delta)
                .clamp(-MAX_MOUSE_LOOK_DELTA_RAD, MAX_MOUSE_LOOK_DELTA_RAD);
        }
        if pitch_delta.is_finite() {
            self.pending_mouse_pitch_delta = (self.pending_mouse_pitch_delta + pitch_delta)
                .clamp(-MAX_MOUSE_LOOK_DELTA_RAD, MAX_MOUSE_LOOK_DELTA_RAD);
        }
    }

    /// Process one keyboard event using classic default key bindings.
    /// Returns `true` when `Esc` is newly pressed to request a clean exit.
    pub fn on_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        self.on_key_with_bindings(code, state, repeat, is_synthetic, &KeyBindings::default())
    }

    /// Process one keyboard event honoring remappable `bindings`.
    /// Returns `true` when `Esc` is newly pressed to request a clean exit.
    pub fn on_key_with_bindings(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
        bindings: &KeyBindings,
    ) -> bool {
        if state == ElementState::Released {
            self.held.remove(&code);
            return false;
        }
        if is_synthetic {
            return false;
        }
        self.held.insert(code);
        if !repeat {
            let mut matched_bindable = false;
            if matches_key_binding(bindings, BindableAction::HandbrakeJump, code) {
                self.pending_jump = true;
                matched_bindable = true;
            }
            if matches_key_binding(bindings, BindableAction::Interact, code) {
                self.pending_enter_exit_car = true;
                matched_bindable = true;
            }
            if matches_key_binding(bindings, BindableAction::Reload, code) {
                self.pending_reload = true;
                self.pending_retry = true;
                matched_bindable = true;
            }
            if matches_key_binding(bindings, BindableAction::SniperScope, code) {
                self.pending_toggle_sniper_scope = true;
                matched_bindable = true;
            }
            if matches_key_binding(bindings, BindableAction::PoliceSiren, code) {
                self.pending_siren_toggle = true;
                matched_bindable = true;
            }
            if matches_key_binding(bindings, BindableAction::RadioNext, code) {
                self.pending_radio_delta = 1;
                matched_bindable = true;
            }
            if matches_key_binding(bindings, BindableAction::RadioPrev, code) {
                self.pending_radio_delta = -1;
                matched_bindable = true;
            }
            if matches_key_binding(bindings, BindableAction::Crouch, code)
                || matches_key_binding(bindings, BindableAction::MeleeBlock, code)
                || matches_key_binding(bindings, BindableAction::Garage, code)
                || matches_key_binding(bindings, BindableAction::Gunshop, code)
            {
                matched_bindable = true;
            }
            let shift_up_is_default = bindings.matches_token(
                BindableAction::ShiftUp,
                BindableAction::ShiftUp.default_key(),
            );
            let shift_down_is_default = bindings.matches_token(
                BindableAction::ShiftDown,
                BindableAction::ShiftDown.default_key(),
            );
            let shift_up_hit = matches_key_binding(bindings, BindableAction::ShiftUp, code)
                || (shift_up_is_default
                    && code == KeyCode::PageUp
                    && !matches_key_binding(bindings, BindableAction::ShiftDown, code));
            let shift_down_hit = matches_key_binding(bindings, BindableAction::ShiftDown, code)
                || (shift_down_is_default
                    && code == KeyCode::PageDown
                    && !matches_key_binding(bindings, BindableAction::ShiftUp, code));
            if shift_up_hit {
                self.pending_manual_shift_delta = self
                    .pending_manual_shift_delta
                    .saturating_add(1)
                    .clamp(-1, 1);
                matched_bindable = true;
            }
            if shift_down_hit {
                self.pending_manual_shift_delta = self
                    .pending_manual_shift_delta
                    .saturating_sub(1)
                    .clamp(-1, 1);
                matched_bindable = true;
            }
            if code == KeyCode::Escape {
                return true;
            }
            if code == KeyCode::F12 {
                self.pending_screenshot = true;
                return false;
            }
            if !matched_bindable {
                match code {
                    KeyCode::KeyC => self.pending_camera_cycle = true,
                    KeyCode::KeyL => self.pending_toggle_headlights = true,
                    KeyCode::F4 => self.mouse_look_locked = !self.mouse_look_locked,
                    KeyCode::F5 => self.pending_toggle_speed_limiter = true,
                    KeyCode::Digit1 => self.pending_select_weapon = Some(1),
                    KeyCode::Digit2 => self.pending_select_weapon = Some(2),
                    KeyCode::Digit3 => self.pending_select_weapon = Some(3),
                    KeyCode::Digit4 => self.pending_select_weapon = Some(4),
                    KeyCode::Digit5 => self.pending_select_weapon = Some(5),
                    KeyCode::Digit6 => self.pending_select_weapon = Some(6),
                    KeyCode::BracketLeft => self.pending_cycle_weapon_delta = -1,
                    KeyCode::BracketRight => self.pending_cycle_weapon_delta = 1,
                    KeyCode::KeyQ => self.pending_toggle_holster = true,
                    KeyCode::Comma => self.pending_turn_signal_delta = -1,
                    KeyCode::Period => self.pending_turn_signal_delta = 1,
                    KeyCode::KeyF => self.pending_fire_weapon = true,
                    KeyCode::KeyG => self.pending_use_medkit = true,
                    _ => {}
                }
            }
        }
        false
    }

    fn is_action_held(&self, bindings: &KeyBindings, action: BindableAction) -> bool {
        self.held
            .iter()
            .any(|&code| matches_key_binding(bindings, action, code))
    }

    /// Process a mouse button event. Left-click triggers weapon fire; holding
    /// right-click enables smooth mouse-look camera control.
    pub fn on_mouse_button(&mut self, button: MouseButton, state: ElementState) {
        match button {
            MouseButton::Left if state == ElementState::Pressed => {
                self.pending_fire_weapon = true;
            }
            MouseButton::Right => {
                let pressed = state == ElementState::Pressed;
                self.right_mouse_held = pressed;
                if !pressed {
                    self.last_cursor_pos = None;
                }
            }
            _ => {}
        }
    }

    /// Process a mouse wheel vertical scroll delta (`> 0` cycles next weapon, `< 0` previous).
    pub fn on_mouse_wheel(&mut self, delta_y: f32) {
        if !delta_y.is_finite() {
            return;
        }
        if delta_y > 0.0 {
            self.pending_cycle_weapon_delta = 1;
        } else if delta_y < 0.0 {
            self.pending_cycle_weapon_delta = -1;
        }
    }

    /// Consume a pending city radio cycle delta (`+1` for `N`, `-1` for `B`, `0` if none).
    pub fn take_radio_delta(&mut self) -> i8 {
        std::mem::take(&mut self.pending_radio_delta)
    }

    /// Process absolute cursor coordinates `(x, y)` from `WindowEvent::CursorMoved`.
    /// When `enabled` and either RMB is held or `F4` mouse-look lock is active,
    /// accumulates finite clamped yaw/pitch deltas from `last_cursor_pos`;
    /// always updates `last_cursor_pos` for finite coordinates.
    pub fn on_cursor_moved(&mut self, x: f64, y: f64, enabled: bool) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if enabled && (self.right_mouse_held || self.mouse_look_locked) {
            if let Some([prev_x, prev_y]) = self.last_cursor_pos {
                self.accumulate_mouse_delta(x - prev_x, y - prev_y);
            }
        }
        self.last_cursor_pos = Some([x, y]);
    }

    /// Process relative raw mouse motion `(dx, dy)` from `DeviceEvent::MouseMotion`.
    /// When `enabled` and either RMB is held or `F4` mouse-look lock is active,
    /// accumulates finite clamped yaw/pitch deltas.
    pub fn on_raw_mouse_motion(&mut self, dx: f64, dy: f64, enabled: bool) {
        if enabled && (self.right_mouse_held || self.mouse_look_locked) {
            self.accumulate_mouse_delta(dx, dy);
        }
    }

    /// Clear all held keys, unconsumed edge triggers, and mouse-look drag state
    /// on focus loss so no movement, camera drag, or vehicle action stays
    /// latched across window switches.
    pub fn on_focus_lost(&mut self) {
        self.held.clear();
        self.pending_jump = false;
        self.pending_enter_exit_car = false;
        self.pending_camera_cycle = false;
        self.pending_toggle_headlights = false;
        self.pending_toggle_speed_limiter = false;
        self.pending_select_weapon = None;
        self.pending_cycle_weapon_delta = 0;
        self.pending_toggle_holster = false;
        self.pending_toggle_sniper_scope = false;
        self.pending_radio_delta = 0;
        self.pending_fire_weapon = false;
        self.pending_reload = false;
        self.pending_use_medkit = false;
        self.pending_retry = false;
        self.pending_manual_shift_delta = 0;
        self.pending_siren_toggle = false;
        self.pending_turn_signal_delta = 0;
        self.pending_screenshot = false;
        self.pending_mouse_yaw_delta = 0.0;
        self.pending_mouse_pitch_delta = 0.0;
        self.right_mouse_held = false;
        self.last_cursor_pos = None;
    }

    /// Consume input for one fixed 16 ms gameplay tick using default control
    /// options. Held movement and camera orbit keys persist until released;
    /// edge-triggered keys (`E`, `C`, `L`, `F5`, `1`/`2`/`3`/`4`, `Q`, `F`/LMB,
    /// `R`, `X`/`PageUp`, `V`/`PageDown`) and pending mouse-look deltas fire
    /// for a single tick only.
    #[cfg(test)]
    pub fn take_tick_input(&mut self) -> GameplayInputState {
        self.take_tick_input_with_options(&GameOptions::default())
    }

    /// Consume input for one fixed 16 ms gameplay tick, applying persistent
    /// player control options (`mouse_sensitivity`, `invert_mouse_y`,
    /// `manual_transmission`).
    pub fn take_tick_input_with_options(&mut self, options: &GameOptions) -> GameplayInputState {
        let left_handed = options.key_bindings.is_left_handed_preset();
        let (forward, backward, left, right, yaw_dir, pitch_dir) = if left_handed {
            (
                f32::from(u8::from(self.held.contains(&KeyCode::ArrowUp))),
                f32::from(u8::from(self.held.contains(&KeyCode::ArrowDown))),
                f32::from(u8::from(self.held.contains(&KeyCode::ArrowLeft))),
                f32::from(u8::from(self.held.contains(&KeyCode::ArrowRight))),
                f32::from(u8::from(self.held.contains(&KeyCode::KeyD)))
                    - f32::from(u8::from(self.held.contains(&KeyCode::KeyA))),
                f32::from(u8::from(self.held.contains(&KeyCode::KeyW)))
                    - f32::from(u8::from(self.held.contains(&KeyCode::KeyS))),
            )
        } else {
            (
                f32::from(u8::from(self.held.contains(&KeyCode::KeyW))),
                f32::from(u8::from(self.held.contains(&KeyCode::KeyS))),
                f32::from(u8::from(self.held.contains(&KeyCode::KeyA))),
                f32::from(u8::from(self.held.contains(&KeyCode::KeyD))),
                f32::from(u8::from(self.held.contains(&KeyCode::ArrowRight)))
                    - f32::from(u8::from(self.held.contains(&KeyCode::ArrowLeft))),
                f32::from(u8::from(self.held.contains(&KeyCode::ArrowUp)))
                    - f32::from(u8::from(self.held.contains(&KeyCode::ArrowDown))),
            )
        };
        let shift_left_is_handbrake = matches_key_binding(
            &options.key_bindings,
            BindableAction::HandbrakeJump,
            KeyCode::ShiftLeft,
        );
        let shift_right_is_handbrake = matches_key_binding(
            &options.key_bindings,
            BindableAction::HandbrakeJump,
            KeyCode::ShiftRight,
        );
        let sprint_or_handbrake = (self.held.contains(&KeyCode::ShiftLeft)
            && !shift_left_is_handbrake)
            || (self.held.contains(&KeyCode::ShiftRight) && !shift_right_is_handbrake);
        let handbrake = self.is_action_held(&options.key_bindings, BindableAction::HandbrakeJump);
        let crouch_is_default = options
            .key_bindings
            .matches_token(BindableAction::Crouch, BindableAction::Crouch.default_key());
        let crouch = self.is_action_held(&options.key_bindings, BindableAction::Crouch)
            || (crouch_is_default && self.held.contains(&KeyCode::ControlRight));
        let jump_pressed = std::mem::take(&mut self.pending_jump);
        let enter_exit_car_pressed = std::mem::take(&mut self.pending_enter_exit_car);
        let camera_cycle_pressed = std::mem::take(&mut self.pending_camera_cycle);
        let toggle_headlights = std::mem::take(&mut self.pending_toggle_headlights);
        let toggle_speed_limiter = std::mem::take(&mut self.pending_toggle_speed_limiter);
        let select_weapon_slot = self.pending_select_weapon.take();
        let cycle_weapon_delta = std::mem::take(&mut self.pending_cycle_weapon_delta);
        let toggle_holster = std::mem::take(&mut self.pending_toggle_holster);
        let toggle_sniper_scope_pressed = std::mem::take(&mut self.pending_toggle_sniper_scope);
        let fire_weapon = std::mem::take(&mut self.pending_fire_weapon);
        let reload_weapon = std::mem::take(&mut self.pending_reload);
        let use_medkit_pressed = std::mem::take(&mut self.pending_use_medkit);
        let retry_game_over = std::mem::take(&mut self.pending_retry);
        let manual_shift_delta = std::mem::take(&mut self.pending_manual_shift_delta).clamp(-1, 1);
        let siren_toggle_pressed = std::mem::take(&mut self.pending_siren_toggle);
        let turn_signal_delta = std::mem::take(&mut self.pending_turn_signal_delta).clamp(-1, 1);
        let melee_block_held = self
            .is_action_held(&options.key_bindings, BindableAction::MeleeBlock)
            || self.right_mouse_held;

        let sensitivity =
            if options.mouse_sensitivity.is_finite() && options.mouse_sensitivity > 0.0 {
                options.mouse_sensitivity
            } else {
                1.0
            };
        let raw_mouse_yaw = std::mem::take(&mut self.pending_mouse_yaw_delta);
        let scaled_mouse_yaw = raw_mouse_yaw * sensitivity;
        let mouse_yaw_delta = if scaled_mouse_yaw.is_finite() {
            scaled_mouse_yaw.clamp(-MAX_MOUSE_LOOK_DELTA_RAD, MAX_MOUSE_LOOK_DELTA_RAD)
        } else {
            0.0
        };
        let raw_mouse_pitch = std::mem::take(&mut self.pending_mouse_pitch_delta);
        let oriented_mouse_pitch = if options.invert_mouse_y {
            -raw_mouse_pitch
        } else {
            raw_mouse_pitch
        };
        let scaled_mouse_pitch = oriented_mouse_pitch * sensitivity;
        let mouse_pitch_delta = if scaled_mouse_pitch.is_finite() {
            scaled_mouse_pitch.clamp(-MAX_MOUSE_LOOK_DELTA_RAD, MAX_MOUSE_LOOK_DELTA_RAD)
        } else {
            0.0
        };

        GameplayInputState {
            forward,
            backward,
            left,
            right,
            sprint_or_handbrake,
            handbrake,
            crouch,
            jump_pressed,
            horn_pressed: self.horn_pressed(),
            enter_exit_car_pressed,
            camera_cycle_pressed,
            toggle_headlights,
            toggle_speed_limiter,
            select_weapon_slot,
            cycle_weapon_delta,
            toggle_holster,
            toggle_sniper_scope_pressed,
            fire_weapon,
            reload_weapon,
            use_medkit_pressed,
            retry_game_over,
            manual_transmission: options.manual_transmission,
            manual_shift_delta,
            siren_toggle_pressed,
            turn_signal_delta,
            melee_block_held,
            look_yaw_delta: yaw_dir * CAMERA_ORBIT_YAW_STEP_RAD + mouse_yaw_delta,
            look_pitch_delta: pitch_dir * CAMERA_ORBIT_PITCH_STEP_RAD + mouse_pitch_delta,
        }
    }

    /// Consume a pending `F12` live screenshot trigger.
    pub fn take_screenshot_request(&mut self) -> bool {
        std::mem::take(&mut self.pending_screenshot)
    }

    /// Whether the vehicle horn key (`H`) is currently held down.
    pub fn horn_pressed(&self) -> bool {
        self.held.contains(&KeyCode::KeyH)
    }
}

fn validate_root_path(root: &Path) -> Result<(), String> {
    if root.as_os_str().is_empty() {
        return Err("Installation root path must not be empty".into());
    }
    Ok(())
}

fn validate_mission_name(mission: &str) -> Result<(), String> {
    if mission.is_empty()
        || mission.len() > 64
        || mission.starts_with(' ')
        || mission.ends_with(' ')
        || !mission
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b' '))
    {
        return Err(
            "Mission name must contain 1..=64 ASCII letters, digits, underscores, hyphens, or internal spaces"
                .into(),
        );
    }
    Ok(())
}

fn validate_model_directories(directories: &[String]) -> Result<(), String> {
    for directory in directories {
        if directory.is_empty() || !directory.is_ascii() || directory.contains('\0') {
            return Err("Model directories must be non-empty ASCII paths without NUL".into());
        }
    }
    Ok(())
}

fn validate_viewport(viewport: [u32; 2]) -> Result<(), String> {
    if viewport[0] == 0 || viewport[1] == 0 || viewport[0] > 8192 || viewport[1] > 8192 {
        return Err(format!(
            "Viewport {}x{} is outside the supported 1..=8192 range",
            viewport[0], viewport[1]
        ));
    }
    Ok(())
}

/// Estimate normalized engine RPM in `0.0..=1.0` for HUD tachometer display.
fn estimate_rpm_norm(in_car: bool, car_speed_kmh: f32, car_gear: i32) -> f32 {
    if !in_car || !car_speed_kmh.is_finite() {
        return 0.0;
    }
    let gear_top_kmh = match car_gear {
        ..=1 => 35.0,
        2 => 65.0,
        3 => 100.0,
        4 => 140.0,
        _ => 185.0,
    };
    let ratio = (car_speed_kmh.abs() / gear_top_kmh).clamp(0.0, 1.0);
    (0.15 + 0.85 * ratio).clamp(0.0, 1.0)
}

#[derive(Clone, Debug, Default)]
struct TickSummary {
    tick_count: u64,
    player_pos: [f32; 3],
    player_yaw: f32,
    in_car: bool,
    car_speed_kmh: f32,
    car_gear: i32,
    camera_pos: [f32; 3],
    camera_target: [f32; 3],
    traffic_cars_active: usize,
    traffic_cars_moved: usize,
    pedestrians_moved: usize,
    pedestrians_animated: usize,
    mission_humans_animated: usize,
    headlights_lit: usize,
    railways_moved: usize,
    bridges_updated: usize,
    shots_fired: u32,
}

impl TickSummary {
    fn from_report(report: &GameTickReport) -> Self {
        Self {
            tick_count: report.tick_count,
            player_pos: report.player_pos,
            player_yaw: report.player_yaw,
            in_car: report.in_car,
            car_speed_kmh: report.car_speed_kmh,
            car_gear: report.car_gear,
            camera_pos: report.camera_pos,
            camera_target: report.camera_target,
            traffic_cars_active: report.city_tick.traffic_cars_active,
            traffic_cars_moved: report.city_tick.traffic_cars_moved,
            pedestrians_moved: report.city_tick.pedestrians_moved,
            pedestrians_animated: report.city_tick.pedestrians_animated,
            mission_humans_animated: report.city_tick.mission_humans_animated,
            headlights_lit: report.city_tick.headlights_lit,
            railways_moved: report.city_tick.railways_moved,
            bridges_updated: report.city_tick.bridges_updated,
            shots_fired: report.shots_fired,
        }
    }

    fn to_world_fx_summary(&self) -> session_world_fx::GameplayTickSummary {
        session_world_fx::GameplayTickSummary {
            player_pos: self.player_pos,
            player_yaw: self.player_yaw,
            camera_pos: self.camera_pos,
            camera_target: self.camera_target,
        }
    }
}

/// Compute the exact drift-free stereo PCM frame count for `dt_ms` at
/// `sample_rate`, carrying sub-millisecond remainder across ticks.
fn stereo_frames_for_ms(sample_rate: u32, dt_ms: u32, remainder: &mut u64) -> usize {
    if sample_rate == 0 || dt_ms == 0 {
        return 0;
    }
    let total = u64::from(sample_rate)
        .saturating_mul(u64::from(dt_ms))
        .saturating_add(*remainder);
    *remainder = total % 1000;
    (total / 1000) as usize
}

/// Discover and attach authentic seamless `A0.dta` vehicle, weapon, per-surface
/// footstep, tire-puncture, ignition, and ambient `.wav` sound assets from
/// `installation` via [`GameplayAudioBridge::attach_authentic_sounds_from_installation`].
/// Never fails window startup if sound assets are absent or use an unsupported
/// codec; returns the number of owned slots attached.
fn attach_installation_gameplay_sounds(
    session: &MissionLoadSession,
    installation: &lhr_assets::Installation,
    bridge: &mut GameplayAudioBridge,
) -> usize {
    bridge.attach_authentic_sounds_from_installation(session.audio(), installation)
}

#[allow(dead_code)]
fn encrypt_gstream_payload(magic: u32, payload: &[u8]) -> Vec<u8> {
    let mut stream = GStream::new();
    stream.set_params(magic, true, false);
    let _ = stream.open_write();
    let head = [magic, 0u32, 1u32, 0u32, 0u32, 0u32];
    let mut encrypted = payload.to_vec();
    stream.crypt_in_place(&mut encrypted);
    let mut out = Vec::with_capacity(24 + encrypted.len());
    for word in head {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&encrypted);
    out
}

/// Persist the active profile `(number, name)` into `save_dir/active_profile.txt`.
pub fn save_active_profile(
    save_dir: &Path,
    profile_number: u32,
    profile_name: &str,
) -> Result<PathBuf, String> {
    let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES as u32;
    if profile_number >= max_profiles {
        return Err(format!(
            "Profile number {profile_number} exceeds MAX_PROFILES ({max_profiles})"
        ));
    }
    let trimmed = profile_name.trim();
    if trimmed.is_empty() {
        return Err("Active profile name must not be empty".into());
    }
    std::fs::create_dir_all(save_dir).map_err(|err| {
        format!(
            "Failed to create save directory '{}': {err}",
            save_dir.display()
        )
    })?;
    let sanitized: String = trimmed.chars().filter(|c| !c.is_control()).collect();
    let path = save_dir.join(ACTIVE_PROFILE_FILE);
    std::fs::write(&path, format!("{profile_number}\n{sanitized}\n")).map_err(|err| {
        format!(
            "Failed to persist active profile '{}': {err}",
            path.display()
        )
    })?;
    Ok(path)
}

/// Load the previously persisted active profile `(number, name)` from `save_dir/active_profile.txt`.
pub fn load_active_profile(save_dir: &Path) -> Option<(u32, String)> {
    let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES as u32;
    let raw = std::fs::read_to_string(save_dir.join(ACTIVE_PROFILE_FILE)).ok()?;
    let mut lines = raw.lines();
    let number: u32 = lines.next()?.trim().parse().ok()?;
    if number >= max_profiles {
        return None;
    }
    let name = lines.next()?.trim();
    if name.is_empty() {
        return None;
    }
    Some((number, name.to_string()))
}

/// Mirror a valid native encrypted `savegame/mafiaNNN.sav` (`ProfileFileHead`)
/// and `savegame/mafiaNNN.SSS` (`SaveGameFileHead` + `SaveGameInfo`) header via
/// [`lhr_engine::load_save_ui::GStream`] alongside the text `.lhrsave` slot.
#[allow(dead_code)]
fn mirror_native_encrypted_save_headers(
    save_dir: &Path,
    profile: &GameSaveProfile,
    profile_number: u32,
    profile_name: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES as u32;
    let clamped_profile_number = profile_number.min(max_profiles.saturating_sub(1));
    let native_dir = save_dir.join("savegame");
    std::fs::create_dir_all(&native_dir).map_err(|err| {
        format!(
            "Failed to create native savegame directory '{}': {err}",
            native_dir.display()
        )
    })?;

    let prof_path = lhr_engine::binary_savegame::profile::ensure_profile(
        save_dir,
        clamped_profile_number,
        profile_name,
    )?;

    let save_slot_idx = u32::from(profile.slot.saturating_sub(1));
    let save_head = SaveGameFileHead {
        magic: SAVEGAME_MAGIC,
        version: SAVEGAME_VERSION,
        number: save_slot_idx,
        unknown_c: [0u8; 8],
        mission_name_id: 5000 + u32::from(profile.slot),
    };
    let save_info = SaveGameInfo {
        number: u32::from(profile.slot),
        unknown_4: 0,
        time: 0,
        date: 0,
        health: profile.player_health.clamp(0, 100) as u32,
        play_time: 0,
        unknown_18: 0,
        steal_cars: 0,
    };
    let mut save_payload = Vec::with_capacity(
        lhr_engine::load_save_ui::SAVEGAME_HEAD_BYTES
            + lhr_engine::load_save_ui::SAVEGAME_INFO_BYTES,
    );
    save_payload.extend_from_slice(&save_head.to_bytes());
    save_payload.extend_from_slice(&save_info.to_bytes());
    let save_bytes = encrypt_gstream_payload(SAVEGAME_MAGIC, &save_payload);
    let save_path = native_dir.join(format!(
        "mafia{clamped_profile_number:03}.{save_slot_idx:03}"
    ));
    std::fs::write(&save_path, &save_bytes).map_err(|err| {
        format!(
            "Failed to mirror native savegame header '{}': {err}",
            save_path.display()
        )
    })?;
    Ok((prof_path, save_path))
}

/// Headless `C_mission::Open` render/loading device used during mission boot.
#[derive(Default)]
struct GameplayOpenDevice;

impl LoadingScreenDevice for GameplayOpenDevice {
    fn set_alpha_blend_state(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn present_loading_screen(&mut self, _frame: LoadingScreenFrame<'_>) -> Result<(), String> {
        Ok(())
    }
}

impl SceneRenderBackend for GameplayOpenDevice {
    fn render_scene(&mut self, arena: &ModelArena, scene: SceneKey) -> Result<u32, ModelError> {
        match arena.scene_active_camera(scene)? {
            None => Ok(I3DERR_GENERIC),
            Some(_) => Err(ModelError::Asset(
                "Gameplay boot Open device does not draw camera scenes during Open".into(),
            )),
        }
    }
}

struct BootInfo {
    initial_streamed_blocks: usize,
    initial_streamed_models: usize,
    initial_player_pos: [f32; 3],
    has_player_actor: bool,
    scene_camera: Option<SceneCameraPose>,
}

/// A real transition has already sampled its outgoing player and car.
/// Run the source global while its actors and differences are still live.
/// An abandoned preview or interrupted boot only needs terminal disposal.
fn teardown_session(session: &mut MissionLoadSession) -> Result<MissionOwnedCounts, String> {
    let ending = session.pending_mission_change().is_some()
        || matches!(session.game_state().mission_end(), 1 | 2);
    let done = if ending {
        session.run_mission_done_start()
    } else {
        Ok(())
    };
    let cleanup = discard_session(session);
    match (done, cleanup) {
        (Ok(()), result) => result,
        (Err(error), Ok(counts)) => Err(format!("{error} (owners after disposal {counts:?})")),
        (Err(error), Err(cleanup)) => Err(format!("{error}. Disposal also failed ({cleanup})")),
    }
}

fn discard_session(session: &mut MissionLoadSession) -> Result<MissionOwnedCounts, String> {
    session
        .discard_terminal_after_interrupted_init_host()
        .map_err(|error| {
            format!(
                "session terminal disposal failed: {error:?} ({:?})",
                session.discard_failure()
            )
        })?;
    session
        .owned_counts()
        .map_err(|error| format!("session owned_counts after disposal: {error:?}"))
}

/// Boot a fresh [`MissionLoadSession`] for either `MISE01` (or any campaign
/// mission) or `freeride` with color-key cutouts and initial city base-block
/// streaming. Any error cleanly tears down the session before returning `Err`.
fn boot_mission_session(
    root: &Path,
    mission: &str,
    model_directories: &[String],
    freeride_selection: Option<FreerideState>,
    viewport: [u32; 2],
    pump_mode: HostMessagePumpMode,
) -> Result<(MissionLoadSession, BootInfo, SceneSnapshotSequence), String> {
    boot_mission_session_with_change(
        root,
        mission,
        model_directories,
        freeride_selection,
        viewport,
        pump_mode,
        None,
        None,
    )
}

fn boot_mission_session_with_change(
    root: &Path,
    mission: &str,
    model_directories: &[String],
    freeride_selection: Option<FreerideState>,
    viewport: [u32; 2],
    pump_mode: HostMessagePumpMode,
    arrival: Option<&CampaignArrival>,
    profile: Option<FreerideProfile>,
) -> Result<(MissionLoadSession, BootInfo, SceneSnapshotSequence), String> {
    let installation = lhr_assets::Installation::open(root)
        .map_err(|error| format!("Cannot open installation at {}: {error}", root.display()))?;
    let mut session = MissionLoadSession::new(installation, Pc24PrecisionState::new(false))
        .map_err(|error| format!("MissionLoadSession creation failed: {error:?}"))?;
    session.set_permissive_original_data(true);

    let mut sequence = SceneSnapshotSequence::default();
    let staged = CampaignArrival::stage(arrival, profile, &mut session, mission);
    let boot = staged.and_then(|()| {
        boot_mission_session_inner(
            &mut session,
            mission,
            model_directories,
            freeride_selection,
            viewport,
            arrival.is_some(),
            pump_mode,
            &mut sequence,
        )
    });
    match boot {
        Ok(info) => Ok((session, info, sequence)),
        Err(error) => {
            let cleanup = discard_session(&mut session);
            match cleanup {
                Ok(counts) if counts == MissionOwnedCounts::default() => Err(error),
                Ok(counts) => Err(format!(
                    "{error}; post-failure disposal left owners: {counts:?}"
                )),
                Err(disposal_err) => Err(format!("{error}; post-failure disposal: {disposal_err}")),
            }
        }
    }
}

fn boot_mission_session_inner(
    session: &mut MissionLoadSession,
    mission: &str,
    model_directories: &[String],
    freeride_selection: Option<FreerideState>,
    viewport: [u32; 2],
    from_campaign: bool,
    pump_mode: HostMessagePumpMode,
    sequence: &mut SceneSnapshotSequence,
) -> Result<BootInfo, String> {
    let size = match viewport.map(i32::try_from) {
        [Ok(width), Ok(height)] => [width, height],
        _ => return Err("Viewport extent exceeds signed Scene coordinate range".into()),
    };
    // Enable RGBA8 color-key cutouts before world/model texture uploads so
    // trees and foliage render with crisp alpha transparency.
    session
        .enable_scene_color_key_cutout()
        .map_err(|error| format!("Enable scene color-key cutout failed: {error}"))?;
    session
        .select_host_message_pump(pump_mode)
        .map_err(|error| format!("Select host message pump failed: {error}"))?;

    // Story garage commands resolve the same vehicle descriptors as Freeride.
    session
        .read_car_database_for_startup()
        .map_err(|error| format!("Car database intake failed: {error}"))?;
    let is_freeride = mission.eq_ignore_ascii_case(FREERIDE_MISSION);
    if is_freeride {
        let sel = freeride_selection.unwrap_or_else(default_freeride_selection);
        session
            .adopt_freeride_selection_host(
                sel.car,
                sel.flags,
                sel.location,
                sel.traffic_density,
                sel.pedestrian_density,
                sel.police_density,
            )
            .map_err(|error| format!("Freeride selection adoption failed: {error}"))?;
    }

    let clock = crate::host_local_time::local_timer_clock()
        .map_err(|error| format!("Local timer clock failed: {error}"))?;
    session
        .install_indicators(IndicatorsState::constructed(clock))
        .map_err(|error| format!("Install HUD indicators failed: {error}"))?;
    let _definitions_loaded = session
        .run_startup_prefix()
        .map_err(|error| format!("Startup definition prefix failed: {error}"))?;

    // Adopt clean profile settings and keyboard/mouse input bindings so HUD and
    // force-feedback GameInit succeed consistently across installations.
    session
        .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
        .map_err(|error| format!("Profile settings adoption failed: {error}"))?;
    let bindings = profile_bindings_after_load_save_init(ProfileFileIntake::NoProfileFile)
        .map_err(|error| format!("Profile control bindings failed: {error}"))?;
    let input = KeyboardMouseInput::from_profile(bindings)
        .map_err(|error| format!("Keyboard/mouse input initialization failed: {error}"))?;
    session
        .adopt_keyboard_mouse_input(input)
        .map_err(|error| format!("Keyboard/mouse input adoption failed: {error}"))?;

    let effective_dirs: Vec<String> = if model_directories.is_empty() {
        vec!["Models".into()]
    } else {
        model_directories.to_vec()
    };
    let dir_slices: Vec<&[u8]> = effective_dirs.iter().map(String::as_bytes).collect();
    let mut screen = InspectionScreen {
        size,
        viewport: [0, 0, size[0], size[1]],
    };
    let mut open_device = GameplayOpenDevice;

    if is_freeride {
        let mut attempt = FreerideAttempt::default();
        let request = FreerideRequest {
            model_directories: &dir_slices,
            projection: DEFAULT_PROJECTION,
        };
        let mut present = |_frame: PresentedFrame<'_>| Ok(());
        let start_result = session.start_freeride_presented(
            &mut attempt,
            request,
            &mut screen,
            &mut open_device,
            FreeridePresentation {
                target: viewport,
                sequence,
                present: &mut present,
            },
        );
        if attempt.init().last() != Some(InitStep::MarkInitialized) {
            return Err(format!(
                "Freeride GameInit did not reach MarkInitialized (last={:?}, result={start_result:?})",
                attempt.init().last()
            ));
        }
        match start_result {
            Ok(FreerideResult::Returned) => {}
            Ok(FreerideResult::OpenFailed(open)) => {
                return Err(format!("Freeride Open failed: {open:?}"));
            }
            Err(FreerideRunError::Callback(failure))
                if failure.step == FreerideStep::GameLoopSingle =>
            {
                // `FreerideSetupAfter` already completed inside `start_freeride_presented`.
            }
            Err(other) => {
                return Err(format!("Freeride startup stopped unexpectedly: {other:?}"));
            }
        }
    } else {
        let mut attempt = NewMissionAttempt::default();
        let request = NewMissionRequest {
            mission,
            model_directories: &dir_slices,
            projection: DEFAULT_PROJECTION,
        };
        let start_result = session.start_new_game_mission_presented(
            &mut attempt,
            request,
            &mut screen,
            &mut open_device,
            viewport,
            sequence,
            |_frame: PresentedFrame<'_>| Ok(()),
        );
        match start_result {
            Ok(NewMissionResult::InitReturned)
                if attempt.init().last() == Some(InitStep::MarkInitialized) => {}
            Ok(other) => {
                return Err(format!(
                    "Mission '{mission}' start did not complete Init (result={other:?}, last={:?})",
                    attempt.init().last()
                ));
            }
            Err(error) => {
                return Err(format!(
                    "Mission '{mission}' startup failed (last={:?}): {error:?}",
                    attempt.init().last()
                ));
            }
        }
    }

    let initial_stream = session
        .stream_base_blocks_around_player(INITIAL_STREAM_RADIUS, Some(INITIAL_STREAM_MAX_BLOCKS))
        .map_err(|error| format!("Initial city base-block streaming failed: {error}"))?;
    let initial_player_pos = session
        .player_select()
        .map(|select| select.player_pos)
        .unwrap_or([0.0; 3]);
    let has_player_actor = session
        .player_select()
        .and_then(|select| select.player)
        .is_some();
    let scene_camera = if is_menu_or_cutscene_mission(mission)
        || is_carcyclopedia_mission(mission)
        || !has_player_actor
    {
        let pose = extract_scene_camera_pose(session);
        if let Some(ref cam) = pose {
            println!(
                "Scene camera resolved for '{mission}': frame='{}' eye={:?} forward={:?}",
                cam.frame_name, cam.eye_pc, cam.forward_pc
            );
        }
        pose
    } else {
        None
    };
    let initial_player_yaw = session.gameplay_tick_state().player_yaw;
    session.enable_mise01_mission(mission, initial_player_pos, initial_player_yaw);
    session.finish_incoming_transition()?;
    if from_campaign {
        session.defer_race_to_script()?;
    } else {
        session.prepare_live_race()?;
    }
    session.start_unowned_recording(mission)?;
    let (initial_player_pos, has_player_actor) =
        if session.gameplay_tick_state().race_course_stats().is_some() {
            (
                session
                    .gameplay_tick_state()
                    .initial_spawn_pos
                    .unwrap_or(initial_player_pos),
                true,
            )
        } else {
            (initial_player_pos, has_player_actor)
        };

    Ok(BootInfo {
        initial_streamed_blocks: initial_stream.blocks_activated,
        initial_streamed_models: initial_stream.models_spawned,
        initial_player_pos,
        has_player_actor,
        scene_camera,
    })
}

/// Incremental GPU scene synchronizer over [`lhr_render::Renderer`].
///
/// When the mesh topology/texture set is stable across frames, only modified
/// vertex buffers (e.g. moving player/car/wheels) and materials are updated in
/// place; when visibility or city block streaming changes the mesh set, only
/// the differing inner draw range is replaced while preserving cached GPU
/// textures.
///
/// When an interactive GPU HUD overlay is installed via [`Self::sync_hud_overlay`],
/// it occupies the exact trailing draw slot (`self.meshes.len()`, i.e.
/// `renderer.draws.last()`), outside `0..self.meshes.len()`, so scene mesh
/// splicing automatically preserves the HUD draw without reallocating its GPU
/// texture across frames.
#[derive(Default)]
struct SceneGpuSync {
    meshes: Vec<Mesh>,
    has_lighting: Vec<bool>,
    last_draw_lighting_fingerprints: Vec<Option<u64>>,
    last_draw_normals: Vec<Option<(usize, u64)>>,
    reflections: Vec<(f32, [f32; 3])>,
    hud_overlay_viewport: Option<[u32; 2]>,
    hud_overlay_empty: bool,
    hud_rgba_scratch: Vec<u8>,
    last_hud_fingerprint: Option<(u64, Option<usize>)>,
}

#[inline]
fn fnv_mix_u64(hash: &mut u64, value: u64) {
    *hash ^= value;
    *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
}

fn mesh_lighting_fingerprint(lighting: &MeshLighting) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    match lighting.mode {
        lhr_render::LightingMode::LightMap {
            base_texture,
            modulate_2x,
        } => {
            fnv_mix_u64(&mut h, 1);
            fnv_mix_u64(
                &mut h,
                u64::from(base_texture) | (u64::from(modulate_2x) << 1),
            );
        }
        lhr_render::LightingMode::VertexColors { modulate_2x } => {
            fnv_mix_u64(&mut h, 2);
            fnv_mix_u64(&mut h, u64::from(modulate_2x));
        }
    }
    match lighting.atlas.as_ref() {
        Some(atlas) => {
            fnv_mix_u64(&mut h, 1);
            fnv_mix_u64(&mut h, Arc::as_ptr(atlas) as usize as u64);
            fnv_mix_u64(
                &mut h,
                u64::from(atlas.width) | (u64::from(atlas.height) << 32),
            );
        }
        None => fnv_mix_u64(&mut h, 0),
    }
    fnv_mix_u64(&mut h, lighting.uv2.len() as u64);
    for &[u, v] in &lighting.uv2 {
        let bits = u64::from(u.to_bits()) | (u64::from(v.to_bits()) << 32);
        fnv_mix_u64(&mut h, bits);
    }
    fnv_mix_u64(&mut h, lighting.colors.len() as u64);
    for &[r, g, b, a] in &lighting.colors {
        let rg = u64::from(r.to_bits()) | (u64::from(g.to_bits()) << 32);
        let ba = u64::from(b.to_bits()) | (u64::from(a.to_bits()) << 32);
        fnv_mix_u64(&mut h, rg);
        fnv_mix_u64(&mut h, ba);
    }
    h
}

fn mesh_normals_fingerprint(normals: &[[f32; 3]]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    fnv_mix_u64(&mut h, normals.len() as u64);
    for &[x, y, z] in normals {
        let xy = u64::from(x.to_bits()) | (u64::from(y.to_bits()) << 32);
        fnv_mix_u64(&mut h, xy);
        fnv_mix_u64(&mut h, u64::from(z.to_bits()));
    }
    h
}

fn hud_raster_viewport(viewport: [u32; 2]) -> [u32; 2] {
    let w = viewport[0].max(1);
    let h = viewport[1].max(1);
    if h > 1080 {
        let hud_h = 1080u32;
        let hud_w = ((u64::from(w) * 1080) / u64::from(h)).max(1) as u32;
        [hud_w, hud_h]
    } else {
        [w, h]
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum HudOverlaySlotAction {
    /// Insert the HUD overlay draw at `index..index` (first interactive frame).
    Insert(usize),
    /// Update the existing HUD overlay texture in-place via `Renderer::update_texture`.
    UpdateInPlace(usize),
    /// Replace the HUD overlay mesh at `index..index + 1` after a viewport resize.
    ReplaceOnResize(usize),
}

fn hud_overlay_slot_action(
    scene_mesh_count: usize,
    current_viewport: Option<[u32; 2]>,
    next_viewport: [u32; 2],
) -> HudOverlaySlotAction {
    match current_viewport {
        None => HudOverlaySlotAction::Insert(scene_mesh_count),
        Some(vp) if vp == next_viewport => HudOverlaySlotAction::UpdateInPlace(scene_mesh_count),
        Some(_) => HudOverlaySlotAction::ReplaceOnResize(scene_mesh_count),
    }
}

impl SceneGpuSync {
    fn sync(
        &mut self,
        renderer: &mut Renderer,
        next_meshes: Vec<Mesh>,
        lighting: &[Option<MeshLighting>],
        draw_normals: &[Option<Vec<[f32; 3]>>],
        reflections: &[(f32, [f32; 3])],
    ) -> Result<(), String> {
        if lighting.len() != next_meshes.len() {
            return Err("Scene snapshot mesh count and lighting count differ".into());
        }
        if draw_normals.len() != next_meshes.len() {
            return Err("Scene snapshot mesh count and normal count differ".into());
        }
        if reflections.len() != next_meshes.len() {
            return Err("Scene snapshot mesh count and reflection count differ".into());
        }
        let old_len = self.meshes.len();
        let next_len = next_meshes.len();
        let (old_range, new_range) = mesh_replacement_ranges(&self.meshes, &next_meshes);
        let prefix = old_range.start;
        let suffix = old_len - old_range.end;
        if !old_range.is_empty() || !new_range.is_empty() {
            renderer.replace_meshes(old_range.clone(), &next_meshes[new_range.clone()])?;
            self.has_lighting.splice(
                old_range.clone(),
                std::iter::repeat_n(false, new_range.len()),
            );
            self.last_draw_lighting_fingerprints.splice(
                old_range.clone(),
                std::iter::repeat_n(None, new_range.len()),
            );
            self.last_draw_normals.splice(
                old_range.clone(),
                std::iter::repeat_n(None, new_range.len()),
            );
            self.reflections.splice(
                old_range,
                std::iter::repeat_n((0.0_f32, [1.0_f32, 1.0, 1.0]), new_range.len()),
            );
        }
        for (index, mesh) in next_meshes.iter().enumerate().take(prefix) {
            let prev = &self.meshes[index];
            if !vertices_equal(&prev.vertices, &mesh.vertices) {
                renderer.update_mesh_vertices(index, &mesh.vertices)?;
            }
            if prev.material != mesh.material {
                renderer.update_render_material(index, mesh.material)?;
            }
        }
        for offset in 0..suffix {
            let old_index = old_len - suffix + offset;
            let new_index = next_len - suffix + offset;
            let prev = &self.meshes[old_index];
            let mesh = &next_meshes[new_index];
            if !vertices_equal(&prev.vertices, &mesh.vertices) {
                renderer.update_mesh_vertices(new_index, &mesh.vertices)?;
            }
            if prev.material != mesh.material {
                renderer.update_render_material(new_index, mesh.material)?;
            }
        }
        for (index, entry) in lighting.iter().enumerate() {
            match entry {
                Some(mesh_lighting) => {
                    let fp = mesh_lighting_fingerprint(mesh_lighting);
                    if !self.has_lighting[index]
                        || self.last_draw_lighting_fingerprints[index] != Some(fp)
                    {
                        renderer.set_mesh_lighting(index, mesh_lighting)?;
                        self.has_lighting[index] = true;
                        self.last_draw_lighting_fingerprints[index] = Some(fp);
                    }
                }
                None if self.has_lighting[index] => {
                    renderer.clear_mesh_lighting(index)?;
                    self.has_lighting[index] = false;
                    self.last_draw_lighting_fingerprints[index] = None;
                }
                None => {}
            }
        }
        for (index, entry) in draw_normals.iter().enumerate() {
            match entry {
                Some(normals) => {
                    let fp = (normals.len(), mesh_normals_fingerprint(normals));
                    if self.last_draw_normals[index] != Some(fp) {
                        renderer.set_mesh_normals(index, normals)?;
                        self.last_draw_normals[index] = Some(fp);
                    }
                }
                None if self.last_draw_normals[index].is_some() => {
                    renderer.clear_mesh_normals(index)?;
                    self.last_draw_normals[index] = None;
                }
                None => {}
            }
        }
        for (index, &(raw_strength, raw_tint)) in reflections.iter().enumerate() {
            let normalized = if raw_strength.is_finite() && raw_strength > 0.001 {
                let tint = raw_tint.map(|c| {
                    if c.is_finite() {
                        c.clamp(0.0, 2.0)
                    } else {
                        1.0
                    }
                });
                (raw_strength.clamp(0.0, 1.0), tint)
            } else {
                (0.0, [1.0, 1.0, 1.0])
            };
            let prev = self.reflections[index];
            let changed = (prev.0 - normalized.0).abs() > 1e-4
                || (prev.1[0] - normalized.1[0]).abs() > 1e-4
                || (prev.1[1] - normalized.1[1]).abs() > 1e-4
                || (prev.1[2] - normalized.1[2]).abs() > 1e-4;
            if changed {
                if normalized.0 <= 0.001 {
                    renderer.clear_mesh_reflection(index)?;
                } else {
                    renderer.set_mesh_reflection(index, normalized.0, normalized.1)?;
                }
                self.reflections[index] = normalized;
            }
        }
        self.meshes = next_meshes;
        Ok(())
    }

    fn hud_design(&self, fallback_viewport: [u32; 2]) -> [f32; 2] {
        let vp = self.hud_overlay_viewport.unwrap_or(fallback_viewport);
        [vp[0].max(1) as f32, vp[1].max(1) as f32]
    }

    fn sync_hud_overlay_texture(
        &mut self,
        renderer: &mut Renderer,
        viewport: [u32; 2],
        texture: lhr_render::Texture,
    ) -> Result<(), String> {
        let design = [viewport[0] as f32, viewport[1] as f32];
        match hud_overlay_slot_action(self.meshes.len(), self.hud_overlay_viewport, viewport) {
            HudOverlaySlotAction::UpdateInPlace(hud_index) => {
                renderer.update_texture(hud_index, &texture)?;
            }
            HudOverlaySlotAction::ReplaceOnResize(hud_index) => {
                let mesh = build_hud_overlay_mesh(design, Arc::new(texture));
                renderer.replace_meshes(hud_index..hud_index + 1, &[mesh])?;
                self.hud_overlay_viewport = Some(viewport);
            }
            HudOverlaySlotAction::Insert(hud_index) => {
                let mesh = build_hud_overlay_mesh(design, Arc::new(texture));
                renderer.replace_meshes(hud_index..hud_index, &[mesh])?;
                self.hud_overlay_viewport = Some(viewport);
            }
        }
        self.hud_overlay_empty = false;
        self.last_hud_fingerprint = None;
        Ok(())
    }

    /// Synchronize the live fullscreen 1930s Mafia HUD overlay at the trailing
    /// draw slot (`self.meshes.len()`), updating its GPU texture in-place at
    /// steady viewport size and cleanly replacing it on window resize.
    ///
    /// Above 1080p, rasterizes at an aspect-preserving `hud_w × 1080` canvas
    /// so GPU bilinear scaling keeps 4K crisp at 4× lower CPU & PCIe cost.
    /// Reuses `self.hud_rgba_scratch` to eliminate per-frame multi-megabyte
    /// heap churn and skips both rasterization and `renderer.update_texture`
    /// whenever the quantized HUD fingerprint is unchanged.
    fn sync_hud_overlay(
        &mut self,
        renderer: &mut Renderer,
        viewport: [u32; 2],
        telemetry: &LiveHudTelemetry,
        hud_assets: Option<&MafiaHudAssets>,
    ) -> Result<(), String> {
        let hud_vp = hud_raster_viewport(viewport);
        let assets_ptr = hud_assets.map(|a| std::ptr::from_ref(a) as usize);
        let fingerprint = (
            hud_overlay_fingerprint(hud_vp, telemetry, hud_assets.is_some()),
            assets_ptr,
        );
        if !self.hud_overlay_empty
            && self.hud_overlay_viewport == Some(hud_vp)
            && self.last_hud_fingerprint == Some(fingerprint)
        {
            return Ok(());
        }
        let [w, h] = build_hud_overlay_texture_with_assets_into(
            hud_vp[0],
            hud_vp[1],
            telemetry,
            hud_assets,
            &mut self.hud_rgba_scratch,
        );
        let raster_vp = [w, h];
        let design = [w as f32, h as f32];
        match hud_overlay_slot_action(self.meshes.len(), self.hud_overlay_viewport, raster_vp) {
            HudOverlaySlotAction::UpdateInPlace(hud_index) => {
                // Temporarily move `hud_rgba_scratch` into the upload wrapper and
                // reclaim its backing allocation immediately after `update_texture`.
                let rgba = std::mem::take(&mut self.hud_rgba_scratch);
                let texture = lhr_render::Texture {
                    width: w,
                    height: h,
                    rgba,
                    repeat: [false, false],
                };
                let result = renderer.update_texture(hud_index, &texture);
                self.hud_rgba_scratch = texture.rgba;
                result?;
            }
            HudOverlaySlotAction::ReplaceOnResize(hud_index) => {
                let texture = lhr_render::Texture {
                    width: w,
                    height: h,
                    rgba: self.hud_rgba_scratch.clone(),
                    repeat: [false, false],
                };
                let mesh = build_hud_overlay_mesh(design, Arc::new(texture));
                renderer.replace_meshes(hud_index..hud_index + 1, &[mesh])?;
                self.hud_overlay_viewport = Some(raster_vp);
            }
            HudOverlaySlotAction::Insert(hud_index) => {
                let texture = lhr_render::Texture {
                    width: w,
                    height: h,
                    rgba: self.hud_rgba_scratch.clone(),
                    repeat: [false, false],
                };
                let mesh = build_hud_overlay_mesh(design, Arc::new(texture));
                renderer.replace_meshes(hud_index..hud_index, &[mesh])?;
                self.hud_overlay_viewport = Some(raster_vp);
            }
        }
        self.hud_overlay_empty = false;
        self.last_hud_fingerprint = Some(fingerprint);
        Ok(())
    }

    /// Synchronize a fully transparent 1×1 HUD overlay (suppressing the in-game
    /// combat HUD on menu and cutscene scenes while preserving the trailing
    /// overlay draw slot so opening the `Esc` pause menu remains seamless).
    /// Skips re-uploading on subsequent frames while already empty.
    fn sync_empty_hud_overlay(
        &mut self,
        renderer: &mut Renderer,
        _viewport: [u32; 2],
    ) -> Result<(), String> {
        if self.hud_overlay_empty && self.hud_overlay_viewport == Some([1, 1]) {
            return Ok(());
        }
        let texture = lhr_render::Texture {
            width: 1,
            height: 1,
            rgba: vec![0u8, 0, 0, 0],
            repeat: [false, false],
        };
        self.sync_hud_overlay_texture(renderer, [1, 1], texture)?;
        self.hud_overlay_empty = true;
        self.last_hud_fingerprint = None;
        Ok(())
    }
}

fn vertices_equal(a: &[Vertex], b: &[Vertex]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(va, vb)| va.position == vb.position && va.uv == vb.uv)
}

fn same_draw_storage(a: &Mesh, b: &Mesh) -> bool {
    a.vertices.len() == b.vertices.len()
        && a.indices == b.indices
        && matches!(a.material, RenderMaterial::Legacy)
            == matches!(b.material, RenderMaterial::Legacy)
        && match (&a.texture, &b.texture) {
            (None, None) => true,
            (Some(ta), Some(tb)) => {
                Arc::ptr_eq(ta, tb)
                    || (ta.width == tb.width
                        && ta.height == tb.height
                        && ta.repeat == tb.repeat
                        && ta.rgba == tb.rgba)
            }
            _ => false,
        }
}

fn mesh_replacement_ranges(current: &[Mesh], next: &[Mesh]) -> (Range<usize>, Range<usize>) {
    let prefix = current
        .iter()
        .zip(next.iter())
        .take_while(|(a, b)| same_draw_storage(a, b))
        .count();
    let suffix = current[prefix..]
        .iter()
        .rev()
        .zip(next[prefix..].iter().rev())
        .take_while(|(a, b)| same_draw_storage(a, b))
        .count();
    (prefix..current.len() - suffix, prefix..next.len() - suffix)
}

fn ensure_parent_dir(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "Cannot create screenshot directory {}: {error}",
                    parent.display()
                )
            })?;
        }
    }
    Ok(())
}

fn build_live_hud_telemetry(
    session: &MissionLoadSession,
    text_db: Option<&lhr_assets::TextDb>,
    summary: &TickSummary,
    viewport: [u32; 2],
    mission_label: &str,
    fallback_camera_label: &'static str,
) -> LiveHudTelemetry {
    let tick_state = session.gameplay_tick_state();
    let live_rpm = tick_state.car_rpm;
    let rpm_norm = if summary.in_car && live_rpm.is_finite() && live_rpm > 0.0 {
        live_rpm.clamp(0.0, 1.0)
    } else {
        estimate_rpm_norm(summary.in_car, summary.car_speed_kmh, summary.car_gear)
    };
    let live_camera_label = if tick_state.tick_count > 0 {
        camera_mode_label_for(tick_state.camera_distance_mode)
    } else {
        fallback_camera_label
    };
    let mut hud = telemetry_from_session_with_text(
        session,
        text_db.map(|db| db as &dyn HudTextLookup),
        summary.in_car,
        summary.car_speed_kmh,
        summary.car_gear,
        rpm_norm,
        summary.player_pos,
        summary.player_yaw,
        mission_label,
        live_camera_label,
        summary.tick_count,
    );
    hud.is_night_mission = is_night_mission(mission_label);
    hud.speed_limiter_on = tick_state.speed_limiter_enabled;
    let camera_under_roof =
        session_world_fx::is_camera_under_roof(session.collision(), summary.camera_pos);
    hud.rain_intensity = if camera_under_roof {
        0.0
    } else {
        tick_state.weather_particles.rain_intensity
    };
    if tick_state.freeride_economy.active {
        if let Some(detailed) = tick_state.freeride_economy.objective_text_detailed() {
            hud.objective_text = Some(detailed);
        }
    }
    hud.exhaust_smoke_alpha = tick_state.weather_particles.exhaust_smoke_alpha;
    hud.particle_tick = tick_state.weather_particles.tick_counter;
    hud.crosshair_spread = tick_state.crosshair_spread();
    hud.crosshair_hit_flash = tick_state.crosshair_hit_flash();
    hud.engine_smoke_alpha = tick_state.engine_smoke_alpha;
    hud.sniper_scope_active = tick_state.sniper_scope_active;
    hud.city_service_prompt = tick_state.city_service_prompt.clone();
    let cam_delta_sq = (summary.camera_target[0] - summary.camera_pos[0]).powi(2)
        + (summary.camera_target[1] - summary.camera_pos[1]).powi(2)
        + (summary.camera_target[2] - summary.camera_pos[2]).powi(2);
    if cam_delta_sq.is_finite() && cam_delta_sq > 1e-4 {
        let aspect = viewport[0] as f32 / viewport[1].max(1) as f32;
        project_world_fx_with_camera(
            tick_state,
            summary.camera_pos,
            summary.camera_target,
            aspect,
            &mut hud,
        );
    }
    hud.suppress_2d_world_fx = true;
    hud
}

#[allow(dead_code)]
fn build_cutscene_hud_telemetry(
    cutscene: &CutsceneTimelineState,
    pause_menu: Option<PauseMenuOverlay>,
) -> LiveHudTelemetry {
    LiveHudTelemetry {
        cutscene_letterbox: true,
        subtitle_text: cutscene.current_subtitle().map(str::to_string),
        pause_menu,
        ..LiveHudTelemetry::default()
    }
}

fn build_cutscene_hud_telemetry_with_host(
    session: &MissionLoadSession,
    text_db: Option<&lhr_assets::TextDb>,
    _cutscene: &CutsceneTimelineState,
    pause_menu: Option<PauseMenuOverlay>,
) -> LiveHudTelemetry {
    let ch = &session.gameplay_tick_state().cutscene_host;
    let subtitle_text = ch
        .active_subtitle_id
        .and_then(|id| text_db.and_then(|db| db.lookup_hud_text(id)))
        .or_else(|| {
            lhr_engine::session_hud_overlay::resolve_staged_subtitle(
                session.game_state().subtitles(),
                text_db.map(|db| db as &dyn HudTextLookup),
            )
        });
    LiveHudTelemetry {
        cutscene_letterbox: true,
        cutscene_fade_alpha: if ch.overlay_fade_alpha.is_finite() {
            ch.overlay_fade_alpha.clamp(0.0, 1.0)
        } else {
            0.0
        },
        cutscene_fade_color: ch.overlay_fade_color,
        credits_screen: ch.credits_overlay(),
        subtitle_text,
        pause_menu,
        ..LiveHudTelemetry::default()
    }
}

fn build_save_profile_from_session(
    mission_name: &str,
    summary: &TickSummary,
    session: &MissionLoadSession,
    slot: u8,
) -> GameSaveProfile {
    let tick_state = session.gameplay_tick_state();
    GameSaveProfile {
        version: SAVE_PROFILE_VERSION,
        slot,
        mission_name: mission_name.to_string(),
        player_pos: summary.player_pos,
        player_yaw: summary.player_yaw,
        player_health: tick_state.combat.player_health,
        car_health: tick_state.combat.car_health,
        cash_usd: tick_state.freeride_economy.cash_usd,
        fares_completed: tick_state.freeride_economy.fares_completed,
        completed_missions: Vec::new(),
        garage_cars: tick_state.salieri_garage.stored_cars.clone(),
        unlocked_weapons_mask: tick_state.weapons.unlocked_weapons_mask,
    }
}

/// Restore saved pose, combat, and economy progress from `profile` onto a live
/// [`MissionLoadSession`] and display the Czech load confirmation toast.
#[allow(dead_code)]
pub fn apply_saved_profile_to_session(
    session: &mut MissionLoadSession,
    profile: &GameSaveProfile,
) -> Result<(), String> {
    profile.validate_gameplay_restore()?;
    let active = &session.gameplay_tick_state().active_mission_name;
    if !active.is_empty() && !active.eq_ignore_ascii_case(&profile.mission_name) {
        return Err("text save does not match the running mission".into());
    }
    session.apply_saved_player_pose(profile.player_pos, profile.player_yaw);
    let max_hp = session
        .gameplay_tick_state()
        .combat
        .player_max_health
        .max(1);
    session.restore_player_lives(profile.player_health, max_hp);
    let state = session.gameplay_tick_state_mut();
    state.combat.car_health = if profile.car_health.is_finite() {
        profile.car_health.clamp(0.0, 100.0)
    } else {
        100.0
    };
    state.freeride_economy.cash_usd = profile.cash_usd;
    state.freeride_economy.fares_completed = profile.fares_completed;
    state.salieri_garage.stored_cars = profile.garage_cars.clone();
    state.salieri_garage.close();
    state.salieri_garage.selected_index = 0;
    state.yellow_pete_gunshop.close();
    state.yellow_pete_gunshop.selected_index = 0;
    if profile.unlocked_weapons_mask != 0 {
        state.weapons.unlocked_weapons_mask = profile.unlocked_weapons_mask;
    }
    state.combat.set_toast("Hra načtena (Slot 1)", 2500);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn capture_frame_with_hud(
    session: &mut MissionLoadSession,
    menu: &script_menu::MenuController,
    text_db: Option<&lhr_assets::TextDb>,
    hud_assets: Option<&MafiaHudAssets>,
    options: &GameOptions,
    renderer: &mut Renderer,
    gpu_sync: &mut SceneGpuSync,
    viewport: [u32; 2],
    sequence: &mut SceneSnapshotSequence,
    summary: &mut TickSummary,
    mission_label: &str,
    camera_mode_label: &'static str,
    use_scene_camera: bool,
    boot_scene_camera: Option<&SceneCameraPose>,
    cutscene: &CutsceneTimelineState,
    carcyclopedia: Option<&CarcyclopediaHostState>,
    path: &Path,
) -> Result<(), String> {
    ensure_parent_dir(path)?;
    let mut snapshot = session
        .snapshot_loaded_scene(viewport, sequence)
        .map_err(|error| format!("Snapshot loaded scene failed: {error}"))?;
    if let Some(cc) = carcyclopedia {
        let (turntable_anchor_pc, showroom_camera_pc) = session.carcyclopedia_showroom_anchors();
        let orbit_pose = cc.compute_orbit_camera_pose(
            turntable_anchor_pc,
            showroom_camera_pc,
            boot_scene_camera,
        );
        apply_scene_camera_to_frame(&orbit_pose, viewport, &mut snapshot.frame);
        summary.camera_pos = orbit_pose.eye_pc;
        summary.camera_target = [
            orbit_pose.eye_pc[0] + orbit_pose.forward_pc[0] * 10.0,
            orbit_pose.eye_pc[1] + orbit_pose.forward_pc[1] * 10.0,
            orbit_pose.eye_pc[2] + orbit_pose.forward_pc[2] * 10.0,
        ];
    } else if use_scene_camera {
        resolve_scene_camera_for_snapshot(
            boot_scene_camera,
            session,
            &mut snapshot,
            viewport,
            summary,
        );
    } else if session
        .gameplay_tick_state()
        .cutscene_host
        .active_camera_pose
        .is_some()
        || session
            .gameplay_tick_state()
            .cutscene_host
            .dialog_camera_pose
            .is_some()
    {
        resolve_scene_camera_for_snapshot(None, session, &mut snapshot, viewport, summary);
    }
    let elapsed_ms = session.gameplay_tick_state().elapsed_ms;
    let preview_seconds = if elapsed_ms > 0 {
        elapsed_ms as f32 * 0.001
    } else {
        summary.tick_count as f32 * (FIXED_TICK_MS as f32 * 0.001)
    };
    apply_session_visual_environment(
        renderer,
        session,
        mission_label,
        summary.camera_pos,
        preview_seconds,
    )
    .map_err(|error| format!("Visual environment setup failed: {error}"))?;
    if !options.sun_shadows {
        renderer.set_shadow_map(ShadowMapConfig::default());
    }
    let world_fx_summary = summary.to_world_fx_summary();
    session_world_fx::apply_session_world_fx_and_lights(
        renderer,
        session,
        &world_fx_summary,
        preview_seconds,
    )
    .map_err(|error| format!("World FX and dynamic lights setup failed: {error}"))?;
    renderer.set_planar_reflection(resolve_planar_reflection_config(
        options,
        snapshot.detected_water_plane_y,
        mission_label,
    ));
    gpu_sync.sync(
        renderer,
        snapshot.scene.meshes,
        &snapshot.lighting,
        &snapshot.draw_normals,
        &snapshot.reflections,
    )?;
    renderer
        .capture_scene_frame(viewport[0], viewport[1], &snapshot.frame, path)
        .map_err(|error| {
            format!(
                "DX12 scene frame capture to {} failed: {error}",
                path.display()
            )
        })?;
    renderer.device.poll(wgpu::Maintain::Wait);
    if menu.is_open() {
        let telemetry = LiveHudTelemetry {
            pause_menu: Some(menu.overlay(session, text_db)?),
            ..LiveHudTelemetry::default()
        };
        composite_hud_on_png_with_assets(path, &telemetry, hud_assets)?;
    } else if let Some(cc) = carcyclopedia {
        let telemetry = LiveHudTelemetry {
            carcyclopedia: Some(cc.to_hud_card()),
            ..LiveHudTelemetry::default()
        };
        composite_hud_on_png_with_assets(path, &telemetry, hud_assets)
            .map_err(|error| format!("HUD compositing on {} failed: {error}", path.display()))?;
    } else if cutscene.active {
        let telemetry = build_cutscene_hud_telemetry_with_host(session, text_db, cutscene, None);
        composite_hud_on_png_with_assets(path, &telemetry, hud_assets)
            .map_err(|error| format!("HUD compositing on {} failed: {error}", path.display()))?;
    } else if !is_menu_or_cutscene_mission(mission_label) {
        let telemetry = build_live_hud_telemetry(
            session,
            text_db,
            summary,
            viewport,
            mission_label,
            camera_mode_label,
        );
        composite_hud_on_png_with_assets(path, &telemetry, hud_assets)
            .map_err(|error| format!("HUD compositing on {} failed: {error}", path.display()))?;
    }
    Ok(())
}

/// Boot a mission, execute scripted 16 ms gameplay ticks, capture DX12 GPU
/// screenshots with HUD compositing, and verify zero leaks on disposal.
pub fn run_scripted_gameplay_capture(
    config: ScriptedCaptureConfig,
) -> Result<ScriptedCaptureReport, String> {
    config.validate()?;
    let (mut session, boot_info, mut sequence) = boot_mission_session(
        &config.root,
        &config.mission,
        &config.model_directories,
        config.freeride_selection,
        config.viewport,
        HostMessagePumpMode::NoWindow,
    )?;

    let mut audio = playback::Playback::default();
    let body_result =
        execute_scripted_capture(&mut session, &config, &boot_info, &mut sequence, &mut audio);
    let teardown_result = teardown_live_resources(&mut session, &mut audio.bridge, &mut None);

    match (body_result, teardown_result) {
        (Ok(mut report), Ok(counts)) => {
            report.owned_counts_after_disposal = counts;
            report.zero_leaks = counts == MissionOwnedCounts::default();
            if !report.zero_leaks {
                return Err(format!(
                    "Scripted gameplay capture leaked session owners after disposal: {counts:?}"
                ));
            }
            println!(
                "Gameplay city summary: mission={} ticks={} traffic_cars={} (moved={}) pedestrians={} (animated={}) mission_humans_animated={} headlights_lit={} railways={} bridges={}",
                report.mission,
                report.ticks_executed,
                report.final_traffic_cars_active,
                report.final_traffic_cars_moved,
                report.final_pedestrians_moved,
                report.final_pedestrians_animated,
                report.final_mission_humans_animated,
                report.final_headlights_lit,
                report.final_railways_moved,
                report.final_bridges_updated,
            );
            println!(
                "Gameplay combat/economy summary: shots_fired={} hits_landed={} enemies_defeated={} hostile_visuals={} dropped_weapons={} cash_usd=${} fares_completed={} fines_paid={} game_over={}",
                report.shots_fired,
                report.hits_landed,
                report.enemies_defeated,
                report.hostile_visuals,
                report.dropped_weapons,
                report.cash_usd,
                report.fares_completed,
                report.fines_paid,
                report.game_over,
            );
            if report.final_mise01.active {
                println!(
                    "MISE01 script phase={:?} mission_complete={}",
                    report.final_mise01.phase,
                    report.final_mise01.is_complete(),
                );
            }
            Ok(report)
        }
        (Ok(_), Err(teardown_err)) => Err(format!(
            "Scripted gameplay capture completed, but session disposal failed: {teardown_err}"
        )),
        (Err(body_err), Ok(counts)) => {
            if counts != MissionOwnedCounts::default() {
                Err(format!(
                    "{body_err}; session disposal also leaked owners: {counts:?}"
                ))
            } else {
                Err(body_err)
            }
        }
        (Err(body_err), Err(teardown_err)) => Err(format!(
            "{body_err}; session disposal also failed: {teardown_err}"
        )),
    }
}

fn execute_scripted_capture(
    session: &mut MissionLoadSession,
    config: &ScriptedCaptureConfig,
    boot_info: &BootInfo,
    sequence: &mut SceneSnapshotSequence,
    audio: &mut playback::Playback,
) -> Result<ScriptedCaptureReport, String> {
    let instance = lhr_render::instance();
    let mut renderer = pollster::block_on(Renderer::new(
        &instance,
        None,
        &Scene { meshes: Vec::new() },
        wgpu::TextureFormat::Rgba8Unorm,
        config.linear_filtering,
    ))
    .map_err(|error| format!("Offscreen DX12 renderer initialization failed: {error}"))?;
    let mut gpu_sync = SceneGpuSync::default();
    let installation = session.installation_arc();
    let text_db = load_localized_text_db(&installation);
    let hud_assets = Some(MafiaHudAssets::load(&installation));

    let mission_label = config.mission.to_ascii_uppercase();
    let camera_mode_label = CAMERA_MODE_LABELS[0];
    let use_scene_camera = is_menu_or_cutscene_mission(&config.mission);
    let _has_player_actor = boot_info.has_player_actor;
    // The scene detector owns the recording name, its differences and its
    // start time. The scene classification only selects the host tick/HUD.
    let cutscene = CutsceneTimelineState::for_scene(&config.mission);
    let mut carcyclopedia = (is_carcyclopedia_mission(&config.mission)
        || config.script == ScriptedAction::CarcyclopediaShowcase)
        .then(|| {
            CarcyclopediaHostState::load_for_installation(Some(&installation), text_db.as_ref())
        });
    if let Some(cc) = carcyclopedia.as_ref() {
        if let Some(card) = cc.selected_card() {
            session.sync_carcyclopedia_car_model(&card.model_id, 0, cc.turntable_yaw);
        }
    }
    if config.script == ScriptedAction::ChampionshipShowcase {
        session.enable_racing_championship()?;
        session.championship_confirm_or_advance()?;
    }
    let mut taxi_driver = None;
    let race_driver = matches!(
        config.script,
        ScriptedAction::AutodromRace | ScriptedAction::ChampionshipShowcase
    )
    .then(|| race_capture::CaptureDriver::from_grid(session))
    .transpose()?;
    audio.attach(session, &installation, &config.mission);
    let options = GameOptions::load_from_dir(&save_profile::default_save_dir());
    audio
        .bridge
        .set_volume_levels(options.music_volume, options.sfx_volume);
    session
        .gameplay_tick_state_mut()
        .audio_bridge
        .set_volume_levels(options.music_volume, options.sfx_volume);
    let mut capture = config.audio_out_path.as_ref().map(|_| Vec::new());
    let mut menu = script_menu::MenuController::default();
    menu.refresh(session);
    let mut total_streamed_blocks = boot_info.initial_streamed_blocks;
    let mut total_streamed_models = boot_info.initial_streamed_models;
    let mut player_anim_ticked_frames: u64 = 0;
    let mut max_explosions_observed: usize = 0;
    let mut captured_paths = Vec::new();
    let mut summary = TickSummary {
        player_pos: boot_info.initial_player_pos,
        in_car: session.gameplay_tick_state().in_car.is_some()
            || config.mission.eq_ignore_ascii_case(FREERIDE_MISSION),
        ..TickSummary::default()
    };

    for tick_idx in 0..config.ticks {
        if playback_stopped(session, &menu) {
            break;
        }
        let completed_tick = tick_idx + 1;
        if let Some(cc) = carcyclopedia.as_mut() {
            cc.tick(FIXED_TICK_MS);
            if config.script == ScriptedAction::CarcyclopediaShowcase {
                if completed_tick.is_multiple_of(25) {
                    cc.next_car();
                }
                if completed_tick == 40 {
                    cc.adjust_zoom(-0.18);
                }
            }
            if let Some(card) = cc.selected_card() {
                session.sync_carcyclopedia_car_model(&card.model_id, 0, cc.turntable_yaw);
            }
            summary.tick_count = u64::from(completed_tick);
        } else if use_scene_camera {
            if cutscene.active || session.gameplay_tick_state().cutscene_host.is_playing() {
                summary.mission_humans_animated = session
                    .tick_cutscene_scene_frame(FIXED_TICK_MS)
                    .map_err(|error| {
                        format!(
                            "tick_cutscene_scene_frame failed at tick {completed_tick}: {error}"
                        )
                    })?;
                session.play_pending_speech(&mut audio.bridge);
            }
            summary.tick_count = u64::from(completed_tick);
        } else {
            let mut input = if config.script == ScriptedAction::Mise01Playthrough {
                let state = session.gameplay_tick_state();
                if !state.mise01.active {
                    return Err("mise01-playthrough requires MISE01".into());
                }
                if state.cutscene_host.is_playing() {
                    session.skip_active_cutscene();
                    GameplayInputState::default()
                } else if state.in_car.is_some() && session.pending_mission_change().is_none() {
                    let driver = match &mut taxi_driver {
                        Some(existing) => existing,
                        None => taxi_driver.insert(first_mission_capture::Driver::new(session)?),
                    };
                    driver.input(session, summary.player_pos)
                } else {
                    GameplayInputState::default()
                }
            } else if let Some(driver) = &race_driver {
                if tick_idx == 0 {
                    GameplayInputState::default()
                } else {
                    driver.input(session, summary.player_pos)
                }
            } else {
                config.script.input_for_tick(tick_idx, summary.in_car)
            };
            if config.script == ScriptedAction::CityShowcase
                && input.toggle_headlights
                && session.headlights_active()
            {
                // Keep headlights ON during city-showcase even in night missions.
                input.toggle_headlights = false;
            }
            let report = session
                .tick_gameplay(FIXED_TICK_MS, &input)
                .map_err(|error| {
                    format!("tick_gameplay failed at tick {completed_tick}: {error}")
                })?;
            total_streamed_blocks += report.streamed_blocks_activated;
            total_streamed_models += report.streamed_models_spawned;
            if report.player_anim_ticked {
                player_anim_ticked_frames += 1;
            }
            max_explosions_observed = max_explosions_observed.max(
                session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .explosions
                    .len(),
            );
            audio.on_gameplay_tick(session, &summary, &report, &installation, &config.mission)?;
            summary = TickSummary::from_report(&report);
        }

        menu.refresh(session);
        if !playback_stopped(session, &menu) {
            let block = audio.mix_tick(session, FIXED_TICK_MS, &mut None)?;
            if let Some(pcm) = &mut capture {
                pcm.extend_from_slice(block);
            }
        }
        // A headless game frame has one virtual presentation. An explicit
        // diagnostic capture can inspect even a frame hidden in the window.
        if carcyclopedia.is_none() && !playback_stopped(session, &menu) {
            session.present_mission_frame()?;
        }
        for (target_tick, extra_path) in &config.extra_captures {
            if *target_tick == completed_tick {
                capture_frame_with_hud(
                    session,
                    &menu,
                    text_db.as_ref(),
                    hud_assets.as_ref(),
                    &options,
                    &mut renderer,
                    &mut gpu_sync,
                    config.viewport,
                    sequence,
                    &mut summary,
                    &mission_label,
                    camera_mode_label,
                    use_scene_camera,
                    boot_info.scene_camera.as_ref(),
                    &cutscene,
                    carcyclopedia.as_ref(),
                    extra_path,
                )?;
                captured_paths.push(extra_path.clone());
            }
        }
    }

    capture_frame_with_hud(
        session,
        &menu,
        text_db.as_ref(),
        hud_assets.as_ref(),
        &options,
        &mut renderer,
        &mut gpu_sync,
        config.viewport,
        sequence,
        &mut summary,
        &mission_label,
        camera_mode_label,
        use_scene_camera,
        boot_info.scene_camera.as_ref(),
        &cutscene,
        carcyclopedia.as_ref(),
        &config.output_path,
    )?;
    captured_paths.push(config.output_path.clone());

    if let (Some(path), Some(pcm)) = (&config.audio_out_path, capture) {
        ensure_parent_dir(path)?;
        mafia_music::write_stereo_wav_i16(path, &pcm, INTERACTIVE_AUDIO_SAMPLE_RATE)?;
        println!(
            "Saved gameplay audio to {} ({} stereo frames)",
            path.display(),
            pcm.len() / 2
        );
    }

    let tick_state = session.gameplay_tick_state();
    if let Some((gates, meters, rivals, driven)) = tick_state.race_course_stats() {
        println!("Race course: gates={gates} length_m={meters:.1} rivals={rivals} progress_m={driven:.1}");
    }
    if tick_state.autodrom_race.active {
        println!(
            "Autodrom race summary: lap={}/{} position={}/{} checkpoints_passed={} finished={}",
            tick_state.autodrom_race.current_lap,
            tick_state.race_total_laps(),
            tick_state.autodrom_race.position,
            tick_state.race_competitor_count(),
            tick_state.autodrom_race.checkpoints_passed,
            tick_state.autodrom_race.finished,
        );
    }
    if tick_state.championship.active {
        let ch = &tick_state.championship;
        println!(
            "Racing championship summary: round={}/{} phase={:?} lap={}/{} position={}/4 car={} difficulty={}",
            ch.round_index + 1,
            lhr_engine::racing_championship::CHAMPIONSHIP_ROUND_COUNT,
            ch.phase,
            ch.current_lap,
            ch.current_round_spec().laps,
            ch.live_position,
            ch.car_class.czech_name(),
            ch.difficulty.czech_name(),
        );
    }
    if tick_state.police_tier() > 0 || tick_state.is_busted() {
        println!(
            "Police pursuit summary: tier={} arrest_progress={:.2} busted={} roadblock={:?} prompt={:?} pursuers={} officers={} dismounted={} siren={}",
            tick_state.police_tier(),
            tick_state.police_arrest_progress(),
            tick_state.is_busted(),
            tick_state.police_roadblock_pos(),
            tick_state.police_prompt(),
            tick_state.police_pursuers().count(),
            tick_state.police_officer_count(),
            tick_state.patrol_officer_count(),
            tick_state.police_siren_active(),
        );
    }
    if lhr_engine::campaign_missions::script_owns_chapter(&tick_state.active_mission_name) {
        let vm = &tick_state.mission_scripts;
        println!(
            "Campaign VM ticks={} isolated={} compass={:?} end={:?} change={:?}",
            vm.tick_count,
            vm.frontiers.len(),
            tick_state.script_waypoint,
            vm.mission_end_status,
            session
                .pending_mission_change()
                .map(|request| request.target()),
        );
    }
    if tick_state.mise14_parnik.active {
        println!(
            "MISE14 Parnik summary: phase={:?} distance_to_target_m={:.1}",
            tick_state.mise14_parnik.phase, tick_state.mise14_parnik.distance_to_target_m,
        );
    }
    if tick_state.campaign_chapter.active {
        let ch = &tick_state.campaign_chapter;
        let title = ch
            .descriptor()
            .map_or(config.mission.as_str(), |d| d.czech_title);
        println!(
            "Campaign chapter summary: title='{}' phase={:?} enemies_alive={}/{} medkit_used={} distance_to_target_m={:.1} next_scene={:?}",
            title,
            ch.phase,
            ch.alive_enemy_count(),
            ch.enemy_count,
            ch.medkit_used,
            ch.distance_to_target_m,
            session.next_campaign_transition_target(),
        );
    }
    let hostile_shots: u32 = tick_state
        .hostile_ai
        .shooters()
        .iter()
        .map(|s| s.shots_fired)
        .sum();
    if !tick_state.grenade_explosions.projectiles.is_empty()
        || !tick_state.grenade_explosions.fire_zones.is_empty()
        || !tick_state.grenade_explosions.explosions.is_empty()
        || max_explosions_observed > 0
        || hostile_shots > 0
    {
        println!(
            "Explosions & hostile AI summary: projectiles={} fire_zones={} explosions={} max_explosions={} hostile_shooters={} hostile_shots={}",
            tick_state.grenade_explosions.projectiles.len(),
            tick_state.grenade_explosions.fire_zones.len(),
            tick_state.grenade_explosions.explosions.len(),
            max_explosions_observed,
            tick_state.hostile_ai.active_count(),
            hostile_shots,
        );
    }
    Ok(ScriptedCaptureReport {
        mission: config.mission.clone(),
        script: config.script,
        ticks_executed: summary.tick_count,
        initial_streamed_blocks: boot_info.initial_streamed_blocks,
        initial_streamed_models: boot_info.initial_streamed_models,
        total_streamed_blocks_activated: total_streamed_blocks,
        total_streamed_models_spawned: total_streamed_models,
        player_anim_ticked_frames,
        final_player_pos: summary.player_pos,
        final_player_yaw: summary.player_yaw,
        final_in_car: summary.in_car,
        final_car_speed_kmh: summary.car_speed_kmh,
        final_car_gear: summary.car_gear,
        final_camera_pos: summary.camera_pos,
        final_camera_target: summary.camera_target,
        final_traffic_cars_active: summary.traffic_cars_active,
        final_traffic_cars_moved: summary.traffic_cars_moved,
        final_pedestrians_moved: summary.pedestrians_moved,
        final_pedestrians_animated: summary.pedestrians_animated,
        final_mission_humans_animated: summary.mission_humans_animated,
        final_headlights_lit: summary.headlights_lit,
        final_railways_moved: summary.railways_moved,
        final_bridges_updated: summary.bridges_updated,
        final_mise01: tick_state.mise01.clone(),
        shots_fired: tick_state.combat.shots_fired,
        hits_landed: tick_state.combat.hits_landed,
        enemies_defeated: tick_state.combat.enemies_defeated,
        hostile_visuals: tick_state.active_hostile_visual_count(),
        dropped_weapons: tick_state.dropped_weapon_count(),
        cash_usd: tick_state.freeride_economy.cash_usd,
        fares_completed: tick_state.freeride_economy.fares_completed,
        fines_paid: tick_state.freeride_economy.fines_paid,
        game_over: tick_state.combat.game_over,
        captured_paths,
        owned_counts_after_disposal: MissionOwnedCounts::default(),
        zero_leaks: false,
    })
}

/// Action selected from the in-game 1930s Mafia pause menu (`Esc`) or an
/// interactive session exit / chapter-progression transition (`Enter` on completion).
#[derive(Clone, Debug, PartialEq)]
pub enum PauseMenuAction {
    Resume,
    RestartMission,
    ReturnToMainMenu,
    QuitApp,
    NextMission(String),
    LoadSavedMission {
        mission_name: String,
        snapshot: Box<lhr_engine::binary_savegame::BinarySaveSnapshot>,
    },
}

// Both interactive windows service the same failure menu. Held keys,
// releases and synthetic focus events cannot dismiss it.
fn failure_key(
    session: &mut MissionLoadSession,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> Option<PauseMenuAction> {
    if !session.campaign_failed() || state != ElementState::Pressed || repeat || is_synthetic {
        return None;
    }
    let retry = match code {
        KeyCode::KeyR => true,
        KeyCode::Escape => false,
        _ => return None,
    };
    if !session.choose_failure_action(retry) {
        return None;
    }
    Some(if retry {
        PauseMenuAction::RestartMission
    } else {
        PauseMenuAction::ReturnToMainMenu
    })
}

/// Alias for [`PauseMenuAction`] representing live interactive gameplay exit / transition reasons.
#[allow(dead_code)]
pub type InteractiveExitReason = PauseMenuAction;

#[allow(clippy::too_many_arguments)]
fn handle_next_chapter_enter_key(
    next_campaign_target: Option<&str>,
    options_menu_open: bool,
    full_map_open: bool,
    pause_menu_open: bool,
    pending_pause_action: &mut Option<PauseMenuAction>,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> bool {
    if options_menu_open
        || full_map_open
        || pause_menu_open
        || state != ElementState::Pressed
        || repeat
        || is_synthetic
        || !matches!(code, KeyCode::Enter | KeyCode::NumpadEnter)
    {
        return false;
    }
    let Some(next_scene) = next_campaign_target else {
        return false;
    };
    *pending_pause_action = Some(InteractiveExitReason::NextMission(next_scene.to_string()));
    true
}

const PAUSE_MENU_ITEM_COUNT: usize = 7;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PauseMenuCommand {
    None,
    OpenSavePicker,
    OpenLoadPicker,
    OpenOptions,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SaveSlotPickerMode {
    Save,
    Load,
}

fn is_planar_reflection_mission(mission: &str) -> bool {
    let lower = mission.trim().to_ascii_lowercase();
    lower.starts_with("freeride")
        || lower == "mise01"
        || lower.starts_with("mise14")
        || lower.starts_with("freekrajina")
}

fn resolve_planar_reflection_config(
    options: &GameOptions,
    detected_water_plane_y: Option<f32>,
    mission: &str,
) -> PlanarReflectionConfig {
    if !options.planar_reflections {
        return PlanarReflectionConfig::default();
    }
    if let Some(plane_y) = detected_water_plane_y {
        PlanarReflectionConfig {
            enabled: true,
            plane_y,
            ripple_strength: 0.012,
            scale_divisor: 2,
        }
    } else if is_planar_reflection_mission(mission) {
        PlanarReflectionConfig {
            enabled: true,
            plane_y: -4.8,
            ripple_strength: 0.012,
            scale_divisor: 2,
        }
    } else {
        PlanarReflectionConfig::default()
    }
}

fn apply_renderer_graphics_options(renderer: &mut Renderer, options: &GameOptions, mission: &str) {
    if let Err(err) = renderer.set_msaa_samples(options.msaa_samples) {
        eprintln!(
            "Note: MSAA {}x unavailable on active adapter ({err})",
            options.msaa_samples
        );
    }
    renderer.set_anisotropy_clamp(options.anisotropy);
    renderer.set_planar_reflection(resolve_planar_reflection_config(options, None, mission));
    if !options.sun_shadows {
        renderer.set_shadow_map(ShadowMapConfig::default());
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CityServiceKind {
    SalieriGarage,
    YellowPeteGunshop,
}

fn resolve_city_service_hotkey(bindings: &KeyBindings, code: KeyCode) -> Option<CityServiceKind> {
    if matches_key_binding(bindings, BindableAction::Garage, code) {
        Some(CityServiceKind::SalieriGarage)
    } else if matches_key_binding(bindings, BindableAction::Gunshop, code) {
        Some(CityServiceKind::YellowPeteGunshop)
    } else {
        None
    }
}

fn is_city_service_map(mission: &str) -> bool {
    let lower = mission.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.contains("krajina") {
        return false;
    }
    if matches!(
        lower.as_str(),
        "freeride"
            | "freeridenoc"
            | "freeitaly"
            | "freehoboken"
            | "extreme"
            | "mesto"
            | "city"
            | "mise01"
            | "mise02"
            | "mise03"
            | "mise04"
            | "mise05"
            | "mise07"
            | "mise08"
            | "mise09"
            | "mise10"
            | "mise11"
            | "mise12"
            | "mise13"
            | "mise15"
            | "mise17"
            | "mise18"
            | "mise19"
            | "mise20"
    ) {
        return true;
    }
    lower.starts_with("free")
        || lower.ends_with("-mesto")
        || lower.ends_with("-mesto2")
        || lower.contains("freeride")
}

fn czech_compass_direction(dx: f32, dz: f32) -> &'static str {
    if !dx.is_finite() || !dz.is_finite() || (dx == 0.0 && dz == 0.0) {
        return "S";
    }
    // Lost Heaven map orientation: +Z = North (S), +X = East (V).
    let angle = dx.atan2(dz).rem_euclid(std::f32::consts::TAU);
    let sector = ((angle / std::f32::consts::FRAC_PI_4).round() as usize) % 8;
    const DIRS: [&str; 8] = ["S", "SV", "V", "JV", "J", "JZ", "Z", "SZ"];
    DIRS[sector]
}

fn check_city_service_access(
    mission: &str,
    player_pos: [f32; 3],
    service: CityServiceKind,
) -> Result<(), String> {
    let lower = mission.trim().to_ascii_lowercase();
    match service {
        CityServiceKind::SalieriGarage => {
            if is_near_salieri_garage(player_pos) || lower.contains("saliery") {
                return Ok(());
            }
            if is_city_service_map(mission) {
                let dx = SALIERI_GARAGE_ANCHOR[0] - player_pos[0];
                let dz = SALIERI_GARAGE_ANCHOR[2] - player_pos[2];
                let dist = dx.hypot(dz);
                if dist.is_finite() {
                    let dir = czech_compass_direction(dx, dz);
                    return Err(format!(
                        "Salieriho garáž (Little Italy) je {:.0} m směrem {dir} — přibliž se.",
                        dist.round()
                    ));
                }
            }
            Err("Salieriho garáž je dostupná pouze u Salieriho baru v Little Italy.".to_string())
        }
        CityServiceKind::YellowPeteGunshop => {
            if is_near_yellow_pete(player_pos) {
                return Ok(());
            }
            if is_city_service_map(mission) {
                let dx = YELLOW_PETE_ANCHOR[0] - player_pos[0];
                let dz = YELLOW_PETE_ANCHOR[2] - player_pos[2];
                let dist = dx.hypot(dz);
                if dist.is_finite() {
                    let dir = czech_compass_direction(dx, dz);
                    return Err(format!(
                        "Zbrojnice Yellow Pete (Hoboken) je {:.0} m směrem {dir} — přibliž se.",
                        dist.round()
                    ));
                }
            }
            Err("Zbrojnice Yellow Pete je dostupná pouze u kina v Hobokenu.".to_string())
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct OptionsMenuKeyResult {
    consumed: bool,
    changed_or_closed: bool,
}

#[allow(clippy::too_many_arguments)]
fn handle_options_menu_key(
    options_menu_open: &mut bool,
    options_selected_index: &mut usize,
    options: &mut GameOptions,
    input: &mut InteractiveInputTracker,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> OptionsMenuKeyResult {
    let item_count = options.menu_items().len().max(1);
    if state == ElementState::Released {
        if *options_menu_open {
            let _ = input.on_key(code, state, repeat, is_synthetic);
            return OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: false,
            };
        }
        return OptionsMenuKeyResult::default();
    }
    if is_synthetic {
        return OptionsMenuKeyResult {
            consumed: *options_menu_open,
            changed_or_closed: false,
        };
    }
    if code == KeyCode::KeyO && !repeat {
        if *options_menu_open {
            *options_menu_open = false;
            return OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            };
        }
        *options_menu_open = true;
        *options_selected_index = 0;
        input.on_focus_lost();
        return OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: false,
        };
    }
    if !*options_menu_open {
        return OptionsMenuKeyResult::default();
    }
    match code {
        KeyCode::Escape if !repeat => {
            *options_menu_open = false;
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        }
        KeyCode::ArrowUp | KeyCode::KeyW => {
            *options_selected_index = (*options_selected_index + item_count - 1) % item_count;
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: false,
            }
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            *options_selected_index = (*options_selected_index + 1) % item_count;
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: false,
            }
        }
        KeyCode::ArrowLeft | KeyCode::KeyA => {
            let _ = options.adjust_item(*options_selected_index, -1);
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        }
        KeyCode::ArrowRight | KeyCode::KeyD => {
            let _ = options.adjust_item(*options_selected_index, 1);
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        }
        KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
            if options.adjust_item(*options_selected_index, 0) {
                *options_menu_open = false;
            }
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        }
        _ => OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: false,
        },
    }
}

fn handle_full_map_key(
    full_map_open: &mut bool,
    pause_menu_open: bool,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> bool {
    if pause_menu_open || state != ElementState::Pressed || repeat || is_synthetic {
        return false;
    }
    match code {
        KeyCode::Tab | KeyCode::KeyM => {
            *full_map_open = !*full_map_open;
            true
        }
        KeyCode::Escape if *full_map_open => {
            *full_map_open = false;
            true
        }
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_pause_menu_key(
    pause_menu_open: &mut bool,
    pause_selected: &mut usize,
    pending_pause_action: &mut Option<PauseMenuAction>,
    pause_command: &mut PauseMenuCommand,
    input: &mut InteractiveInputTracker,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> bool {
    if state == ElementState::Released {
        if *pause_menu_open {
            let _ = input.on_key(code, state, repeat, is_synthetic);
            return true;
        }
        return false;
    }
    if is_synthetic {
        return *pause_menu_open;
    }
    if code == KeyCode::Escape && !repeat {
        if *pause_menu_open {
            *pause_menu_open = false;
            *pending_pause_action = Some(PauseMenuAction::Resume);
        } else {
            *pause_menu_open = true;
            *pause_selected = 0;
            input.on_focus_lost();
        }
        return true;
    }
    if !*pause_menu_open {
        return false;
    }
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            *pause_selected = (*pause_selected + PAUSE_MENU_ITEM_COUNT - 1) % PAUSE_MENU_ITEM_COUNT;
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            *pause_selected = (*pause_selected + 1) % PAUSE_MENU_ITEM_COUNT;
        }
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if !repeat => {
            match *pause_selected {
                0 => {
                    *pause_menu_open = false;
                    *pending_pause_action = Some(PauseMenuAction::Resume);
                }
                1 => {
                    *pause_command = PauseMenuCommand::OpenSavePicker;
                }
                2 => {
                    *pause_command = PauseMenuCommand::OpenLoadPicker;
                }
                3 => {
                    *pause_menu_open = false;
                    *pause_command = PauseMenuCommand::OpenOptions;
                }
                4 => {
                    *pending_pause_action = Some(PauseMenuAction::RestartMission);
                }
                5 => {
                    *pending_pause_action = Some(PauseMenuAction::ReturnToMainMenu);
                }
                _ => {
                    *pending_pause_action = Some(PauseMenuAction::QuitApp);
                }
            }
        }
        _ => {}
    }
    true
}

/// Result of feeding one keyboard event into [`LiveGameplaySessionController::handle_key`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameplayKeyOutcome {
    /// Continue running the active live gameplay session.
    Continue,
    /// Legacy immediate exit signal (pause menu actions are now consumed via
    /// [`LiveGameplaySessionController::take_pause_action`]).
    #[allow(dead_code)]
    ExitRequested,
}

/// Summary returned by [`LiveGameplaySessionController::shutdown`] after
/// draining live CPAL audio, releasing the host audio bridge, and running
/// terminal session disposal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveGameplayShutdownReport {
    pub mission: String,
    pub ticks_executed: u64,
    pub owned_counts_after_disposal: MissionOwnedCounts,
    pub zero_leaks: bool,
}

/// Drain live CPAL speaker output, release the host audio bridge, and execute
/// terminal session disposal while asserting zero leaked session owners.
pub(crate) fn teardown_live_resources(
    session: &mut MissionLoadSession,
    host_audio_bridge: &mut GameplayAudioBridge,
    audio_output: &mut Option<DeviceAudioOutput>,
) -> Result<MissionOwnedCounts, String> {
    // Drain and close the live CPAL audio output stream before tearing down the
    // session so no audio thread or queued PCM outlives the gameplay session.
    if let Some(mut output) = audio_output.take() {
        let _ = output.clear_queue();
        drop(output);
    }

    let bridge_release = release_gameplay_audio_bridge(session, host_audio_bridge);
    let session_teardown = teardown_session(session);
    match (bridge_release, session_teardown) {
        (Ok(()), Ok(counts)) if counts == MissionOwnedCounts::default() => Ok(counts),
        (Ok(()), Ok(counts)) => Err(format!(
            "Interactive gameplay session leaked owners after disposal: {counts:?}"
        )),
        (Ok(()), Err(error)) => Err(error),
        (Err(bridge_err), Ok(counts)) if counts == MissionOwnedCounts::default() => {
            Err(format!("Host audio bridge release failed: {bridge_err}"))
        }
        (Err(bridge_err), Ok(counts)) => Err(format!(
            "Host audio bridge release failed ({bridge_err}); leaked owners: {counts:?}"
        )),
        (Err(bridge_err), Err(teardown_err)) => Err(format!(
            "Host audio bridge release failed ({bridge_err}); session disposal: {teardown_err}"
        )),
    }
}

fn playback_stopped(session: &MissionLoadSession, menu: &script_menu::MenuController) -> bool {
    menu.is_open()
        || session.pending_mission_change().is_some()
        || session.campaign_failed()
        || session.campaign_finished()
}

fn gate_pending_mission_change<P, T>(
    fmv: &InWindowFmvStateMachine<P>,
    script_menu_open: bool,
    script_menu_error: bool,
    pending: Option<T>,
) -> Option<T> {
    if fmv.is_active() || script_menu_open || script_menu_error {
        return None;
    }
    pending
}

fn gate_campaign_finished<P>(
    fmv: &InWindowFmvStateMachine<P>,
    script_menu_open: bool,
    session_campaign_finished: bool,
) -> bool {
    !fmv.is_active() && !script_menu_open && session_campaign_finished
}

struct LiveSessionBootBundle {
    profile: ProfileProgress,
    renderer: Renderer,
    session: MissionLoadSession,
    installation: Arc<lhr_assets::Installation>,
    boot_info: BootInfo,
    sequence: SceneSnapshotSequence,
    text_db: Option<lhr_assets::TextDb>,
    hud_assets: Option<MafiaHudAssets>,
    audio: playback::Playback,
    attached_sounds: usize,
    carcyclopedia: Option<CarcyclopediaHostState>,
}

/// Reusable live DX12 gameplay session controller over [`MissionLoadSession`].
///
/// Runs inside either a standalone `--play-mission` window or an existing
/// `winit` window/swapchain (such as the Czech Main Menu shell) without
/// creating a second `winit::EventLoop`.
pub struct LiveGameplaySessionController {
    profile: ProfileProgress,
    config: InteractiveGameplayConfig,
    mission_label: String,
    renderer: Renderer,
    surface_config: wgpu::SurfaceConfiguration,
    gpu_sync: SceneGpuSync,
    session: MissionLoadSession,
    installation: Arc<lhr_assets::Installation>,
    text_db: Option<lhr_assets::TextDb>,
    hud_assets: Option<MafiaHudAssets>,
    audio: playback::Playback,
    audio_output: Option<DeviceAudioOutput>,
    sequence: SceneSnapshotSequence,
    input: InteractiveInputTracker,
    summary: TickSummary,
    has_ticked: bool,
    last_redraw: Option<Instant>,
    accumulated_ms: u32,
    next_frame_at: Instant,
    pause_menu_open: bool,
    script_menu: script_menu::MenuController,
    script_menu_error: Option<String>,
    failure_input_cleared: bool,
    pause_selected: usize,
    save_slot_picker: Option<SaveSlotPickerMode>,
    save_slot_picker_selected: usize,
    save_slot_entries: Vec<save_profile::SaveSlotMetadata>,
    cutscene_overlay_texture_cache:
        std::collections::BTreeMap<String, Option<Arc<lhr_assets::Texture>>>,
    pending_pause_action: Option<PauseMenuAction>,
    options: GameOptions,
    applied_display_mode: DisplayMode,
    applied_resolution_preset: ResolutionPreset,
    applied_vsync: bool,
    options_menu_open: bool,
    options_selected_index: usize,
    active_radio_track: Option<String>,
    full_map_open: bool,
    raw_mouse_motion_seen: bool,
    use_scene_camera: bool,
    boot_scene_camera: Option<SceneCameraPose>,
    cutscene: CutsceneTimelineState,
    carcyclopedia: Option<CarcyclopediaHostState>,
    fmv: InWindowFmvStateMachine<InWindowFmvPlayer>,
}

/// Allow saving on ALL playable chapters (including native `scene2.bin` VM
/// chapters via `VMS2`+`WRL1`), disallowing only failed/finished/game-over
/// states, pre-start story race preludes, and non-playable `00menu`/`fmv` scenes.
fn can_save_session(session: &MissionLoadSession) -> bool {
    if session.campaign_failed() || session.campaign_finished() {
        return false;
    }
    let state = session.gameplay_tick_state();
    if state.combat.game_over {
        return false;
    }
    if state.story_race() {
        return state.race_course_stats().is_some() && !state.autodrom_race.finished;
    }
    !save_profile::is_non_playable_scene(&state.active_mission_name)
}

fn load_cutscene_overlay_texture(
    installation: &lhr_assets::Installation,
    cache: &mut std::collections::BTreeMap<String, Option<Arc<lhr_assets::Texture>>>,
    raw_name: &str,
) -> Option<Arc<lhr_assets::Texture>> {
    let trimmed = raw_name.trim().replace('\\', "/");
    if trimmed.is_empty() {
        return None;
    }
    let key = trimmed.to_ascii_lowercase();
    if let Some(cached) = cache.get(&key) {
        return cached.clone();
    }
    if cache.len() >= 32 {
        cache.clear();
    }
    let mut candidates = Vec::with_capacity(4);
    if trimmed.contains('/') {
        candidates.push(trimmed.clone());
    } else {
        candidates.push(format!("maps/{trimmed}"));
        candidates.push(trimmed.clone());
    }
    if !key.ends_with(".tga") && !key.ends_with(".bmp") {
        let base = if trimmed.contains('/') {
            trimmed.clone()
        } else {
            format!("maps/{trimmed}")
        };
        candidates.push(format!("{base}.tga"));
        candidates.push(format!("{base}.bmp"));
    }
    let decoded = candidates.into_iter().find_map(|path| {
        let bytes = installation.read_optional(&path).ok().flatten()?;
        let tex = if bytes.starts_with(b"BM") {
            lhr_assets::decode_bmp_original(&bytes)
                .ok()
                .or_else(|| lhr_assets::decode_bmp(&bytes).ok())
        } else {
            lhr_assets::decode_tga(&bytes).ok()
        }?;
        Some(Arc::new(tex))
    });
    cache.insert(key, decoded.clone());
    decoded
}

fn format_save_slot_row_label(meta: &save_profile::SaveSlotMetadata) -> String {
    if meta.occupied && meta.cash_usd > 0 {
        format!("{} | ${}", meta.display_label, meta.cash_usd)
    } else {
        meta.display_label.clone()
    }
}

fn resolve_slot_load_transition(
    snapshot: lhr_engine::binary_savegame::BinarySaveSnapshot,
    active_mission: &str,
) -> Result<Option<InteractiveExitReason>, String> {
    match snapshot.check_restore_mission(active_mission)? {
        lhr_engine::binary_savegame::RestoreMissionCheck::SameMission => Ok(None),
        lhr_engine::binary_savegame::RestoreMissionCheck::NeedsSceneReload { target_mission } => {
            Ok(Some(InteractiveExitReason::LoadSavedMission {
                mission_name: target_mission,
                snapshot: Box::new(snapshot),
            }))
        }
    }
}

impl LiveGameplaySessionController {
    fn boot_bundle(
        config: &InteractiveGameplayConfig,
        gpu: lhr_render::RenderDevice,
        format: wgpu::TextureFormat,
        viewport: [u32; 2],
    ) -> Result<LiveSessionBootBundle, String> {
        let mut renderer = Renderer::with_device(
            gpu,
            &Scene { meshes: Vec::new() },
            format,
            config.linear_filtering,
        )
        .map_err(|error| format!("Gameplay renderer initialization failed: {error}"))?;

        if config.incoming_change.is_some()
            && (config.pending_binary_save.is_some() || config.championship_mode)
        {
            return Err("a scene change cannot also restore a save or start a championship".into());
        }
        // Restoring a nested story race also needs its script issuer and result
        // register. Leave the direct-start grid unbuilt until the VM runs.
        let saved_story = config
            .pending_binary_save
            .as_ref()
            .and_then(|save| save.script_race_settings())
            .map(|_| CampaignArrival::default());
        let profile = ProfileProgress::open(
            &save_profile::default_save_dir(),
            config.active_profile_number,
            &config.active_profile_name,
        )?;
        let (mut session, boot_info, sequence) = boot_mission_session_with_change(
            &config.root,
            &config.mission,
            &config.model_directories,
            config.freeride_selection,
            viewport,
            HostMessagePumpMode::NotPumpedOneShotWindow,
            config.incoming_change.as_ref().or(saved_story.as_ref()),
            Some(profile.unlocks()),
        )?;

        // Resolve the save and its live owners before rebinding the surface.
        // On error the caller can continue using the original menu swapchain.
        let restored = if let Some(snapshot) = &config.pending_binary_save {
            session.apply_binary_save_snapshot(snapshot)
        } else if config.championship_mode {
            session.enable_racing_championship()
        } else {
            Ok(())
        };
        if let Err(error) = restored {
            teardown_session(&mut session)?;
            return Err(format!("gameplay setup failed: {error}"));
        }
        let installation = session.installation_arc();
        let text_db = load_localized_text_db(&installation);
        let hud_assets = Some(MafiaHudAssets::load(&installation));
        let mut audio = playback::Playback::default();
        audio.enable_async_music();
        let carcyclopedia = is_carcyclopedia_mission(&config.mission).then(|| {
            CarcyclopediaHostState::load_for_installation(Some(&installation), text_db.as_ref())
        });
        let attached_sounds = audio.attach(&session, &installation, &config.mission);

        if let Some(cc) = carcyclopedia.as_ref() {
            if let Some(card) = cc.selected_card() {
                session.sync_carcyclopedia_car_model(&card.model_id, 0, cc.turntable_yaw);
            }
        }

        if let Err(error) = apply_session_visual_environment(
            &mut renderer,
            &session,
            &config.mission,
            boot_info.initial_player_pos,
            0.0,
        ) {
            let mut no_audio = None;
            let _ = teardown_live_resources(&mut session, &mut audio.bridge, &mut no_audio);
            return Err(format!("Initial visual environment setup failed: {error}"));
        }

        Ok(LiveSessionBootBundle {
            profile,
            renderer,
            session,
            installation,
            boot_info,
            sequence,
            text_db,
            hud_assets,
            audio,
            attached_sounds,
            carcyclopedia,
        })
    }

    fn finish_boot(
        config: InteractiveGameplayConfig,
        surface_config: wgpu::SurfaceConfiguration,
        options: GameOptions,
        mut bundle: LiveSessionBootBundle,
    ) -> Self {
        apply_renderer_graphics_options(&mut bundle.renderer, &options, &config.mission);
        let _ = apply_session_visual_environment_with_draw_distance(
            &mut bundle.renderer,
            &bundle.session,
            &config.mission,
            bundle.boot_info.initial_player_pos,
            0.0,
            options.draw_distance_multiplier,
        );
        if !options.sun_shadows {
            bundle.renderer.set_shadow_map(ShadowMapConfig::default());
        }
        bundle
            .audio
            .bridge
            .set_volume_levels(options.music_volume, options.sfx_volume);
        {
            let tick_state = bundle.session.gameplay_tick_state_mut();
            tick_state
                .audio_bridge
                .set_volume_levels(options.music_volume, options.sfx_volume);
            tick_state.rain_effects_enabled = options.rain_effects_enabled;
        }
        if config
            .pending_binary_save
            .as_ref()
            .and_then(|save| save.car)
            .is_none()
        {
            bundle
                .session
                .set_player_speed_limiter(options.speed_limiter_default);
        }

        let mut audio_output = None;
        let audio_device_label =
            match DeviceAudioOutput::open_default(INTERACTIVE_AUDIO_SAMPLE_RATE) {
                Ok(output) => {
                    let label = format!(
                        "{} ({INTERACTIVE_AUDIO_SAMPLE_RATE} Hz)",
                        output.device_name()
                    );
                    audio_output = Some(output);
                    label
                }
                Err(error) => format!("silent ({error})"),
            };

        let mission_label = config.mission.to_ascii_uppercase();
        let use_scene_camera = is_menu_or_cutscene_mission(&config.mission);
        let _has_player_actor = bundle.boot_info.has_player_actor;
        let boot_scene_camera = bundle.boot_info.scene_camera;
        let championship_requested = bundle.session.gameplay_tick_state().championship.active;
        let cutscene = if championship_requested {
            CutsceneTimelineState::for_scene("")
        } else {
            CutsceneTimelineState::for_scene(&config.mission)
        };
        // Script-owned cutscenes start through the same detector as capture.
        let (init_player_pos, init_player_yaw, init_in_car) =
            if let Some(ref snapshot) = config.pending_binary_save {
                let tick_state = bundle.session.gameplay_tick_state();
                (
                    if snapshot.player.in_car {
                        snapshot.car.map_or(snapshot.player.pos, |c| c.pos)
                    } else {
                        snapshot.player.pos
                    },
                    tick_state.player_yaw,
                    tick_state.in_car.is_some(),
                )
            } else {
                (
                    bundle.boot_info.initial_player_pos,
                    bundle.session.gameplay_tick_state().player_yaw,
                    bundle.session.gameplay_tick_state().in_car.is_some()
                        || config.mission.eq_ignore_ascii_case(FREERIDE_MISSION),
                )
            };
        let summary = TickSummary {
            player_pos: init_player_pos,
            player_yaw: init_player_yaw,
            in_car: init_in_car,
            ..TickSummary::default()
        };
        println!(
            "Lost Heaven Reborn live gameplay ready: mission={} streamed_blocks={} streamed_models={} audio={} attached_sounds={} chapter_voices={} controls=[WASD move/drive, Shift/Space sprint/handbrake, E enter/exit car, X/V manuální řazení, H horn, L headlights, N/B rádio, F4 mouse-look lock, F5 speed limiter, F6/F7 garáž/zbraně, Tab/M map, 1..6/Q/F/LMB/R weapons/throwables/reload/retry, Z dalekohled/optika, G tankování/lékárnička, O nastavení, Enter confirm or advance when offered, RMB/Arrows orbit, C camera, F12 screenshot, Esc skip/pause/back]",
            config.mission,
            bundle.boot_info.initial_streamed_blocks,
            bundle.boot_info.initial_streamed_models,
            audio_device_label,
            bundle.attached_sounds,
            bundle.audio.chapter_voice_tracks.len(),
        );
        let now = Instant::now();
        let mut script_menu = script_menu::MenuController::default();
        script_menu.refresh(&mut bundle.session);
        let mut fmv = InWindowFmvStateMachine::new();
        if let Some((candidate, _)) = resolve_mission_fmv_video(&config.root, &config.mission) {
            fmv.enqueue(candidate, None);
            let gpu = bundle.renderer.render_device();
            let format = surface_config.format;
            let linear = config.linear_filtering;
            if fmv.start_next_available(|entry| {
                InWindowFmvPlayer::try_open(&config.root, entry, gpu.clone(), format, linear)
            }) {
                if let Some(output) = audio_output.as_mut() {
                    let _ = output.clear_queue();
                }
            }
        }
        Self {
            config,
            mission_label,
            profile: bundle.profile,
            renderer: bundle.renderer,
            surface_config,
            gpu_sync: SceneGpuSync::default(),
            session: bundle.session,
            installation: bundle.installation,
            text_db: bundle.text_db,
            hud_assets: bundle.hud_assets,
            audio: bundle.audio,
            audio_output,
            sequence: bundle.sequence,
            input: InteractiveInputTracker::default(),
            summary,
            has_ticked: false,
            last_redraw: Some(now),
            accumulated_ms: 0,
            next_frame_at: now,
            pause_menu_open: false,
            script_menu,
            script_menu_error: None,
            failure_input_cleared: false,
            pause_selected: 0,
            save_slot_picker: None,
            save_slot_picker_selected: 0,
            save_slot_entries: Vec::new(),
            cutscene_overlay_texture_cache: std::collections::BTreeMap::new(),
            pending_pause_action: None,
            applied_display_mode: options.display_mode,
            applied_resolution_preset: options.resolution_preset,
            applied_vsync: options.vsync,
            options,
            options_menu_open: false,
            options_selected_index: 0,
            active_radio_track: None,
            full_map_open: false,
            raw_mouse_motion_seen: false,
            use_scene_camera,
            boot_scene_camera,
            cutscene,
            carcyclopedia: bundle.carcyclopedia,
            fmv,
        }
    }

    /// Boot a live gameplay session on a brand-new `wgpu::Surface` and return
    /// both the controller and its configured [`LoadingSwapchain`].
    pub fn start_with_surface(
        config: InteractiveGameplayConfig,
        adapter: &wgpu::Adapter,
        surface: wgpu::Surface<'static>,
        mut surface_config: wgpu::SurfaceConfiguration,
    ) -> Result<(Self, LoadingSwapchain<'static>), String> {
        config.validate()?;
        let format = surface_config.format.remove_srgb_suffix();
        if !surface.get_capabilities(adapter).formats.contains(&format) {
            return Err("Canonical Scene requires an unorm presentation target".into());
        }
        let options = GameOptions::load_from_dir(&save_profile::default_save_dir());
        surface_config.format = format;
        surface_config.width = surface_config.width.max(1);
        surface_config.height = surface_config.height.max(1);
        surface_config.present_mode = present_mode_for_vsync(options.vsync);

        let mut bundle = Self::boot_bundle(
            &config,
            pollster::block_on(lhr_render::RenderDevice::request(adapter))?,
            format,
            [surface_config.width, surface_config.height],
        )?;
        let swapchain = LoadingSwapchain::new(surface, &bundle.renderer.device);
        if let Err(error) = swapchain.configure(&surface_config) {
            let mut no_audio = None;
            let _ = teardown_live_resources(
                &mut bundle.session,
                &mut bundle.audio.bridge,
                &mut no_audio,
            );
            return Err(error);
        }

        let controller = Self::finish_boot(config, surface_config, options, bundle);
        Ok((controller, swapchain))
    }

    /// Restore saved pose, combat, and economy progress from `profile` onto this
    /// active gameplay session.
    #[allow(dead_code)]
    pub fn apply_saved_profile(&mut self, profile: &GameSaveProfile) -> Result<(), String> {
        apply_saved_profile_to_session(&mut self.session, profile)?;
        if profile.player_pos.iter().all(|v| v.is_finite()) {
            self.summary.player_pos = profile.player_pos;
        }
        if profile.player_yaw.is_finite() {
            self.summary.player_yaw = self.session.gameplay_tick_state().player_yaw;
        }
        Ok(())
    }

    /// Boot a live gameplay session onto an existing [`LoadingSwapchain`]
    /// (such as the Czech Main Menu window) without creating a new window or
    /// `EventLoop`. On boot failure, the existing swapchain stays untouched.
    pub fn start_on_swapchain(
        config: InteractiveGameplayConfig,
        adapter: &wgpu::Adapter,
        gpu: lhr_render::RenderDevice,
        swapchain: &LoadingSwapchain<'static>,
        mut surface_config: wgpu::SurfaceConfiguration,
    ) -> Result<Self, String> {
        config.validate()?;
        let format = surface_config.format.remove_srgb_suffix();
        if !swapchain.supports_format(adapter, format) {
            return Err("Canonical Scene requires an unorm presentation target".into());
        }
        let options = GameOptions::load_from_dir(&save_profile::default_save_dir());
        surface_config.format = format;
        surface_config.width = surface_config.width.max(1);
        surface_config.height = surface_config.height.max(1);
        surface_config.present_mode = present_mode_for_vsync(options.vsync);

        let mut bundle = Self::boot_bundle(
            &config,
            gpu,
            format,
            [surface_config.width, surface_config.height],
        )?;
        if let Err(error) = swapchain.configure_for_device(&bundle.renderer.device, &surface_config)
        {
            let mut no_audio = None;
            let _ = teardown_live_resources(
                &mut bundle.session,
                &mut bundle.audio.bridge,
                &mut no_audio,
            );
            return Err(error);
        }

        Ok(Self::finish_boot(config, surface_config, options, bundle))
    }

    /// Current live game options held by this session controller.
    pub fn options(&self) -> &GameOptions {
        &self.options
    }

    /// Re-apply `DisplayMode`, `ResolutionPreset`, and `VSync` to `window` and
    /// `swapchain` whenever they change in the in-game Options menu.
    pub fn sync_display_options(
        &mut self,
        window: &Window,
        swapchain: &LoadingSwapchain<'static>,
    ) -> Result<(), String> {
        if self.options.display_mode != self.applied_display_mode
            || self.options.resolution_preset != self.applied_resolution_preset
        {
            apply_window_display_options(window, &self.options);
            self.applied_display_mode = self.options.display_mode;
            self.applied_resolution_preset = self.options.resolution_preset;
        }
        let desired_present_mode = present_mode_for_vsync(self.options.vsync);
        if self.options.vsync != self.applied_vsync
            || self.surface_config.present_mode != desired_present_mode
        {
            self.surface_config.present_mode = desired_present_mode;
            swapchain.configure(&self.surface_config)?;
            self.applied_vsync = self.options.vsync;
        }
        Ok(())
    }

    /// Suggested window title for the active live gameplay mission.
    pub fn window_title(&self) -> String {
        format!("Lost Heaven Reborn — {}", self.config.mission)
    }

    /// Timestamp for the next 60 FPS frame wakeup (`ControlFlow::WaitUntil`).
    pub fn next_frame_at(&self) -> Instant {
        self.next_frame_at
    }

    /// Whether the in-game 1930s pause menu (`Esc`) is currently open.
    #[allow(dead_code)]
    pub fn is_paused(&self) -> bool {
        self.pause_menu_open
    }

    /// Take the latest pending [`PauseMenuAction`] chosen from the in-game pause menu.
    pub fn take_pause_action(&mut self) -> Option<PauseMenuAction> {
        self.pending_pause_action.take()
    }

    pub fn pending_mission_change(&self) -> Option<&MissionDestination> {
        gate_pending_mission_change(
            &self.fmv,
            self.script_menu.is_open(),
            self.script_menu_error.is_some(),
            self.session.pending_mission_change(),
        )
    }

    fn gameplay_stopped(&self) -> bool {
        playback_stopped(&self.session, &self.script_menu)
    }

    pub fn campaign_finished(&self) -> bool {
        gate_campaign_finished(
            &self.fmv,
            self.script_menu.is_open(),
            self.session.campaign_finished(),
        )
    }

    fn refresh_script_menu(&mut self) {
        if self.session.campaign_failed() {
            if !self.failure_input_cleared {
                self.full_map_open = false;
                self.input.on_focus_lost();
                if let Some(output) = self.audio_output.as_mut() {
                    let _ = output.clear_queue();
                }
                self.failure_input_cleared = true;
            }
            return;
        }
        self.failure_input_cleared = false;
        let open = self.script_menu.is_open();
        self.script_menu.refresh(&mut self.session);
        if !open && self.script_menu.is_open() {
            self.full_map_open = false;
            self.input.on_focus_lost();
            self.accumulated_ms = 0;
        }
    }

    pub fn campaign_arrival(&self) -> Result<CampaignArrival, String> {
        CampaignArrival::from_session(&self.session)
    }

    pub fn initial_mission_change(&self) -> Option<CampaignArrival> {
        self.config.incoming_change.clone().or_else(|| {
            self.session
                .gameplay_tick_state()
                .story_race()
                .then(|| CampaignArrival {
                    change: None,
                    garage: self.session.garage_roster(),
                })
        })
    }

    fn refresh_save_slot_entries(&mut self, mode: SaveSlotPickerMode) {
        let save_dir = save_profile::default_save_dir();
        let all =
            save_profile::list_profile_save_slots(&save_dir, self.config.active_profile_number);
        self.save_slot_entries = match mode {
            SaveSlotPickerMode::Save => all.into_iter().filter(|meta| !meta.is_autosave).collect(),
            SaveSlotPickerMode::Load => all,
        };
        let total = self.save_slot_entries.len() + 1;
        if self.save_slot_picker_selected >= total {
            self.save_slot_picker_selected = total.saturating_sub(1);
        }
    }

    fn perform_disk_autosave(&mut self, tag: &str) {
        if !can_save_session(&self.session) {
            return;
        }
        let save_dir = save_profile::default_save_dir();
        let profile =
            build_save_profile_from_session(&self.config.mission, &self.summary, &self.session, 1);
        let snapshot = self
            .session
            .capture_binary_save_snapshot(&self.config.mission, &profile.completed_missions);
        let saved = snapshot.validate_gameplay_restore().and_then(|()| {
            let _ = lhr_engine::binary_savegame::profile::ensure_profile(
                &save_dir,
                self.config.active_profile_number,
                &self.config.active_profile_name,
            );
            save_profile::save_binary_slot(
                &save_dir,
                self.config.active_profile_number,
                save_profile::AUTOSAVE_SLOT_INDEX,
                &snapshot,
            )
            .map(|_| ())
        });
        match saved {
            Ok(()) => {
                self.session
                    .gameplay_tick_state_mut()
                    .combat
                    .set_toast("Hra automaticky uložena.", 2500);
            }
            Err(error) => {
                eprintln!("Autosave ({tag}) failed: {error}");
            }
        }
    }

    fn save_active_session_to_slot(&mut self, slot_index: u32) {
        if !can_save_session(&self.session) {
            self.session
                .gameplay_tick_state_mut()
                .combat
                .set_toast("V tuto chvíli nelze hru uložit", 2500);
            return;
        }
        let slot_index = slot_index.clamp(1, save_profile::MANUAL_SAVE_SLOT_COUNT);
        let profile_slot = slot_index.clamp(1, 3) as u8;
        let profile = build_save_profile_from_session(
            &self.config.mission,
            &self.summary,
            &self.session,
            profile_slot,
        );
        let save_dir = save_profile::default_save_dir();
        let snapshot = self
            .session
            .capture_binary_save_snapshot(&self.config.mission, &profile.completed_missions);
        let saved = snapshot.validate_gameplay_restore().and_then(|()| {
            let _ = lhr_engine::binary_savegame::profile::ensure_profile(
                &save_dir,
                self.config.active_profile_number,
                &self.config.active_profile_name,
            );
            save_profile::save_binary_slot(
                &save_dir,
                self.config.active_profile_number,
                slot_index,
                &snapshot,
            )
            .map(|_| ())
        });
        let toast = match saved {
            Ok(()) => format!("Hra uložena (Slot {slot_index})"),
            Err(error) => {
                eprintln!("Failed to save game to Slot {slot_index}: {error}");
                "Chyba uložení".to_string()
            }
        };
        self.session
            .gameplay_tick_state_mut()
            .combat
            .set_toast(toast, 2500);
    }

    fn load_active_session_from_slot(&mut self, slot_index: u32) -> bool {
        let slot_label = if slot_index == save_profile::AUTOSAVE_SLOT_INDEX {
            "Autosave".to_string()
        } else {
            format!("Slot {slot_index}")
        };
        let save_dir = save_profile::default_save_dir();
        let exists = lhr_engine::binary_savegame::binary_slot_path(
            &save_dir,
            self.config.active_profile_number,
            slot_index,
        )
        .map(|path| path.is_file());
        match exists {
            Ok(false) => {
                self.session
                    .gameplay_tick_state_mut()
                    .combat
                    .set_toast(format!("{slot_label} je prázdný"), 2500);
                return false;
            }
            Err(error) => {
                eprintln!("Failed to resolve {slot_label} path: {error}");
                self.session
                    .gameplay_tick_state_mut()
                    .combat
                    .set_toast(format!("Chyba načtení ({slot_label})"), 2500);
                return false;
            }
            Ok(true) => {}
        }

        let snapshot = match save_profile::load_binary_slot(
            &save_dir,
            self.config.active_profile_number,
            slot_index,
        ) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                eprintln!("Failed to load {slot_label}: {error}");
                self.session
                    .gameplay_tick_state_mut()
                    .combat
                    .set_toast(format!("Chyba načtení ({slot_label})"), 2500);
                return false;
            }
        };

        let active_mission = {
            let name = self
                .session
                .gameplay_tick_state()
                .active_mission_name
                .trim();
            if !name.is_empty() {
                name.to_string()
            } else {
                self.config.mission.clone()
            }
        };

        match resolve_slot_load_transition(snapshot.clone(), &active_mission) {
            Ok(Some(reload_reason)) => {
                self.pending_pause_action = Some(reload_reason);
                true
            }
            Ok(None) => match self.session.apply_binary_save_snapshot(&snapshot) {
                Ok(()) => {
                    let tick_state = self.session.gameplay_tick_state();
                    self.summary.player_pos = if snapshot.player.in_car {
                        snapshot.car.map_or(snapshot.player.pos, |c| c.pos)
                    } else {
                        snapshot.player.pos
                    };
                    self.summary.player_yaw = tick_state.player_yaw;
                    self.summary.in_car = tick_state.in_car.is_some();
                    self.session
                        .gameplay_tick_state_mut()
                        .combat
                        .set_toast(format!("Hra načtena ({slot_label})"), 2500);
                    true
                }
                Err(error) => {
                    eprintln!("Failed to apply {slot_label} save: {error}");
                    self.session
                        .gameplay_tick_state_mut()
                        .combat
                        .set_toast(format!("Chyba načtení ({slot_label})"), 2500);
                    false
                }
            },
            Err(error) => {
                eprintln!("Failed to validate {slot_label} save: {error}");
                self.session
                    .gameplay_tick_state_mut()
                    .combat
                    .set_toast(format!("Chyba načtení ({slot_label})"), 2500);
                false
            }
        }
    }

    fn delete_save_slot(&mut self, mode: SaveSlotPickerMode, slot_index: u32) {
        let save_dir = save_profile::default_save_dir();
        let slot_label = if slot_index == save_profile::AUTOSAVE_SLOT_INDEX {
            "Autosave".to_string()
        } else {
            format!("Slot {slot_index}")
        };
        let toast = match save_profile::delete_profile_save_slot(
            &save_dir,
            self.config.active_profile_number,
            slot_index,
        ) {
            Ok(true) => format!("Pozice smazána ({slot_label})"),
            Ok(false) => format!("{slot_label} je již prázdný"),
            Err(error) => {
                eprintln!("Failed to delete {slot_label}: {error}");
                format!("Chyba mazání ({slot_label})")
            }
        };
        self.refresh_save_slot_entries(mode);
        self.session
            .gameplay_tick_state_mut()
            .combat
            .set_toast(toast, 2500);
    }

    fn build_pause_or_slot_picker_overlay(&self) -> PauseMenuOverlay {
        if let Some(mode) = self.save_slot_picker {
            let (title, footer_hint) = match mode {
                SaveSlotPickerMode::Save => (
                    "ULOŽIT HRU",
                    "SIPKY: VYBER  |  ENTER: ULOZIT  |  DEL: SMAZAT  |  ESC: ZPET",
                ),
                SaveSlotPickerMode::Load => (
                    "NAČÍST HRU",
                    "SIPKY: VYBER  |  ENTER: NACIST  |  DEL: SMAZAT  |  ESC: ZPET",
                ),
            };
            let mut items: Vec<String> = self
                .save_slot_entries
                .iter()
                .map(format_save_slot_row_label)
                .collect();
            items.push("Zpět".to_string());
            let selected_index = self
                .save_slot_picker_selected
                .min(items.len().saturating_sub(1));
            PauseMenuOverlay {
                title: title.to_string(),
                items,
                selected_index,
                footer_hint: footer_hint.to_string(),
            }
        } else {
            PauseMenuOverlay::czech_default(self.pause_selected)
        }
    }

    fn apply_and_save_options(&mut self) {
        apply_renderer_graphics_options(&mut self.renderer, &self.options, &self.config.mission);
        self.audio
            .bridge
            .set_volume_levels(self.options.music_volume, self.options.sfx_volume);
        {
            let tick_state = self.session.gameplay_tick_state_mut();
            tick_state
                .audio_bridge
                .set_volume_levels(self.options.music_volume, self.options.sfx_volume);
            tick_state.rain_effects_enabled = self.options.rain_effects_enabled;
        }
        let _ = self.options.save_to_dir(&save_profile::default_save_dir());
    }

    fn build_options_menu_overlay(&self) -> PauseMenuOverlay {
        let items = self.options.menu_items();
        PauseMenuOverlay {
            title: "NASTAVENÍ".into(),
            selected_index: self
                .options_selected_index
                .min(items.len().saturating_sub(1)),
            items,
            footer_hint: "Šipky / WASD: Výběr / Změnit  |  Enter: Potvrdit  |  Esc: Zpět".into(),
        }
    }

    /// Forward one keyboard event to the live gameplay options/map/pause menu or input tracker.
    pub fn handle_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> GameplayKeyOutcome {
        if self.fmv.is_active() {
            if state == ElementState::Pressed && !repeat && !is_synthetic {
                let _ = self
                    .fmv
                    .handle_skip_input(FmvSkipInput::Key(code), InWindowFmvPlayer::stop);
                if !self.fmv.is_active() {
                    self.last_redraw = Some(Instant::now());
                    self.accumulated_ms = 0;
                }
            }
            return GameplayKeyOutcome::Continue;
        }
        if self.script_menu_error.is_some() {
            return GameplayKeyOutcome::Continue;
        }
        if self.session.campaign_failed() && !self.pause_menu_open && !self.options_menu_open {
            if let Some(action) = failure_key(&mut self.session, code, state, repeat, is_synthetic)
            {
                self.pending_pause_action = Some(action);
            } else if code == KeyCode::F12 {
                let _ = self.input.on_key(code, state, repeat, is_synthetic);
            }
            return GameplayKeyOutcome::Continue;
        }
        if self.script_menu.is_open() {
            if let Err(error) =
                self.script_menu
                    .handle_key(&mut self.session, code, state, repeat, is_synthetic)
            {
                // A failed return may already have changed the script owner.
                // Report it on redraw and never replay the selection.
                self.script_menu_error = Some(error);
            }
            if !self.script_menu.is_open() {
                self.input.on_focus_lost();
                self.last_redraw = Some(Instant::now());
                self.accumulated_ms = 0;
            }
            return GameplayKeyOutcome::Continue;
        }
        let was_options_open = self.options_menu_open;
        let options_result = handle_options_menu_key(
            &mut self.options_menu_open,
            &mut self.options_selected_index,
            &mut self.options,
            &mut self.input,
            code,
            state,
            repeat,
            is_synthetic,
        );
        if options_result.consumed {
            if !was_options_open && self.options_menu_open {
                let tick_state = self.session.gameplay_tick_state_mut();
                tick_state.salieri_garage.close();
                tick_state.yellow_pete_gunshop.close();
            }
            if options_result.changed_or_closed {
                self.apply_and_save_options();
            }
            if was_options_open && !self.options_menu_open && !self.pause_menu_open {
                self.last_redraw = Some(Instant::now());
                self.accumulated_ms = 0;
            }
            return GameplayKeyOutcome::Continue;
        }
        if let Some(cc) = self.carcyclopedia.as_mut() {
            if state == ElementState::Pressed && !is_synthetic {
                let allow_repeat = matches!(
                    code,
                    KeyCode::ArrowLeft
                        | KeyCode::ArrowRight
                        | KeyCode::KeyA
                        | KeyCode::KeyD
                        | KeyCode::ArrowUp
                        | KeyCode::ArrowDown
                );
                if !repeat || allow_repeat {
                    if let Some(outcome) = cc.handle_key(code) {
                        if outcome == CarcyclopediaKeyOutcome::ExitToMainMenu {
                            self.pending_pause_action = Some(PauseMenuAction::ReturnToMainMenu);
                        } else if let Some(card) = cc.selected_card() {
                            self.session.sync_carcyclopedia_car_model(
                                &card.model_id,
                                0,
                                cc.turntable_yaw,
                            );
                        }
                        return GameplayKeyOutcome::Continue;
                    }
                }
            }
            if code == KeyCode::F12 && state == ElementState::Pressed && !repeat && !is_synthetic {
                let _ = self.input.on_key(code, state, repeat, is_synthetic);
            }
            return GameplayKeyOutcome::Continue;
        }
        let championship_modal_open = self.session.gameplay_tick_state().championship_modal_open();
        let cutscene_playing = self
            .session
            .gameplay_tick_state()
            .cutscene_host
            .is_playing();
        // City service hotkeys (default F6: Salieri's Garage; default F7: Yellow Pete's Gunshop).
        if !self.pause_menu_open && !self.options_menu_open && !championship_modal_open {
            if !cutscene_playing && state == ElementState::Pressed && !repeat && !is_synthetic {
                match resolve_city_service_hotkey(&self.options.key_bindings, code) {
                    Some(CityServiceKind::SalieriGarage) => {
                        let already_open =
                            self.session.gameplay_tick_state().salieri_garage.modal_open;
                        if already_open {
                            self.session
                                .gameplay_tick_state_mut()
                                .salieri_garage
                                .close();
                            self.last_redraw = Some(Instant::now());
                            self.accumulated_ms = 0;
                        } else {
                            match check_city_service_access(
                                &self.config.mission,
                                self.summary.player_pos,
                                CityServiceKind::SalieriGarage,
                            ) {
                                Ok(()) => {
                                    let tick_state = self.session.gameplay_tick_state_mut();
                                    tick_state.yellow_pete_gunshop.close();
                                    tick_state.salieri_garage.open();
                                    self.full_map_open = false;
                                    self.input.on_focus_lost();
                                }
                                Err(toast) => {
                                    self.session
                                        .gameplay_tick_state_mut()
                                        .combat
                                        .set_toast(toast, 3000);
                                }
                            }
                        }
                        return GameplayKeyOutcome::Continue;
                    }
                    Some(CityServiceKind::YellowPeteGunshop) => {
                        let already_open = self
                            .session
                            .gameplay_tick_state()
                            .yellow_pete_gunshop
                            .modal_open;
                        if already_open {
                            self.session
                                .gameplay_tick_state_mut()
                                .yellow_pete_gunshop
                                .close();
                            self.last_redraw = Some(Instant::now());
                            self.accumulated_ms = 0;
                        } else {
                            match check_city_service_access(
                                &self.config.mission,
                                self.summary.player_pos,
                                CityServiceKind::YellowPeteGunshop,
                            ) {
                                Ok(()) => {
                                    let tick_state = self.session.gameplay_tick_state_mut();
                                    tick_state.salieri_garage.close();
                                    tick_state.yellow_pete_gunshop.open();
                                    self.full_map_open = false;
                                    self.input.on_focus_lost();
                                }
                                Err(toast) => {
                                    self.session
                                        .gameplay_tick_state_mut()
                                        .combat
                                        .set_toast(toast, 3000);
                                }
                            }
                        }
                        return GameplayKeyOutcome::Continue;
                    }
                    None => {}
                }
            }

            if self.session.gameplay_tick_state().salieri_garage.modal_open {
                if state == ElementState::Released {
                    let _ = self.input.on_key(code, state, repeat, is_synthetic);
                    return GameplayKeyOutcome::Continue;
                }
                if !is_synthetic {
                    let tick_state = self.session.gameplay_tick_state_mut();
                    let entries = tick_state
                        .salieri_garage
                        .menu_entries(tick_state.campaign_chapter.extreme.completed_mask);
                    match code {
                        KeyCode::Escape if !repeat => {
                            tick_state.salieri_garage.close();
                            self.last_redraw = Some(Instant::now());
                            self.accumulated_ms = 0;
                        }
                        KeyCode::ArrowUp | KeyCode::KeyW => {
                            tick_state.salieri_garage.move_selection(-1, entries.len());
                        }
                        KeyCode::ArrowDown | KeyCode::KeyS => {
                            tick_state.salieri_garage.move_selection(1, entries.len());
                        }
                        KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                            if let Some(entry) =
                                entries.get(tick_state.salieri_garage.selected_index)
                            {
                                match &entry.kind {
                                    SalieriGarageEntryKind::ParkCurrentCar => {
                                        if self.session.gameplay_tick_state().in_car.is_some() {
                                            let active_name = self.session.active_car_model_name();
                                            let tick_state = self.session.gameplay_tick_state_mut();
                                            let car_id = active_name.unwrap_or_else(|| {
                                                let mut n =
                                                    tick_state.salieri_garage.stored_cars.len() + 1;
                                                loop {
                                                    let candidate = format!("vozu_{n}");
                                                    if !tick_state
                                                        .salieri_garage
                                                        .stored_cars
                                                        .iter()
                                                        .any(|existing| {
                                                            existing
                                                                .eq_ignore_ascii_case(&candidate)
                                                        })
                                                    {
                                                        break candidate;
                                                    }
                                                    n += 1;
                                                }
                                            });
                                            if tick_state.salieri_garage.park_car(&car_id) {
                                                tick_state.combat.set_toast(
                                                    format!("Vůz zaparkován v garáži ({car_id})."),
                                                    2600,
                                                );
                                            } else {
                                                tick_state.combat.set_toast(
                                                    "Salieriho garáž je plná nebo vůz již stojí uvnitř.",
                                                    2600,
                                                );
                                            }
                                        } else {
                                            self.session
                                                .gameplay_tick_state_mut()
                                                .combat
                                                .set_toast(
                                                    "Pro zaparkování musíš sedět ve vozidle.",
                                                    2400,
                                                );
                                        }
                                    }
                                    SalieriGarageEntryKind::RepairCurrentCar => {
                                        if self.session.gameplay_tick_state().in_car.is_some() {
                                            let needs_repair =
                                                self.session.active_car_needs_repair();
                                            if !needs_repair {
                                                self.session
                                                    .gameplay_tick_state_mut()
                                                    .combat
                                                    .set_toast(
                                                        "Vůz je již v perfektním stavu.",
                                                        2400,
                                                    );
                                            } else {
                                                let tick_state =
                                                    self.session.gameplay_tick_state_mut();
                                                let charge = tick_state.freeride_economy.active;
                                                if charge
                                                    && tick_state.freeride_economy.cash_usd
                                                        < GARAGE_REPAIR_COST_USD
                                                {
                                                    tick_state.combat.set_toast(
                                                        format!(
                                                            "Nedostatek peněz na opravu (${GARAGE_REPAIR_COST_USD})."
                                                        ),
                                                        2600,
                                                    );
                                                } else {
                                                    if charge {
                                                        tick_state.freeride_economy.cash_usd =
                                                            tick_state
                                                                .freeride_economy
                                                                .cash_usd
                                                                .saturating_sub(
                                                                    GARAGE_REPAIR_COST_USD,
                                                                );
                                                    }
                                                    self.session.repair_active_car();
                                                    let msg = if charge {
                                                        format!(
                                                            "Vůz opraven v Salieriho garáži (-${GARAGE_REPAIR_COST_USD})."
                                                        )
                                                    } else {
                                                        "Vůz opraven v Salieriho garáži."
                                                            .to_string()
                                                    };
                                                    self.session
                                                        .gameplay_tick_state_mut()
                                                        .combat
                                                        .set_toast(msg, 2600);
                                                }
                                            }
                                        } else {
                                            self.session
                                                .gameplay_tick_state_mut()
                                                .combat
                                                .set_toast(
                                                    "Pro opravu musíš sedět ve vozidle.",
                                                    2400,
                                                );
                                        }
                                    }
                                    SalieriGarageEntryKind::SpawnCar {
                                        model_id,
                                        display_name,
                                        ..
                                    } => {
                                        let model_id = model_id.clone();
                                        let display_name = display_name.clone();
                                        let spawned = self
                                            .session
                                            .spawn_garage_vehicle(&model_id)
                                            .unwrap_or(false);
                                        let toast = if spawned {
                                            format!("Přistaven vůz z garáže: {display_name}")
                                        } else {
                                            format!(
                                                "Vůz {display_name} vybrán (model není v datech)"
                                            )
                                        };
                                        let tick_state = self.session.gameplay_tick_state_mut();
                                        tick_state.combat.set_toast(toast, 2600);
                                        tick_state.salieri_garage.close();
                                        self.last_redraw = Some(Instant::now());
                                        self.accumulated_ms = 0;
                                    }
                                    SalieriGarageEntryKind::Close => {
                                        tick_state.salieri_garage.close();
                                        self.last_redraw = Some(Instant::now());
                                        self.accumulated_ms = 0;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                return GameplayKeyOutcome::Continue;
            }

            if self
                .session
                .gameplay_tick_state()
                .yellow_pete_gunshop
                .modal_open
            {
                if state == ElementState::Released {
                    let _ = self.input.on_key(code, state, repeat, is_synthetic);
                    return GameplayKeyOutcome::Continue;
                }
                if !is_synthetic {
                    let tick_state = self.session.gameplay_tick_state_mut();
                    match code {
                        KeyCode::Escape if !repeat => {
                            tick_state.yellow_pete_gunshop.close();
                            self.last_redraw = Some(Instant::now());
                            self.accumulated_ms = 0;
                        }
                        KeyCode::ArrowUp | KeyCode::KeyW => {
                            tick_state.yellow_pete_gunshop.move_selection(-1);
                        }
                        KeyCode::ArrowDown | KeyCode::KeyS => {
                            tick_state.yellow_pete_gunshop.move_selection(1);
                        }
                        KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                            let idx = tick_state.yellow_pete_gunshop.selected_index;
                            let mut loadout = tick_state.weapons.to_weapon_loadout();
                            let outcome = tick_state.yellow_pete_gunshop.try_purchase(
                                idx,
                                &mut tick_state.freeride_economy.cash_usd,
                                tick_state.freeride_economy.active,
                                &mut loadout,
                            );
                            if outcome.bought {
                                tick_state.weapons.sync_from_weapon_loadout(&loadout);
                                if !tick_state.weapons.active_has_scope() {
                                    tick_state.sniper_scope_active = false;
                                }
                                tick_state.combat.set_toast(outcome.toast, 2800);
                                let _ = self
                                    .session
                                    .sync_gunshop_purchase_to_inventory(outcome.item_id);
                            } else {
                                tick_state.combat.set_toast(outcome.toast, 2800);
                            }
                        }
                        _ => {}
                    }
                }
                return GameplayKeyOutcome::Continue;
            }
        }
        if championship_modal_open {
            self.full_map_open = false;
        } else if handle_full_map_key(
            &mut self.full_map_open,
            self.pause_menu_open,
            code,
            state,
            repeat,
            is_synthetic,
        ) {
            return GameplayKeyOutcome::Continue;
        }
        if code == KeyCode::Escape
            && state == ElementState::Pressed
            && !repeat
            && !is_synthetic
            && !self.pause_menu_open
            && !self.options_menu_open
            && !self.full_map_open
            && self
                .session
                .gameplay_tick_state()
                .cutscene_host
                .is_playing()
        {
            self.session.skip_active_cutscene();
            self.audio.bridge.discard_stopped_speech();
            return GameplayKeyOutcome::Continue;
        }
        if let Some(mode) = self.save_slot_picker {
            if state == ElementState::Released {
                let _ = self.input.on_key(code, state, repeat, is_synthetic);
                return GameplayKeyOutcome::Continue;
            }
            if is_synthetic {
                return GameplayKeyOutcome::Continue;
            }
            let total_items = self.save_slot_entries.len() + 1;
            match code {
                KeyCode::Escape if !repeat => {
                    self.save_slot_picker = None;
                }
                KeyCode::ArrowUp | KeyCode::KeyW => {
                    self.save_slot_picker_selected =
                        (self.save_slot_picker_selected + total_items - 1) % total_items;
                }
                KeyCode::ArrowDown | KeyCode::KeyS => {
                    self.save_slot_picker_selected =
                        (self.save_slot_picker_selected + 1) % total_items;
                }
                KeyCode::Delete | KeyCode::Backspace if !repeat => {
                    if let Some(meta) = self.save_slot_entries.get(self.save_slot_picker_selected) {
                        let slot_index = meta.slot_index;
                        self.delete_save_slot(mode, slot_index);
                    }
                }
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if !repeat => {
                    if let Some(meta) = self.save_slot_entries.get(self.save_slot_picker_selected) {
                        let slot_index = meta.slot_index;
                        match mode {
                            SaveSlotPickerMode::Save => {
                                self.save_active_session_to_slot(slot_index);
                                self.save_slot_picker = None;
                                self.pause_menu_open = false;
                                self.last_redraw = Some(Instant::now());
                                self.accumulated_ms = 0;
                            }
                            SaveSlotPickerMode::Load => {
                                if self.load_active_session_from_slot(slot_index) {
                                    self.save_slot_picker = None;
                                    self.pause_menu_open = false;
                                    self.last_redraw = Some(Instant::now());
                                    self.accumulated_ms = 0;
                                }
                            }
                        }
                    } else {
                        self.save_slot_picker = None;
                    }
                }
                _ => {}
            }
            return GameplayKeyOutcome::Continue;
        }
        let was_paused = self.pause_menu_open;
        let mut pause_command = PauseMenuCommand::None;
        if handle_pause_menu_key(
            &mut self.pause_menu_open,
            &mut self.pause_selected,
            &mut self.pending_pause_action,
            &mut pause_command,
            &mut self.input,
            code,
            state,
            repeat,
            is_synthetic,
        ) {
            match pause_command {
                PauseMenuCommand::None => {}
                PauseMenuCommand::OpenSavePicker => {
                    self.save_slot_picker = Some(SaveSlotPickerMode::Save);
                    self.save_slot_picker_selected = 0;
                    self.refresh_save_slot_entries(SaveSlotPickerMode::Save);
                }
                PauseMenuCommand::OpenLoadPicker => {
                    self.save_slot_picker = Some(SaveSlotPickerMode::Load);
                    self.save_slot_picker_selected = 0;
                    self.refresh_save_slot_entries(SaveSlotPickerMode::Load);
                    if let Some(first_occupied) = self
                        .save_slot_entries
                        .iter()
                        .position(|entry| entry.occupied)
                    {
                        self.save_slot_picker_selected = first_occupied;
                    }
                }
                PauseMenuCommand::OpenOptions => {
                    self.save_slot_picker = None;
                    self.options_menu_open = true;
                    self.options_selected_index = 0;
                    self.input.on_focus_lost();
                }
            }
            if was_paused && !self.pause_menu_open && !self.options_menu_open {
                self.save_slot_picker = None;
                self.last_redraw = Some(Instant::now());
                self.accumulated_ms = 0;
            }
            return GameplayKeyOutcome::Continue;
        }
        if championship_modal_open && !self.pause_menu_open && !self.options_menu_open {
            if state == ElementState::Pressed && !repeat && !is_synthetic {
                let action = match code {
                    KeyCode::ArrowLeft | KeyCode::KeyA => self.session.championship_cycle_car(-1),
                    KeyCode::ArrowRight | KeyCode::KeyD => self.session.championship_cycle_car(1),
                    KeyCode::ArrowUp | KeyCode::KeyW => {
                        self.session.championship_cycle_difficulty(-1);
                        Ok(())
                    }
                    KeyCode::ArrowDown | KeyCode::KeyS => {
                        self.session.championship_cycle_difficulty(1);
                        Ok(())
                    }
                    KeyCode::Enter | KeyCode::NumpadEnter => {
                        self.session.championship_confirm_or_advance()
                    }
                    KeyCode::F12 => {
                        let _ = self.input.on_key(code, state, repeat, is_synthetic);
                        Ok(())
                    }
                    _ => Ok(()),
                };
                if let Err(error) = action {
                    eprintln!("race setup failed: {error}");
                    self.pending_pause_action = Some(PauseMenuAction::ReturnToMainMenu);
                }
            }
            return GameplayKeyOutcome::Continue;
        }
        // A story retry replaces the session even when the map is open.
        // Never leak that R into the per-tick restart for standalone races.
        if (code == KeyCode::KeyR
            || matches_key_binding(&self.options.key_bindings, BindableAction::Reload, code))
            && state == ElementState::Pressed
            && !repeat
            && !is_synthetic
            && !self.pause_menu_open
            && !self.options_menu_open
            && self.session.requires_scene_retry()
        {
            self.full_map_open = false;
            self.pending_pause_action = Some(PauseMenuAction::RestartMission);
            return GameplayKeyOutcome::Continue;
        }
        if handle_next_chapter_enter_key(
            self.session.manual_campaign_transition_target(),
            self.options_menu_open,
            self.full_map_open,
            self.pause_menu_open,
            &mut self.pending_pause_action,
            code,
            state,
            repeat,
            is_synthetic,
        ) {
            return GameplayKeyOutcome::Continue;
        }
        let _ = self.input.on_key_with_bindings(
            code,
            state,
            repeat,
            is_synthetic,
            &self.options.key_bindings,
        );
        GameplayKeyOutcome::Continue
    }

    /// Alias for [`Self::handle_key`].
    #[allow(dead_code)]
    pub fn on_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> GameplayKeyOutcome {
        self.handle_key(code, state, repeat, is_synthetic)
    }

    fn mouse_look_enabled(&self) -> bool {
        let tick = self.session.gameplay_tick_state();
        !self.fmv.is_active()
            && !self.pause_menu_open
            && !self.options_menu_open
            && !self.full_map_open
            && !tick.salieri_garage.modal_open
            && !tick.yellow_pete_gunshop.modal_open
            && !self.script_menu.is_open()
            && !self.session.campaign_failed()
    }

    /// Forward a mouse wheel scroll event to cycle owned weapons when no modal is open.
    pub fn handle_mouse_wheel(&mut self, delta: MouseScrollDelta) {
        if !self.mouse_look_enabled() {
            return;
        }
        let delta_y = match delta {
            MouseScrollDelta::LineDelta(_, y) => y,
            MouseScrollDelta::PixelDelta(pos) => pos.y as f32,
        };
        self.input.on_mouse_wheel(delta_y);
    }

    /// Forward one mouse button event to the live gameplay input tracker when
    /// neither the pause menu, options submenu, nor the full-screen city map is open.
    pub fn handle_mouse_button(&mut self, button: MouseButton, state: ElementState) {
        if self.fmv.is_active() {
            if state == ElementState::Pressed {
                let _ = self
                    .fmv
                    .handle_skip_input(FmvSkipInput::MouseClick, InWindowFmvPlayer::stop);
                if !self.fmv.is_active() {
                    self.last_redraw = Some(Instant::now());
                    self.accumulated_ms = 0;
                }
            }
            return;
        }
        if !self.mouse_look_enabled() {
            if button == MouseButton::Right && state == ElementState::Released {
                self.input.on_mouse_button(button, state);
            }
            return;
        }
        self.input.on_mouse_button(button, state);
    }

    /// Forward a window cursor-position update to the live mouse-look tracker.
    /// Automatically suppressed once relative raw mouse motion events are active
    /// so physical mouse movement is never double-counted.
    pub fn handle_cursor_moved(&mut self, x: f64, y: f64) {
        if self.raw_mouse_motion_seen {
            return;
        }
        let enabled = self.mouse_look_enabled();
        self.input.on_cursor_moved(x, y, enabled);
    }

    /// Forward relative raw mouse motion (`DeviceEvent::MouseMotion`) to the
    /// live mouse-look tracker.
    pub fn handle_raw_mouse_motion(&mut self, dx: f64, dy: f64) {
        self.raw_mouse_motion_seen = true;
        let enabled = self.mouse_look_enabled();
        self.input.on_raw_mouse_motion(dx, dy, enabled);
    }

    /// Clear held movement/vehicle keys when the host window loses focus.
    pub fn on_focus_lost(&mut self) {
        self.input.on_focus_lost();
    }

    /// Update the gameplay presentation viewport after a window resize.
    pub fn on_resized(
        &mut self,
        swapchain: &LoadingSwapchain<'static>,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        if width > 0 && height > 0 {
            self.surface_config.width = width;
            self.surface_config.height = height;
            swapchain.configure(&self.surface_config)?;
        }
        Ok(())
    }

    fn enqueue_in_window_fmv(&mut self, video_name: String, aspect_hint: Option<(f32, f32)>) {
        let hint = aspect_hint.or_else(|| {
            video_name.trim().eq_ignore_ascii_case("intro").then_some((
                lhr_engine::video_player::INTRO_VIDEO.1,
                lhr_engine::video_player::INTRO_VIDEO.2,
            ))
        });
        self.fmv.enqueue(video_name, hint);
        let root = &self.config.root;
        let gpu = self.renderer.render_device();
        let format = self.surface_config.format;
        let linear = self.config.linear_filtering;
        if self.fmv.start_next_available(|entry| {
            InWindowFmvPlayer::try_open(root, entry, gpu.clone(), format, linear)
        }) {
            self.input.on_focus_lost();
            if let Some(output) = self.audio_output.as_mut() {
                let _ = output.clear_queue();
            }
            self.last_redraw = None;
            self.accumulated_ms = 0;
        }
    }

    fn step_and_present_active_fmv(
        &mut self,
        window: &Window,
        swapchain: &LoadingSwapchain<'static>,
    ) -> Result<(), String> {
        let still_playing = match self.fmv.active_mut() {
            Some(player) => player.step_and_present(window, swapchain, &self.surface_config)?,
            None => false,
        };
        if !still_playing {
            let root = &self.config.root;
            let gpu = self.renderer.render_device();
            let format = self.surface_config.format;
            let linear = self.config.linear_filtering;
            self.fmv
                .finish_current_and_advance(InWindowFmvPlayer::stop, |entry| {
                    InWindowFmvPlayer::try_open(root, entry, gpu.clone(), format, linear)
                });
            if !self.fmv.is_active() {
                self.last_redraw = Some(Instant::now());
                self.accumulated_ms = 0;
            }
        }
        Ok(())
    }

    /// Execute fixed 16 ms gameplay simulation ticks, mix live 44.1 kHz CPAL
    /// audio, synchronize GPU meshes + sky/fog + 1930s HUD overlay, and present
    /// one frame on `swapchain`.
    pub fn step_and_render(
        &mut self,
        window: &Window,
        swapchain: &LoadingSwapchain<'static>,
    ) -> Result<(), String> {
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            self.next_frame_at = Instant::now() + Duration::from_millis(u64::from(FIXED_TICK_MS));
            return Ok(());
        }
        self.sync_display_options(window, swapchain)?;
        if self.fmv.is_active() {
            self.step_and_present_active_fmv(window, swapchain)?;
            let interval = self.fmv.active().map_or(
                Duration::from_millis(u64::from(FIXED_TICK_MS)),
                InWindowFmvPlayer::frame_interval,
            );
            self.next_frame_at = Instant::now() + interval;
            return Ok(());
        }
        let viewport = [self.surface_config.width, self.surface_config.height];

        if let Some(error) = &self.script_menu_error {
            return Err(format!("script menu failed: {error}"));
        }
        self.refresh_script_menu();
        let city_service_modal_open = {
            let tick = self.session.gameplay_tick_state();
            tick.salieri_garage.modal_open || tick.yellow_pete_gunshop.modal_open
        };
        let now = Instant::now();
        if self.pause_menu_open
            || self.options_menu_open
            || city_service_modal_open
            || self.gameplay_stopped()
        {
            // A modal return or a scene change must not release a burst of old ticks.
            self.last_redraw = Some(now);
            self.accumulated_ms = 0;
        } else {
            let elapsed_ms = self.last_redraw.map_or(FIXED_TICK_MS, |prev| {
                now.saturating_duration_since(prev)
                    .as_millis()
                    .min(u128::from(MAX_FRAME_ELAPSED_MS)) as u32
            });
            self.last_redraw = Some(now);
            self.accumulated_ms = self.accumulated_ms.saturating_add(elapsed_ms);

            let mut ticks_to_run =
                (self.accumulated_ms / FIXED_TICK_MS).min(MAX_CATCHUP_TICKS_PER_FRAME);
            self.accumulated_ms %= FIXED_TICK_MS;
            if !self.has_ticked && ticks_to_run == 0 {
                ticks_to_run = 1;
            }

            for _ in 0..ticks_to_run {
                let tick_dt_ms = if let Some(cc) = self.carcyclopedia.as_mut() {
                    cc.tick(FIXED_TICK_MS);
                    if let Some(card) = cc.selected_card() {
                        self.session.sync_carcyclopedia_car_model(
                            &card.model_id,
                            0,
                            cc.turntable_yaw,
                        );
                    }
                    self.summary.tick_count = self.summary.tick_count.saturating_add(1);
                    self.has_ticked = true;
                    FIXED_TICK_MS
                } else if self.use_scene_camera {
                    if self.cutscene.active
                        || self
                            .session
                            .gameplay_tick_state()
                            .cutscene_host
                            .is_playing()
                    {
                        self.summary.mission_humans_animated = self
                            .session
                            .tick_cutscene_scene_frame(FIXED_TICK_MS)
                            .map_err(|error| {
                                format!("tick_cutscene_scene_frame failed: {error}")
                            })?;
                        self.audio
                            .drain_cutscene_sound_events(&mut self.session, &self.installation);
                        self.session.play_pending_speech(&mut self.audio.bridge);
                    }
                    self.summary.tick_count = self.summary.tick_count.saturating_add(1);
                    self.has_ticked = true;
                    FIXED_TICK_MS
                } else {
                    let radio_delta = self.input.take_radio_delta();
                    let in_car_for_radio = self.session.gameplay_tick_state().in_car.is_some();
                    if radio_delta > 0 || (radio_delta < 0 && in_car_for_radio) {
                        let (track_path, track_title) = mafia_music::cycle_city_radio_track(
                            self.active_radio_track.as_deref(),
                            isize::from(radio_delta),
                        );
                        self.active_radio_track = Some(track_path.to_string());
                        self.audio.request_radio_track_async(
                            Arc::clone(&self.installation),
                            track_path.to_string(),
                            0.35,
                        );
                        self.session
                            .gameplay_tick_state_mut()
                            .combat
                            .set_toast(format!("RÁDIO: {track_title}"), 2600);
                    }
                    let input = self.input.take_tick_input_with_options(&self.options);
                    let report = self
                        .session
                        .tick_gameplay(FIXED_TICK_MS, &input)
                        .map_err(|error| format!("tick_gameplay failed: {error}"))?;
                    self.audio.on_gameplay_tick(
                        &mut self.session,
                        &self.summary,
                        &report,
                        &self.installation,
                        &self.config.mission,
                    )?;
                    self.summary = TickSummary::from_report(&report);
                    self.has_ticked = true;
                    if self.session.gameplay_tick_state().championship_modal_open() {
                        self.full_map_open = false;
                        self.input.on_focus_lost();
                    }

                    report.dt_ms
                };

                if let Some(autosave_tag) = self
                    .session
                    .gameplay_tick_state_mut()
                    .mission_scripts
                    .take_pending_disk_autosave()
                {
                    self.perform_disk_autosave(&autosave_tag);
                }

                if let Some(video_name) = self
                    .session
                    .gameplay_tick_state_mut()
                    .mission_scripts
                    .take_pending_play_video()
                {
                    self.enqueue_in_window_fmv(video_name, None);
                }
                if self.fmv.is_active() {
                    break;
                }

                self.refresh_script_menu();
                if self.gameplay_stopped() {
                    break;
                }
                self.audio
                    .mix_tick(&mut self.session, tick_dt_ms, &mut self.audio_output)?;
            }
        }

        if self.fmv.is_active() {
            self.step_and_present_active_fmv(window, swapchain)?;
            let interval = self.fmv.active().map_or(
                Duration::from_millis(u64::from(FIXED_TICK_MS)),
                InWindowFmvPlayer::frame_interval,
            );
            self.next_frame_at = Instant::now() + interval;
            return Ok(());
        }

        let mut snapshot = self
            .session
            .snapshot_loaded_scene_with_draw_distance(
                viewport,
                &mut self.sequence,
                self.options.draw_distance_multiplier,
            )
            .map_err(|error| format!("Scene snapshot failed: {error}"))?;
        if let Some(cc) = self.carcyclopedia.as_ref() {
            let (turntable_anchor_pc, showroom_camera_pc) =
                self.session.carcyclopedia_showroom_anchors();
            let orbit_pose = cc.compute_orbit_camera_pose(
                turntable_anchor_pc,
                showroom_camera_pc,
                self.boot_scene_camera.as_ref(),
            );
            apply_scene_camera_to_frame(&orbit_pose, viewport, &mut snapshot.frame);
            self.summary.camera_pos = orbit_pose.eye_pc;
            self.summary.camera_target = [
                orbit_pose.eye_pc[0] + orbit_pose.forward_pc[0] * 10.0,
                orbit_pose.eye_pc[1] + orbit_pose.forward_pc[1] * 10.0,
                orbit_pose.eye_pc[2] + orbit_pose.forward_pc[2] * 10.0,
            ];
        } else if self.use_scene_camera {
            resolve_scene_camera_for_snapshot(
                self.boot_scene_camera.as_ref(),
                &self.session,
                &mut snapshot,
                viewport,
                &mut self.summary,
            );
        } else if self
            .session
            .gameplay_tick_state()
            .cutscene_host
            .active_camera_pose
            .is_some()
            || self
                .session
                .gameplay_tick_state()
                .cutscene_host
                .dialog_camera_pose
                .is_some()
        {
            resolve_scene_camera_for_snapshot(
                None,
                &self.session,
                &mut snapshot,
                viewport,
                &mut self.summary,
            );
        }
        let elapsed_ms = self.session.gameplay_tick_state().elapsed_ms;
        let preview_seconds = if elapsed_ms > 0 {
            elapsed_ms as f32 * 0.001
        } else {
            self.summary.tick_count as f32 * (FIXED_TICK_MS as f32 * 0.001)
        };
        apply_session_visual_environment_with_draw_distance(
            &mut self.renderer,
            &self.session,
            &self.config.mission,
            self.summary.camera_pos,
            preview_seconds,
            self.options.draw_distance_multiplier,
        )
        .map_err(|error| format!("Visual environment update failed: {error}"))?;
        if !self.options.sun_shadows {
            self.renderer.set_shadow_map(ShadowMapConfig::default());
        }
        let world_fx_summary = self.summary.to_world_fx_summary();
        session_world_fx::apply_session_world_fx_and_lights(
            &mut self.renderer,
            &self.session,
            &world_fx_summary,
            preview_seconds,
        )
        .map_err(|error| format!("World FX and dynamic lights update failed: {error}"))?;
        self.session
            .gameplay_tick_state_mut()
            .set_detected_water_plane_y(snapshot.detected_water_plane_y);
        self.renderer
            .set_planar_reflection(resolve_planar_reflection_config(
                &self.options,
                snapshot.detected_water_plane_y,
                &self.config.mission,
            ));
        self.gpu_sync.sync(
            &mut self.renderer,
            snapshot.scene.meshes,
            &snapshot.lighting,
            &snapshot.draw_normals,
            &snapshot.reflections,
        )?;
        let (cutscene_overlay_texture, cutscene_overlay_opaque) = {
            let ch = &self.session.gameplay_tick_state().cutscene_host;
            let name = ch.active_overlay_texture_name().map(str::to_string);
            let opaque = ch.overlay_is_opaque();
            let tex = name.as_deref().and_then(|tex_name| {
                load_cutscene_overlay_texture(
                    &self.installation,
                    &mut self.cutscene_overlay_texture_cache,
                    tex_name,
                )
            });
            (tex, opaque)
        };
        if self.script_menu.is_open() {
            let menu = self
                .script_menu
                .overlay(&self.session, self.text_db.as_ref())?;
            let texture = menu.build_texture(viewport, self.hud_assets.as_ref());
            self.gpu_sync
                .sync_hud_overlay_texture(&mut self.renderer, viewport, texture)?;
        } else if let Some(cc) = self.carcyclopedia.as_ref() {
            let mut telemetry = LiveHudTelemetry {
                carcyclopedia: Some(cc.to_hud_card()),
                ..LiveHudTelemetry::default()
            };
            if self.options_menu_open {
                telemetry.options_menu = Some(self.build_options_menu_overlay());
            }
            self.gpu_sync.sync_hud_overlay(
                &mut self.renderer,
                viewport,
                &telemetry,
                self.hud_assets.as_ref(),
            )?;
        } else if self.cutscene.active {
            let pause_menu = self
                .pause_menu_open
                .then(|| self.build_pause_or_slot_picker_overlay());
            let mut telemetry = build_cutscene_hud_telemetry_with_host(
                &self.session,
                self.text_db.as_ref(),
                &self.cutscene,
                pause_menu,
            );
            telemetry.cutscene_overlay_texture = cutscene_overlay_texture;
            telemetry.cutscene_overlay_opaque = cutscene_overlay_opaque;
            if self.options_menu_open {
                telemetry.options_menu = Some(self.build_options_menu_overlay());
            }
            self.gpu_sync.sync_hud_overlay(
                &mut self.renderer,
                viewport,
                &telemetry,
                self.hud_assets.as_ref(),
            )?;
        } else if is_menu_or_cutscene_mission(&self.config.mission)
            && !self.pause_menu_open
            && !self.options_menu_open
            && cutscene_overlay_texture.is_none()
        {
            self.gpu_sync
                .sync_empty_hud_overlay(&mut self.renderer, viewport)?;
        } else {
            let mut telemetry = build_live_hud_telemetry(
                &self.session,
                self.text_db.as_ref(),
                &self.summary,
                viewport,
                &self.mission_label,
                CAMERA_MODE_LABELS[0],
            );
            telemetry.cutscene_overlay_texture = cutscene_overlay_texture;
            telemetry.cutscene_overlay_opaque = cutscene_overlay_opaque;
            telemetry.speedometer_mph = self.options.speedometer_mph;
            telemetry.full_map_open = self.full_map_open
                && !self.pause_menu_open
                && !self.options_menu_open
                && !city_service_modal_open;
            if self.pause_menu_open {
                telemetry.pause_menu = Some(self.build_pause_or_slot_picker_overlay());
            } else {
                let tick_state = self.session.gameplay_tick_state();
                if tick_state.salieri_garage.modal_open {
                    let entries = tick_state
                        .salieri_garage
                        .menu_entries(tick_state.campaign_chapter.extreme.completed_mask);
                    telemetry.pause_menu = Some(PauseMenuOverlay {
                        title: "SALIERIHO GARÁŽ".into(),
                        items: entries.into_iter().map(|e| e.label).collect(),
                        selected_index: tick_state.salieri_garage.selected_index,
                        footer_hint: "SIPKY: VYBER | ENTER: POTVRDIT | ESC/F6: ZAVRIT".into(),
                    });
                } else if tick_state.yellow_pete_gunshop.modal_open {
                    let entries = tick_state
                        .yellow_pete_gunshop
                        .menu_entries(tick_state.freeride_economy.active);
                    telemetry.pause_menu = Some(PauseMenuOverlay {
                        title: "ZBROJNICE YELLOW PETE".into(),
                        items: entries.into_iter().map(|e| e.label).collect(),
                        selected_index: tick_state.yellow_pete_gunshop.selected_index,
                        footer_hint: "SIPKY: VYBER | ENTER: KOUPIT/VYBAVIT | ESC/F7: ZAVRIT".into(),
                    });
                }
            }
            if self.options_menu_open {
                telemetry.options_menu = Some(self.build_options_menu_overlay());
            }
            self.gpu_sync.sync_hud_overlay(
                &mut self.renderer,
                viewport,
                &telemetry,
                self.hud_assets.as_ref(),
            )?;
        }
        let hud_design = self.gpu_sync.hud_design(viewport);

        // One rendered frame, even when it needed several fixed updates.
        // Never hide a blocking menu, or consume mission frames while paused.
        if self.carcyclopedia.is_none()
            && !self.pause_menu_open
            && !self.options_menu_open
            && !city_service_modal_open
            && !self.gameplay_stopped()
            && !self.session.present_mission_frame()?
        {
            self.next_frame_at = Instant::now() + Duration::from_millis(u64::from(FIXED_TICK_MS));
            return Ok(());
        }
        let frame = &snapshot.frame;
        let renderer = &self.renderer;
        let surface_config = &self.surface_config;
        let presented = swapchain.present_redraw(window, renderer, surface_config, |texture| {
            let view = texture.create_view(&Default::default());
            let encoder = renderer.render_scene_frame_with_overlay(
                &view,
                viewport[0],
                viewport[1],
                frame,
                hud_design,
            )?;
            Ok(vec![encoder.finish()])
        })?;
        // A timeout or surface reconfiguration did not display this frame.
        // Leave F12 pending until the next successful presentation.
        if presented && self.input.take_screenshot_request() {
            let screenshot_path = self
                .config
                .screenshot_dir
                .join(format!("screenshot_{}.png", self.summary.tick_count));
            ensure_parent_dir(&screenshot_path)?;
            self.renderer
                .capture_scene_frame_with_overlay(
                    viewport[0],
                    viewport[1],
                    &snapshot.frame,
                    hud_design,
                    &screenshot_path,
                )
                .map_err(|error| {
                    format!(
                        "Live F12 screenshot capture to {} failed: {error}",
                        screenshot_path.display()
                    )
                })?;
            self.renderer.device.poll(wgpu::Maintain::Wait);
            println!(
                "Saved live gameplay screenshot with HUD: {}",
                screenshot_path.display()
            );
        }
        self.next_frame_at = Instant::now() + Duration::from_millis(u64::from(FIXED_TICK_MS));
        Ok(())
    }

    /// Wait for GPU work to finish, drain live CPAL audio, release the host
    /// audio bridge, and run terminal disposal verifying zero leaks.
    pub fn shutdown(mut self) -> Result<LiveGameplayShutdownReport, String> {
        self.fmv.shutdown(InWindowFmvPlayer::stop);
        self.renderer.device.poll(wgpu::Maintain::Wait);
        let counts = teardown_live_resources(
            &mut self.session,
            &mut self.audio.bridge,
            &mut self.audio_output,
        )?;
        // Failed missions apply GarageGameDone during release. The profile
        // survives terminal disposal, unlike mission actors and garage slots.
        self.profile
            .finish(self.session.garage_roster().profile())?;
        let zero_leaks = counts == MissionOwnedCounts::default();
        println!(
            "Live gameplay session disposed: mission={} ticks={} zero_leaks={} owned_counts={:?}",
            self.config.mission, self.summary.tick_count, zero_leaks, counts,
        );
        Ok(LiveGameplayShutdownReport {
            mission: self.config.mission,
            ticks_executed: self.summary.tick_count,
            owned_counts_after_disposal: counts,
            zero_leaks,
        })
    }
}

/// Boot the requested mission in a winit window and run until a close,
/// menu return or campaign completion. Check resource counts on exit.
pub fn run_interactive_gameplay_window(config: InteractiveGameplayConfig) -> Result<(), String> {
    config.validate()?;
    let event_loop =
        EventLoop::new().map_err(|error| format!("Gameplay event loop initialization: {error}"))?;
    let mut app = InteractiveGameplayApp::new(config);
    let loop_result = event_loop
        .run_app(&mut app)
        .map_err(|error| format!("Gameplay event loop error: {error}"));

    let teardown_result = match app.controller.take() {
        Some(controller) => controller.shutdown().map(|_| ()),
        None => Ok(()),
    };

    let run_result = match (loop_result, app.error.take()) {
        (Ok(()), None) => Ok(()),
        (Ok(()), Some(error)) => Err(error),
        (Err(error), None) => Err(error),
        (Err(loop_err), Some(app_err)) => Err(format!("{app_err}; event loop: {loop_err}")),
    };

    match (run_result, teardown_result) {
        (Ok(()), Ok(())) => Ok(()),
        (Ok(()), Err(teardown_err)) => Err(teardown_err),
        (Err(run_err), Ok(())) => Err(run_err),
        (Err(run_err), Err(teardown_err)) => {
            Err(format!("{run_err}; session disposal: {teardown_err}"))
        }
    }
}

struct InteractiveGameplayApp {
    config: InteractiveGameplayConfig,
    window: Option<Arc<Window>>,
    adapter: Option<wgpu::Adapter>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    swapchain: Option<LoadingSwapchain<'static>>,
    controller: Option<LiveGameplaySessionController>,
    window_focused: bool,
    raw_mouse_motion_seen: bool,
    exit_requested: bool,
    error: Option<String>,
}

impl InteractiveGameplayApp {
    fn new(config: InteractiveGameplayConfig) -> Self {
        Self {
            config,
            window: None,
            adapter: None,
            surface_config: None,
            swapchain: None,
            controller: None,
            window_focused: true,
            raw_mouse_motion_seen: false,
            exit_requested: false,
            error: None,
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, message: String) {
        if self.error.is_none() {
            self.error = Some(message);
        }
        self.exit_requested = true;
        event_loop.exit();
    }

    fn dispatch_key(
        &mut self,
        event_loop: &ActiveEventLoop,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) {
        let Some(controller) = self.controller.as_mut() else {
            return;
        };
        let _ = controller.handle_key(code, state, repeat, is_synthetic);
        if let (Some(window), Some(swapchain)) = (self.window.as_ref(), self.swapchain.as_ref()) {
            if let Err(error) = controller.sync_display_options(window, swapchain) {
                self.fail(event_loop, error);
                return;
            }
            if let Some(surface) = self.surface_config.as_mut() {
                surface.present_mode = present_mode_for_vsync(controller.options().vsync);
            }
        }
        match controller.take_pause_action() {
            Some(PauseMenuAction::ReturnToMainMenu | PauseMenuAction::QuitApp) => {
                self.exit_requested = true;
                event_loop.exit();
            }
            Some(PauseMenuAction::RestartMission) => self.reload_scene(event_loop, None),
            Some(PauseMenuAction::NextMission(next_scene)) => {
                self.reload_scene(event_loop, Some(next_scene))
            }
            Some(PauseMenuAction::LoadSavedMission {
                mission_name,
                snapshot,
            }) => {
                if let Err(error) = self.replace_session_with_snapshot(mission_name, *snapshot) {
                    self.fail(event_loop, error);
                }
            }
            Some(PauseMenuAction::Resume) | None => {}
        }
    }

    fn reload_scene(&mut self, event_loop: &ActiveEventLoop, next: Option<String>) {
        if let Err(error) = self.replace_session(next) {
            self.fail(event_loop, error);
        }
    }

    fn replace_session_with_snapshot(
        &mut self,
        mission_name: String,
        snapshot: lhr_engine::binary_savegame::BinarySaveSnapshot,
    ) -> Result<(), String> {
        let old = self.controller.as_ref().ok_or("no mission to replace")?;
        self.config.incoming_change = None;
        self.config.championship_mode = snapshot.restores_championship();
        self.config.freeride_selection = mission_name
            .eq_ignore_ascii_case(FREERIDE_MISSION)
            .then(default_freeride_selection);
        self.config.mission = mission_name;
        self.config.pending_binary_save = Some(snapshot);
        let gpu = old.renderer.render_device();
        let old = self.controller.take().ok_or("no mission to close")?;
        let report = old.shutdown()?;
        if !report.zero_leaks || report.owned_counts_after_disposal != MissionOwnedCounts::default()
        {
            return Err(format!(
                "cross-mission load leaked mission owners: {:?}",
                report.owned_counts_after_disposal
            ));
        }
        let window = self.window.as_ref().ok_or("no gameplay window")?;
        let size = window.inner_size();
        let surface = self.surface_config.as_mut().ok_or("no gameplay surface")?;
        surface.width = size.width.max(1);
        surface.height = size.height.max(1);
        let fresh = LiveGameplaySessionController::start_on_swapchain(
            self.config.clone(),
            self.adapter.as_ref().ok_or("no gameplay adapter")?,
            gpu,
            self.swapchain.as_ref().ok_or("no gameplay swapchain")?,
            surface.clone(),
        )?;
        surface.present_mode = present_mode_for_vsync(fresh.options().vsync);
        window.set_title(&fresh.window_title());
        self.controller = Some(fresh);
        window.request_redraw();
        Ok(())
    }

    fn replace_session(&mut self, next: Option<String>) -> Result<(), String> {
        let old = self.controller.as_ref().ok_or("no mission to replace")?;
        if let Some(scene) = next {
            self.config.incoming_change = Some(old.campaign_arrival()?);
            self.config.pending_binary_save = None;
            self.config.championship_mode = false;
            self.config.freeride_selection = scene
                .eq_ignore_ascii_case(FREERIDE_MISSION)
                .then(default_freeride_selection);
            self.config.mission = scene;
        } else {
            self.config.incoming_change = old.initial_mission_change();
            self.config.pending_binary_save = None;
        }
        // Keep only the presentation device across a restart. Closing a
        // mission still releases all of its meshes, audio and game owners.
        let gpu = old.renderer.render_device();
        let old = self.controller.take().ok_or("no mission to close")?;
        let report = old.shutdown()?;
        if !report.zero_leaks || report.owned_counts_after_disposal != MissionOwnedCounts::default()
        {
            return Err(format!(
                "scene change leaked mission owners: {:?}",
                report.owned_counts_after_disposal
            ));
        }
        let window = self.window.as_ref().ok_or("no gameplay window")?;
        let size = window.inner_size();
        let surface = self.surface_config.as_mut().ok_or("no gameplay surface")?;
        surface.width = size.width.max(1);
        surface.height = size.height.max(1);
        let fresh = LiveGameplaySessionController::start_on_swapchain(
            self.config.clone(),
            self.adapter.as_ref().ok_or("no gameplay adapter")?,
            gpu,
            self.swapchain.as_ref().ok_or("no gameplay swapchain")?,
            surface.clone(),
        )?;
        surface.present_mode = present_mode_for_vsync(fresh.options().vsync);
        window.set_title(&fresh.window_title());
        self.controller = Some(fresh);
        window.request_redraw();
        Ok(())
    }

    fn initialize_window_and_session(
        &mut self,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        let initial_options = GameOptions::load_from_dir(&save_profile::default_save_dir());
        let initial_dims = initial_options.resolution_preset.dimensions();
        let title = format!("Lost Heaven Reborn — {}", self.config.mission);
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title(title)
                        .with_inner_size(PhysicalSize::new(initial_dims[0], initial_dims[1])),
                )
                .map_err(|error| format!("Gameplay window creation failed: {error}"))?,
        );
        apply_window_display_options(&window, &initial_options);
        let instance = lhr_render::instance();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| format!("Gameplay DX12 surface creation failed: {error}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .ok_or("No surface-compatible graphics adapter available for gameplay window")?;
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);
        let mut surface_config = surface
            .get_default_config(&adapter, width, height)
            .ok_or("Gameplay window has no presentation configuration")?;
        surface_config.present_mode = present_mode_for_vsync(initial_options.vsync);

        let (controller, swapchain) = LiveGameplaySessionController::start_with_surface(
            self.config.clone(),
            &adapter,
            surface,
            surface_config.clone(),
        )?;
        window.request_redraw();
        self.adapter = Some(adapter);
        self.surface_config = Some(surface_config);
        self.controller = Some(controller);
        self.swapchain = Some(swapchain);
        self.window = Some(window);
        Ok(())
    }
}

impl ApplicationHandler for InteractiveGameplayApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() || self.exit_requested {
            return;
        }
        if let Err(error) = self.initialize_window_and_session(event_loop) {
            self.fail(event_loop, error);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.exit_requested {
            return;
        }
        let Some(window) = self.window.as_ref() else {
            return;
        };
        if window.id() != window_id {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.exit_requested = true;
                event_loop.exit();
            }
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                if !focused {
                    if let Some(controller) = self.controller.as_mut() {
                        controller.on_focus_lost();
                    }
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.dispatch_key(event_loop, code, event.state, event.repeat, is_synthetic);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.window_focused && !self.raw_mouse_motion_seen {
                    if let Some(controller) = self.controller.as_mut() {
                        controller.handle_cursor_moved(position.x, position.y);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(controller) = self.controller.as_mut() {
                    controller.handle_mouse_button(button, state);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(controller) = self.controller.as_mut() {
                    controller.handle_mouse_wheel(delta);
                }
            }
            WindowEvent::Resized(size) => {
                if let (Some(controller), Some(swapchain)) =
                    (self.controller.as_mut(), self.swapchain.as_ref())
                {
                    if let Err(error) = controller.on_resized(swapchain, size.width, size.height) {
                        self.fail(event_loop, error);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(controller), Some(swapchain)) =
                    (self.controller.as_mut(), self.swapchain.as_ref())
                {
                    if let Err(error) = controller.step_and_render(window, swapchain) {
                        self.fail(event_loop, error);
                    } else if let Some(change) = controller.pending_mission_change() {
                        let target = change.target().to_owned();
                        self.reload_scene(event_loop, Some(target));
                    } else if controller.campaign_finished() {
                        event_loop.exit();
                    }
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if self.exit_requested || !self.window_focused {
            return;
        }
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            self.raw_mouse_motion_seen = true;
            if let Some(controller) = self.controller.as_mut() {
                controller.handle_raw_mouse_motion(dx, dy);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.exit_requested {
            event_loop.exit();
            return;
        }
        let Some(controller) = self.controller.as_ref() else {
            return;
        };
        let next_frame_at = controller.next_frame_at();
        if Instant::now() >= next_frame_at {
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(next_frame_at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lhr_engine::session_vehicle_audio_bridge::GameplayAudioSlot;

    #[test]
    fn scripted_action_generates_expected_inputs() {
        let idle = ScriptedAction::Idle.input_for_tick(0, false);
        assert_eq!(idle.forward, 0.0);
        assert_eq!(idle.backward, 0.0);
        assert_eq!(idle.left, 0.0);
        assert_eq!(idle.right, 0.0);
        assert!(!idle.sprint_or_handbrake);
        assert!(!idle.enter_exit_car_pressed);
        assert!(!idle.camera_cycle_pressed);

        let walk = ScriptedAction::WalkForward.input_for_tick(5, false);
        assert_eq!(walk.forward, 1.0);
        assert_eq!(walk.right, 0.0);
        assert!(!walk.enter_exit_car_pressed);

        let drive_on_foot_t0 = ScriptedAction::DriveForward.input_for_tick(0, false);
        assert!(drive_on_foot_t0.enter_exit_car_pressed);
        assert_eq!(drive_on_foot_t0.forward, 0.0);

        let drive_in_car_t0 = ScriptedAction::DriveForward.input_for_tick(0, true);
        assert!(!drive_in_car_t0.enter_exit_car_pressed);
        assert_eq!(drive_in_car_t0.forward, 1.0);

        let turn_in_car = ScriptedAction::DriveTurnRight.input_for_tick(4, true);
        assert_eq!(turn_in_car.forward, 1.0);
        assert_eq!(turn_in_car.right, 1.0);
        assert!(!turn_in_car.enter_exit_car_pressed);

        let board_t0 = ScriptedAction::BoardAndDrive.input_for_tick(0, false);
        assert!(board_t0.enter_exit_car_pressed);
        assert_eq!(board_t0.forward, 0.0);

        let board_t1_on_foot = ScriptedAction::BoardAndDrive.input_for_tick(1, false);
        assert!(!board_t1_on_foot.enter_exit_car_pressed);
        assert_eq!(board_t1_on_foot.forward, 1.0);

        let board_t15_retry = ScriptedAction::BoardAndDrive.input_for_tick(15, false);
        assert!(board_t15_retry.enter_exit_car_pressed);
        assert_eq!(board_t15_retry.forward, 1.0);

        let board_already_in_car = ScriptedAction::BoardAndDrive.input_for_tick(0, true);
        assert!(!board_already_in_car.enter_exit_car_pressed);
        assert_eq!(board_already_in_car.forward, 1.0);

        let showcase_t0 = ScriptedAction::CityShowcase.input_for_tick(0, false);
        assert_eq!(showcase_t0.select_weapon_slot, Some(1));
        assert!(!showcase_t0.toggle_holster);
        let showcase_t3 = ScriptedAction::CityShowcase.input_for_tick(3, false);
        assert!(showcase_t3.toggle_holster);
        let showcase_t5 = ScriptedAction::CityShowcase.input_for_tick(5, false);
        assert!(showcase_t5.enter_exit_car_pressed);
        let showcase_t6 = ScriptedAction::CityShowcase.input_for_tick(6, true);
        assert!(showcase_t6.toggle_headlights);
        let showcase_drive = ScriptedAction::CityShowcase.input_for_tick(50, true);
        assert_eq!(showcase_drive.forward, 1.0);
        assert!(!showcase_drive.toggle_headlights);
        let showcase_curve_r = ScriptedAction::CityShowcase.input_for_tick(115, true);
        assert_eq!(showcase_curve_r.forward, 1.0);
        assert!(showcase_curve_r.right > 0.0);
        let showcase_curve_l = ScriptedAction::CityShowcase.input_for_tick(145, true);
        assert_eq!(showcase_curve_l.forward, 1.0);
        assert!(showcase_curve_l.left > 0.0);
    }

    #[test]
    fn scripted_action_parser_accepts_canonical_aliases_and_rejects_unknown() {
        assert_eq!(ScriptedAction::parse("idle").unwrap(), ScriptedAction::Idle);
        assert_eq!(
            ScriptedAction::parse("walk-forward").unwrap(),
            ScriptedAction::WalkForward
        );
        assert_eq!(
            ScriptedAction::parse("drive_forward").unwrap(),
            ScriptedAction::DriveForward
        );
        assert_eq!(
            ScriptedAction::parse("Drive-Turn-Right").unwrap(),
            ScriptedAction::DriveTurnRight
        );
        assert_eq!(
            ScriptedAction::parse("board-and-drive").unwrap(),
            ScriptedAction::BoardAndDrive
        );
        assert_eq!(
            ScriptedAction::parse("city-showcase").unwrap(),
            ScriptedAction::CityShowcase
        );
        assert_eq!(
            ScriptedAction::parse("city_showcase").unwrap(),
            ScriptedAction::CityShowcase
        );
        assert_eq!(
            ScriptedAction::parse("showcase").unwrap(),
            ScriptedAction::CityShowcase
        );
        assert_eq!(
            ScriptedAction::parse("mise01-playthrough").unwrap(),
            ScriptedAction::Mise01Playthrough
        );
        assert_eq!(
            ScriptedAction::parse("mise01").unwrap(),
            ScriptedAction::Mise01Playthrough
        );
        assert_eq!(
            ScriptedAction::parse("mission1").unwrap(),
            ScriptedAction::Mise01Playthrough
        );
        assert_eq!(
            ScriptedAction::parse("freeride-taxi").unwrap(),
            ScriptedAction::FreerideTaxi
        );
        assert_eq!(
            ScriptedAction::parse("freeride_taxi").unwrap(),
            ScriptedAction::FreerideTaxi
        );
        assert_eq!(
            ScriptedAction::parse("taxi").unwrap(),
            ScriptedAction::FreerideTaxi
        );
        assert_eq!(
            ScriptedAction::parse("combat-showcase").unwrap(),
            ScriptedAction::CombatShowcase
        );
        assert_eq!(
            ScriptedAction::parse("combat_showcase").unwrap(),
            ScriptedAction::CombatShowcase
        );
        assert_eq!(
            ScriptedAction::parse("combat").unwrap(),
            ScriptedAction::CombatShowcase
        );
        assert_eq!(
            ScriptedAction::parse("locomotion-showcase").unwrap(),
            ScriptedAction::LocomotionShowcase
        );
        assert_eq!(
            ScriptedAction::parse("locomotion_showcase").unwrap(),
            ScriptedAction::LocomotionShowcase
        );
        assert_eq!(
            ScriptedAction::parse("anim-showcase").unwrap(),
            ScriptedAction::LocomotionShowcase
        );
        assert_eq!(
            ScriptedAction::parse("locomotion").unwrap(),
            ScriptedAction::LocomotionShowcase
        );
        assert_eq!(
            ScriptedAction::parse("autodrom-race").unwrap(),
            ScriptedAction::AutodromRace
        );
        assert_eq!(
            ScriptedAction::parse("autodrom_race").unwrap(),
            ScriptedAction::AutodromRace
        );
        assert_eq!(
            ScriptedAction::parse("autodrom").unwrap(),
            ScriptedAction::AutodromRace
        );
        assert_eq!(
            ScriptedAction::parse("fairplay").unwrap(),
            ScriptedAction::AutodromRace
        );
        assert_eq!(
            ScriptedAction::parse("taxi-shift").unwrap(),
            ScriptedAction::TaxiShift
        );
        assert_eq!(
            ScriptedAction::parse("taxi_shift").unwrap(),
            ScriptedAction::TaxiShift
        );
        assert_eq!(
            ScriptedAction::parse("mise02a-taxi").unwrap(),
            ScriptedAction::TaxiShift
        );
        assert!(ScriptedAction::parse("fly").is_err());
    }

    #[test]
    fn autodrom_race_and_taxi_shift_scripts_parse_and_drive() {
        for alias in [
            "autodrom-race",
            "autodrom_race",
            "autodrom",
            "fairplay",
            "FairPlay",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::AutodromRace,
                "failed to parse autodrom alias '{alias}'"
            );
        }
        for alias in ["taxi-shift", "taxi_shift", "mise02a-taxi", "MISE02A-TAXI"] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::TaxiShift,
                "failed to parse taxi-shift alias '{alias}'"
            );
        }

        // AutodromRace boards on tick 0 if on foot, drives forward, and applies gentle steering.
        let race_foot_t0 = ScriptedAction::AutodromRace.input_for_tick(0, false);
        assert!(race_foot_t0.enter_exit_car_pressed);
        assert_eq!(race_foot_t0.forward, 0.0);

        let race_car_t0 = ScriptedAction::AutodromRace.input_for_tick(0, true);
        assert!(!race_car_t0.enter_exit_car_pressed);
        assert_eq!(race_car_t0.forward, 1.0);
        assert_eq!(race_car_t0.left, 0.0);
        assert_eq!(race_car_t0.right, 0.0);

        let race_steer = ScriptedAction::AutodromRace.input_for_tick(130, true);
        assert_eq!(race_steer.forward, 1.0);
        assert!(race_steer.right > 0.0);
        assert_eq!(race_steer.left, 0.0);

        // TaxiShift boards on tick 0 if on foot and drives forward afterward.
        let taxi_foot_t0 = ScriptedAction::TaxiShift.input_for_tick(0, false);
        assert!(taxi_foot_t0.enter_exit_car_pressed);
        assert_eq!(taxi_foot_t0.forward, 0.0);

        let taxi_car_t0 = ScriptedAction::TaxiShift.input_for_tick(0, true);
        assert!(!taxi_car_t0.enter_exit_car_pressed);
        assert_eq!(taxi_car_t0.forward, 1.0);

        let taxi_drive = ScriptedAction::TaxiShift.input_for_tick(40, true);
        assert!(!taxi_drive.enter_exit_car_pressed);
        assert_eq!(taxi_drive.forward, 1.0);
    }

    #[test]
    fn locomotion_showcase_script_parses_and_matches_m29_keyframes() {
        for alias in [
            "locomotion-showcase",
            "locomotion_showcase",
            "anim-showcase",
            "locomotion",
            "Locomotion-Showcase",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::LocomotionShowcase,
                "failed to parse alias '{alias}'"
            );
        }

        // 0..25: idle breathing (default)
        for t in [0, 12, 24] {
            assert_eq!(
                ScriptedAction::LocomotionShowcase.input_for_tick(t, false),
                GameplayInputState::default(),
                "expected idle default at tick {t}"
            );
        }

        // 25..85: walk forward
        for t in [25, 50, 84] {
            let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
            assert_eq!(inp.forward, 1.0);
            assert_eq!(inp.backward, 0.0);
            assert_eq!(inp.right, 0.0);
            assert!(!inp.sprint_or_handbrake);
            assert_eq!(inp.select_weapon_slot, None);
            assert!(!inp.fire_weapon);
        }

        // 85..140: sprint forward
        for t in [85, 110, 139] {
            let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
            assert_eq!(inp.forward, 1.0);
            assert!(inp.sprint_or_handbrake);
            assert_eq!(inp.backward, 0.0);
            assert_eq!(inp.select_weapon_slot, None);
            assert!(!inp.fire_weapon);
        }

        // 140..175: backpedal
        for t in [140, 160, 174] {
            let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
            assert_eq!(inp.backward, 1.0);
            assert_eq!(inp.forward, 0.0);
            assert!(!inp.sprint_or_handbrake);
            assert_eq!(inp.select_weapon_slot, None);
            assert!(!inp.fire_weapon);
        }

        // 175..215: draw Colt 1911 on tick 175, strafe right, fire on 185 & 200
        let t175 = ScriptedAction::LocomotionShowcase.input_for_tick(175, false);
        assert_eq!(t175.select_weapon_slot, Some(1));
        assert_eq!(t175.right, 1.0);
        assert!(!t175.fire_weapon);

        for t in [176, 184, 186, 199, 201, 214] {
            let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
            assert_eq!(inp.right, 1.0);
            assert_eq!(inp.forward, 0.0);
            assert_eq!(inp.select_weapon_slot, None);
            assert!(!inp.fire_weapon, "unexpected Colt shot at tick {t}");
        }
        for t in [185, 200] {
            let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
            assert_eq!(inp.right, 1.0);
            assert_eq!(inp.select_weapon_slot, None);
            assert!(inp.fire_weapon, "expected Colt shot at tick {t}");
        }

        // 215..260: switch to Thompson 1928 on tick 215, walk forward, fire burst on 225, 232, 239
        let t215 = ScriptedAction::LocomotionShowcase.input_for_tick(215, false);
        assert_eq!(t215.select_weapon_slot, Some(2));
        assert_eq!(t215.forward, 1.0);
        assert_eq!(t215.right, 0.0);
        assert!(!t215.fire_weapon);

        for t in [216, 224, 226, 231, 233, 238, 240, 259] {
            let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
            assert_eq!(inp.forward, 1.0);
            assert_eq!(inp.right, 0.0);
            assert_eq!(inp.select_weapon_slot, None);
            assert!(!inp.fire_weapon, "unexpected Thompson shot at tick {t}");
        }
        for t in [225, 232, 239] {
            let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
            assert_eq!(inp.forward, 1.0);
            assert_eq!(inp.select_weapon_slot, None);
            assert!(inp.fire_weapon, "expected Thompson burst shot at tick {t}");
        }

        // Post-sequence (>= 260): idle default
        assert_eq!(
            ScriptedAction::LocomotionShowcase.input_for_tick(260, false),
            GameplayInputState::default()
        );
    }

    #[test]
    fn freeride_taxi_and_combat_showcase_scripts_match_m26_schedule() {
        let taxi_in_car = ScriptedAction::FreerideTaxi.input_for_tick(0, true);
        assert_eq!(taxi_in_car.forward, 1.0);
        assert!(!taxi_in_car.enter_exit_car_pressed);
        let taxi_on_foot = ScriptedAction::FreerideTaxi.input_for_tick(0, false);
        assert!(taxi_on_foot.enter_exit_car_pressed);

        let c0 = ScriptedAction::CombatShowcase.input_for_tick(0, false);
        assert_eq!(c0.select_weapon_slot, Some(1));
        assert!(!c0.fire_weapon);
        assert!(!c0.reload_weapon);

        for t in [4, 24, 44] {
            let shot = ScriptedAction::CombatShowcase.input_for_tick(t, false);
            assert!(shot.fire_weapon, "expected Colt shot at tick {t}");
            assert!(!shot.reload_weapon);
        }
        assert!(
            !ScriptedAction::CombatShowcase
                .input_for_tick(5, false)
                .fire_weapon
        );

        let reload = ScriptedAction::CombatShowcase.input_for_tick(50, false);
        assert!(reload.reload_weapon);
        assert!(!reload.fire_weapon);

        let switch = ScriptedAction::CombatShowcase.input_for_tick(115, false);
        assert_eq!(switch.select_weapon_slot, Some(2));
        assert!(!switch.fire_weapon);

        for t in [120, 126, 132, 138] {
            assert!(
                ScriptedAction::CombatShowcase
                    .input_for_tick(t, false)
                    .fire_weapon,
                "expected Thompson burst shot at tick {t}"
            );
        }
        for t in [119, 121, 125, 141] {
            assert!(
                !ScriptedAction::CombatShowcase
                    .input_for_tick(t, false)
                    .fire_weapon,
                "unexpected shot at tick {t}"
            );
        }
    }

    #[test]
    fn mise01_capture_inputs_do_not_force_script_outcomes() {
        for tick in [0, 10, 15, 20, 25] {
            for seated in [false, true] {
                assert_eq!(
                    ScriptedAction::Mise01Playthrough.input_for_tick(tick, seated),
                    GameplayInputState::default()
                );
            }
        }
    }

    #[test]
    fn pause_menu_key_state_machine_toggles_navigates_wraps_and_dispatches_actions() {
        let mut open = false;
        let mut selected = 2usize;
        let mut pending: Option<PauseMenuAction> = None;
        let mut pause_command = PauseMenuCommand::None;
        let mut input = InteractiveInputTracker::default();

        // Confirm PauseMenuOverlay::czech_default matches the 7-item layout.
        let overlay = PauseMenuOverlay::czech_default(1);
        assert_eq!(overlay.items.len(), PAUSE_MENU_ITEM_COUNT);
        assert_eq!(overlay.items[0], "Pokračovat");
        assert_eq!(overlay.items[1], "Uložit hru");
        assert_eq!(overlay.items[2], "Načíst hru");
        assert_eq!(overlay.items[3], "Nastavení");
        assert_eq!(overlay.items[4], "Restartovat misi");
        assert_eq!(overlay.items[5], "Hlavní menu");
        assert_eq!(overlay.items[6], "Konec");

        // Hold W before pausing to verify pausing clears held movement inputs.
        assert!(!input.on_key(KeyCode::KeyW, ElementState::Pressed, false, false));
        assert_eq!(input.take_tick_input().forward, 1.0);

        // Esc opens pause menu at index 0 and clears movement inputs.
        assert!(handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(open);
        assert_eq!(selected, 0);
        assert_eq!(pending, None);
        assert_eq!(pause_command, PauseMenuCommand::None);
        assert_eq!(input.take_tick_input().forward, 0.0);

        // ArrowUp wraps 0 -> 6 (Konec / QuitApp).
        assert!(handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::ArrowUp,
            ElementState::Pressed,
            false,
            false,
        ));
        assert_eq!(selected, 6);

        // Enter on 6 selects QuitApp.
        assert!(handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        ));
        assert_eq!(pending.take(), Some(PauseMenuAction::QuitApp));
        assert_eq!(pause_command, PauseMenuCommand::None);

        // ArrowDown wraps 6 -> 0..=5 (Hlavní menu).
        for expected in [0, 1, 2, 3, 4, 5] {
            handle_pause_menu_key(
                &mut open,
                &mut selected,
                &mut pending,
                &mut pause_command,
                &mut input,
                KeyCode::ArrowDown,
                ElementState::Pressed,
                false,
                false,
            );
            assert_eq!(selected, expected);
        }
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Space,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(pending.take(), Some(PauseMenuAction::ReturnToMainMenu));
        assert_eq!(pause_command, PauseMenuCommand::None);

        // KeyW decrements 5 -> 4 (Restartovat misi), Enter selects RestartMission.
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::KeyW,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 4);
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(pending.take(), Some(PauseMenuAction::RestartMission));

        // KeyW decrements 4 -> 3 (Nastavení), Enter closes pause menu & requests OpenOptions.
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::KeyW,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 3);
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(!open);
        assert_eq!(pause_command, PauseMenuCommand::OpenOptions);
        pause_command = PauseMenuCommand::None;

        // Re-open with Esc (resets to 0), navigate to 2 (Načíst hru), Enter requests OpenLoadPicker.
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(open);
        assert_eq!(selected, 0);
        for expected in [1, 2] {
            handle_pause_menu_key(
                &mut open,
                &mut selected,
                &mut pending,
                &mut pause_command,
                &mut input,
                KeyCode::ArrowDown,
                ElementState::Pressed,
                false,
                false,
            );
            assert_eq!(selected, expected);
        }
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(open);
        assert_eq!(pause_command, PauseMenuCommand::OpenLoadPicker);
        pause_command = PauseMenuCommand::None;

        // KeyW decrements 2 -> 1 (Uložit hru), Enter requests OpenSavePicker.
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::KeyW,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 1);
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(open);
        assert_eq!(pause_command, PauseMenuCommand::OpenSavePicker);
        pause_command = PauseMenuCommand::None;

        // KeyW decrements 1 -> 0 (Pokračovat), Enter closes menu & emits Resume.
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::KeyW,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 0);
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(!open);
        assert_eq!(pause_command, PauseMenuCommand::None);
        assert_eq!(pending.take(), Some(PauseMenuAction::Resume));

        // Esc opens then Esc again closes & resumes.
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(open);
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(!open);
        assert_eq!(pause_command, PauseMenuCommand::None);
        assert_eq!(pending.take(), Some(PauseMenuAction::Resume));
    }

    #[test]
    fn interactive_input_tracker_distinguishes_edge_triggers_from_held_keys() {
        let mut tracker = InteractiveInputTracker::default();
        assert_eq!(camera_mode_label_for(0), "FOLLOW");
        assert_eq!(camera_mode_label_for(1), "FAR");
        assert_eq!(camera_mode_label_for(2), "HOOD");
        assert_eq!(camera_mode_label_for(3), "FOLLOW");

        // Synthetic presses are ignored; synthetic releases still clear keys.
        assert!(!tracker.on_key(KeyCode::KeyW, ElementState::Pressed, false, true));
        assert_eq!(tracker.take_tick_input().forward, 0.0);

        // Held WASD + Shift + ArrowRight persists across ticks until released.
        assert!(!tracker.on_key(KeyCode::KeyW, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::KeyD, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::ShiftLeft, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::ArrowRight, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::KeyE, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::KeyC, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::F12, ElementState::Pressed, false, false));

        let tick1 = tracker.take_tick_input();
        assert_eq!(tick1.forward, 1.0);
        assert_eq!(tick1.right, 1.0);
        assert!(tick1.sprint_or_handbrake);
        assert!(tick1.look_yaw_delta > 0.0);
        assert!(tick1.enter_exit_car_pressed);
        assert!(tick1.camera_cycle_pressed);
        assert!(tracker.take_screenshot_request());
        assert!(!tracker.take_screenshot_request());

        // OS key repeats must NOT re-trigger edge actions E/C/F12.
        assert!(!tracker.on_key(KeyCode::KeyE, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::KeyC, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::F12, ElementState::Pressed, true, false));
        let tick2 = tracker.take_tick_input();
        assert_eq!(tick2.forward, 1.0);
        assert_eq!(tick2.right, 1.0);
        assert!(tick2.sprint_or_handbrake);
        assert!(!tick2.enter_exit_car_pressed);
        assert!(!tick2.camera_cycle_pressed);
        assert!(!tracker.take_screenshot_request());

        // Releasing KeyE then pressing again fires edge trigger once more.
        assert!(!tracker.on_key(KeyCode::KeyE, ElementState::Released, false, false));
        assert!(!tracker.on_key(KeyCode::KeyE, ElementState::Pressed, false, false));
        assert!(tracker.take_tick_input().enter_exit_car_pressed);

        // Edge-triggered L (headlights), 1/2 (weapons), Q (holster), F (fire), R (reload/retry).
        assert!(!tracker.on_key(KeyCode::KeyL, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::Digit2, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::KeyQ, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::KeyF, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::KeyR, ElementState::Pressed, false, false));
        let edge = tracker.take_tick_input();
        assert!(edge.toggle_headlights);
        assert_eq!(edge.select_weapon_slot, Some(2));
        assert!(edge.toggle_holster);
        assert!(edge.fire_weapon);
        assert!(edge.reload_weapon);
        assert!(edge.retry_game_over);

        // Left mouse button triggers fire_weapon for a single tick; release and right click do not.
        tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
        tracker.on_mouse_button(MouseButton::Left, ElementState::Released);
        assert!(!tracker.take_tick_input().fire_weapon);
        tracker.on_mouse_button(MouseButton::Left, ElementState::Pressed);
        assert!(tracker.take_tick_input().fire_weapon);
        assert!(!tracker.take_tick_input().fire_weapon);

        // Repeat presses of L/1/Q/F/R must not re-fire.
        assert!(!tracker.on_key(KeyCode::KeyL, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::Digit1, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::KeyQ, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::KeyF, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::KeyR, ElementState::Pressed, true, false));
        let after_repeat = tracker.take_tick_input();
        assert!(!after_repeat.toggle_headlights);
        assert_eq!(after_repeat.select_weapon_slot, None);
        assert!(!after_repeat.toggle_holster);
        assert!(!after_repeat.fire_weapon);
        assert!(!after_repeat.reload_weapon);
        assert!(!after_repeat.retry_game_over);

        // Escape press requests exit; repeat Escape does not.
        assert!(!tracker.on_key(KeyCode::Escape, ElementState::Pressed, true, false));
        assert!(tracker.on_key(KeyCode::Escape, ElementState::Pressed, false, false));

        // Focus loss clears held keys and unconsumed edge triggers.
        assert!(!tracker.on_key(KeyCode::KeyH, ElementState::Pressed, false, false));
        assert!(tracker.horn_pressed());
        assert!(!tracker.on_key(KeyCode::KeyH, ElementState::Released, false, false));
        assert!(!tracker.horn_pressed());
        assert!(!tracker.on_key(KeyCode::KeyH, ElementState::Pressed, false, false));
        assert!(tracker.horn_pressed());
        assert!(!tracker.on_key(KeyCode::F12, ElementState::Pressed, false, false));
        tracker.on_focus_lost();
        assert!(!tracker.horn_pressed());
        let after_blur = tracker.take_tick_input();
        assert_eq!(after_blur.forward, 0.0);
        assert_eq!(after_blur.right, 0.0);
        assert!(!after_blur.sprint_or_handbrake);
        assert!(!tracker.take_screenshot_request());
    }

    #[test]
    fn stereo_frames_for_ms_tracks_exact_44100hz_without_drift() {
        let mut rem = 0u64;
        let mut total_frames = 0usize;
        // 62 * 16 ms + 8 ms = 1000 ms => exact 44,100 frames.
        for _ in 0..62 {
            total_frames += stereo_frames_for_ms(INTERACTIVE_AUDIO_SAMPLE_RATE, 16, &mut rem);
        }
        total_frames += stereo_frames_for_ms(INTERACTIVE_AUDIO_SAMPLE_RATE, 8, &mut rem);
        assert_eq!(total_frames, INTERACTIVE_AUDIO_SAMPLE_RATE as usize);
        assert_eq!(rem, 0);
        assert_eq!(stereo_frames_for_ms(0, 16, &mut rem), 0);
        assert_eq!(stereo_frames_for_ms(44_100, 0, &mut rem), 0);
    }

    #[test]
    fn select_gameplay_sound_paths_classifies_czech_and_english_wavs() {
        let catalog = vec![
            "sounds/music_theme.ogg".to_string(),
            "sounds/motor_taxi.wav".to_string(),
            "sounds/smyk_asphalt.wav".to_string(),
            "sounds/klakson01.wav".to_string(),
            "sounds/razeni.wav".to_string(),
            "sounds/krok_beton.wav".to_string(),
            "sounds/ambient_wind.wav".to_string(),
        ];
        let selected = lhr_engine::session_vehicle_audio_bridge::select_authentic_gameplay_sound_paths_from_catalog(&catalog);
        assert_eq!(selected.engine.as_deref(), Some("sounds/motor_taxi.wav"));
        assert_eq!(selected.skid.as_deref(), Some("sounds/smyk_asphalt.wav"));
        assert_eq!(selected.horn.as_deref(), Some("sounds/klakson01.wav"));
        assert_eq!(selected.gear_shift.as_deref(), Some("sounds/razeni.wav"));
        assert_eq!(selected.footstep.as_deref(), Some("sounds/krok_beton.wav"));
    }

    #[test]
    fn attach_installation_gameplay_sounds_loads_mixes_and_releases_with_zero_leaks() {
        let make_pcm_wav = |sample_rate: u32, freq_hz: f32, frames: usize| -> Vec<u8> {
            let data_len = (frames * 2) as u32;
            let riff_len = 36 + data_len;
            let mut wav = Vec::with_capacity((44 + data_len) as usize);
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&riff_len.to_le_bytes());
            wav.extend_from_slice(b"WAVE");
            wav.extend_from_slice(b"fmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
            wav.extend_from_slice(&1u16.to_le_bytes()); // mono
            wav.extend_from_slice(&sample_rate.to_le_bytes());
            wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&data_len.to_le_bytes());
            for i in 0..frames {
                let t = i as f32 / sample_rate as f32;
                let s = ((t * freq_hz * std::f32::consts::TAU).sin() * 12_000.0) as i16;
                wav.extend_from_slice(&s.to_le_bytes());
            }
            wav
        };

        let root =
            std::env::temp_dir().join(format!("lhr-live-host-audio-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Sounds")).unwrap();
        std::fs::write(
            root.join("Sounds/motor_bolt.wav"),
            make_pcm_wav(22_050, 110.0, 2205),
        )
        .unwrap();
        std::fs::write(
            root.join("Sounds/klakson_bolt.wav"),
            make_pcm_wav(22_050, 440.0, 2205),
        )
        .unwrap();
        // Also place a corrupt/non-PCM wav to verify graceful skipping.
        std::fs::write(root.join("Sounds/skid_bad.wav"), b"NOT_A_WAV").unwrap();

        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&root).unwrap(),
            Pc24PrecisionState::new(false),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();
        let attached = attach_installation_gameplay_sounds(&session, &installation, &mut bridge);
        assert_eq!(attached, 2);
        assert!(bridge.has_slot(GameplayAudioSlot::Engine));
        assert!(bridge.has_slot(GameplayAudioSlot::Horn));
        assert!(!bridge.has_slot(GameplayAudioSlot::Skid));
        assert_eq!(bridge.owned_sound_count(), 2);

        let mut pcm = vec![0.0_f32; 705 * 2];
        session
            .audio()
            .mix_stereo(INTERACTIVE_AUDIO_SAMPLE_RATE, &mut pcm)
            .unwrap();
        assert_eq!(session.audio().mixed_frames().unwrap(), 705);

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(bridge.owned_sound_count(), 0);
        assert_eq!(session.audio().live_sound_count().unwrap(), 0);
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn retry_reuses_the_saved_garage_with_the_profiles_final_unlocks() {
        let root = std::env::temp_dir().join(format!("lhr-profile-retry-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let fresh = || {
            MissionLoadSession::new(
                lhr_assets::Installation::open(&root).unwrap(),
                Pc24PrecisionState::new(false),
            )
            .unwrap()
        };
        let mut arrival = CampaignArrival::default();
        arrival.garage.cars[7] = 4;
        arrival.garage.shown_cars[12] = 6;
        arrival.garage.steal_cars = 0x80;
        arrival.garage.set_profile(FreerideProfile::NEW_PROFILE);
        let mut outgoing = fresh();
        CampaignArrival::stage(Some(&arrival), None, &mut outgoing, "story").unwrap();
        outgoing
            .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
            .unwrap();
        outgoing.save_game_new_game_for_new_mission().unwrap();
        assert_eq!(outgoing.garage_roster(), arrival.garage);

        // A failed mission can unlock a race car during GarageGameDone.
        // Its new campaign slots and theft permissions must stay behind.
        let profile = ProfileProgress::open(&root, 1, "Driver").unwrap();
        let mut changed = outgoing.garage_roster();
        changed.cars[9] = 7;
        changed.steal_cars |= 8;
        changed.freeride_enabled = 3;
        changed.freeride_cars = 1 << 20;
        changed.race_cars = 0x11;
        outgoing.restore_garage_roster(changed);
        assert_eq!(
            teardown_session(&mut outgoing).unwrap(),
            MissionOwnedCounts::default()
        );
        profile.finish(outgoing.garage_roster().profile()).unwrap();

        let incoming = ProfileProgress::open(&root, 1, "Driver").unwrap().unlocks();
        assert_eq!(incoming, changed.profile());
        for retry in [Some(&arrival), None] {
            let mut session = fresh();
            CampaignArrival::stage(retry, Some(incoming), &mut session, "story").unwrap();
            session
                .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
                .unwrap();
            session.save_game_new_game_for_new_mission().unwrap();
            let mut expected = retry.map(|a| a.garage).unwrap_or_default();
            expected.set_profile(incoming);
            assert_eq!(session.garage_roster(), expected);
            assert_eq!(
                teardown_session(&mut session).unwrap(),
                MissionOwnedCounts::default()
            );
        }
        let other = ProfileProgress::open(&root, 4, "Other").unwrap();
        assert_eq!(other.unlocks(), FreerideProfile::NEW_PROFILE);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn teardown_live_resources_verifies_zero_leaks_across_sequential_sessions() {
        let make_pcm_wav = |sample_rate: u32, freq_hz: f32, frames: usize| -> Vec<u8> {
            let data_len = (frames * 2) as u32;
            let riff_len = 36 + data_len;
            let mut wav = Vec::with_capacity((44 + data_len) as usize);
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&riff_len.to_le_bytes());
            wav.extend_from_slice(b"WAVE");
            wav.extend_from_slice(b"fmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&sample_rate.to_le_bytes());
            wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&data_len.to_le_bytes());
            for i in 0..frames {
                let t = i as f32 / sample_rate as f32;
                let s = ((t * freq_hz * std::f32::consts::TAU).sin() * 10_000.0) as i16;
                wav.extend_from_slice(&s.to_le_bytes());
            }
            wav
        };

        let root = std::env::temp_dir().join(format!(
            "lhr-live-host-sequential-teardown-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Sounds")).unwrap();
        std::fs::write(
            root.join("Sounds/motor_taxi.wav"),
            make_pcm_wav(22_050, 120.0, 2205),
        )
        .unwrap();

        for mission_tag in ["MISE01", "freeride"] {
            let installation = lhr_assets::Installation::open(&root).unwrap();
            let mut session = MissionLoadSession::new(
                lhr_assets::Installation::open(&root).unwrap(),
                Pc24PrecisionState::new(false),
            )
            .unwrap();
            let mut bridge = GameplayAudioBridge::default();
            let attached =
                attach_installation_gameplay_sounds(&session, &installation, &mut bridge);
            assert_eq!(attached, 1, "expected 1 sound attached for {mission_tag}");
            let mut audio_output = None;
            let counts = teardown_live_resources(&mut session, &mut bridge, &mut audio_output)
                .expect("sequential live teardown must succeed with zero leaks");
            assert_eq!(counts, MissionOwnedCounts::default());
            assert_eq!(bridge.owned_sound_count(), 0);
            assert_eq!(session.audio().live_sound_count().unwrap(), 0);
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn config_validation_rejects_bad_missions_viewports_and_paths() {
        let valid_capture = ScriptedCaptureConfig::new(
            PathBuf::from("/synthetic-installation"),
            "MISE01",
            ScriptedAction::WalkForward,
            30,
            PathBuf::from("out.png"),
        );
        assert!(valid_capture.validate().is_ok());

        let mut bad_mission = valid_capture.clone();
        bad_mission.mission = "../escape".into();
        assert!(bad_mission.validate().is_err());

        let mut bad_viewport = valid_capture.clone();
        bad_viewport.viewport = [0, 768];
        assert!(bad_viewport.validate().is_err());

        let mut bad_dir = valid_capture.clone();
        bad_dir.model_directories.push("bad\0dir".into());
        assert!(bad_dir.validate().is_err());

        let mut bad_extra = valid_capture.clone();
        bad_extra
            .extra_captures
            .push((31, PathBuf::from("mid.png")));
        assert!(bad_extra.validate().is_err());

        let mut valid_extra = valid_capture;
        valid_extra
            .extra_captures
            .push((15, PathBuf::from("mid.png")));
        assert!(valid_extra.validate().is_ok());

        let valid_window =
            InteractiveGameplayConfig::new(PathBuf::from("/synthetic-installation"), "freeride");
        assert!(valid_window.validate().is_ok());

        let mut bad_window = valid_window;
        bad_window.root = PathBuf::new();
        assert!(bad_window.validate().is_err());
    }

    #[test]
    fn default_freeride_selection_matches_canonical_values() {
        let state = default_freeride_selection();
        assert_eq!(state.car, 1);
        assert_eq!(state.flags, 0);
        assert_eq!(state.location, 1);
        assert_eq!(state.traffic_density, 1.0);
        assert_eq!(state.pedestrian_density, 1.0);
        assert_eq!(state.police_density, 1.0);
    }

    #[test]
    fn estimate_rpm_norm_is_bounded_and_zero_on_foot() {
        assert_eq!(estimate_rpm_norm(false, 50.0, 2), 0.0);
        assert_eq!(estimate_rpm_norm(true, f32::NAN, 1), 0.0);
        let idle = estimate_rpm_norm(true, 0.0, 1);
        assert!((idle - 0.15).abs() < 1e-6);
        let redline = estimate_rpm_norm(true, 250.0, 4);
        assert!((redline - 1.0).abs() < 1e-6);
    }

    #[test]
    fn mesh_replacement_ranges_handle_stable_growing_and_shrinking_scenes() {
        let make_mesh = |tag: u8| Mesh {
            vertices: vec![
                Vertex {
                    position: [0.0, 0.0, 0.0],
                    uv: [0.0, 0.0],
                },
                Vertex {
                    position: [1.0, 0.0, 0.0],
                    uv: [1.0, 0.0],
                },
                Vertex {
                    position: [0.0, 1.0, 0.0],
                    uv: [0.0, 1.0],
                },
            ],
            indices: vec![0, 1, 2],
            texture: Some(Arc::new(lhr_render::Texture {
                width: 1,
                height: 1,
                rgba: vec![tag, 0, 0, 255],
                repeat: [false, false],
            })),
            material: RenderMaterial::Legacy,
        };
        let a = vec![make_mesh(1), make_mesh(2), make_mesh(3)];
        let same = vec![make_mesh(1), make_mesh(2), make_mesh(3)];
        assert_eq!(mesh_replacement_ranges(&a, &same), (3..3, 3..3));

        let grown = vec![make_mesh(1), make_mesh(9), make_mesh(8), make_mesh(3)];
        assert_eq!(mesh_replacement_ranges(&a, &grown), (1..2, 1..3));

        let shrunk = vec![make_mesh(1), make_mesh(3)];
        assert_eq!(mesh_replacement_ranges(&grown, &shrunk), (1..3, 1..1));
    }

    #[test]
    fn hud_overlay_slot_action_preserves_trailing_slot_across_scene_changes_and_resizes() {
        // Initial install appends at exact scene mesh count.
        assert_eq!(
            hud_overlay_slot_action(423, None, [1280, 720]),
            HudOverlaySlotAction::Insert(423)
        );
        // Steady viewport size updates the trailing HUD texture in-place even as
        // scene mesh counts grow/shrink from city streaming or visibility changes.
        assert_eq!(
            hud_overlay_slot_action(450, Some([1280, 720]), [1280, 720]),
            HudOverlaySlotAction::UpdateInPlace(450)
        );
        assert_eq!(
            hud_overlay_slot_action(310, Some([1280, 720]), [1280, 720]),
            HudOverlaySlotAction::UpdateInPlace(310)
        );
        // Window resize replaces only the single trailing HUD slot.
        assert_eq!(
            hud_overlay_slot_action(310, Some([1280, 720]), [1920, 1080]),
            HudOverlaySlotAction::ReplaceOnResize(310)
        );
    }

    #[test]
    fn mesh_lighting_and_normal_fingerprints_distinguish_mutations() {
        let base_normals = vec![[0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
        let rotated_normals = vec![[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]];
        assert_eq!(
            mesh_normals_fingerprint(&base_normals),
            mesh_normals_fingerprint(&base_normals)
        );
        assert_ne!(
            mesh_normals_fingerprint(&base_normals),
            mesh_normals_fingerprint(&rotated_normals)
        );

        let base_lighting = MeshLighting {
            uv2: vec![[0.25, 0.5], [0.75, 0.25]],
            colors: vec![[1.0, 0.9, 0.8, 1.0], [0.5, 0.5, 0.5, 1.0]],
            atlas: None,
            mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
        };
        let mut changed_color = MeshLighting {
            uv2: base_lighting.uv2.clone(),
            colors: base_lighting.colors.clone(),
            atlas: None,
            mode: base_lighting.mode,
        };
        changed_color.colors[0][0] = 0.75;
        assert_eq!(
            mesh_lighting_fingerprint(&base_lighting),
            mesh_lighting_fingerprint(&base_lighting)
        );
        assert_ne!(
            mesh_lighting_fingerprint(&base_lighting),
            mesh_lighting_fingerprint(&changed_color)
        );
    }

    #[test]
    fn validate_mission_name_allows_internal_spaces_and_rejects_unsafe_names() {
        for valid in [
            "MISE01",
            "mise02-saliery",
            "fmv konec",
            "fmv intermezzo05",
            "mission_02",
        ] {
            assert!(
                validate_mission_name(valid).is_ok(),
                "expected valid mission name: {valid:?}"
            );
        }
        for invalid in [
            "",
            " ",
            " bad",
            "bad ",
            "../bad",
            "..",
            "a/b",
            "a\\b",
            "a\tb",
            "a\nb",
            "a\0b",
            "mise02-č",
        ] {
            assert!(
                validate_mission_name(invalid).is_err(),
                "expected invalid mission name: {invalid:?}"
            );
        }
    }

    #[test]
    fn is_menu_or_cutscene_mission_matches_menu_intro_intermezzo_and_fmv() {
        for matched in [
            "00menu",
            "00MENU",
            " 00Menu ",
            "intro",
            "INTRO",
            "intermezzo",
            "intermezzo01",
            "Intermezzo_05",
            "fmv",
            "fmv konec",
            "FMV_intermezzo02",
        ] {
            assert!(
                is_menu_or_cutscene_mission(matched),
                "expected menu/cutscene match for {matched:?}"
            );
        }
        for gameplay in [
            "",
            "MISE01",
            "mise02-saliery",
            "freeride",
            "extreme",
            "tutorial",
            "00menu_extra",
            "intro_city",
        ] {
            assert!(
                !is_menu_or_cutscene_mission(gameplay),
                "expected gameplay mission (not menu/cutscene) for {gameplay:?}"
            );
        }
    }

    #[test]
    fn scene_camera_pose_extraction_and_interior_room_fallback_stay_inside_room() {
        // Row-major SMatrix: row 1 = up, row 2 = forward, row 3 = eye.
        let mat: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0, // row 0 (right)
            0.0, 1.0, 0.0, 0.0, // row 1 (up)
            0.0, 0.0, 1.0, 0.0, // row 2 (forward)
            2.5, 1.6, -3.0, 1.0, // row 3 (eye)
        ];
        let pose = extract_pose_from_matrix(mat, "intro_pos".into(), 0.87, 0.1, 300.0)
            .expect("valid matrix should produce scene camera pose");
        assert_eq!(pose.frame_name, "intro_pos");
        assert_eq!(pose.eye_pc, [2.5, 1.6, -3.0]);
        assert_eq!(pose.forward_pc, [0.0, 0.0, 1.0]);
        assert_eq!(pose.up_pc, [0.0, 1.0, 0.0]);

        // Room static mesh spanning [-4..4, 0..3.2, -5..5] in GPU space.
        let room_mesh = Mesh {
            vertices: vec![
                Vertex {
                    position: [-4.0, 0.0, -5.0],
                    uv: [0.0, 0.0],
                },
                Vertex {
                    position: [4.0, 3.2, 5.0],
                    uv: [1.0, 1.0],
                },
                Vertex {
                    position: [0.0, 0.0, 0.0],
                    uv: [0.5, 0.5],
                },
            ],
            indices: vec![0, 1, 2],
            texture: None,
            material: RenderMaterial::Legacy,
        };
        let meshes = [room_mesh];
        assert!(pose_eye_is_near_room_bounds(&pose, &meshes, &[0]));

        // A camera floating outside at [10, 5, 10] must be rejected by room bounds.
        let outside_pose = SceneCameraPose {
            frame_name: "outside".into(),
            eye_pc: [10.0, 5.0, 10.0],
            forward_pc: [0.0, 0.0, -1.0],
            up_pc: [0.0, 1.0, 0.0],
            vertical_fov_radians: 0.87,
            near: 0.1,
            far: 300.0,
        };
        assert!(!pose_eye_is_near_room_bounds(&outside_pose, &meshes, &[0]));

        // Interior room fallback must place the eye strictly inside the room AABB.
        let fallback =
            compute_interior_room_camera(&meshes, &[0]).expect("room bounds fallback pose");
        let eye_gpu = [fallback.eye_pc[0], fallback.eye_pc[1], -fallback.eye_pc[2]];
        assert!(eye_gpu[0] > -4.0 && eye_gpu[0] < 4.0);
        assert!(eye_gpu[1] > 0.0 && eye_gpu[1] < 3.2);
        assert!(eye_gpu[2] > -5.0 && eye_gpu[2] < 5.0);
    }

    #[test]
    #[ignore = "requires a DX12/Vulkan GPU adapter; run with --ignored"]
    fn gpu_hud_overlay_and_visual_environment_survive_scene_growth_shrink_and_resize() {
        use lhr_render::{SceneRenderFrame, SceneRenderPass};
        use session_visual_environment::{
            build_lab_environment, ExtractedFogLight, ExtractedSceneAtmosphere,
        };

        let make_tri = |x: f32, rgb: [u8; 3]| Mesh {
            vertices: vec![
                Vertex {
                    position: [x, -0.2, 0.5],
                    uv: [0.0, 0.0],
                },
                Vertex {
                    position: [x + 0.2, -0.2, 0.5],
                    uv: [1.0, 0.0],
                },
                Vertex {
                    position: [x, 0.2, 0.5],
                    uv: [0.0, 1.0],
                },
            ],
            indices: vec![0, 1, 2],
            texture: Some(Arc::new(lhr_render::Texture {
                width: 1,
                height: 1,
                rgba: vec![rgb[0], rgb[1], rgb[2], 255],
                repeat: [false; 2],
            })),
            material: RenderMaterial::Legacy,
        };

        let instance = lhr_render::instance();
        let mut renderer = pollster::block_on(Renderer::new(
            &instance,
            None,
            &Scene { meshes: Vec::new() },
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .expect("GPU renderer");

        let (day_env, _, _, _) = build_lab_environment(
            &ExtractedSceneAtmosphere {
                fog_light: Some(ExtractedFogLight {
                    light_type: 5,
                    color: [0.333, 0.376, 0.400],
                    near_frac: 0.30,
                    far_frac: 1.00,
                }),
                ambient_color: Some([0.4693, 0.5512, 0.6981]),
                camera_far: 280.0,
                ..ExtractedSceneAtmosphere::default()
            },
            "freeride",
        );
        renderer
            .set_lab_environment(day_env, [0.0, 0.0, 0.0], 0.0)
            .unwrap();

        let telemetry = LiveHudTelemetry {
            health: 100,
            max_health: 100,
            in_car: true,
            speed_kmh: 64.0,
            speedometer_mph: true,
            car_gear: 3,
            car_rpm_norm: 0.6,
            player_pos: [0.0; 3],
            player_yaw_rad: 0.0,
            radar_cars: vec![[10.0, 20.0]],
            traffic_blips: Vec::new(),
            subtitle_text: None,
            objective_text: None,
            mission_label: "FREERIDE".into(),
            camera_mode_label: "FOLLOW",
            fps_or_tick: 1,
            ..LiveHudTelemetry::default()
        };

        let mut sync = SceneGpuSync::default();

        // Frame 1: 2 meshes + initial HUD insert at 128x128.
        sync.sync(
            &mut renderer,
            vec![make_tri(-0.8, [200, 40, 40]), make_tri(0.6, [40, 200, 40])],
            &[None, None],
            &[None, None],
            &[(0.0, [1.0; 3]); 2],
        )
        .unwrap();
        sync.sync_hud_overlay(&mut renderer, [128, 128], &telemetry, None)
            .unwrap();
        assert_eq!(sync.hud_overlay_viewport, Some([128, 128]));

        // Frame 2: scene grows to 3 meshes, HUD updates in-place via update_texture.
        sync.sync(
            &mut renderer,
            vec![
                make_tri(-0.8, [200, 40, 40]),
                make_tri(0.0, [40, 40, 200]),
                make_tri(0.6, [40, 200, 40]),
            ],
            &[None, None, None],
            &[None, None, None],
            &[(0.0, [1.0; 3]); 3],
        )
        .unwrap();
        sync.sync_hud_overlay(&mut renderer, [128, 128], &telemetry, None)
            .unwrap();

        // Frame 3: scene shrinks to 1 mesh + viewport resizes to 160x120.
        sync.sync(
            &mut renderer,
            vec![make_tri(-0.8, [200, 40, 40])],
            &[None],
            &[None],
            &[(0.0, [1.0; 3]); 1],
        )
        .unwrap();
        sync.sync_hud_overlay(&mut renderer, [160, 120], &telemetry, None)
            .unwrap();
        assert_eq!(sync.hud_overlay_viewport, Some([160, 120]));

        let frame = SceneRenderFrame {
            viewport: [0, 0, 160, 120],
            initial_cull: None,
            backdrop: SceneRenderPass {
                view_projection: glam::Mat4::IDENTITY,
                draws: vec![],
            },
            main: SceneRenderPass {
                view_projection: glam::Mat4::IDENTITY,
                draws: vec![0],
            },
            near: SceneRenderPass {
                view_projection: glam::Mat4::IDENTITY,
                draws: vec![],
            },
        };
        let out_path =
            std::env::temp_dir().join(format!("lhr-gpu-hud-env-test-{}.png", std::process::id()));
        renderer
            .capture_scene_frame_with_overlay(160, 120, &frame, [160.0, 120.0], &out_path)
            .unwrap();
        let bytes = std::fs::read(&out_path).unwrap();
        let _ = std::fs::remove_file(&out_path);
        let (w, h, rgba) = lhr_engine::session_hud_overlay::decode_png_to_rgba8(&bytes).unwrap();
        assert_eq!((w, h), (160, 120));
        // Top-right empty sky pixel must match the authentic Lost Heaven daytime sky, not black!
        let sky_px = &rgba[(8 * 160 + 150) * 4..(8 * 160 + 150) * 4 + 4];
        assert!(
            sky_px[2] > 130 && sky_px[2] > sky_px[0],
            "expected daytime sky blue, got {sky_px:?}"
        );
        // Bottom-left health card region must differ from bare sky due to live GPU HUD overlay.
        let hud_region_differs = (90..118).any(|y| {
            (4..70).any(|x| {
                let px = &rgba[(y * 160 + x) * 4..(y * 160 + x) * 4 + 4];
                px[0].abs_diff(sky_px[0]) > 20
                    || px[1].abs_diff(sky_px[1]) > 20
                    || px[2].abs_diff(sky_px[2]) > 20
            })
        });
        assert!(
            hud_region_differs,
            "expected GPU HUD overlay pixels in bottom-left"
        );
    }

    #[test]
    fn f5_speed_limiter_key_and_night_mission_classification() {
        let mut tracker = InteractiveInputTracker::default();

        // Pressing F5 triggers a single-tick speed limiter toggle.
        assert!(!tracker.on_key(KeyCode::F5, ElementState::Pressed, false, false));
        let tick1 = tracker.take_tick_input();
        assert!(tick1.toggle_speed_limiter);

        // Next tick does not re-trigger without a new press.
        let tick2 = tracker.take_tick_input();
        assert!(!tick2.toggle_speed_limiter);

        // Key repeat and synthetic presses must not trigger the speed limiter.
        assert!(!tracker.on_key(KeyCode::F5, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::F5, ElementState::Pressed, false, true));
        assert!(!tracker.take_tick_input().toggle_speed_limiter);

        // Focus loss clears an unconsumed F5 trigger.
        assert!(!tracker.on_key(KeyCode::F5, ElementState::Pressed, false, false));
        tracker.on_focus_lost();
        assert!(!tracker.take_tick_input().toggle_speed_limiter);

        // Night mission helper covers MISE01, freeridenoc, freekrajinanoc, and any *noc* name.
        assert!(is_night_mission("MISE01"));
        assert!(is_night_mission("mise01"));
        assert!(is_night_mission("freeridenoc"));
        assert!(is_night_mission("freekrajinanoc"));
        assert!(is_night_mission("custom_noc_scene"));
        assert!(!is_night_mission("freeride"));
        assert!(!is_night_mission("freekrajina"));
        assert!(!is_night_mission("mise02-ulicka"));

        // ScriptedCaptureConfig validates audio_out_path.
        let mut cfg = ScriptedCaptureConfig::new(
            PathBuf::from("game"),
            "MISE01",
            ScriptedAction::Idle,
            10,
            PathBuf::from("out.png"),
        );
        cfg.audio_out_path = Some(PathBuf::from("out.wav"));
        assert!(cfg.validate().is_ok());
        cfg.audio_out_path = Some(PathBuf::new());
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn full_map_toggle_with_tab_m_and_esc_closes_map_before_pause_menu() {
        let mut full_map_open = false;
        let mut pause_menu_open = false;
        let mut pause_selected = 0usize;
        let mut pending_pause_action: Option<PauseMenuAction> = None;
        let mut input = InteractiveInputTracker::default();

        // Tab opens full-screen city map.
        assert!(handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::Tab,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(full_map_open);
        assert!(!pause_menu_open);

        // Key repeat, synthetic press, and key release do not toggle map.
        assert!(!handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::Tab,
            ElementState::Pressed,
            true,
            false,
        ));
        assert!(!handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::KeyM,
            ElementState::Pressed,
            false,
            true,
        ));
        assert!(!handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::Tab,
            ElementState::Released,
            false,
            false,
        ));
        assert!(full_map_open);

        // M toggles map closed, then opens it again.
        assert!(handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::KeyM,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(!full_map_open);
        assert!(handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::KeyM,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(full_map_open);

        // First Esc closes the full-screen map instead of opening the Pause Menu.
        assert!(handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(!full_map_open);
        assert!(!pause_menu_open);

        // Second Esc is not consumed by map handler and opens the Pause Menu.
        assert!(!handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            false,
        ));
        let mut pause_command = PauseMenuCommand::None;
        assert!(handle_pause_menu_key(
            &mut pause_menu_open,
            &mut pause_selected,
            &mut pending_pause_action,
            &mut pause_command,
            &mut input,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(pause_menu_open);
        assert!(!full_map_open);

        // While Pause Menu is open, Tab and M must not open the city map.
        assert!(!handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::Tab,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(!handle_full_map_key(
            &mut full_map_open,
            pause_menu_open,
            KeyCode::KeyM,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(!full_map_open);
    }

    #[test]
    fn cutscene_letterbox_telemetry_and_saved_profile_restore_work_as_expected() {
        // 00menu stays HUD-free (cutscene.active == false), while intro/intermezzo/fmv are active.
        assert!(!CutsceneTimelineState::for_scene("00menu").active);
        assert!(!CutsceneTimelineState::for_scene("MISE01").active);

        let mut cutscene = CutsceneTimelineState::for_scene("intro");
        assert!(cutscene.active);
        let initial_hud = build_cutscene_hud_telemetry(&cutscene, None);
        assert!(initial_hud.cutscene_letterbox);
        assert!(initial_hud.pause_menu.is_none());
        let first_subtitle = initial_hud
            .subtitle_text
            .clone()
            .expect("intro should have an initial Czech subtitle");
        assert!(first_subtitle.contains("Lost Heaven"));

        // Advance cutscene timeline and verify subtitle beat advances and pause overlay passes through.
        for _ in 0..350 {
            cutscene.tick(FIXED_TICK_MS);
        }
        let paused_hud =
            build_cutscene_hud_telemetry(&cutscene, Some(PauseMenuOverlay::czech_default(1)));
        assert!(paused_hud.cutscene_letterbox);
        let later_subtitle = paused_hud
            .subtitle_text
            .clone()
            .expect("intro should still have a Czech subtitle after advancing");
        assert_ne!(later_subtitle, first_subtitle);
        let pause = paused_hud
            .pause_menu
            .expect("pause overlay should be preserved in cutscene telemetry");
        assert_eq!(pause.items.len(), PAUSE_MENU_ITEM_COUNT);
        assert_eq!(pause.items[1], "Uložit hru");

        // Verify apply_saved_profile_to_session restores combat + economy + Czech toast.
        let root = std::env::temp_dir().join(format!(
            "lhr-live-host-save-restore-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();

        let profile = GameSaveProfile {
            version: SAVE_PROFILE_VERSION,
            slot: 1,
            mission_name: "freeride".to_string(),
            player_pos: [12.0, 1.5, -24.0],
            player_yaw: 0.75,
            player_health: 64,
            car_health: 78.5,
            cash_usd: 1450,
            fares_completed: 7,
            completed_missions: vec!["MISE01".to_string()],
            garage_cars: Vec::new(),
            unlocked_weapons_mask: 0,
        };
        let mut taxi = profile.clone();
        taxi.mission_name = "mise02a-taxi".into();
        let before = session.gameplay_tick_state().clone();
        assert!(apply_saved_profile_to_session(&mut session, &taxi).is_err());
        assert_eq!(session.gameplay_tick_state(), &before);
        apply_saved_profile_to_session(&mut session, &profile).unwrap();

        let state = session.gameplay_tick_state();
        assert!((state.player_yaw - 0.75).abs() < 1e-5);
        assert_eq!(state.combat.player_health, 64);
        assert!((state.combat.car_health - 78.5).abs() < 1e-5);
        assert_eq!(state.freeride_economy.cash_usd, 1450);
        assert_eq!(state.freeride_economy.fares_completed, 7);
        assert_eq!(state.combat.active_toast(), Some("Hra načtena (Slot 1)"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn options_menu_key_state_machine_toggles_navigates_adjusts_and_closes() {
        let mut open = false;
        let mut selected = 3usize;
        let mut options = GameOptions::default();
        let mut input = InteractiveInputTracker::default();

        // Hold W before opening options to verify opening clears held gameplay keys.
        assert!(!input.on_key(KeyCode::KeyW, ElementState::Pressed, false, false));
        assert_eq!(input.take_tick_input().forward, 1.0);

        // Repeat and synthetic KeyO presses do not open the menu.
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::KeyO,
                ElementState::Pressed,
                true,
                false,
            ),
            OptionsMenuKeyResult::default()
        );
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::KeyO,
                ElementState::Pressed,
                false,
                true,
            ),
            OptionsMenuKeyResult::default()
        );
        assert!(!open);

        // Pressing KeyO opens the options submenu at index 0 and clears movement input.
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::KeyO,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: false,
            }
        );
        assert!(open);
        assert_eq!(selected, 0);
        assert_eq!(input.take_tick_input().forward, 0.0);

        // ArrowRight increments music_volume (row 0); ArrowLeft decrements it back.
        let initial_music = options.music_volume;
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::ArrowRight,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        );
        assert!(options.music_volume > initial_music);
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::ArrowLeft,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        );
        assert!((options.music_volume - initial_music).abs() < 1e-6);

        // ArrowUp wraps 0 -> 17 ("Zpět"); ArrowDown wraps 17 -> 0 -> 1 -> 2 (speedometer_mph).
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::ArrowUp,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: false,
            }
        );
        assert_eq!(selected, 17);
        for expected in [0, 1, 2] {
            let res = handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::ArrowDown,
                ElementState::Pressed,
                false,
                false,
            );
            assert!(res.consumed && !res.changed_or_closed);
            assert_eq!(selected, expected);
        }

        // Enter on row 2 toggles speedometer_mph without closing the menu.
        assert!(!options.speedometer_mph);
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::Enter,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        );
        assert!(options.speedometer_mph);
        assert!(open);

        // WASD navigation (KeyS/KeyW/KeyD/KeyA) works identically to Arrow keys.
        for expected in [3, 4, 5, 6, 7, 8, 9, 10, 11] {
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::KeyS,
                ElementState::Pressed,
                false,
                false,
            );
            assert_eq!(selected, expected);
        }
        // Row 11 = sun_shadows, row 12 = planar_reflections; toggle via KeyD / KeyA.
        let initial_shadows = options.sun_shadows;
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::KeyD,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        );
        assert_eq!(options.sun_shadows, !initial_shadows);
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::KeyS,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 12);
        let initial_reflections = options.planar_reflections;
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::KeyA,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(options.planar_reflections, !initial_reflections);

        // Advance through rows 13..=16 (display_mode, resolution_preset, vsync, key_bindings).
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 13);
        let initial_display_mode = options.display_mode;
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::ArrowRight,
            ElementState::Pressed,
            false,
            false,
        );
        assert_ne!(options.display_mode, initial_display_mode);

        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 14);
        let initial_res = options.resolution_preset;
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::ArrowRight,
            ElementState::Pressed,
            false,
            false,
        );
        assert_ne!(options.resolution_preset, initial_res);

        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 15);
        let initial_vsync = options.vsync;
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(options.vsync, !initial_vsync);

        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 16);
        let initial_preset = options.key_bindings.preset_label();
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::ArrowRight,
            ElementState::Pressed,
            false,
            false,
        );
        assert_ne!(options.key_bindings.preset_label(), initial_preset);

        // Navigate to row 17 ("Zpět") and press Enter to close.
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 17);
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::Enter,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        );
        assert!(!open);

        // Re-open with KeyO, verify KeyW wraps 0 -> 17, and close with Escape.
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::KeyO,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(open);
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::KeyW,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, 17);
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::Escape,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        );
        assert!(!open);

        // Re-open with KeyO and toggle closed with KeyO.
        handle_options_menu_key(
            &mut open,
            &mut selected,
            &mut options,
            &mut input,
            KeyCode::KeyO,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(open);
        assert_eq!(
            handle_options_menu_key(
                &mut open,
                &mut selected,
                &mut options,
                &mut input,
                KeyCode::KeyO,
                ElementState::Pressed,
                false,
                false,
            ),
            OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            }
        );
        assert!(!open);

        // Verify overlay construction shape matches Czech Options specification.
        let overlay = PauseMenuOverlay {
            title: "NASTAVENÍ".into(),
            items: options.menu_items(),
            selected_index: selected,
            footer_hint: "Šipky / WASD: Výběr / Změnit  |  Enter: Potvrdit  |  Esc: Zpět".into(),
        };
        assert_eq!(overlay.title, "NASTAVENÍ");
        assert_eq!(overlay.items.len(), options.menu_items().len());
        assert_eq!(overlay.items.len(), 18);
        assert_eq!(overlay.items[2], "Jednotky rychlosti: MPH");
        assert_eq!(overlay.items[17], "Zpět");
    }

    #[test]
    fn planar_reflection_option_gates_water_and_mission_reflections() {
        let mut opts = GameOptions {
            planar_reflections: true,
            ..GameOptions::default()
        };
        let enabled = resolve_planar_reflection_config(&opts, Some(-3.2), "freeride");
        assert!(enabled.enabled);
        assert!((enabled.plane_y - (-3.2)).abs() < 1e-6);

        let fallback = resolve_planar_reflection_config(&opts, None, "mise01");
        assert!(fallback.enabled);
        assert!((fallback.plane_y - (-4.8)).abs() < 1e-6);

        opts.planar_reflections = false;
        let disabled = resolve_planar_reflection_config(&opts, Some(-3.2), "freeride");
        assert!(!disabled.enabled);
    }

    #[test]
    fn f6_garage_and_f7_gunshop_require_proximity_with_czech_distance_toast() {
        // Near Salieri's Garage in Little Italy -> allowed.
        assert_eq!(
            check_city_service_access(
                "freeride",
                [
                    SALIERI_GARAGE_ANCHOR[0] + 2.0,
                    SALIERI_GARAGE_ANCHOR[1],
                    SALIERI_GARAGE_ANCHOR[2] - 2.0,
                ],
                CityServiceKind::SalieriGarage,
            ),
            Ok(())
        );
        // Inside Salieri's Bar story scene -> allowed cleanly.
        assert_eq!(
            check_city_service_access(
                "MISE03-SALIERY",
                [0.0, 0.0, 0.0],
                CityServiceKind::SalieriGarage,
            ),
            Ok(())
        );
        // Far away on city map -> Czech toast with distance and compass direction.
        let garage_err = check_city_service_access(
            "freeride",
            [-1768.0, -5.0, -74.0],
            CityServiceKind::SalieriGarage,
        )
        .expect_err("garage should require proximity");
        assert!(garage_err.contains("100 m"));
        assert!(garage_err.contains("S"));

        // Near Yellow Pete's Gunshop in Hoboken -> allowed.
        assert_eq!(
            check_city_service_access(
                "freeride",
                [
                    YELLOW_PETE_ANCHOR[0] - 1.5,
                    YELLOW_PETE_ANCHOR[1],
                    YELLOW_PETE_ANCHOR[2] + 1.5,
                ],
                CityServiceKind::YellowPeteGunshop,
            ),
            Ok(())
        );
        // Far away in Little Italy -> Hoboken is to the East (+X = "V").
        let gunshop_err = check_city_service_access(
            "freeitaly",
            SALIERI_GARAGE_ANCHOR,
            CityServiceKind::YellowPeteGunshop,
        )
        .expect_err("gunshop should require proximity");
        assert!(gunshop_err.contains("Yellow Pete"));
        assert!(gunshop_err.contains("V"));

        // Non-city interior/countryside map -> helpful Czech toast without teleporting.
        let countryside_err = check_city_service_access(
            "freekrajina",
            [0.0, 0.0, 0.0],
            CityServiceKind::SalieriGarage,
        )
        .expect_err("countryside has no Salieri garage");
        assert!(countryside_err.contains("Little Italy"));
    }

    #[test]
    fn mouse_look_rmb_hold_tracks_cursor_and_raw_motion_and_clears_on_release() {
        let mut tracker = InteractiveInputTracker::default();

        // Moving the cursor without RMB held or F4 lock active updates baseline only.
        tracker.on_cursor_moved(100.0, 200.0, true);
        tracker.on_cursor_moved(140.0, 180.0, true);
        let idle_tick = tracker.take_tick_input();
        assert_eq!(idle_tick.look_yaw_delta, 0.0);
        assert_eq!(idle_tick.look_pitch_delta, 0.0);
        assert_eq!(tracker.last_cursor_pos, Some([140.0, 180.0]));

        // Holding RMB enables cursor-delta accumulation; moving up (-dy) pitches negatively (tilts camera UP via -sin(pitch) > 0).
        tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
        assert!(tracker.right_mouse_held);
        tracker.on_cursor_moved(165.0, 160.0, true);
        let tick1 = tracker.take_tick_input();
        assert!((tick1.look_yaw_delta - 25.0 * MOUSE_LOOK_RAD_PER_PX).abs() < 1e-6);
        assert!((tick1.look_pitch_delta - (-20.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

        // Drained deltas reset to zero on the following tick.
        let tick2 = tracker.take_tick_input();
        assert_eq!(tick2.look_yaw_delta, 0.0);
        assert_eq!(tick2.look_pitch_delta, 0.0);

        // Disabled state (e.g. pause/options/map open) suppresses deltas while updating baseline.
        tracker.on_cursor_moved(200.0, 220.0, false);
        tracker.on_raw_mouse_motion(30.0, -15.0, false);
        let disabled_tick = tracker.take_tick_input();
        assert_eq!(disabled_tick.look_yaw_delta, 0.0);
        assert_eq!(disabled_tick.look_pitch_delta, 0.0);
        assert_eq!(tracker.last_cursor_pos, Some([200.0, 220.0]));

        // Mouse-look adds cleanly on top of keyboard arrow orbit deltas.
        assert!(!tracker.on_key(KeyCode::ArrowRight, ElementState::Pressed, false, false));
        tracker.on_raw_mouse_motion(10.0, -5.0, true);
        let combined = tracker.take_tick_input();
        assert!(
            (combined.look_yaw_delta - (CAMERA_ORBIT_YAW_STEP_RAD + 10.0 * MOUSE_LOOK_RAD_PER_PX))
                .abs()
                < 1e-6
        );
        assert!((combined.look_pitch_delta - (-5.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
        assert!(!tracker.on_key(KeyCode::ArrowRight, ElementState::Released, false, false));

        // Releasing RMB clears right_mouse_held and last_cursor_pos so re-pressing never jumps.
        tracker.on_mouse_button(MouseButton::Right, ElementState::Released);
        assert!(!tracker.right_mouse_held);
        assert_eq!(tracker.last_cursor_pos, None);
        tracker.on_raw_mouse_motion(20.0, 20.0, true);
        assert_eq!(tracker.take_tick_input().look_yaw_delta, 0.0);

        tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
        tracker.on_cursor_moved(500.0, 400.0, true);
        let first_after_repress = tracker.take_tick_input();
        assert_eq!(first_after_repress.look_yaw_delta, 0.0);
        assert_eq!(first_after_repress.look_pitch_delta, 0.0);
        assert_eq!(tracker.last_cursor_pos, Some([500.0, 400.0]));
    }

    #[test]
    fn mouse_look_f4_toggle_enables_and_disables_locked_camera_orbit() {
        let mut tracker = InteractiveInputTracker::default();
        assert!(!tracker.mouse_look_locked);

        // Synthetic and repeat F4 presses do not toggle lock.
        assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, false, true));
        assert!(!tracker.mouse_look_locked);
        assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, true, false));
        assert!(!tracker.mouse_look_locked);

        // Fresh F4 press locks mouse-look ON without requiring RMB.
        assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, false, false));
        assert!(tracker.mouse_look_locked);
        assert!(!tracker.on_key(KeyCode::F4, ElementState::Released, false, false));

        tracker.on_cursor_moved(300.0, 300.0, true);
        tracker.on_cursor_moved(290.0, 315.0, true);
        let tick = tracker.take_tick_input();
        assert!((tick.look_yaw_delta - (-10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
        assert!((tick.look_pitch_delta - (15.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

        // Raw mouse motion also works while F4 lock is active.
        tracker.on_raw_mouse_motion(12.0, -8.0, true);
        let raw_tick = tracker.take_tick_input();
        assert!((raw_tick.look_yaw_delta - 12.0 * MOUSE_LOOK_RAD_PER_PX).abs() < 1e-6);
        assert!((raw_tick.look_pitch_delta - (-8.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

        // Pressing F4 again disables mouse-look lock.
        assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, false, false));
        assert!(!tracker.mouse_look_locked);
        tracker.on_raw_mouse_motion(40.0, -40.0, true);
        let after_unlock = tracker.take_tick_input();
        assert_eq!(after_unlock.look_yaw_delta, 0.0);
        assert_eq!(after_unlock.look_pitch_delta, 0.0);
    }

    #[test]
    fn mouse_look_clamps_extreme_deltas_and_ignores_non_finite_values() {
        let mut tracker = InteractiveInputTracker::default();
        tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);

        // Single huge spike clamps to +/- MAX_MOUSE_LOOK_DELTA_RAD.
        tracker.on_raw_mouse_motion(5000.0, -5000.0, true);
        let clamped_pos = tracker.take_tick_input();
        assert!((clamped_pos.look_yaw_delta - MAX_MOUSE_LOOK_DELTA_RAD).abs() < 1e-6);
        assert!((clamped_pos.look_pitch_delta - (-MAX_MOUSE_LOOK_DELTA_RAD)).abs() < 1e-6);

        // Multiple deltas accumulating past limit clamp cleanly.
        tracker.on_raw_mouse_motion(-60.0, 60.0, true);
        tracker.on_raw_mouse_motion(-60.0, 60.0, true);
        let clamped_neg = tracker.take_tick_input();
        assert!((clamped_neg.look_yaw_delta - (-MAX_MOUSE_LOOK_DELTA_RAD)).abs() < 1e-6);
        assert!((clamped_neg.look_pitch_delta - MAX_MOUSE_LOOK_DELTA_RAD).abs() < 1e-6);

        // Non-finite cursor or raw values are ignored without corrupting state.
        tracker.on_cursor_moved(100.0, 100.0, true);
        tracker.on_cursor_moved(f64::NAN, 120.0, true);
        tracker.on_cursor_moved(120.0, f64::INFINITY, true);
        tracker.on_raw_mouse_motion(f64::NAN, f64::NEG_INFINITY, true);
        assert_eq!(tracker.last_cursor_pos, Some([100.0, 100.0]));
        let clean = tracker.take_tick_input();
        assert_eq!(clean.look_yaw_delta, 0.0);
        assert_eq!(clean.look_pitch_delta, 0.0);
    }

    #[test]
    fn mouse_look_focus_loss_resets_deltas_rmb_hold_and_cursor_baseline() {
        let mut tracker = InteractiveInputTracker::default();
        tracker.on_cursor_moved(250.0, 180.0, true);
        tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
        tracker.on_cursor_moved(280.0, 160.0, true);
        assert!(tracker.pending_mouse_yaw_delta > 0.0);
        assert!(tracker.pending_mouse_pitch_delta < 0.0);
        assert!(tracker.right_mouse_held);
        assert_eq!(tracker.last_cursor_pos, Some([280.0, 160.0]));

        tracker.on_focus_lost();
        assert_eq!(tracker.pending_mouse_yaw_delta, 0.0);
        assert_eq!(tracker.pending_mouse_pitch_delta, 0.0);
        assert!(!tracker.right_mouse_held);
        assert_eq!(tracker.last_cursor_pos, None);

        let after_blur = tracker.take_tick_input();
        assert_eq!(after_blur.look_yaw_delta, 0.0);
        assert_eq!(after_blur.look_pitch_delta, 0.0);

        // Motion after blur does not accumulate until RMB is pressed again.
        tracker.on_raw_mouse_motion(50.0, -50.0, true);
        let still_zero = tracker.take_tick_input();
        assert_eq!(still_zero.look_yaw_delta, 0.0);
        assert_eq!(still_zero.look_pitch_delta, 0.0);
    }

    #[test]
    fn digit3_and_digit4_select_pump_shotgun_and_baseball_bat_as_edge_triggers() {
        let mut tracker = InteractiveInputTracker::default();

        // Digit3 selects slot 3 (Pump Shotgun) for a single tick.
        assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Pressed, false, false));
        let t1 = tracker.take_tick_input();
        assert_eq!(t1.select_weapon_slot, Some(3));
        assert_eq!(tracker.take_tick_input().select_weapon_slot, None);

        // Digit4 selects slot 4 (Baseball Bat) for a single tick.
        assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Pressed, false, false));
        let t2 = tracker.take_tick_input();
        assert_eq!(t2.select_weapon_slot, Some(4));
        assert_eq!(tracker.take_tick_input().select_weapon_slot, None);

        // Repeat, synthetic, and release events must not trigger Digit3/Digit4.
        assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Pressed, false, true));
        assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Pressed, false, true));
        assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Released, false, false));
        assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Released, false, false));
        assert_eq!(tracker.take_tick_input().select_weapon_slot, None);

        // Focus loss clears an unconsumed Digit3 or Digit4 selection.
        assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Pressed, false, false));
        tracker.on_focus_lost();
        assert_eq!(tracker.take_tick_input().select_weapon_slot, None);
        assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Pressed, false, false));
        tracker.on_focus_lost();
        assert_eq!(tracker.take_tick_input().select_weapon_slot, None);
    }

    #[test]
    fn weapon_showcase_script_parses_and_matches_m32_keyframes() {
        for alias in [
            "weapon-showcase",
            "weapon_showcase",
            "weapons",
            "Weapon-Showcase",
            " WEAPONS ",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::WeaponShowcase,
                "failed to parse weapon showcase alias '{alias}'"
            );
        }

        let expected_select = |t: u32| match t {
            0 => Some(1),
            45 => Some(2),
            95 => Some(3),
            140 => Some(4),
            _ => None,
        };
        let expected_fire = |t: u32| matches!(t, 12 | 30 | 55 | 62 | 69 | 110 | 155);

        for t in 0..=180 {
            let inp = ScriptedAction::WeaponShowcase.input_for_tick(t, false);
            assert_eq!(
                inp.select_weapon_slot,
                expected_select(t),
                "unexpected weapon slot at tick {t}"
            );
            assert_eq!(
                inp.fire_weapon,
                expected_fire(t),
                "unexpected fire_weapon at tick {t}"
            );
            assert_eq!(inp.forward, 0.0);
            assert_eq!(inp.backward, 0.0);
            assert_eq!(inp.left, 0.0);
            assert_eq!(inp.right, 0.0);
            assert!(!inp.reload_weapon);
            assert!(!inp.toggle_holster);
        }

        // Post-sequence (>= 175) is clean default idle.
        assert_eq!(
            ScriptedAction::WeaponShowcase.input_for_tick(175, false),
            GameplayInputState::default()
        );
    }

    #[test]
    fn morello_party_script_parses_and_matches_m33_keyframes() {
        for alias in [
            "morello-party",
            "morello_party",
            "mise03-morello",
            "Morello-Party",
            " MISE03-MORELLO ",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::MorelloParty,
                "failed to parse morello party alias '{alias}'"
            );
        }

        for t in 0..=120 {
            let inp = ScriptedAction::MorelloParty.input_for_tick(t, false);
            assert_eq!(
                inp.select_weapon_slot,
                (t == 0).then_some(4),
                "unexpected weapon slot at tick {t}"
            );
            assert_eq!(inp.forward, 1.0, "expected forward sprint at tick {t}");
            assert!(
                inp.sprint_or_handbrake,
                "expected sprint_or_handbrake at tick {t}"
            );
            assert_eq!(
                inp.fire_weapon,
                t > 0 && t.is_multiple_of(30),
                "unexpected swing at tick {t}"
            );
            assert_eq!(inp.backward, 0.0);
            assert_eq!(inp.left, 0.0);
            assert_eq!(inp.right, 0.0);
            assert!(!inp.reload_weapon);
            assert!(!inp.toggle_holster);
        }
    }

    #[test]
    fn parnik_mission_script_parses_and_matches_m33_keyframes() {
        for alias in [
            "parnik-mission",
            "parnik_mission",
            "mise14-parnik",
            "Parnik-Mission",
            " MISE14-PARNIK ",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::ParnikMission,
                "failed to parse parnik mission alias '{alias}'"
            );
        }

        for t in 0..=100 {
            let inp = ScriptedAction::ParnikMission.input_for_tick(t, false);
            assert_eq!(
                inp.select_weapon_slot,
                (t == 0).then_some(1),
                "unexpected weapon slot at tick {t}"
            );
            assert_eq!(inp.forward, 1.0, "expected forward walk at tick {t}");
            assert!(
                !inp.sprint_or_handbrake,
                "expected steady deck walk at tick {t}"
            );
            assert_eq!(inp.fire_weapon, t == 70, "unexpected shot at tick {t}");
            assert_eq!(inp.backward, 0.0);
            assert_eq!(inp.left, 0.0);
            assert_eq!(inp.right, 0.0);
            assert!(!inp.reload_weapon);
            assert!(!inp.toggle_holster);
        }
    }

    #[test]
    fn interactive_input_tracker_maps_digit5_digit6_and_key_g_one_shot() {
        let mut tracker = InteractiveInputTracker::default();

        // Digit5 -> Molotov (slot 5)
        assert!(!tracker.on_key(KeyCode::Digit5, ElementState::Pressed, false, false));
        let tick1 = tracker.take_tick_input();
        assert_eq!(tick1.select_weapon_slot, Some(5));
        assert!(!tick1.use_medkit_pressed);
        // One-shot: next tick clears select_weapon_slot.
        assert_eq!(tracker.take_tick_input().select_weapon_slot, None);

        // Digit6 -> Frag Grenade (slot 6)
        assert!(!tracker.on_key(KeyCode::Digit6, ElementState::Pressed, false, false));
        let tick2 = tracker.take_tick_input();
        assert_eq!(tick2.select_weapon_slot, Some(6));
        assert!(!tick2.use_medkit_pressed);

        // KeyG -> one-shot Medkit heal
        assert!(!tracker.on_key(KeyCode::KeyG, ElementState::Pressed, false, false));
        let tick3 = tracker.take_tick_input();
        assert!(tick3.use_medkit_pressed);
        assert!(!tracker.take_tick_input().use_medkit_pressed);

        // Focus loss clears pending medkit trigger.
        let _ = tracker.on_key(KeyCode::KeyG, ElementState::Pressed, false, false);
        tracker.on_focus_lost();
        assert!(!tracker.take_tick_input().use_medkit_pressed);
    }

    #[test]
    fn next_chapter_enter_key_emits_interactive_exit_reason_only_without_modals() {
        let mut pending: Option<InteractiveExitReason> = None;

        // Suppressed when pause/options/map modal is open.
        for (opts, map, pause) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            assert!(!handle_next_chapter_enter_key(
                Some("mise02a-taxi"),
                opts,
                map,
                pause,
                &mut pending,
                KeyCode::Enter,
                ElementState::Pressed,
                false,
                false,
            ));
            assert_eq!(pending, None);
        }

        // Suppressed when no target, on release, on repeat, or on synthetic press.
        assert!(!handle_next_chapter_enter_key(
            None,
            false,
            false,
            false,
            &mut pending,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(!handle_next_chapter_enter_key(
            Some("mise02a-taxi"),
            false,
            false,
            false,
            &mut pending,
            KeyCode::Enter,
            ElementState::Released,
            false,
            false,
        ));
        assert!(!handle_next_chapter_enter_key(
            Some("mise02a-taxi"),
            false,
            false,
            false,
            &mut pending,
            KeyCode::Enter,
            ElementState::Pressed,
            true,
            false,
        ));
        assert!(!handle_next_chapter_enter_key(
            Some("mise02a-taxi"),
            false,
            false,
            false,
            &mut pending,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            true,
        ));
        assert_eq!(pending, None);

        // Active completion + Enter without modals -> NextMission("mise02a-taxi").
        assert!(handle_next_chapter_enter_key(
            Some("mise02a-taxi"),
            false,
            false,
            false,
            &mut pending,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        ));
        assert_eq!(
            pending.take(),
            Some(InteractiveExitReason::NextMission("mise02a-taxi".into()))
        );

        // NumpadEnter also transitions cleanly.
        assert!(handle_next_chapter_enter_key(
            Some("fmv konec"),
            false,
            false,
            false,
            &mut pending,
            KeyCode::NumpadEnter,
            ElementState::Pressed,
            false,
            false,
        ));
        assert_eq!(
            pending.take(),
            Some(InteractiveExitReason::NextMission("fmv konec".into()))
        );
    }

    #[test]
    fn molotov_showcase_and_gallery_finale_scripts_parse_and_match_keyframes() {
        for alias in [
            "molotov-showcase",
            "molotov_showcase",
            "molotov",
            "grenades",
            "Molotov-Showcase",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::MolotovShowcase,
                "failed to parse molotov-showcase alias '{alias}'"
            );
        }
        for alias in [
            "gallery-finale",
            "gallery_finale",
            "gallery",
            "mise20-galery",
            "Gallery-Finale",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::GalleryFinale,
                "failed to parse gallery-finale alias '{alias}'"
            );
        }

        // MolotovShowcase: 0..=5 select Molotov (5), tick 8 throw, 10..=45 watch,
        // tick 50 select Frag Grenade (6), tick 54 throw, 55..=145 watch.
        for t in 0..=5 {
            let inp = ScriptedAction::MolotovShowcase.input_for_tick(t, false);
            assert_eq!(inp.select_weapon_slot, Some(5));
            assert!(!inp.fire_weapon);
        }
        assert!(
            ScriptedAction::MolotovShowcase
                .input_for_tick(8, false)
                .fire_weapon
        );
        for t in 10..=45 {
            assert_eq!(
                ScriptedAction::MolotovShowcase.input_for_tick(t, false),
                GameplayInputState::default()
            );
        }
        assert_eq!(
            ScriptedAction::MolotovShowcase
                .input_for_tick(50, false)
                .select_weapon_slot,
            Some(6)
        );
        assert!(
            ScriptedAction::MolotovShowcase
                .input_for_tick(54, false)
                .fire_weapon
        );
        for t in 55..=145 {
            assert_eq!(
                ScriptedAction::MolotovShowcase.input_for_tick(t, false),
                GameplayInputState::default()
            );
        }

        // GalleryFinale: Thompson (2), advance & bursts, Molotov (5) + throw, G Medkit, return fire.
        assert_eq!(
            ScriptedAction::GalleryFinale
                .input_for_tick(0, false)
                .select_weapon_slot,
            Some(2)
        );
        assert!(
            ScriptedAction::GalleryFinale
                .input_for_tick(20, false)
                .fire_weapon
        );
        assert_eq!(
            ScriptedAction::GalleryFinale
                .input_for_tick(20, false)
                .forward,
            1.0
        );
        assert_eq!(
            ScriptedAction::GalleryFinale
                .input_for_tick(56, false)
                .select_weapon_slot,
            Some(5)
        );
        assert!(
            ScriptedAction::GalleryFinale
                .input_for_tick(62, false)
                .fire_weapon
        );
        assert!(
            ScriptedAction::GalleryFinale
                .input_for_tick(72, false)
                .use_medkit_pressed
        );
        assert_eq!(
            ScriptedAction::GalleryFinale
                .input_for_tick(80, false)
                .select_weapon_slot,
            Some(2)
        );
        assert!(
            ScriptedAction::GalleryFinale
                .input_for_tick(93, false)
                .fire_weapon
        );
    }

    #[test]
    fn milestone37_crouch_jump_controls_and_combat_mechanics_showcase() {
        // 1. ControlLeft / ControlRight (held) -> crouch; Space (press, !repeat) -> jump_pressed;
        //    KeyC preserved as camera cycle; Space still engages handbrake while held.
        let mut tracker = InteractiveInputTracker::default();
        assert!(!tracker.on_key(KeyCode::ControlLeft, ElementState::Pressed, false, false));
        let t1 = tracker.take_tick_input();
        assert!(t1.crouch);
        assert!(!t1.jump_pressed);

        // Held crouch persists until released.
        assert!(tracker.take_tick_input().crouch);
        assert!(!tracker.on_key(KeyCode::ControlLeft, ElementState::Released, false, false));
        assert!(!tracker.take_tick_input().crouch);

        // ControlRight also activates crouch; focus loss clears it.
        assert!(!tracker.on_key(KeyCode::ControlRight, ElementState::Pressed, false, false));
        assert!(tracker.take_tick_input().crouch);
        tracker.on_focus_lost();
        assert!(!tracker.take_tick_input().crouch);

        // Shift sprints on foot without triggering jump or space-handbrake.
        assert!(!tracker.on_key(KeyCode::ShiftLeft, ElementState::Pressed, false, false));
        let shift_tick = tracker.take_tick_input();
        assert!(shift_tick.sprint_or_handbrake);
        assert!(!shift_tick.handbrake);
        assert!(!shift_tick.jump_pressed);
        assert!(!tracker.on_key(KeyCode::ShiftLeft, ElementState::Released, false, false));
        assert!(!tracker.take_tick_input().sprint_or_handbrake);

        // Space triggers jump_pressed for a single tick and engages in-car handbrake while held
        // WITHOUT injecting on-foot sprint_or_handbrake.
        assert!(!tracker.on_key(KeyCode::Space, ElementState::Pressed, false, false));
        let jump_tick = tracker.take_tick_input();
        assert!(jump_tick.jump_pressed);
        assert!(jump_tick.handbrake);
        assert!(!jump_tick.sprint_or_handbrake);

        // OS key repeat on Space must NOT re-trigger jump_pressed.
        assert!(!tracker.on_key(KeyCode::Space, ElementState::Pressed, true, false));
        let hold_tick = tracker.take_tick_input();
        assert!(!hold_tick.jump_pressed);
        assert!(hold_tick.handbrake);
        assert!(!hold_tick.sprint_or_handbrake);
        assert!(!tracker.on_key(KeyCode::Space, ElementState::Released, false, false));
        assert!(!tracker.take_tick_input().handbrake);

        // Focus loss clears an unconsumed jump_pressed edge trigger.
        assert!(!tracker.on_key(KeyCode::Space, ElementState::Pressed, false, false));
        tracker.on_focus_lost();
        assert!(!tracker.take_tick_input().jump_pressed);

        // KeyC remains camera cycle (does not crouch).
        assert!(!tracker.on_key(KeyCode::KeyC, ElementState::Pressed, false, false));
        let cam_tick = tracker.take_tick_input();
        assert!(cam_tick.camera_cycle_pressed);
        assert!(!cam_tick.crouch);

        // 2. ScriptedAction::CombatMechanicsShowcase parsing and deterministic keyframes.
        for alias in [
            "combat-mechanics-showcase",
            "combat_mechanics_showcase",
            "combat-mechanics",
            "combat_mechanics",
            "Combat-Mechanics-Showcase",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::CombatMechanicsShowcase,
                "failed to parse combat-mechanics-showcase alias '{alias}'"
            );
        }

        // Tick 0: idle baseline.
        assert_eq!(
            ScriptedAction::CombatMechanicsShowcase.input_for_tick(0, false),
            GameplayInputState::default()
        );
        // Ticks 1..=30: crouch walk forward.
        for t in 1..=30 {
            let inp = ScriptedAction::CombatMechanicsShowcase.input_for_tick(t, false);
            assert!(inp.crouch, "expected crouch at tick {t}");
            assert_eq!(inp.forward, 1.0, "expected forward=1.0 at tick {t}");
            assert!(!inp.jump_pressed);
        }
        // Tick 35: jump.
        let jump = ScriptedAction::CombatMechanicsShowcase.input_for_tick(35, false);
        assert!(jump.jump_pressed);
        assert!(!jump.crouch);
        // Ticks 50..=120: select Colt 1911 on tick 50 and fire at hostile targets.
        assert_eq!(
            ScriptedAction::CombatMechanicsShowcase
                .input_for_tick(50, false)
                .select_weapon_slot,
            Some(1)
        );
        assert!(
            (50..=120).any(|t| {
                ScriptedAction::CombatMechanicsShowcase
                    .input_for_tick(t, false)
                    .fire_weapon
            }),
            "expected weapon fire during ticks 50..=120"
        );
        // Ticks 121..=160: approach and trigger interact.
        for t in 121..=160 {
            let inp = ScriptedAction::CombatMechanicsShowcase.input_for_tick(t, false);
            assert_eq!(
                inp.forward, 1.0,
                "expected approach forward=1.0 at tick {t}"
            );
        }
        assert!(
            (121..=160).any(|t| {
                ScriptedAction::CombatMechanicsShowcase
                    .input_for_tick(t, false)
                    .enter_exit_car_pressed
            }),
            "expected interact trigger during ticks 121..=160"
        );
    }

    #[test]
    fn carcyclopedia_state_controls_orbit_camera_script_and_native_save_mirror() {
        assert!(is_carcyclopedia_mission("autosalon"));
        assert!(is_carcyclopedia_mission("AUTOSALON"));
        assert!(!is_carcyclopedia_mission("MISE01"));

        for alias in [
            "carcyclopedia-showcase",
            "carcyclopedia_showcase",
            "carcyclopedia",
            "autosalon",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::CarcyclopediaShowcase
            );
        }

        let mut cc = CarcyclopediaHostState::load_for_installation(None, None);
        assert!(cc.entries.len() >= 3);
        assert_eq!(cc.selected_index, 0);
        assert!(cc.auto_rotate);

        let initial_yaw = cc.turntable_yaw;
        cc.tick(100);
        assert!(cc.turntable_yaw != initial_yaw);

        assert_eq!(
            cc.handle_key(KeyCode::ArrowRight),
            Some(CarcyclopediaKeyOutcome::Consumed)
        );
        assert_eq!(cc.selected_index, 1);
        assert_eq!(
            cc.handle_key(KeyCode::KeyA),
            Some(CarcyclopediaKeyOutcome::Consumed)
        );
        assert_eq!(cc.selected_index, 0);

        let zoom_before = cc.zoom;
        assert_eq!(
            cc.handle_key(KeyCode::ArrowUp),
            Some(CarcyclopediaKeyOutcome::Consumed)
        );
        assert!(cc.zoom < zoom_before);
        assert_eq!(
            cc.handle_key(KeyCode::ArrowDown),
            Some(CarcyclopediaKeyOutcome::Consumed)
        );

        assert_eq!(
            cc.handle_key(KeyCode::KeyR),
            Some(CarcyclopediaKeyOutcome::Consumed)
        );
        assert!(!cc.auto_rotate);
        let frozen_yaw = cc.turntable_yaw;
        cc.tick(200);
        assert_eq!(cc.turntable_yaw, frozen_yaw);

        assert_eq!(
            cc.handle_key(KeyCode::Escape),
            Some(CarcyclopediaKeyOutcome::ExitToMainMenu)
        );

        let card = cc.to_hud_card();
        assert!(card.index_label.starts_with("1 / "));
        assert_eq!(card.footer_hint, CarcyclopediaHudCard::DEFAULT_FOOTER_HINT);

        let pose = cc.compute_orbit_camera_pose(None, None, None);
        assert!(pose.eye_pc.iter().all(|v| v.is_finite()));
        assert!(pose.forward_pc.iter().all(|v| v.is_finite()));
        let dist_origin = glam::Vec3::from_array(pose.eye_pc).length();
        assert!(
            (3.8..=8.5).contains(&dist_origin),
            "fallback showroom camera distance must stay inside showroom bounds: {dist_origin}"
        );

        // Verify is_named_scene_camera accepts autosalon / autosalon2 and showroom
        // orbit camera stays strictly <= 8.5m from NGon02 across all zoom levels.
        assert!(is_named_scene_camera("autosalon"));
        assert!(is_named_scene_camera("AutoSalon2"));
        let ngon = [2.0_f32, 0.1, -1.5];
        let far_cam = [25.0_f32, 18.0, 20.0];
        for zoom in [0.55_f32, 1.0, 1.85] {
            cc.zoom = zoom;
            let showroom_pose = cc.compute_orbit_camera_pose(Some(ngon), Some(far_cam), None);
            let dist = (glam::Vec3::from_array(showroom_pose.eye_pc)
                - glam::Vec3::from_array(ngon))
            .length();
            assert!(
                (3.8..=8.5).contains(&dist),
                "showroom orbit camera at zoom={zoom} must stay strictly <= 8.5m from NGon02, got {dist:.2}m"
            );
            let rel_y = showroom_pose.eye_pc[1] - ngon[1];
            assert!(
                (1.5..=3.6).contains(&rel_y),
                "showroom eye height must stay inside showroom ceiling, got {rel_y:.2}m"
            );
        }

        // Verify native encrypted savegame/mafia000.sav & mafia000.000 mirror round-trips via GStream.
        let tmp_dir = std::env::temp_dir().join(format!(
            "lhr-native-save-mirror-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let profile = GameSaveProfile {
            version: SAVE_PROFILE_VERSION,
            slot: 1,
            mission_name: "MISE01".into(),
            player_pos: [1.0, 2.0, 3.0],
            player_yaw: 0.5,
            player_health: 92,
            car_health: 100.0,
            cash_usd: 500,
            fares_completed: 2,
            completed_missions: Vec::new(),
            garage_cars: Vec::new(),
            unlocked_weapons_mask: 0,
        };
        let (prof_path, save_path) =
            mirror_native_encrypted_save_headers(&tmp_dir, &profile, 0, "Tommy").unwrap();
        assert!(prof_path.exists());
        assert!(save_path.exists());

        // Also verify non-zero active profile writes mafia002.sav & mafia002.000 with its own name.
        let (prof2_path, save2_path) =
            mirror_native_encrypted_save_headers(&tmp_dir, &profile, 2, "Paulie").unwrap();
        assert!(prof2_path.ends_with("mafia002.sav"));
        assert!(save2_path.ends_with("mafia002.000"));
        let prof2_raw = std::fs::read(&prof2_path).unwrap();
        let mut prof2_dec = prof2_raw[24..].to_vec();
        let mut s_p2 = GStream::new();
        s_p2.set_params(PROFILE_MAGIC, true, false);
        s_p2.decrypt_in_place(&mut prof2_dec);
        let decoded_p2 =
            ProfileFileHead::from_bytes(&prof2_dec).expect("valid Paulie ProfileFileHead");
        assert_eq!(decoded_p2.number, 2);
        assert_eq!(decoded_p2.name_str(), "Paulie");

        // Decrypt both files with GStream::decrypt_in_place and verify exact binary headers.
        let prof_raw = std::fs::read(&prof_path).unwrap();
        assert_eq!(
            prof_raw.len(),
            24 + lhr_engine::load_save_ui::PROFILE_HEAD_BYTES
        );
        let mut prof_dec = prof_raw[24..].to_vec();
        let mut s1 = GStream::new();
        s1.set_params(PROFILE_MAGIC, true, false);
        s1.decrypt_in_place(&mut prof_dec);
        let decoded_prof = ProfileFileHead::from_bytes(&prof_dec).expect("valid ProfileFileHead");
        assert_eq!(decoded_prof.magic, PROFILE_MAGIC);
        assert_eq!(decoded_prof.version, PROFILE_VERSION);
        assert_eq!(decoded_prof.name_str(), "Tommy");

        let save_raw = std::fs::read(&save_path).unwrap();
        assert_eq!(
            save_raw.len(),
            24 + lhr_engine::load_save_ui::SAVEGAME_HEAD_BYTES
                + lhr_engine::load_save_ui::SAVEGAME_INFO_BYTES
        );
        let mut save_dec = save_raw[24..].to_vec();
        let mut s2 = GStream::new();
        s2.set_params(SAVEGAME_MAGIC, true, false);
        s2.decrypt_in_place(&mut save_dec);
        let decoded_save = SaveGameFileHead::from_bytes(&save_dec).expect("valid SaveGameFileHead");
        let decoded_info =
            SaveGameInfo::from_bytes(&save_dec[lhr_engine::load_save_ui::SAVEGAME_HEAD_BYTES..])
                .expect("valid SaveGameInfo");
        assert_eq!(decoded_save.magic, SAVEGAME_MAGIC);
        assert_eq!(decoded_save.version, SAVEGAME_VERSION);
        assert_eq!(decoded_info.health, 92);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn milestone43_championship_and_police_scripts_and_config_defaults() {
        for alias in [
            "championship-showcase",
            "championship_showcase",
            "championship",
            "grand-prix",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::ChampionshipShowcase
            );
        }
        for alias in [
            "police-showcase",
            "police_showcase",
            "police",
            "police-pursuit",
        ] {
            assert_eq!(
                ScriptedAction::parse(alias).unwrap(),
                ScriptedAction::PoliceShowcase
            );
        }

        // ChampionshipShowcase drives forward in car and attempts to board if on foot.
        assert!(
            ScriptedAction::ChampionshipShowcase
                .input_for_tick(0, false)
                .enter_exit_car_pressed
        );
        let champ_drive = ScriptedAction::ChampionshipShowcase.input_for_tick(25, true);
        assert!(champ_drive.forward > 0.5);

        // PoliceShowcase exits car if seated, equips Thompson (slot 2), and fires bursts.
        assert!(
            ScriptedAction::PoliceShowcase
                .input_for_tick(0, true)
                .enter_exit_car_pressed
        );
        assert_eq!(
            ScriptedAction::PoliceShowcase
                .input_for_tick(6, false)
                .select_weapon_slot,
            Some(2)
        );
        assert!(
            ScriptedAction::PoliceShowcase
                .input_for_tick(12, false)
                .fire_weapon
        );

        // InteractiveGameplayConfig defaults safely to championship_mode=false & pending_binary_save=None.
        let cfg = InteractiveGameplayConfig::new(PathBuf::from("game"), "mise06-autodrom");
        assert!(!cfg.championship_mode);
        assert!(cfg.pending_binary_save.is_none());
    }

    #[test]
    fn manual_shift_delta_edge_triggers_on_x_pageup_v_pagedown_and_consumes() {
        let mut tracker = InteractiveInputTracker::default();

        // KeyX triggers +1 once, then resets to 0 on the following tick.
        assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, false, false));
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 1);
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

        // Repeat and synthetic presses do not trigger shifts.
        assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::PageUp, ElementState::Pressed, false, true));
        assert!(!tracker.on_key(KeyCode::KeyV, ElementState::Pressed, true, false));
        assert!(!tracker.on_key(KeyCode::PageDown, ElementState::Pressed, false, true));
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

        // PageUp triggers +1; KeyV and PageDown each trigger -1.
        assert!(!tracker.on_key(KeyCode::PageUp, ElementState::Pressed, false, false));
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 1);
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

        assert!(!tracker.on_key(KeyCode::KeyV, ElementState::Pressed, false, false));
        assert_eq!(tracker.take_tick_input().manual_shift_delta, -1);
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

        assert!(!tracker.on_key(KeyCode::PageDown, ElementState::Pressed, false, false));
        assert_eq!(tracker.take_tick_input().manual_shift_delta, -1);
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

        // Multiple upshifts or downshifts within one tick clamp to -1..=1.
        assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::PageUp, ElementState::Pressed, false, false));
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 1);

        assert!(!tracker.on_key(KeyCode::KeyV, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::PageDown, ElementState::Pressed, false, false));
        assert_eq!(tracker.take_tick_input().manual_shift_delta, -1);

        // Focus loss clears any unconsumed pending manual shift.
        assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, false, false));
        tracker.on_focus_lost();
        assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);
    }

    #[test]
    fn mouse_look_applies_mouse_sensitivity_invert_y_and_guards_non_finite() {
        let mut tracker = InteractiveInputTracker::default();
        tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);

        // 2.0x sensitivity without Y inversion scales both axes cleanly.
        let high_sens = GameOptions {
            mouse_sensitivity: 2.0,
            invert_mouse_y: false,
            ..GameOptions::default()
        };
        tracker.on_raw_mouse_motion(10.0, -5.0, true);
        let tick_high = tracker.take_tick_input_with_options(&high_sens);
        assert!((tick_high.look_yaw_delta - (20.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
        assert!((tick_high.look_pitch_delta - (-10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

        // 0.5x sensitivity with invert_mouse_y flips pitch sign and scales both axes.
        let low_inverted = GameOptions {
            mouse_sensitivity: 0.5,
            invert_mouse_y: true,
            ..GameOptions::default()
        };
        tracker.on_cursor_moved(100.0, 200.0, true);
        tracker.on_cursor_moved(120.0, 180.0, true);
        let tick_inv = tracker.take_tick_input_with_options(&low_inverted);
        assert!((tick_inv.look_yaw_delta - (10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
        assert!((tick_inv.look_pitch_delta - (10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

        // Non-finite or non-positive sensitivity safely falls back to 1.0x.
        for bad_sens in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.5] {
            let bad_opts = GameOptions {
                mouse_sensitivity: bad_sens,
                invert_mouse_y: true,
                ..GameOptions::default()
            };
            tracker.on_raw_mouse_motion(10.0, 4.0, true);
            let tick_safe = tracker.take_tick_input_with_options(&bad_opts);
            assert!(tick_safe.look_yaw_delta.is_finite());
            assert!(tick_safe.look_pitch_delta.is_finite());
            assert!((tick_safe.look_yaw_delta - (10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
            assert!((tick_safe.look_pitch_delta - (-4.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
        }
    }

    #[test]
    fn manual_transmission_forwarded_through_gameplay_input_into_vehicle_drive_step() {
        use lhr_engine::session_vehicle_audio_bridge::{
            step_vehicle_drive_with_input, VehicleDriveInput, VehicleDriveParams, VehicleDriveState,
        };

        let mut tracker = InteractiveInputTracker::default();
        let manual_opts = GameOptions {
            manual_transmission: true,
            ..GameOptions::default()
        };
        assert!(!tracker.on_key(KeyCode::KeyW, ElementState::Pressed, false, false));

        let params = VehicleDriveParams::default();
        let mut drive_state = VehicleDriveState::default();

        // Shift from neutral (0) to 1st gear via KeyX and accelerate hard.
        assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, false, false));
        let shift1_input = tracker.take_tick_input_with_options(&manual_opts);
        assert!(shift1_input.manual_transmission);
        assert_eq!(shift1_input.manual_shift_delta, 1);

        let out1 = step_vehicle_drive_with_input(
            &mut drive_state,
            &params,
            VehicleDriveInput {
                throttle: shift1_input.forward,
                brake: shift1_input.backward,
                handbrake: shift1_input.handbrake,
                steer: shift1_input.right - shift1_input.left,
                manual_transmission: shift1_input.manual_transmission,
                manual_shift_delta: shift1_input.manual_shift_delta,
                fuel_empty: false,
            },
            1.0 / 60.0,
        );
        assert_eq!(out1.gear, 1);

        // Hold full throttle for 3 seconds without shifting: manual transmission holds gear 1.
        for _ in 0..180 {
            let hold_input = tracker.take_tick_input_with_options(&manual_opts);
            assert!(hold_input.manual_transmission);
            assert_eq!(hold_input.manual_shift_delta, 0);
            let out = step_vehicle_drive_with_input(
                &mut drive_state,
                &params,
                VehicleDriveInput {
                    throttle: hold_input.forward,
                    brake: hold_input.backward,
                    handbrake: hold_input.handbrake,
                    steer: hold_input.right - hold_input.left,
                    manual_transmission: hold_input.manual_transmission,
                    manual_shift_delta: hold_input.manual_shift_delta,
                    fuel_empty: false,
                },
                1.0 / 60.0,
            );
            assert_eq!(out.gear, 1);
        }

        // Shift up to 2nd gear via PageUp, then down back to 1st gear via KeyV.
        assert!(!tracker.on_key(KeyCode::PageUp, ElementState::Pressed, false, false));
        let up_input = tracker.take_tick_input_with_options(&manual_opts);
        assert_eq!(up_input.manual_shift_delta, 1);
        let out_up = step_vehicle_drive_with_input(
            &mut drive_state,
            &params,
            VehicleDriveInput {
                throttle: up_input.forward,
                brake: up_input.backward,
                handbrake: up_input.handbrake,
                steer: up_input.right - up_input.left,
                manual_transmission: up_input.manual_transmission,
                manual_shift_delta: up_input.manual_shift_delta,
                fuel_empty: false,
            },
            1.0 / 60.0,
        );
        assert_eq!(out_up.gear, 2);

        assert!(!tracker.on_key(KeyCode::KeyV, ElementState::Pressed, false, false));
        let down_input = tracker.take_tick_input_with_options(&manual_opts);
        assert_eq!(down_input.manual_shift_delta, -1);
        let out_down = step_vehicle_drive_with_input(
            &mut drive_state,
            &params,
            VehicleDriveInput {
                throttle: down_input.forward,
                brake: down_input.backward,
                handbrake: down_input.handbrake,
                steer: down_input.right - down_input.left,
                manual_transmission: down_input.manual_transmission,
                manual_shift_delta: down_input.manual_shift_delta,
                fuel_empty: false,
            },
            1.0 / 60.0,
        );
        assert_eq!(out_down.gear, 1);
    }

    #[test]
    fn fmv_video_candidates_and_resolution_handle_konec_intermezzo05_and_missing_gracefully() {
        let konec = fmv_video_candidates_for_mission("fmv konec");
        assert!(konec.iter().any(|c| c == "konec"));
        assert!(konec.iter().any(|c| c == "fmv konec"));

        let inter05 = fmv_video_candidates_for_mission("FMV intermezzo05");
        assert!(inter05.iter().any(|c| c == "intermezzo05"));
        assert!(inter05.iter().any(|c| c == "fmv intermezzo05"));

        assert!(fmv_video_candidates_for_mission("MISE01").is_empty());
        assert!(fmv_video_candidates_for_mission("freeride").is_empty());

        let tmp =
            std::env::temp_dir().join(format!("lhr-m58-fmv-resolve-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("videos")).unwrap();

        // Missing files return None cleanly so callers fall straight through to 3D scenes.
        assert_eq!(resolve_mission_fmv_video(&tmp, "fmv konec"), None);
        assert_eq!(resolve_mission_fmv_video(&tmp, "fmv intermezzo05"), None);

        // Matching .bik / .avi files resolve automatically.
        let konec_bik = tmp.join("videos").join("konec.bik");
        std::fs::write(&konec_bik, b"BIKi").unwrap();
        let resolved_konec = resolve_mission_fmv_video(&tmp, "fmv konec").unwrap();
        assert_eq!(resolved_konec.0, "konec");
        assert_eq!(resolved_konec.1, konec_bik);

        let inter05_avi = tmp.join("videos").join("intermezzo05.avi");
        std::fs::write(&inter05_avi, b"RIFF").unwrap();
        let resolved_inter = resolve_mission_fmv_video(&tmp, "fmv intermezzo05").unwrap();
        assert_eq!(resolved_inter.0, "intermezzo05");
        assert_eq!(resolved_inter.1, inter05_avi);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn in_window_fmv_state_machine_advances_queue_and_skips_cleanly_on_all_triggers() {
        #[derive(Debug)]
        struct MockPlayer {
            stopped: bool,
        }

        // Natural progression skips missing entries and advances logo1 -> logo2 -> Idle.
        let mut sm: InWindowFmvStateMachine<MockPlayer> = InWindowFmvStateMachine::new();
        assert_eq!(sm.phase(), InWindowFmvPhase::Idle);
        sm.enqueue("missing_logo", None);
        sm.enqueue("logo1", Some((800.0, 600.0)));
        sm.enqueue("logo2", Some((704.0, 400.0)));

        let open = |entry: &QueuedFmvEntry| {
            (entry.name != "missing_logo").then_some(MockPlayer { stopped: false })
        };
        assert!(sm.start_next_available(open));
        assert_eq!(
            sm.phase(),
            InWindowFmvPhase::Playing {
                name: "logo1".to_string()
            }
        );

        // Non-skip key is consumed without ending FMV playback.
        let mut stop_calls = 0usize;
        assert!(sm.handle_skip_input(FmvSkipInput::Key(KeyCode::KeyW), |p| {
            p.stopped = true;
            stop_calls += 1;
        }));
        assert_eq!(stop_calls, 0);
        assert!(sm.is_active());

        // Natural EOF advances cleanly from logo1 -> logo2 -> Idle.
        assert!(sm.finish_current_and_advance(
            |p| {
                p.stopped = true;
                stop_calls += 1;
            },
            open
        ));
        assert_eq!(stop_calls, 1);
        assert_eq!(
            sm.phase(),
            InWindowFmvPhase::Playing {
                name: "logo2".to_string()
            }
        );
        assert!(!sm.finish_current_and_advance(
            |p| {
                p.stopped = true;
                stop_calls += 1;
            },
            open
        ));
        assert_eq!(stop_calls, 2);
        assert_eq!(sm.phase(), InWindowFmvPhase::Idle);

        // Esc, Space, Enter, NumpadEnter, and MouseClick immediately skip and clear queue.
        for trigger in [
            FmvSkipInput::Key(KeyCode::Escape),
            FmvSkipInput::Key(KeyCode::Space),
            FmvSkipInput::Key(KeyCode::Enter),
            FmvSkipInput::Key(KeyCode::NumpadEnter),
            FmvSkipInput::MouseClick,
        ] {
            sm.enqueue("logo1", None);
            sm.enqueue("logo3", None);
            assert!(sm.start_next_available(open));
            assert!(sm.is_active());
            let mut skipped = false;
            assert!(sm.handle_skip_input(trigger, |p| {
                p.stopped = true;
                skipped = true;
            }));
            assert!(skipped, "trigger {trigger:?} must invoke stop callback");
            assert_eq!(sm.phase(), InWindowFmvPhase::Idle);
            assert!(
                !sm.start_next_available(open),
                "remaining queue must be cleared on skip"
            );
        }
    }

    #[test]
    fn blit_video_frame_letterboxed_into_reuses_allocation_and_matches_reference() {
        let src_w = 4u32;
        let src_h = 2u32;
        let dst_w = 8u32;
        let dst_h = 6u32;
        let rect = lhr_engine::video_player::compute_play_logo_rect(
            dst_w,
            dst_h,
            src_w as f32,
            src_h as f32,
        );
        let frame_a: Vec<u8> = (0..(src_w * src_h * 4) as usize)
            .map(|i| ((i * 19) & 0xff) as u8)
            .collect();
        let frame_b: Vec<u8> = (0..(src_w * src_h * 4) as usize)
            .map(|i| ((i * 37 + 11) & 0xff) as u8)
            .collect();

        let mut reusable = Vec::new();
        clear_fmv_canvas_opaque_black(&mut reusable, dst_w, dst_h);
        blit_video_frame_letterboxed_into(
            &frame_a,
            src_w,
            src_h,
            dst_w,
            dst_h,
            rect,
            &mut reusable,
        );
        let expected_a = lhr_engine::video_player::blit_video_frame_letterboxed(
            &frame_a, src_w, src_h, dst_w, dst_h, rect,
        );
        assert_eq!(reusable, expected_a);

        let ptr_before = reusable.as_ptr();
        let cap_before = reusable.capacity();
        blit_video_frame_letterboxed_into(
            &frame_b,
            src_w,
            src_h,
            dst_w,
            dst_h,
            rect,
            &mut reusable,
        );
        assert_eq!(reusable.as_ptr(), ptr_before);
        assert_eq!(reusable.capacity(), cap_before);
        let expected_b = lhr_engine::video_player::blit_video_frame_letterboxed(
            &frame_b, src_w, src_h, dst_w, dst_h, rect,
        );
        assert_eq!(reusable, expected_b);
    }

    #[test]
    fn m60c_can_save_session_unlocked_for_native_vm_chapters_and_disabled_for_menu() {
        let root =
            std::env::temp_dir().join(format!("lhr-m60c-can-save-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();

        for playable in [
            "MISE01",
            "mise02-ulicka",
            "mise04-mesto",
            "mise11-vila",
            "freeride",
        ] {
            session.enable_mise01_mission(playable, [0.0; 3], 0.0);
            assert!(
                can_save_session(&session),
                "can_save_session must be enabled for playable chapter '{playable}'"
            );
        }

        for non_playable in ["00menu", "00MENU", "fmv", "fmv_intro", ""] {
            session.enable_mise01_mission(non_playable, [0.0; 3], 0.0);
            assert!(
                !can_save_session(&session),
                "can_save_session must be disabled for non-playable scene '{non_playable}'"
            );
        }

        session.enable_mise01_mission("MISE01", [0.0; 3], 0.0);
        session.gameplay_tick_state_mut().combat.game_over = true;
        assert!(!can_save_session(&session));

        session.discard_terminal().unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn m60c_cross_mission_load_returns_load_saved_mission_and_caches_overlay_texture() {
        use lhr_engine::binary_savegame::{BinarySaveSnapshot, BinaryVmProgramFullState};

        let mut snap = BinarySaveSnapshot {
            mission_name: "mise04-mesto".to_string(),
            cash_usd: 500,
            ..Default::default()
        };
        snap.player.health = 90;
        snap.player.max_health = 100;
        snap.extensions
            .vm_programs_full
            .push(BinaryVmProgramFullState {
                kind: 2,
                owner_name: "main_script".to_string(),
                owner_id: 0,
                pc: 7,
                ai_priority: 50,
                ..Default::default()
            });

        // Same mission -> None (in-place restore).
        assert_eq!(
            resolve_slot_load_transition(snap.clone(), "MISE04-MESTO").unwrap(),
            None
        );
        // Different active mission -> InteractiveExitReason::LoadSavedMission.
        assert_eq!(
            resolve_slot_load_transition(snap.clone(), "MISE01").unwrap(),
            Some(InteractiveExitReason::LoadSavedMission {
                mission_name: "mise04-mesto".to_string(),
                snapshot: Box::new(snap.clone()),
            })
        );
        assert_eq!(
            resolve_slot_load_transition(snap.clone(), "freeride").unwrap(),
            Some(InteractiveExitReason::LoadSavedMission {
                mission_name: "mise04-mesto".to_string(),
                snapshot: Box::new(snap),
            })
        );

        // Verify load_cutscene_overlay_texture decodes and caches maps/*.tga.
        let root =
            std::env::temp_dir().join(format!("lhr-m60c-overlay-tex-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("maps")).unwrap();
        // Minimal 2x2 uncompressed 32-bit BGRA TGA (top-left origin).
        let mut tga = vec![0u8; 18 + 2 * 2 * 4];
        tga[2] = 2;
        tga[12] = 2;
        tga[14] = 2;
        tga[16] = 32;
        tga[17] = 0x20;
        for px in tga[18..].as_chunks_mut::<4>().0 {
            *px = [10, 40, 220, 255];
        }
        std::fs::write(root.join("maps/newspaper.tga"), &tga).unwrap();

        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut cache = std::collections::BTreeMap::new();
        let first = load_cutscene_overlay_texture(&installation, &mut cache, "newspaper.tga")
            .expect("newspaper.tga must decode from maps/");
        assert_eq!((first.width, first.height), (2, 2));
        let second = load_cutscene_overlay_texture(&installation, &mut cache, "NEWSPAPER.TGA")
            .expect("cached hit");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(load_cutscene_overlay_texture(&installation, &mut cache, "missing.tga").is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn m61c_input_bindings_siren_melee_block_and_turn_signals() {
        let mut tracker = InteractiveInputTracker::default();

        // KeyK edge-triggers police siren toggle for one tick only.
        assert!(!tracker.on_key(KeyCode::KeyK, ElementState::Pressed, false, false));
        let t1 = tracker.take_tick_input();
        assert!(t1.siren_toggle_pressed);
        assert_eq!(t1.turn_signal_delta, 0);
        assert!(!t1.melee_block_held);
        let t2 = tracker.take_tick_input();
        assert!(!t2.siren_toggle_pressed);
        assert!(!tracker.on_key(KeyCode::KeyK, ElementState::Released, false, false));

        // KeyB holds melee_block_held until released.
        assert!(!tracker.on_key(KeyCode::KeyB, ElementState::Pressed, false, false));
        assert!(tracker.take_tick_input().melee_block_held);
        assert!(tracker.take_tick_input().melee_block_held);
        assert!(!tracker.on_key(KeyCode::KeyB, ElementState::Released, false, false));
        assert!(!tracker.take_tick_input().melee_block_held);

        // Right mouse button also holds melee_block_held until released.
        tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
        assert!(tracker.take_tick_input().melee_block_held);
        tracker.on_mouse_button(MouseButton::Right, ElementState::Released);
        assert!(!tracker.take_tick_input().melee_block_held);

        // KeyComma (-1 left) and KeyPeriod (+1 right) edge-trigger manual turn signals.
        assert!(!tracker.on_key(KeyCode::Comma, ElementState::Pressed, false, false));
        assert_eq!(tracker.take_tick_input().turn_signal_delta, -1);
        assert_eq!(tracker.take_tick_input().turn_signal_delta, 0);
        assert!(!tracker.on_key(KeyCode::Comma, ElementState::Released, false, false));

        assert!(!tracker.on_key(KeyCode::Period, ElementState::Pressed, false, false));
        assert_eq!(tracker.take_tick_input().turn_signal_delta, 1);
        assert_eq!(tracker.take_tick_input().turn_signal_delta, 0);
        assert!(!tracker.on_key(KeyCode::Period, ElementState::Released, false, false));

        // Focus loss clears held block and pending edge triggers.
        assert!(!tracker.on_key(KeyCode::KeyK, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::Comma, ElementState::Pressed, false, false));
        assert!(!tracker.on_key(KeyCode::KeyB, ElementState::Pressed, false, false));
        tracker.on_focus_lost();
        let after_blur = tracker.take_tick_input();
        assert!(!after_blur.siren_toggle_pressed);
        assert_eq!(after_blur.turn_signal_delta, 0);
        assert!(!after_blur.melee_block_held);
    }

    #[test]
    fn present_mode_for_vsync_maps_to_auto_vsync_and_no_vsync() {
        assert_eq!(present_mode_for_vsync(true), wgpu::PresentMode::AutoVsync);
        assert_eq!(
            present_mode_for_vsync(false),
            wgpu::PresentMode::AutoNoVsync
        );
    }

    #[test]
    fn key_code_to_token_covers_standard_and_preset_keys() {
        assert_eq!(key_code_to_token(KeyCode::KeyA), Some("KeyA"));
        assert_eq!(key_code_to_token(KeyCode::KeyE), Some("KeyE"));
        assert_eq!(key_code_to_token(KeyCode::KeyZ), Some("KeyZ"));
        assert_eq!(key_code_to_token(KeyCode::Digit0), Some("Digit0"));
        assert_eq!(key_code_to_token(KeyCode::Digit9), Some("Digit9"));
        assert_eq!(key_code_to_token(KeyCode::Space), Some("Space"));
        assert_eq!(key_code_to_token(KeyCode::ControlLeft), Some("ControlLeft"));
        assert_eq!(
            key_code_to_token(KeyCode::ControlRight),
            Some("ControlRight")
        );
        assert_eq!(key_code_to_token(KeyCode::ShiftLeft), Some("ShiftLeft"));
        assert_eq!(key_code_to_token(KeyCode::ShiftRight), Some("ShiftRight"));
        assert_eq!(key_code_to_token(KeyCode::PageUp), Some("PageUp"));
        assert_eq!(key_code_to_token(KeyCode::PageDown), Some("PageDown"));
        assert_eq!(key_code_to_token(KeyCode::F1), Some("F1"));
        assert_eq!(key_code_to_token(KeyCode::F6), Some("F6"));
        assert_eq!(key_code_to_token(KeyCode::F7), Some("F7"));
        assert_eq!(key_code_to_token(KeyCode::F12), Some("F12"));
        assert_eq!(key_code_to_token(KeyCode::Tab), Some("Tab"));
        assert_eq!(key_code_to_token(KeyCode::Comma), Some("Comma"));
        assert_eq!(key_code_to_token(KeyCode::Period), Some("Period"));
        assert_eq!(key_code_to_token(KeyCode::BracketLeft), Some("BracketLeft"));
        assert_eq!(
            key_code_to_token(KeyCode::BracketRight),
            Some("BracketRight")
        );
        assert_eq!(key_code_to_token(KeyCode::ArrowUp), Some("ArrowUp"));
        assert_eq!(key_code_to_token(KeyCode::ArrowDown), Some("ArrowDown"));
        assert_eq!(key_code_to_token(KeyCode::ArrowLeft), Some("ArrowLeft"));
        assert_eq!(key_code_to_token(KeyCode::ArrowRight), Some("ArrowRight"));
        assert_eq!(key_code_to_token(KeyCode::Numpad0), Some("Numpad0"));
        assert_eq!(key_code_to_token(KeyCode::Backspace), Some("Backspace"));
        assert_eq!(key_code_to_token(KeyCode::Slash), Some("Slash"));
        assert_eq!(key_code_to_token(KeyCode::Semicolon), Some("Semicolon"));
        assert_eq!(key_code_to_token(KeyCode::Quote), Some("Quote"));
    }

    #[test]
    fn custom_rebound_key_bindings_trigger_gameplay_and_city_service_actions() {
        let mut options = GameOptions::default();
        assert!(options
            .key_bindings
            .rebind(BindableAction::Interact, "KeyF"));
        assert!(options.key_bindings.rebind(BindableAction::Reload, "KeyT"));
        assert!(options
            .key_bindings
            .rebind(BindableAction::SniperScope, "KeyY"));
        assert!(options
            .key_bindings
            .rebind(BindableAction::HandbrakeJump, "KeyJ"));
        assert!(options.key_bindings.rebind(BindableAction::Crouch, "KeyC"));
        assert!(options
            .key_bindings
            .rebind(BindableAction::PoliceSiren, "KeyP"));
        assert!(options
            .key_bindings
            .rebind(BindableAction::MeleeBlock, "KeyM"));
        assert!(options.key_bindings.rebind(BindableAction::ShiftUp, "KeyU"));
        assert!(options
            .key_bindings
            .rebind(BindableAction::ShiftDown, "KeyI"));
        assert!(options
            .key_bindings
            .rebind(BindableAction::RadioNext, "Digit8"));
        assert!(options
            .key_bindings
            .rebind(BindableAction::RadioPrev, "Digit7"));
        assert!(options.key_bindings.rebind(BindableAction::Garage, "F9"));
        assert!(options.key_bindings.rebind(BindableAction::Gunshop, "F10"));

        let mut tracker = InteractiveInputTracker::default();

        // Old classic keys no longer trigger rebound actions.
        assert!(!tracker.on_key_with_bindings(
            KeyCode::KeyE,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        assert!(!tracker.on_key_with_bindings(
            KeyCode::KeyR,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        assert!(!tracker.on_key_with_bindings(
            KeyCode::KeyK,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        assert!(!tracker.on_key_with_bindings(
            KeyCode::KeyX,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        assert!(!tracker.on_key_with_bindings(
            KeyCode::Space,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        assert!(!tracker.on_key_with_bindings(
            KeyCode::ControlLeft,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        assert!(!tracker.on_key_with_bindings(
            KeyCode::KeyB,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        let ignored = tracker.take_tick_input_with_options(&options);
        assert!(!ignored.enter_exit_car_pressed);
        assert!(!ignored.reload_weapon);
        assert!(!ignored.siren_toggle_pressed);
        assert_eq!(ignored.manual_shift_delta, 0);
        assert!(!ignored.jump_pressed);
        assert!(!ignored.handbrake);
        assert!(!ignored.crouch);
        assert!(!ignored.melee_block_held);
        assert_eq!(tracker.take_radio_delta(), 0);
        tracker.on_focus_lost();

        // Custom rebound keys trigger Interact, Reload, SniperScope, PoliceSiren, ShiftUp,
        // HandbrakeJump, Crouch, MeleeBlock, and RadioNext cleanly without leaking fixed defaults.
        for key in [
            KeyCode::KeyF,
            KeyCode::KeyT,
            KeyCode::KeyY,
            KeyCode::KeyP,
            KeyCode::KeyU,
            KeyCode::KeyJ,
            KeyCode::KeyC,
            KeyCode::KeyM,
            KeyCode::Digit8,
        ] {
            assert!(!tracker.on_key_with_bindings(
                key,
                ElementState::Pressed,
                false,
                false,
                &options.key_bindings,
            ));
        }
        let custom = tracker.take_tick_input_with_options(&options);
        assert!(custom.enter_exit_car_pressed);
        assert!(
            !custom.fire_weapon,
            "rebound Interact on KeyF must not double-fire fixed KeyF weapon fire"
        );
        assert!(custom.reload_weapon);
        assert!(custom.retry_game_over);
        assert!(custom.toggle_sniper_scope_pressed);
        assert!(custom.siren_toggle_pressed);
        assert_eq!(custom.manual_shift_delta, 1);
        assert!(custom.jump_pressed);
        assert!(custom.handbrake);
        assert!(custom.crouch);
        assert!(
            !custom.camera_cycle_pressed,
            "rebound Crouch on KeyC must not double-trigger fixed KeyC camera cycle"
        );
        assert!(custom.melee_block_held);
        assert_eq!(tracker.take_radio_delta(), 1);

        // ShiftDown and RadioPrev custom bindings.
        assert!(!tracker.on_key_with_bindings(
            KeyCode::KeyI,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        assert!(!tracker.on_key_with_bindings(
            KeyCode::Digit7,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        let down = tracker.take_tick_input_with_options(&options);
        assert_eq!(down.manual_shift_delta, -1);
        assert_eq!(tracker.take_radio_delta(), -1);

        // City service hotkeys Garage (rebound to F9) and Gunshop (rebound to F10).
        assert_eq!(
            resolve_city_service_hotkey(&options.key_bindings, KeyCode::F6),
            None
        );
        assert_eq!(
            resolve_city_service_hotkey(&options.key_bindings, KeyCode::F7),
            None
        );
        assert_eq!(
            resolve_city_service_hotkey(&options.key_bindings, KeyCode::F9),
            Some(CityServiceKind::SalieriGarage)
        );
        assert_eq!(
            resolve_city_service_hotkey(&options.key_bindings, KeyCode::F10),
            Some(CityServiceKind::YellowPeteGunshop)
        );
        assert_eq!(
            resolve_city_service_hotkey(&KeyBindings::default(), KeyCode::F6),
            Some(CityServiceKind::SalieriGarage)
        );
        assert_eq!(
            resolve_city_service_hotkey(&KeyBindings::default(), KeyCode::F7),
            Some(CityServiceKind::YellowPeteGunshop)
        );
    }

    #[test]
    fn fmv_active_gates_pending_mission_change_and_campaign_finished() {
        let mut fmv: InWindowFmvStateMachine<()> = InWindowFmvStateMachine::new();
        assert!(!fmv.is_active());
        assert_eq!(
            gate_pending_mission_change(&fmv, false, false, Some("mise01")),
            Some("mise01")
        );
        assert!(gate_campaign_finished(&fmv, false, true));

        // While an FMV (e.g. PLAY_AVI_INTRO or `fmv konec`) is active, both
        // pending_mission_change and campaign_finished must stay gated.
        fmv.enqueue("konec", None);
        assert!(fmv.start_next_available(|_| Some(())));
        assert!(fmv.is_active());
        assert_eq!(
            gate_pending_mission_change(&fmv, false, false, Some("mise01")),
            None
        );
        assert!(!gate_campaign_finished(&fmv, false, true));

        // Once the FMV finishes or is skipped, mission transition / campaign
        // completion resumes cleanly.
        assert!(!fmv.finish_current_and_advance(|_| {}, |_| None));
        assert!(!fmv.is_active());
        assert_eq!(
            gate_pending_mission_change(&fmv, false, false, Some("mise01")),
            Some("mise01")
        );
        assert!(gate_campaign_finished(&fmv, false, true));

        // Script menu / error gates remain honored when FMV is idle.
        assert_eq!(
            gate_pending_mission_change(&fmv, true, false, Some("mise01")),
            None
        );
        assert_eq!(
            gate_pending_mission_change(&fmv, false, true, Some("mise01")),
            None
        );
        assert!(!gate_campaign_finished(&fmv, true, true));
    }

    #[test]
    fn fmv_clock_accumulator_preserves_sub_ms_remainder_and_caps_hitches() {
        let t0 = Instant::now();
        let mut last_tick: Option<Instant> = None;

        // First sample establishes baseline and advances by 0 ms.
        assert_eq!(advance_fmv_clock_ms(&mut last_tick, t0), 0);
        assert_eq!(last_tick, Some(t0));

        // Simulate VSync OFF at 2500 FPS (0.4 ms per tick): 25 ticks = 10.0 ms wall time.
        // Without sub-ms retention, every tick would compute 0 ms and freeze on frame 0.
        let mut total_ms = 0u32;
        for step in 1..=25u64 {
            let now = t0 + Duration::from_micros(step * 400);
            total_ms += advance_fmv_clock_ms(&mut last_tick, now);
        }
        assert_eq!(total_ms, 10);

        // A long hitch (> 250 ms) caps the step to 250 ms and snaps `last_tick = Some(now)`
        // so subsequent normal ticks do not drain a stale backlog.
        let after_hitch = t0 + Duration::from_millis(620);
        assert_eq!(
            advance_fmv_clock_ms(&mut last_tick, after_hitch),
            MAX_FMV_STEP_DELTA_MS
        );
        assert_eq!(last_tick, Some(after_hitch));
        assert_eq!(
            advance_fmv_clock_ms(&mut last_tick, after_hitch + Duration::from_millis(16)),
            16
        );

        // Pacing interval stays cleanly bounded for standard, high-FPS, and non-finite rates.
        assert_eq!(fmv_frame_interval(25.0), Duration::from_millis(16));
        assert_eq!(fmv_frame_interval(30.0), Duration::from_millis(16));
        assert_eq!(fmv_frame_interval(60.0), Duration::from_millis(16));
        assert_eq!(fmv_frame_interval(120.0), Duration::from_millis(8));
        assert_eq!(fmv_frame_interval(f32::NAN), Duration::from_millis(16));
    }

    #[test]
    fn rebound_crouch_and_melee_block_do_not_double_trigger_and_left_handed_preset_uses_arrows() {
        // Rebinding Crouch/MeleeBlock/Garage/Gunshop onto hardcoded camera/action keys
        // must never double-trigger the fixed action.
        let mut options = GameOptions::default();
        assert!(options.key_bindings.rebind(BindableAction::Crouch, "KeyC"));
        assert!(options
            .key_bindings
            .rebind(BindableAction::MeleeBlock, "KeyF"));
        assert!(options.key_bindings.rebind(BindableAction::Garage, "KeyL"));
        assert!(options.key_bindings.rebind(BindableAction::Gunshop, "KeyQ"));

        let mut tracker = InteractiveInputTracker::default();
        for key in [KeyCode::KeyC, KeyCode::KeyF, KeyCode::KeyL, KeyCode::KeyQ] {
            assert!(!tracker.on_key_with_bindings(
                key,
                ElementState::Pressed,
                false,
                false,
                &options.key_bindings,
            ));
        }
        let rebound_tick = tracker.take_tick_input_with_options(&options);
        assert!(rebound_tick.crouch);
        assert!(!rebound_tick.camera_cycle_pressed);
        assert!(rebound_tick.melee_block_held);
        assert!(!rebound_tick.fire_weapon);
        assert!(!rebound_tick.toggle_headlights);
        assert!(!rebound_tick.toggle_holster);

        // Also check MeleeBlock rebound onto KeyG (medkit).
        tracker.on_focus_lost();
        assert!(options
            .key_bindings
            .rebind(BindableAction::MeleeBlock, "KeyG"));
        assert!(!tracker.on_key_with_bindings(
            KeyCode::KeyG,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
        let block_g_tick = tracker.take_tick_input_with_options(&options);
        assert!(block_g_tick.melee_block_held);
        assert!(!block_g_tick.use_medkit_pressed);

        // "Šipky / Levák" preset maps Arrow keys to movement, WASD to camera orbit,
        // and prevents ShiftRight from colliding sprint vs handbrake.
        let left_handed_opts = GameOptions {
            key_bindings: KeyBindings::arrows_left_handed(),
            ..GameOptions::default()
        };
        assert!(left_handed_opts.key_bindings.is_left_handed_preset());

        let mut lh_tracker = InteractiveInputTracker::default();
        assert!(!lh_tracker.on_key_with_bindings(
            KeyCode::ArrowUp,
            ElementState::Pressed,
            false,
            false,
            &left_handed_opts.key_bindings,
        ));
        assert!(!lh_tracker.on_key_with_bindings(
            KeyCode::ArrowLeft,
            ElementState::Pressed,
            false,
            false,
            &left_handed_opts.key_bindings,
        ));
        let move_tick = lh_tracker.take_tick_input_with_options(&left_handed_opts);
        assert_eq!(move_tick.forward, 1.0);
        assert_eq!(move_tick.backward, 0.0);
        assert_eq!(move_tick.left, 1.0);
        assert_eq!(move_tick.right, 0.0);
        assert_eq!(move_tick.look_yaw_delta, 0.0);
        assert_eq!(move_tick.look_pitch_delta, 0.0);

        lh_tracker.on_focus_lost();
        assert!(!lh_tracker.on_key_with_bindings(
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
            &left_handed_opts.key_bindings,
        ));
        assert!(!lh_tracker.on_key_with_bindings(
            KeyCode::ArrowRight,
            ElementState::Pressed,
            false,
            false,
            &left_handed_opts.key_bindings,
        ));
        assert!(!lh_tracker.on_key_with_bindings(
            KeyCode::KeyD,
            ElementState::Pressed,
            false,
            false,
            &left_handed_opts.key_bindings,
        ));
        assert!(!lh_tracker.on_key_with_bindings(
            KeyCode::KeyW,
            ElementState::Pressed,
            false,
            false,
            &left_handed_opts.key_bindings,
        ));
        let orbit_tick = lh_tracker.take_tick_input_with_options(&left_handed_opts);
        assert_eq!(orbit_tick.forward, 0.0);
        assert_eq!(orbit_tick.backward, 1.0);
        assert_eq!(orbit_tick.left, 0.0);
        assert_eq!(orbit_tick.right, 1.0);
        assert!(orbit_tick.look_yaw_delta > 0.0);
        assert!(orbit_tick.look_pitch_delta > 0.0);

        // ShiftRight triggers HandbrakeJump without conflicting sprint_or_handbrake;
        // ShiftLeft still triggers sprint_or_handbrake independently.
        lh_tracker.on_focus_lost();
        assert!(!lh_tracker.on_key_with_bindings(
            KeyCode::ShiftRight,
            ElementState::Pressed,
            false,
            false,
            &left_handed_opts.key_bindings,
        ));
        let rshift_tick = lh_tracker.take_tick_input_with_options(&left_handed_opts);
        assert!(rshift_tick.handbrake);
        assert!(rshift_tick.jump_pressed);
        assert!(
            !rshift_tick.sprint_or_handbrake,
            "ShiftRight bound to HandbrakeJump must not simultaneously trigger sprint"
        );

        lh_tracker.on_focus_lost();
        assert!(!lh_tracker.on_key_with_bindings(
            KeyCode::ShiftLeft,
            ElementState::Pressed,
            false,
            false,
            &left_handed_opts.key_bindings,
        ));
        let lshift_tick = lh_tracker.take_tick_input_with_options(&left_handed_opts);
        assert!(lshift_tick.sprint_or_handbrake);
        assert!(!lshift_tick.handbrake);
    }
}
