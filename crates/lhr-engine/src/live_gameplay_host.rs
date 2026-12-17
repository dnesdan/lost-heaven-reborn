//! Live DX12 interactive gameplay host and scripted headless gameplay capture
//! harness over [`MissionLoadSession`].
//!
//! Provides two flagship host entry points over the real session owners:
//! - [`run_scripted_gameplay_capture`]: boots `MISE01` or `freeride` with
//!   color-key alpha cutouts, pre-streams nearest city `cache.bin` blocks,
//!   executes deterministic 16 ms `tick_gameplay` steps for a [`ScriptedAction`],
//!   renders one or more DX12 GPU screenshots with live HUD compositing, and
//!   verifies zero resource leaks after terminal disposal.
//! - [`run_interactive_gameplay_window`]: opens a `1280x720` `winit`/`wgpu`
//!   DX12 window and runs a live 60 FPS interactive gameplay loop (`WASD`,
//!   `Shift`/`Space`, `E`, arrows, `C`, `F12` screenshot with HUD, `Esc` exit)
//!   with incremental GPU draw synchronization and zero-leak disposal on exit.
#![forbid(unsafe_code)]

use lhr_engine::{
    game_camera_projection::GameCameraProjection,
    game_init_order::{InitStep, PresentedFrame},
    game_loadsave_controls::profile_bindings_after_load_save_init,
    game_loadsave_lifecycle::{FreerideState, ProfileFileIntake},
    host_message_pump::HostMessagePumpMode,
    host_scene_adapters::InspectionScreen,
    indicators::IndicatorsState,
    load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame},
    loading_surface::LoadingSwapchain,
    mission_load_session::{
        FreerideAttempt, FreeridePresentation, FreerideRequest, FreerideResult, FreerideRunError,
        FreerideStep, GameTickReport, GameplayInputState, MissionLoadSession, MissionOwnedCounts,
        FREERIDE_MISSION,
    },
    mission_new_game_order::{NewMissionAttempt, NewMissionRequest, NewMissionResult},
    model_loading::{ModelArena, ModelError},
    native_precision::Pc24PrecisionState,
    scene_ownership::SceneKey,
    scene_projection::SceneRenderBackend,
    scene_render::SceneSnapshotSequence,
    session_hud_overlay::{composite_hud_on_png, telemetry_from_session},
    session_input::KeyboardMouseInput,
};
use lhr_render::{Mesh, MeshLighting, RenderMaterial, Renderer, Scene, Vertex};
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
    event::{ElementState, WindowEvent},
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
            _ => Err(format!(
                "Unknown gameplay script '{raw}'; expected idle, walk-forward, drive-forward, drive-turn-right or board-and-drive"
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
    pub captured_paths: Vec<PathBuf>,
    pub owned_counts_after_disposal: MissionOwnedCounts,
    pub zero_leaks: bool,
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
}

impl InteractiveGameplayConfig {
    #[allow(dead_code)]
    pub fn new(root: PathBuf, mission: impl Into<String>) -> Self {
        Self {
            root,
            mission: mission.into(),
            model_directories: vec!["Models".into()],
            freeride_selection: None,
            viewport: DEFAULT_WINDOW_VIEWPORT,
            screenshot_dir: PathBuf::from("."),
            linear_filtering: false,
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

/// Tracks held movement/orbit keys and single-tick edge-triggered actions
/// (`E` enter/exit car, `C` cycle camera, `F12` screenshot) for the interactive
/// DX12 window loop.
#[derive(Clone, Debug, Default)]
pub struct InteractiveInputTracker {
    held: HashSet<KeyCode>,
    pending_enter_exit_car: bool,
    pending_camera_cycle: bool,
    pending_screenshot: bool,
}

impl InteractiveInputTracker {
    /// Process one keyboard event. Returns `true` when `Esc` is newly pressed
    /// to request a clean exit.
    pub fn on_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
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
            match code {
                KeyCode::KeyE => self.pending_enter_exit_car = true,
                KeyCode::KeyC => self.pending_camera_cycle = true,
                KeyCode::F12 => self.pending_screenshot = true,
                KeyCode::Escape => return true,
                _ => {}
            }
        }
        false
    }

    /// Clear all held keys and unconsumed edge triggers on focus loss so no
    /// movement or vehicle action stays latched across window switches.
    pub fn on_focus_lost(&mut self) {
        self.held.clear();
        self.pending_enter_exit_car = false;
        self.pending_camera_cycle = false;
        self.pending_screenshot = false;
    }

    /// Consume input for one fixed 16 ms gameplay tick. Held movement and
    /// camera orbit keys persist until released; `E` and `C` fire for a single
    /// tick only.
    pub fn take_tick_input(&mut self) -> GameplayInputState {
        let forward = f32::from(u8::from(self.held.contains(&KeyCode::KeyW)));
        let backward = f32::from(u8::from(self.held.contains(&KeyCode::KeyS)));
        let left = f32::from(u8::from(self.held.contains(&KeyCode::KeyA)));
        let right = f32::from(u8::from(self.held.contains(&KeyCode::KeyD)));
        let sprint_or_handbrake = self.held.contains(&KeyCode::ShiftLeft)
            || self.held.contains(&KeyCode::ShiftRight)
            || self.held.contains(&KeyCode::Space);
        let yaw_dir = f32::from(u8::from(self.held.contains(&KeyCode::ArrowRight)))
            - f32::from(u8::from(self.held.contains(&KeyCode::ArrowLeft)));
        let pitch_dir = f32::from(u8::from(self.held.contains(&KeyCode::ArrowUp)))
            - f32::from(u8::from(self.held.contains(&KeyCode::ArrowDown)));
        let enter_exit_car_pressed = std::mem::take(&mut self.pending_enter_exit_car);
        let camera_cycle_pressed = std::mem::take(&mut self.pending_camera_cycle);

        GameplayInputState {
            forward,
            backward,
            left,
            right,
            sprint_or_handbrake,
            enter_exit_car_pressed,
            camera_cycle_pressed,
            look_yaw_delta: yaw_dir * CAMERA_ORBIT_YAW_STEP_RAD,
            look_pitch_delta: pitch_dir * CAMERA_ORBIT_PITCH_STEP_RAD,
        }
    }

    /// Consume a pending `F12` live screenshot trigger.
    pub fn take_screenshot_request(&mut self) -> bool {
        std::mem::take(&mut self.pending_screenshot)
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
        || !mission
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(
            "Mission name must contain 1..=64 ASCII letters, digits, underscores or hyphens".into(),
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
        }
    }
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
}

/// Cleanly retire retained program runtimes and run terminal disposal on
/// `session`, returning the post-disposal [`MissionOwnedCounts`].
fn teardown_session(session: &mut MissionLoadSession) -> Result<MissionOwnedCounts, String> {
    session
        .discard_terminal_after_interrupted_init_host()
        .map_err(|error| format!("session terminal disposal failed: {error:?}"))?;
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
    let size = match viewport.map(i32::try_from) {
        [Ok(width), Ok(height)] => [width, height],
        _ => return Err("Viewport extent exceeds signed Scene coordinate range".into()),
    };
    let installation = lhr_assets::Installation::open(root)
        .map_err(|error| format!("Cannot open installation at {}: {error}", root.display()))?;
    let mut session = MissionLoadSession::new(installation, Pc24PrecisionState::new(false))
        .map_err(|error| format!("MissionLoadSession creation failed: {error:?}"))?;

    let mut sequence = SceneSnapshotSequence::default();
    let boot = boot_mission_session_inner(
        &mut session,
        mission,
        model_directories,
        freeride_selection,
        viewport,
        size,
        pump_mode,
        &mut sequence,
    );
    match boot {
        Ok(info) => Ok((session, info, sequence)),
        Err(error) => {
            let cleanup = teardown_session(&mut session);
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
    size: [i32; 2],
    pump_mode: HostMessagePumpMode,
    sequence: &mut SceneSnapshotSequence,
) -> Result<BootInfo, String> {
    // Enable RGBA8 color-key cutouts before world/model texture uploads so
    // trees and foliage render with crisp alpha transparency.
    session
        .enable_scene_color_key_cutout()
        .map_err(|error| format!("Enable scene color-key cutout failed: {error}"))?;
    session
        .select_host_message_pump(pump_mode)
        .map_err(|error| format!("Select host message pump failed: {error}"))?;

    let is_freeride = mission.eq_ignore_ascii_case(FREERIDE_MISSION);
    if is_freeride {
        session
            .read_car_database_for_startup()
            .map_err(|error| format!("Freeride car database intake failed: {error}"))?;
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

    Ok(BootInfo {
        initial_streamed_blocks: initial_stream.blocks_activated,
        initial_streamed_models: initial_stream.models_spawned,
        initial_player_pos,
    })
}

/// Incremental GPU scene synchronizer over [`lhr_render::Renderer`].
///
/// When the mesh topology/texture set is stable across frames, only modified
/// vertex buffers (e.g. moving player/car/wheels) and materials are updated in
/// place; when visibility or city block streaming changes the mesh set, only
/// the differing inner draw range is replaced while preserving cached GPU
/// textures.
#[derive(Default)]
struct SceneGpuSync {
    meshes: Vec<Mesh>,
    has_lighting: Vec<bool>,
}

impl SceneGpuSync {
    fn sync(
        &mut self,
        renderer: &mut Renderer,
        next_meshes: Vec<Mesh>,
        lighting: &[Option<MeshLighting>],
    ) -> Result<(), String> {
        if lighting.len() != next_meshes.len() {
            return Err("Scene snapshot mesh count and lighting count differ".into());
        }
        let old_len = self.meshes.len();
        let next_len = next_meshes.len();
        let (old_range, new_range) = mesh_replacement_ranges(&self.meshes, &next_meshes);
        let prefix = old_range.start;
        let suffix = old_len - old_range.end;
        if !old_range.is_empty() || !new_range.is_empty() {
            renderer.replace_meshes(old_range.clone(), &next_meshes[new_range.clone()])?;
            self.has_lighting
                .splice(old_range, std::iter::repeat_n(false, new_range.len()));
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
                    renderer.set_mesh_lighting(index, mesh_lighting)?;
                    self.has_lighting[index] = true;
                }
                None if self.has_lighting[index] => {
                    renderer.clear_mesh_lighting(index)?;
                    self.has_lighting[index] = false;
                }
                None => {}
            }
        }
        self.meshes = next_meshes;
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

fn capture_frame_with_hud(
    session: &mut MissionLoadSession,
    renderer: &mut Renderer,
    gpu_sync: &mut SceneGpuSync,
    viewport: [u32; 2],
    sequence: &mut SceneSnapshotSequence,
    summary: &TickSummary,
    mission_label: &str,
    camera_mode_label: &'static str,
    path: &Path,
) -> Result<(), String> {
    ensure_parent_dir(path)?;
    let snapshot = session
        .snapshot_loaded_scene(viewport, sequence)
        .map_err(|error| format!("Snapshot loaded scene failed: {error}"))?;
    gpu_sync.sync(renderer, snapshot.scene.meshes, &snapshot.lighting)?;
    renderer
        .capture_scene_frame(viewport[0], viewport[1], &snapshot.frame, path)
        .map_err(|error| {
            format!(
                "DX12 scene frame capture to {} failed: {error}",
                path.display()
            )
        })?;
    renderer.device.poll(wgpu::Maintain::Wait);
    let live_rpm = session.gameplay_tick_state().car_rpm;
    let rpm_norm = if summary.in_car && live_rpm.is_finite() && live_rpm > 0.0 {
        live_rpm.clamp(0.0, 1.0)
    } else {
        estimate_rpm_norm(summary.in_car, summary.car_speed_kmh, summary.car_gear)
    };
    let live_camera_label = if session.gameplay_tick_state().tick_count > 0 {
        camera_mode_label_for(session.gameplay_tick_state().camera_distance_mode)
    } else {
        camera_mode_label
    };
    let telemetry = telemetry_from_session(
        session,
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
    composite_hud_on_png(path, &telemetry)
        .map_err(|error| format!("HUD compositing on {} failed: {error}", path.display()))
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

    let body_result = execute_scripted_capture(&mut session, &config, &boot_info, &mut sequence);
    let teardown_result = teardown_session(&mut session);

    match (body_result, teardown_result) {
        (Ok(mut report), Ok(counts)) => {
            report.owned_counts_after_disposal = counts;
            report.zero_leaks = counts == MissionOwnedCounts::default();
            if !report.zero_leaks {
                return Err(format!(
                    "Scripted gameplay capture leaked session owners after disposal: {counts:?}"
                ));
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

    let mission_label = config.mission.to_ascii_uppercase();
    let camera_mode_label = CAMERA_MODE_LABELS[0];
    let mut total_streamed_blocks = boot_info.initial_streamed_blocks;
    let mut total_streamed_models = boot_info.initial_streamed_models;
    let mut player_anim_ticked_frames: u64 = 0;
    let mut captured_paths = Vec::new();
    let mut summary = TickSummary {
        player_pos: boot_info.initial_player_pos,
        in_car: config.mission.eq_ignore_ascii_case(FREERIDE_MISSION),
        ..TickSummary::default()
    };

    for tick_idx in 0..config.ticks {
        let input = config.script.input_for_tick(tick_idx, summary.in_car);
        let report = session
            .tick_gameplay(FIXED_TICK_MS, &input)
            .map_err(|error| format!("tick_gameplay failed at tick {}: {error}", tick_idx + 1))?;
        let _dt_ms = report.dt_ms;
        total_streamed_blocks += report.streamed_blocks_activated;
        total_streamed_models += report.streamed_models_spawned;
        if report.player_anim_ticked {
            player_anim_ticked_frames += 1;
        }
        summary = TickSummary::from_report(&report);

        let completed_tick = tick_idx + 1;
        for (target_tick, extra_path) in &config.extra_captures {
            if *target_tick == completed_tick {
                capture_frame_with_hud(
                    session,
                    &mut renderer,
                    &mut gpu_sync,
                    config.viewport,
                    sequence,
                    &summary,
                    &mission_label,
                    camera_mode_label,
                    extra_path,
                )?;
                captured_paths.push(extra_path.clone());
            }
        }
    }

    capture_frame_with_hud(
        session,
        &mut renderer,
        &mut gpu_sync,
        config.viewport,
        sequence,
        &summary,
        &mission_label,
        camera_mode_label,
        &config.output_path,
    )?;
    captured_paths.push(config.output_path.clone());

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
        captured_paths,
        owned_counts_after_disposal: MissionOwnedCounts::default(),
        zero_leaks: false,
    })
}

/// Open a real `winit` DX12 gameplay window (`1280x720` default), boot the
/// requested mission (`MISE01` or `freeride`), and run a live 60 FPS
/// interactive gameplay loop until window close or `Esc`, verifying zero
/// resource leaks on exit.
pub fn run_interactive_gameplay_window(config: InteractiveGameplayConfig) -> Result<(), String> {
    config.validate()?;
    let event_loop =
        EventLoop::new().map_err(|error| format!("Gameplay event loop initialization: {error}"))?;
    let mut app = InteractiveGameplayApp::new(config);
    let loop_result = event_loop
        .run_app(&mut app)
        .map_err(|error| format!("Gameplay event loop error: {error}"));

    let teardown_result = if let Some(mut session) = app.session.take() {
        match teardown_session(&mut session) {
            Ok(counts) if counts == MissionOwnedCounts::default() => Ok(()),
            Ok(counts) => Err(format!(
                "Interactive gameplay session leaked owners after disposal: {counts:?}"
            )),
            Err(error) => Err(error),
        }
    } else {
        Ok(())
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
    mission_label: String,
    window: Option<Arc<Window>>,
    swapchain: Option<LoadingSwapchain<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    renderer: Option<Renderer>,
    gpu_sync: SceneGpuSync,
    session: Option<MissionLoadSession>,
    sequence: SceneSnapshotSequence,
    input: InteractiveInputTracker,
    summary: TickSummary,
    has_ticked: bool,
    last_redraw: Option<Instant>,
    accumulated_ms: u32,
    next_frame_at: Instant,
    exit_requested: bool,
    error: Option<String>,
}

impl InteractiveGameplayApp {
    fn new(config: InteractiveGameplayConfig) -> Self {
        let mission_label = config.mission.to_ascii_uppercase();
        Self {
            config,
            mission_label,
            window: None,
            swapchain: None,
            surface_config: None,
            renderer: None,
            gpu_sync: SceneGpuSync::default(),
            session: None,
            sequence: SceneSnapshotSequence::default(),
            input: InteractiveInputTracker::default(),
            summary: TickSummary::default(),
            has_ticked: false,
            last_redraw: None,
            accumulated_ms: 0,
            next_frame_at: Instant::now(),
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

    fn initialize_window_and_session(
        &mut self,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        let title = format!("Lost Heaven Reborn — {}", self.config.mission);
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title(title)
                        .with_inner_size(PhysicalSize::new(
                            self.config.viewport[0],
                            self.config.viewport[1],
                        )),
                )
                .map_err(|error| format!("Gameplay window creation failed: {error}"))?,
        );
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
        let format = surface_config.format.remove_srgb_suffix();
        if !surface.get_capabilities(&adapter).formats.contains(&format) {
            return Err("Canonical Scene requires an unorm presentation target".into());
        }
        surface_config.format = format;
        let renderer = pollster::block_on(Renderer::with_adapter(
            &adapter,
            &Scene { meshes: Vec::new() },
            format,
            self.config.linear_filtering,
        ))
        .map_err(|error| format!("Gameplay renderer initialization failed: {error}"))?;
        let swapchain = LoadingSwapchain::new(surface, &renderer.device);
        swapchain.configure(&surface_config)?;

        let target = [surface_config.width, surface_config.height];
        let (session, boot_info, sequence) = boot_mission_session(
            &self.config.root,
            &self.config.mission,
            &self.config.model_directories,
            self.config.freeride_selection,
            target,
            HostMessagePumpMode::NotPumpedOneShotWindow,
        )?;
        self.summary = TickSummary {
            player_pos: boot_info.initial_player_pos,
            in_car: self.config.mission.eq_ignore_ascii_case(FREERIDE_MISSION),
            ..TickSummary::default()
        };
        self.session = Some(session);
        self.sequence = sequence;
        self.renderer = Some(renderer);
        self.swapchain = Some(swapchain);
        self.surface_config = Some(surface_config);
        self.last_redraw = Some(Instant::now());
        self.next_frame_at = Instant::now();
        println!(
            "Lost Heaven Reborn live gameplay ready: mission={} streamed_blocks={} streamed_models={} controls=[WASD move/drive, Shift/Space sprint/handbrake, E enter/exit car, Arrows orbit, C camera, F12 screenshot, Esc exit]",
            self.config.mission,
            boot_info.initial_streamed_blocks,
            boot_info.initial_streamed_models,
        );
        window.request_redraw();
        self.window = Some(window);
        Ok(())
    }

    fn step_and_render(&mut self) -> Result<(), String> {
        let Some(window) = self.window.as_ref() else {
            return Ok(());
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            self.next_frame_at = Instant::now() + Duration::from_millis(u64::from(FIXED_TICK_MS));
            return Ok(());
        }
        let Some(surface_config) = self.surface_config.as_ref() else {
            return Ok(());
        };
        let viewport = [surface_config.width, surface_config.height];
        let Some(session) = self.session.as_mut() else {
            return Ok(());
        };

        let now = Instant::now();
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
            let input = self.input.take_tick_input();
            let report = session
                .tick_gameplay(FIXED_TICK_MS, &input)
                .map_err(|error| format!("tick_gameplay failed: {error}"))?;
            self.summary = TickSummary::from_report(&report);
            self.has_ticked = true;
        }

        let snapshot = session
            .snapshot_loaded_scene(viewport, &mut self.sequence)
            .map_err(|error| format!("Scene snapshot failed: {error}"))?;
        let renderer = self
            .renderer
            .as_mut()
            .ok_or("Gameplay renderer unavailable")?;
        self.gpu_sync
            .sync(renderer, snapshot.scene.meshes, &snapshot.lighting)?;

        if self.input.take_screenshot_request() {
            let screenshot_path = self
                .config
                .screenshot_dir
                .join(format!("screenshot_{}.png", self.summary.tick_count));
            ensure_parent_dir(&screenshot_path)?;
            renderer
                .capture_scene_frame(viewport[0], viewport[1], &snapshot.frame, &screenshot_path)
                .map_err(|error| {
                    format!(
                        "Live F12 screenshot capture to {} failed: {error}",
                        screenshot_path.display()
                    )
                })?;
            renderer.device.poll(wgpu::Maintain::Wait);
            let live_rpm = session.gameplay_tick_state().car_rpm;
            let rpm_norm = if self.summary.in_car && live_rpm.is_finite() && live_rpm > 0.0 {
                live_rpm.clamp(0.0, 1.0)
            } else {
                estimate_rpm_norm(
                    self.summary.in_car,
                    self.summary.car_speed_kmh,
                    self.summary.car_gear,
                )
            };
            let live_camera_label =
                camera_mode_label_for(session.gameplay_tick_state().camera_distance_mode);
            let telemetry = telemetry_from_session(
                session,
                self.summary.in_car,
                self.summary.car_speed_kmh,
                self.summary.car_gear,
                rpm_norm,
                self.summary.player_pos,
                self.summary.player_yaw,
                &self.mission_label,
                live_camera_label,
                self.summary.tick_count,
            );
            composite_hud_on_png(&screenshot_path, &telemetry)?;
            println!(
                "Saved live gameplay screenshot with HUD: {}",
                screenshot_path.display()
            );
        }

        let swapchain = self
            .swapchain
            .as_ref()
            .ok_or("Gameplay swapchain unavailable")?;
        let renderer = self
            .renderer
            .as_ref()
            .ok_or("Gameplay renderer unavailable")?;
        let frame = &snapshot.frame;
        let _scheduled = swapchain.present_redraw(window, renderer, surface_config, |texture| {
            let view = texture.create_view(&Default::default());
            let encoder = renderer.render_scene_frame(&view, viewport[0], viewport[1], frame)?;
            Ok(vec![encoder.finish()])
        })?;
        self.next_frame_at = Instant::now() + Duration::from_millis(u64::from(FIXED_TICK_MS));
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
            WindowEvent::Focused(false) => {
                self.input.on_focus_lost();
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if self
                        .input
                        .on_key(code, event.state, event.repeat, is_synthetic)
                    {
                        self.exit_requested = true;
                        event_loop.exit();
                    }
                }
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    if let (Some(surface_config), Some(swapchain)) =
                        (self.surface_config.as_mut(), self.swapchain.as_ref())
                    {
                        surface_config.width = size.width;
                        surface_config.height = size.height;
                        if let Err(error) = swapchain.configure(surface_config) {
                            self.fail(event_loop, error);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.step_and_render() {
                    self.fail(event_loop, error);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.exit_requested {
            event_loop.exit();
            return;
        }
        let now = Instant::now();
        if now >= self.next_frame_at {
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame_at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(ScriptedAction::parse("fly").is_err());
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

        // Escape press requests exit; repeat Escape does not.
        assert!(!tracker.on_key(KeyCode::Escape, ElementState::Pressed, true, false));
        assert!(tracker.on_key(KeyCode::Escape, ElementState::Pressed, false, false));

        // Focus loss clears held keys and unconsumed edge triggers.
        assert!(!tracker.on_key(KeyCode::F12, ElementState::Pressed, false, false));
        tracker.on_focus_lost();
        let after_blur = tracker.take_tick_input();
        assert_eq!(after_blur.forward, 0.0);
        assert_eq!(after_blur.right, 0.0);
        assert!(!after_blur.sprint_or_handbrake);
        assert!(!tracker.take_screenshot_request());
    }

    #[test]
    fn config_validation_rejects_bad_missions_viewports_and_paths() {
        let valid_capture = ScriptedCaptureConfig::new(
            PathBuf::from("F:/Mafia"),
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

        let valid_window = InteractiveGameplayConfig::new(PathBuf::from("F:/Mafia"), "freeride");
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
}
