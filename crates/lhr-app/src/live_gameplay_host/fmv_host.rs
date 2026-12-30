//! In-window skippable FMV playback state machine, letterboxed frame blitter,
//! and DX12 fullscreen quad presenter shared by `MainShellApp` and
//! `LiveGameplaySessionController`.
#![forbid(unsafe_code)]

use super::FIXED_TICK_MS;
use crate::loading_surface::LoadingSwapchain;
use lhr_render::{Mesh, Renderer, Scene, Vertex};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{keyboard::KeyCode, window::Window};

/// Canonical 16:9 letterboxed presentation canvas for in-window FMV playback.
pub(crate) const FMV_CANVAS_SIZE: [u32; 2] = [1280, 720];

/// Short Czech HUD status toast shown once when a retail `.bik`/`.avi` FMV is
/// skipped because optional `ffmpeg`/`ffprobe` is not installed on `PATH`.
pub(crate) const FMV_MISSING_FFMPEG_TOAST: &str = "FMV přeskočeno — chybí volitelný ffmpeg";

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

/// Resolves the first matching video file for an FMV mission scene from loose
/// files under `root` or DTA archives in `installation`.
#[allow(dead_code)]
pub(crate) fn resolve_mission_fmv_video_from_installation(
    installation: &lhr_assets::Installation,
    root: &Path,
    mission: &str,
) -> Option<(String, lhr_engine::video_player::ResolvedVideoFile)> {
    for candidate in fmv_video_candidates_for_mission(mission) {
        if let Some(resolved) =
            lhr_engine::video_player::resolve_video_from_installation(installation, root, &candidate)
        {
            return Some((candidate, resolved));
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

/// Typed outcome of attempting to open one queued FMV entry.
#[derive(Debug)]
pub(crate) enum FmvOpenOutcome<P> {
    /// Video opened and is ready for frame-timed playback.
    Opened(P),
    /// Video uses a codec requiring optional `ffmpeg`/`ffprobe` on `PATH`.
    MissingExternalTool { hint: String },
    /// Video file was absent or skipped due to a non-fatal error.
    Skipped,
}

impl<P> From<Option<P>> for FmvOpenOutcome<P> {
    fn from(value: Option<P>) -> Self {
        match value {
            Some(player) => Self::Opened(player),
            None => Self::Skipped,
        }
    }
}

/// Skippable in-window FMV queue and lifecycle state machine shared by
/// [`LiveGameplaySessionController`] and `MainShellApp`.
pub(crate) struct InWindowFmvStateMachine<P> {
    active: Option<(String, P)>,
    /// Optional resolved video file handle kept alive for the duration of the
    /// active FMV (declared after `active` so the player drops and closes file
    /// handles before any extracted DTA temporary file is removed).
    active_video_file: Option<lhr_engine::video_player::ResolvedVideoFile>,
    queue: std::collections::VecDeque<QueuedFmvEntry>,
    logged_missing_ffmpeg_hint: bool,
    pending_status_toast: Option<String>,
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
            active_video_file: None,
            queue: std::collections::VecDeque::new(),
            logged_missing_ffmpeg_hint: false,
            pending_status_toast: None,
        }
    }

    /// Associates a [`lhr_engine::video_player::ResolvedVideoFile`] with the
    /// currently playing FMV so extracted DTA temporary files stay alive while
    /// playback runs and are cleaned up automatically on skip, finish,
    /// shutdown, or drop.
    #[allow(dead_code)]
    pub(crate) fn set_active_video_file(
        &mut self,
        file: Option<lhr_engine::video_player::ResolvedVideoFile>,
    ) {
        self.active_video_file = file;
    }

    /// Returns the resolved video file handle attached to the active FMV, if any.
    #[allow(dead_code)]
    pub(crate) fn active_video_file(
        &self,
    ) -> Option<&lhr_engine::video_player::ResolvedVideoFile> {
        self.active_video_file.as_ref()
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

    /// Logs the actionable missing-`ffmpeg` diagnostic at most once per session
    /// and stages a short Czech HUD status toast without spamming stderr.
    pub(crate) fn record_missing_ffmpeg_hint(&mut self, video_name: &str, hint: &str) -> bool {
        if self.logged_missing_ffmpeg_hint {
            return false;
        }
        self.logged_missing_ffmpeg_hint = true;
        eprintln!("FMV '{video_name}' přeskočeno: {hint}");
        self.pending_status_toast = Some(FMV_MISSING_FFMPEG_TOAST.to_string());
        true
    }

    /// Consumes any staged short Czech HUD status toast emitted when an FMV was
    /// skipped due to missing optional `ffmpeg`.
    pub(crate) fn take_status_toast(&mut self) -> Option<String> {
        self.pending_status_toast.take()
    }

    #[cfg(test)]
    pub(crate) fn logged_missing_ffmpeg_hint(&self) -> bool {
        self.logged_missing_ffmpeg_hint
    }

    pub(crate) fn enqueue(&mut self, name: impl Into<String>, aspect_hint: Option<(f32, f32)>) {
        let name = name.into();
        if !name.trim().is_empty() {
            self.queue.push_back(QueuedFmvEntry { name, aspect_hint });
        }
    }

    /// Pops entries from the queue until one opens cleanly, gracefully skipping
    /// any missing video files or unavailable decoders and logging missing
    /// optional `ffmpeg` diagnostics at most once per session.
    pub(crate) fn start_next_available<R: Into<FmvOpenOutcome<P>>>(
        &mut self,
        mut open: impl FnMut(&QueuedFmvEntry) -> R,
    ) -> bool {
        if self.active.is_some() {
            return true;
        }
        while let Some(entry) = self.queue.pop_front() {
            match open(&entry).into() {
                FmvOpenOutcome::Opened(player) => {
                    self.active = Some((entry.name, player));
                    return true;
                }
                FmvOpenOutcome::MissingExternalTool { hint } => {
                    let _ = self.record_missing_ffmpeg_hint(&entry.name, &hint);
                }
                FmvOpenOutcome::Skipped => {}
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
            self.active_video_file = None;
            self.queue.clear();
        }
        true
    }

    /// Finishes the current video cleanly at natural end-of-stream and starts
    /// the next queued video if any exists.
    pub(crate) fn finish_current_and_advance<R: Into<FmvOpenOutcome<P>>>(
        &mut self,
        on_finish: impl FnOnce(&mut P),
        open: impl FnMut(&QueuedFmvEntry) -> R,
    ) -> bool {
        if let Some((_, mut player)) = self.active.take() {
            on_finish(&mut player);
        }
        self.active_video_file = None;
        self.start_next_available(open)
    }

    /// Stops any active FMV cleanly and drops all queued entries.
    pub(crate) fn shutdown(&mut self, on_stop: impl FnOnce(&mut P)) {
        if let Some((_, mut player)) = self.active.take() {
            on_stop(&mut player);
        }
        self.active_video_file = None;
        self.queue.clear();
    }
}

/// Maximum wall-clock delta (ms) applied to a single FMV playback step before
/// snapping the clock forward so OS hitches or window drags never backlog playback.
pub(super) const MAX_FMV_STEP_DELTA_MS: u32 = 250;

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
    /// Keeps any DTA-extracted temporary video file alive for the lifetime of
    /// `playback`; declared after `playback` so decoder handles close first.
    _resolved_file: Option<lhr_engine::video_player::ResolvedVideoFile>,
    rect: lhr_engine::video_player::VideoRect,
    renderer: Renderer,
    canvas_rgba: Vec<u8>,
    uploaded_frame_index: Option<usize>,
    last_tick: Option<Instant>,
}

impl InWindowFmvPlayer {
    /// Resolves `entry.name` under `root` and opens a streaming/buffered
    /// [`lhr_engine::video_player::InteractiveVideoPlayback`]. Reports missing
    /// optional `ffmpeg`/`ffprobe` via [`FmvOpenOutcome::MissingExternalTool`]
    /// so the state machine logs the actionable diagnostic at most once per
    /// session instead of spamming stderr.
    pub(crate) fn try_open_typed(
        root: &Path,
        entry: &QueuedFmvEntry,
        gpu: lhr_render::RenderDevice,
        format: wgpu::TextureFormat,
        linear: bool,
    ) -> FmvOpenOutcome<Self> {
        Self::try_open_typed_with_installation(None, root, entry, gpu, format, linear)
    }

    /// Resolves `entry.name` from loose files under `root` or (when
    /// `installation` is provided) Mafia `A*.dta` archives, keeping any
    /// extracted temporary file alive until the player closes or drops.
    #[allow(dead_code)]
    pub(crate) fn try_open_typed_with_installation(
        installation: Option<&lhr_assets::Installation>,
        root: &Path,
        entry: &QueuedFmvEntry,
        gpu: lhr_render::RenderDevice,
        format: wgpu::TextureFormat,
        linear: bool,
    ) -> FmvOpenOutcome<Self> {
        let resolved = match installation {
            Some(inst) => lhr_engine::video_player::resolve_video_from_installation(
                inst,
                root,
                &entry.name,
            ),
            None => lhr_engine::video_player::resolve_video_path(root, &entry.name)
                .map(lhr_engine::video_player::ResolvedVideoFile::loose),
        };
        let Some(resolved) = resolved else {
            return FmvOpenOutcome::Skipped;
        };
        Self::open_resolved_typed(resolved, entry, gpu, format, linear)
    }

    fn open_resolved_typed(
        resolved: lhr_engine::video_player::ResolvedVideoFile,
        entry: &QueuedFmvEntry,
        gpu: lhr_render::RenderDevice,
        format: wgpu::TextureFormat,
        linear: bool,
    ) -> FmvOpenOutcome<Self> {
        let mut playback =
            match lhr_engine::video_player::InteractiveVideoPlayback::open_typed(resolved.path()) {
                Ok(playback) => playback,
                Err(error) => {
                    let tls_hint = lhr_engine::video_player::take_last_missing_external_tool_hint();
                    if let Some(hint) = error.missing_external_tool_hint().or(tls_hint) {
                        return FmvOpenOutcome::MissingExternalTool { hint };
                    }
                    eprintln!(
                        "In-window FMV '{}' skipped ({error}); resuming scene",
                        entry.name
                    );
                    return FmvOpenOutcome::Skipped;
                }
            };
        let src_w = playback.width();
        let src_h = playback.height();
        let (sx, sy) = entry.aspect_hint.unwrap_or((src_w as f32, src_h as f32));
        let [dst_w, dst_h] = FMV_CANVAS_SIZE;
        let rect = lhr_engine::video_player::compute_play_logo_rect(dst_w, dst_h, sx, sy);
        let Some(first_frame) = playback.current_frame() else {
            playback.skip();
            return FmvOpenOutcome::Skipped;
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
                return FmvOpenOutcome::Skipped;
            }
        };
        println!(
            "Playing in-window FMV: {} ({}x{} @{:.2}fps streaming={} dta={})",
            resolved.path().display(),
            src_w,
            src_h,
            playback.fps(),
            playback.is_streaming(),
            resolved.is_extracted_from_dta()
        );
        FmvOpenOutcome::Opened(Self {
            playback,
            _resolved_file: Some(resolved),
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
