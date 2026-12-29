// Original-data menu and static scene inspection; mission scripts are not executed.
#[path = "assembly.rs"]
mod assembly;
#[path = "driving_view.rs"]
mod driving_view;
#[cfg(feature = "engine-lab")]
#[path = "engine_lab.rs"]
mod engine_lab;
#[cfg(not(feature = "engine-lab"))]
#[path = "engine_lab_disabled.rs"]
mod engine_lab;
mod freeride_window;
mod host_local_time;
mod lab_app;
mod lab_camera;
mod lab_catalog;
mod lab_files;
mod lab_owner_inspection;
#[cfg(feature = "engine-lab")]
mod lab_owner_ui;
#[path = "lab_playback.rs"]
mod lab_playback;
mod lab_preset;
mod lab_scene;
mod lab_state;
#[path = "live_gameplay_host.rs"]
mod live_gameplay_host;
#[path = "mission_load_probe.rs"]
mod mission_load_probe;
use lhr_engine::loading_surface::LoadingSwapchain;
use lhr_engine::menu;
#[path = "neighborhood.rs"]
mod neighborhood;
use glam::{Mat4, Quat, Vec3};
use lhr_render::{Camera, Mesh, Renderer, Scene, Texture, Vertex};
use std::{path::PathBuf, sync::Arc};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};
const INITIAL_CAR_VIEWPORT: [u32; 2] = [960, 640];

/// Lab and driving input must not interpret focus-restoration presses as
/// application actions or held input. Keep every release, including synthetic
/// releases, so existing keys are cleared.
fn application_key(
    ignore_synthetic_presses: bool,
    key: PhysicalKey,
    state: ElementState,
    is_synthetic: bool,
) -> Option<KeyCode> {
    if ignore_synthetic_presses && is_synthetic && state == ElementState::Pressed {
        return None;
    }
    match key {
        PhysicalKey::Code(code) => Some(code),
        PhysicalKey::Unidentified(_) => None,
    }
}

fn menu_navigation(code: KeyCode, shift: bool) -> Option<menu::Navigation> {
    match code {
        KeyCode::ArrowLeft => Some(menu::Navigation::Previous),
        KeyCode::ArrowRight => Some(menu::Navigation::Next),
        KeyCode::Tab if shift => Some(menu::Navigation::Previous),
        KeyCode::Tab => Some(menu::Navigation::Next),
        KeyCode::ArrowUp => Some(menu::Navigation::PreviousId),
        KeyCode::ArrowDown => Some(menu::Navigation::NextId),
        _ => None,
    }
}

#[derive(Clone)]
struct Options {
    freeride_start_probe: bool,
    freeride_selection: Option<lhr_engine::game_loadsave_lifecycle::FreerideState>,
    probe_window_layout: Option<menu::MenuComponentCreateContext>,
    mission_load_probe: bool,
    probe_model_directories: Vec<String>,
    probe_render_capture: Option<PathBuf>,
    probe_post_init_capture: Option<PathBuf>,
    play_mission: bool,
    play_intro_logos: bool,
    play_video: Option<String>,
    play_video_capture: Option<PathBuf>,
    gameplay_capture: Option<PathBuf>,
    gameplay_audio_out: Option<PathBuf>,
    gameplay_script: live_gameplay_host::ScriptedAction,
    gameplay_ticks: u32,
    gameplay_sequence_dir: Option<PathBuf>,
    gameplay_sequence_stride: u32,
    /// Diagnostic: the probe's Open device refuses this loading-screen
    /// Present (0-based), to exercise the stop and its disposal.
    probe_refuse_loading_present: Option<usize>,
    root: Option<PathBuf>,
    model: Option<String>,
    animation: Option<String>,
    animation_steps: Option<u32>,
    sample_animation_ms: Option<u32>,
    skeletal_animation: bool,
    capture: Option<PathBuf>,
    headless: bool,
    frames: u32,
    linear: bool,
    textures: String,
    synthetic: bool,
    lab: bool,
    lab_scene: Option<lab_scene::SyntheticPreset>,
    lab_preset: Option<PathBuf>,
    mission: Option<String>,
    car_inspection: bool,
    car_driving: bool,
    audio_capture: Option<PathBuf>,
    steer: Option<f32>,
    steer_steps: u32,
}
fn options() -> Result<Options, String> {
    parse_options(std::env::args().skip(1))
}
fn parse_freeride_selection(
    raw: &str,
) -> Result<lhr_engine::game_loadsave_lifecycle::FreerideState, String> {
    let values: [&str; 6] =
        raw.split(',').collect::<Vec<_>>().try_into().map_err(|_| {
            "Freeride selection requires CAR,FLAGS,LOCATION,TRAFFIC,PEDESTRIANS,POLICE"
        })?;
    let word = |index: usize| {
        values[index]
            .parse::<u32>()
            .map_err(|_| "Invalid unsigned decimal Freeride selection word")
    };
    let density = |index: usize| {
        values[index]
            .parse::<f32>()
            .map_err(|_| "Invalid Freeride density")
    };
    let mut state = lhr_engine::game_loadsave_lifecycle::FreerideState::default();
    state.store_a(word(0)?, word(1)?, density(3)?, density(4)?, density(5)?);
    state.store_b(word(2)?);
    Ok(state)
}
fn parse_options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut result = Options {
        freeride_start_probe: false,
        freeride_selection: None,
        probe_window_layout: None,
        mission_load_probe: false,
        probe_model_directories: Vec::new(),
        probe_render_capture: None,
        probe_post_init_capture: None,
        play_mission: false,
        play_intro_logos: false,
        play_video: None,
        play_video_capture: None,
        gameplay_capture: None,
        gameplay_audio_out: None,
        gameplay_script: live_gameplay_host::ScriptedAction::Idle,
        gameplay_ticks: 60,
        gameplay_sequence_dir: None,
        gameplay_sequence_stride: 3,
        probe_refuse_loading_present: None,
        root: None,
        model: None,
        animation: None,
        animation_steps: None,
        sample_animation_ms: None,
        skeletal_animation: false,
        capture: None,
        headless: false,
        frames: 0,
        linear: false,
        textures: "maps".into(),
        synthetic: false,
        lab: false,
        lab_scene: None,
        lab_preset: None,
        mission: None,
        car_inspection: false,
        car_driving: false,
        audio_capture: None,
        steer: None,
        steer_steps: 1,
    };
    let mut provided_options = Vec::new();
    let mut steer_steps_set = false;
    while let Some(arg) = args.next() {
        provided_options.push(arg.clone());
        match arg.as_str() {
            "--freeride-start-probe" => result.freeride_start_probe = true,
            "--freeride-selection" => {
                if result.freeride_selection.is_some() {
                    return Err("--freeride-selection may be supplied only once".into());
                }
                result.freeride_selection = Some(parse_freeride_selection(&args.next().ok_or("Missing Freeride selection")?)?);
            }
            "--probe-window-pc24-layout" => {
                if result.probe_window_layout.is_some() {
                    return Err("--probe-window-pc24-layout may be supplied only once".into());
                }
                let layout = args.next().ok_or("Missing window layout")?;
                result.probe_window_layout = Some(freeride_window::parse_pc24_layout(&layout)?);
            }
            "--mission-load-probe" => result.mission_load_probe = true,
            "--probe-model-dir" => result.probe_model_directories.push(args.next().ok_or("Missing probe model directory")?),
            "--probe-render-capture" => result.probe_render_capture = Some(args.next().ok_or("Missing probe GPU capture output")?.into()),
            "--probe-post-init-capture" => result.probe_post_init_capture = Some(args.next().ok_or("Missing post-Init GPU capture output")?.into()),
            "--play-mission" => result.play_mission = true,
            "--play-intro-logos" => result.play_intro_logos = true,
            "--play-video" => {
                let target = args.next().ok_or("Missing video name or path")?;
                if target.trim().is_empty() {
                    return Err("--play-video requires a non-empty video name or path".into());
                }
                result.play_video = Some(target);
            }
            "--play-video-capture" => {
                let path: PathBuf = args
                    .next()
                    .ok_or("Missing video capture output")?
                    .into();
                if path.as_os_str().is_empty() {
                    return Err("--play-video-capture requires a non-empty output path".into());
                }
                result.play_video_capture = Some(path);
            }
            "--gameplay-capture" => result.gameplay_capture = Some(args.next().ok_or("Missing gameplay capture output")?.into()),
            "--gameplay-audio-out" => {
                let path: PathBuf = args
                    .next()
                    .ok_or("Missing gameplay audio output")?
                    .into();
                if path.as_os_str().is_empty() {
                    return Err("Gameplay audio output path must not be empty".into());
                }
                result.gameplay_audio_out = Some(path);
            }
            "--gameplay-script" => {
                let raw = args.next().ok_or("Missing gameplay script name")?;
                result.gameplay_script = live_gameplay_host::ScriptedAction::parse(&raw)?;
            }
            "--gameplay-ticks" => {
                result.gameplay_ticks = args
                    .next()
                    .ok_or("Missing gameplay tick count")?
                    .parse()
                    .map_err(|_| "Invalid gameplay tick count")?;
            }
            "--gameplay-sequence-dir" => {
                let dir: PathBuf = args
                    .next()
                    .ok_or("Missing gameplay sequence output directory")?
                    .into();
                if dir.as_os_str().is_empty() {
                    return Err("Gameplay sequence output directory must not be empty".into());
                }
                result.gameplay_sequence_dir = Some(dir);
            }
            "--gameplay-sequence-stride" => {
                let stride: u32 = args
                    .next()
                    .ok_or("Missing gameplay sequence stride")?
                    .parse()
                    .map_err(|_| "Invalid gameplay sequence stride")?;
                if stride == 0 {
                    return Err("Gameplay sequence stride must be at least 1".into());
                }
                result.gameplay_sequence_stride = stride;
            }
            "--probe-refuse-loading-present" => result.probe_refuse_loading_present = Some(args.next().ok_or("Missing loading-screen present index")?.parse().map_err(|_| "Invalid loading-screen present index")?),
            "--textures" => result.textures = args.next().ok_or("Missing textures argument")?,
            "--root" => result.root = Some(args.next().ok_or("Missing root argument")?.into()),
            "--sample-animation-ms" => result.sample_animation_ms = Some(args.next().ok_or("Missing animation sample time")?.parse().map_err(|_| "Invalid animation sample time")?),
            "--animation-steps" => result.animation_steps = Some(args.next().ok_or("Missing animation steps")?.parse().map_err(|_|"Invalid animation steps")?),
            "--skeletal-animation" => result.skeletal_animation = true,
            "--animation" => result.animation = Some(args.next().ok_or("Missing animation argument")?),
            "--model" => result.model = Some(args.next().ok_or("Missing model argument")?),
            "--capture" => result.capture = Some(args.next().ok_or("Missing capture argument")?.into()),
            "--headless" => result.headless = true,
            "--linear" => result.linear = true,
            "--frames" => result.frames = args.next().ok_or("Missing frame count")?.parse().map_err(|_| "Invalid frame count")?,
            "--synthetic" => result.synthetic = true,
            "--lab-scene" => {
                result.lab_scene = Some(match args.next().ok_or("Missing Lab scene name")?.as_str() {
                    "gallery" => lab_scene::SyntheticPreset::Gallery,
                    "courtyard" => lab_scene::SyntheticPreset::Courtyard,
                    "primitives" => lab_scene::SyntheticPreset::Primitives,
                    "lights" => lab_scene::SyntheticPreset::LightStudy,
                    _ => return Err("Lab scene must be gallery, courtyard, primitives or lights".into()),
                });
            },
            "--lab-preset" => result.lab_preset = Some(args.next().ok_or("Missing Lab preset path")?.into()),
            "--lab" => {
                if !cfg!(feature = "engine-lab") {
                    return Err("--lab requires a build with --features engine-lab".into());
                }
                result.lab = true;
            },
            "--mission" => result.mission = Some(args.next().ok_or("Missing mission argument")?),
            "--car-inspection" => result.car_inspection = true,
            "--car-driving" => result.car_driving = true,
            "--audio-capture" => result.audio_capture = Some(args.next().ok_or("Missing audio capture output")?.into()),
            "--steer" => result.steer = Some(args.next().ok_or("Missing steering request")?.parse().map_err(|_| "Invalid steering request")?),
            "--steer-steps" => { steer_steps_set = true; result.steer_steps = args.next().ok_or("Missing steering preview step count")?.parse().map_err(|_| "Invalid steering preview step count")?; },
            "--help" => return Err(concat!(
                "Usage: lhr-engine [--synthetic | --root DIRECTORY [--model RELATIVE_4DS [--animation RELATIVE_5DS] | --mission NAME]] ",
                "[--car-driving | --car-inspection [--steer VALUE [--steer-steps N]]] [--textures RELATIVE_DIRECTORY] [--headless --capture PNG [--animation-steps N]] [--frames N] [--linear]. ",
                "--lab requires --features engine-lab and a native window. It opens scenes/models, environment previews, camera and model tools, presets and actual driving input. F1 panel, F2 pause, F3 16 ms step, F4 reload. --synthetic --lab starts the public gallery; --root may also supply its asset browser. --lab-scene gallery|courtyard|primitives|lights selects a public --synthetic scene, including headless captures. --lab-preset FILE.lhr-lab loads presentation settings for --lab or --headless. --capture omits the Lab overlay. ",
                "--mission-load-probe --root DIRECTORY --mission NAME [--probe-model-dir DIRECTORY ...] [[--probe-render-capture PNG] [--probe-refuse-loading-present N] | --probe-window-pc24-layout SCALE_X,SCALE_Y,LEFT_MARGIN] runs the shared load-session diagnostic. The window presents the Open and Init loading frames and the reached Init Scene on one swapchain, then stops at the first unowned step; it is not playable. A refused loading-screen present (0-based) exercises the Open stop and its disposal. Optional GPU capture renders the actual retained mission Scene, and does not execute gameplay. Other presentation and playback flags are excluded. ",
                "--freeride-start-probe --root DIRECTORY [--probe-model-dir DIRECTORY ...] [--freeride-selection CAR,FLAGS,LOCATION,TRAFFIC,PEDESTRIANS,POLICE] [--probe-render-capture PNG | --probe-window-pc24-layout SCALE_X,SCALE_Y,LEFT_MARGIN] diagnoses original Freeride startup. Optional selection is explicit StoreA/StoreB input, not menu execution. Capture draws only the reached Init Scene frame. Window mode explicitly supplies diagnostic layout and PC24 nearest precision for Open/Init loading frames on one swapchain; it is not playable. No implicit selection or filename fallback. ",
                "--play-mission --root DIRECTORY [--mission NAME] [--freeride-selection CAR,FLAGS,LOCATION,TRAFFIC,PEDESTRIANS,POLICE] [--linear] opens the live interactive DX12 gameplay window (WASD move/drive, Shift sprint, Space handbrake, E enter/exit car, arrows orbit camera, C cycle camera, F12 screenshot with HUD, Esc exit). ",
                "--play-video NAME_OR_PATH [--root DIRECTORY] [--play-video-capture PNG] [--linear] resolves a video via PlayLogo rules (.avi -> .bik -> .mp4), decodes it, and either writes a letterboxed 1280x720 PNG capture or plays it interactively in a DX12 window (Esc/Space/Enter/click skips). ",
                "--play-intro-logos (with --root menu mode) plays startup logos (logo1, logo3, logo2) fullscreen inside the DX12 window before entering the Czech Main Menu (Esc/Space/Enter/click skips; missing files skip straight to the menu). ",
                "--gameplay-capture PNG --root DIRECTORY [--mission NAME] [--freeride-selection ...] [--gameplay-script idle|walk-forward|drive-forward|drive-turn-right|board-and-drive] [--gameplay-ticks N] [--gameplay-sequence-dir DIR [--gameplay-sequence-stride N]] [--gameplay-audio-out WAV] [--linear] runs scripted 16 ms ticks, captures a DX12 frame (plus optional strided sequence frames and 44.1 kHz soundtrack WAV) with HUD, and verifies zero leaks on disposal. ",
                "--audio-capture WAV records the actual mixed driving audio and requires --car-driving. ",
                "--car-driving requires --root and --model and opens the original MISE01 driving world. W accelerates, S brakes, A/D steer, Space applies the handbrake; R reloads and Escape exits. The chase camera is a host view. ",
                "--car-inspection requires --root and --model; constructs and initializes the CPU car, then renders that same live arena's camera-selected owned LOD and source distance fade, with unlit materials. A/D previews the original wheel-steering update; arrows/W/S control the camera. R explicitly reloads the car and resets live input. Lighting, other material effects, body simulation, driving and mission execution are unavailable. ",
                "--steer accepts a finite normalized request in [-1,1]; --steer-steps 0..600 (default 1) applies that request through controlled 16 ms host inspection-clock steps before presentation. This previews actual initialized wheel frames, without translating the car or claiming a driving simulation. ",
                "Headless --animation-steps 0..600 uses controlled 16 ms inspection-clock steps; omit it for one platform-clock step. ",
                "Root alone opens the original Czech main menu (Nová hra / Volná jízda / Konec). ",
                "Menu: arrows, Tab/Shift+Tab, Enter or mouse (1 = Nová hra live MISE01, F/2 or click Volná jízda = live Freeride, Esc/Konec = exit). Inside live gameplay (WASD, Shift/Space, E enter/exit car, H horn, arrows orbit, C camera, F12 screenshot), Esc tears down the session with zero leaks and returns seamlessly to the Czech main menu. ",
                "Scene inspection: arrows orbit, W/S zoom. --animation alone admits a matched single-root position track. Add --skeletal-animation for sequential skeletal slot0 mode2 playback, or --sample-animation-ms MS for one independent skeletal pose. Original profile, cutscene, mission-script and gameplay execution are not implemented. ",
                "Sampling is provisional nearest (or --linear), not verified original behavior."
            ).into()),
            _ => return Err("Unknown command option".into()),
        }
    }
    if result.play_video.is_some() {
        for option in &provided_options {
            if !matches!(
                option.as_str(),
                "--play-video" | "--play-video-capture" | "--root" | "--linear"
            ) {
                return Err(format!("{option} is not used by --play-video; omit it"));
            }
        }
        return Ok(result);
    }
    if result.play_video_capture.is_some() {
        return Err("--play-video-capture requires --play-video".into());
    }
    if result.play_mission && result.gameplay_capture.is_some() {
        return Err("--play-mission excludes --gameplay-capture".into());
    }
    if result.play_mission {
        for option in &provided_options {
            if !matches!(
                option.as_str(),
                "--play-mission" | "--root" | "--mission" | "--freeride-selection" | "--linear"
            ) {
                return Err(format!("{option} is not used by --play-mission; omit it"));
            }
        }
        if result.root.is_none() {
            return Err("--play-mission requires --root".into());
        }
        return Ok(result);
    }
    if result.gameplay_capture.is_some() {
        for option in &provided_options {
            if !matches!(
                option.as_str(),
                "--gameplay-capture"
                    | "--gameplay-audio-out"
                    | "--root"
                    | "--mission"
                    | "--freeride-selection"
                    | "--gameplay-script"
                    | "--gameplay-ticks"
                    | "--gameplay-sequence-dir"
                    | "--gameplay-sequence-stride"
                    | "--linear"
            ) {
                return Err(format!(
                    "{option} is not used by --gameplay-capture; omit it"
                ));
            }
        }
        if result.root.is_none() {
            return Err("--gameplay-capture requires --root".into());
        }
        if provided_options
            .iter()
            .any(|o| o == "--gameplay-sequence-stride")
            && result.gameplay_sequence_dir.is_none()
        {
            return Err("--gameplay-sequence-stride requires --gameplay-sequence-dir".into());
        }
        if result.gameplay_sequence_dir.is_some() {
            let count = result.gameplay_ticks / result.gameplay_sequence_stride;
            if count > 600 {
                return Err(format!(
                    "Gameplay sequence frame count {count} exceeds maximum 600"
                ));
            }
        }
        return Ok(result);
    }
    if provided_options.iter().any(|o| {
        matches!(
            o.as_str(),
            "--gameplay-script"
                | "--gameplay-ticks"
                | "--gameplay-sequence-dir"
                | "--gameplay-sequence-stride"
                | "--gameplay-audio-out"
        )
    }) {
        return Err(
            "--gameplay-script, --gameplay-ticks, --gameplay-sequence-*, and --gameplay-audio-out require --gameplay-capture"
                .into(),
        );
    }
    if result.freeride_selection.is_some() && !result.freeride_start_probe {
        return Err("--freeride-selection requires --freeride-start-probe".into());
    }
    if result.probe_window_layout.is_some()
        && !result.freeride_start_probe
        && !result.mission_load_probe
    {
        return Err(
            "--probe-window-pc24-layout requires --freeride-start-probe or --mission-load-probe"
                .into(),
        );
    }
    if result.freeride_start_probe {
        for option in &provided_options {
            if !matches!(
                option.as_str(),
                "--freeride-start-probe"
                    | "--root"
                    | "--probe-model-dir"
                    | "--freeride-selection"
                    | "--probe-render-capture"
                    | "--probe-post-init-capture"
                    | "--probe-window-pc24-layout"
            ) {
                return Err(format!(
                    "{option} is not used by --freeride-start-probe; omit it"
                ));
            }
        }
        if result.root.is_none() {
            return Err("--freeride-start-probe requires --root".into());
        }
        if result.probe_window_layout.is_some() && result.probe_render_capture.is_some() {
            return Err("--probe-window-pc24-layout excludes --probe-render-capture".into());
        }
        mission_load_probe::validate_inputs("freeride", &result.probe_model_directories)?;
        return Ok(result);
    }
    if result.mission_load_probe {
        for option in &provided_options {
            if !matches!(
                option.as_str(),
                "--mission-load-probe"
                    | "--root"
                    | "--mission"
                    | "--probe-model-dir"
                    | "--probe-render-capture"
                    | "--probe-post-init-capture"
                    | "--probe-refuse-loading-present"
                    | "--probe-window-pc24-layout"
            ) {
                return Err(format!(
                    "{option} is not used by --mission-load-probe; omit it"
                ));
            }
        }
        if result.root.is_none() || result.mission.is_none() {
            return Err("--mission-load-probe requires --root and --mission".into());
        }
        if result.probe_window_layout.is_some()
            && (result.probe_render_capture.is_some()
                || result.probe_refuse_loading_present.is_some())
        {
            return Err("--probe-window-pc24-layout excludes --probe-render-capture and --probe-refuse-loading-present".into());
        }
        let mission = result
            .mission
            .as_deref()
            .ok_or("--mission-load-probe requires --root and --mission")?;
        mission_load_probe::validate_inputs(mission, &result.probe_model_directories)?;
        return Ok(result);
    }
    if !result.probe_model_directories.is_empty() {
        return Err("--probe-model-dir requires --mission-load-probe".into());
    }
    if result.probe_render_capture.is_some() {
        return Err("--probe-render-capture requires --mission-load-probe".into());
    }
    if result.probe_post_init_capture.is_some() {
        return Err(
            "--probe-post-init-capture requires --mission-load-probe or --freeride-start-probe"
                .into(),
        );
    }
    if result.probe_refuse_loading_present.is_some() {
        return Err("--probe-refuse-loading-present requires --mission-load-probe".into());
    }
    if result.skeletal_animation
        && (result.animation.is_none() || result.sample_animation_ms.is_some())
    {
        return Err(
            "--skeletal-animation requires --animation and excludes --sample-animation-ms".into(),
        );
    }
    if result.sample_animation_ms.is_some()
        && (result.animation.is_none() || result.animation_steps.is_some())
    {
        return Err(
            "--sample-animation-ms requires --animation and excludes --animation-steps".into(),
        );
    }
    if let Some(steps) = result.animation_steps {
        if !result.headless || result.animation.is_none() || steps > 600 {
            return Err("--animation-steps requires headless animation and a count 0..600".into());
        }
    }
    if result.animation.is_some() && (result.root.is_none() || result.model.is_none()) {
        return Err("Animation inspection requires --root and --model".into());
    }
    if result.model.is_some() && result.root.is_none() {
        return Err("A model requires an installation root".into());
    }
    if result.car_inspection
        && (result.root.is_none()
            || result.model.is_none()
            || result.animation.is_some()
            || result.mission.is_some()
            || result.textures != "maps")
    {
        return Err("--car-inspection requires --root and --model, original maps, and no animation or mission selection".into());
    }
    if result.audio_capture.is_some() && !result.car_driving {
        return Err("--audio-capture requires --car-driving".into());
    }
    if result.car_driving
        && (result.root.is_none()
            || result.model.is_none()
            || result.car_inspection
            || result.animation.is_some()
            || result.mission.is_some()
            || result.textures != "maps"
            || result.headless
            || result.steer.is_some()
            || steer_steps_set)
    {
        return Err("--car-driving requires --root and --model, original maps, a window, and excludes inspection, steering preview, animation and mission selection".into());
    }
    if result
        .steer
        .is_some_and(|value| !value.is_finite() || !(-1.0..=1.0).contains(&value))
    {
        return Err("--steer requires a finite value in [-1,1]".into());
    }
    if (result.steer.is_some() && !result.car_inspection)
        || (steer_steps_set && result.steer.is_none())
        || result.steer_steps > 600
    {
        return Err(
            "Steering preview requires --car-inspection; --steer-steps 0..600 requires --steer"
                .into(),
        );
    }
    if result.mission.is_some() && (result.root.is_none() || result.model.is_some()) {
        return Err("A mission requires an installation root and no model".into());
    }
    if let Some(name) = &result.mission {
        mission_load_probe::validate_mission_name(name)?;
    }
    if result.lab && result.headless {
        return Err("Engine Lab requires a native window; omit --headless".into());
    }
    if result.headless && result.frames != 0 {
        return Err("Headless mode captures exactly one frame; omit --frames".into());
    }
    if result.headless && result.capture.is_none() {
        return Err("Headless mode requires a capture output".into());
    }
    if (!result.synthetic && result.root.is_none())
        || (result.synthetic && result.root.is_some() && !result.lab)
    {
        return Err(
            "Select --synthetic or --root; combining them requires --lab for the asset browser"
                .into(),
        );
    }
    if result.synthetic
        && (result.model.is_some() || result.mission.is_some() || result.animation.is_some())
    {
        return Err("A synthetic scene excludes model, mission and animation selection".into());
    }
    if result.lab_scene.is_some() && !result.synthetic {
        return Err("--lab-scene requires --synthetic".into());
    }
    if result.lab_preset.is_some() && !result.lab && !result.headless {
        return Err("--lab-preset requires --lab or --headless".into());
    }
    if result.capture.is_some() && !result.headless && result.frames == 0 {
        return Err("Window capture requires a bounded --frames count".into());
    }
    if result.play_intro_logos
        && (result.root.is_none()
            || result.headless
            || result.synthetic
            || result.model.is_some()
            || result.mission.is_some()
            || result.lab
            || result.car_inspection
            || result.car_driving)
    {
        return Err(
            "--play-intro-logos requires interactive menu mode (--root DIRECTORY without --headless/--synthetic/--model/--mission/--lab/--car-*)"
                .into(),
        );
    }
    Ok(result)
}
fn synthetic() -> Scene {
    Scene {
        meshes: vec![Mesh {
            material: Default::default(),
            vertices: vec![
                Vertex {
                    position: [-1., -1., 0.],
                    uv: [0., 1.],
                },
                Vertex {
                    position: [1., -1., 0.],
                    uv: [1., 1.],
                },
                Vertex {
                    position: [1., 1., 0.],
                    uv: [1., 0.],
                },
                Vertex {
                    position: [-1., 1., 0.],
                    uv: [0., 0.],
                },
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(Arc::new(Texture {
                width: 2,
                height: 2,
                repeat: [true, true],
                rgba: vec![
                    255, 32, 32, 255, 32, 255, 32, 255, 32, 32, 255, 255, 255, 255, 32, 255,
                ],
            })),
        }],
    }
}
fn charge_scene(total: &mut usize, additional: usize, limit: usize) -> Result<(), String> {
    let next = total.checked_add(additional).ok_or("Scene size overflow")?;
    if next > limit {
        return Err("Scene exceeds resource quota".into());
    }
    *total = next;
    Ok(())
}
fn source_rotation(q: [f32; 4]) -> Result<Quat, String> {
    let rotation = Quat::from_xyzw(-q[1], -q[2], -q[3], q[0]);
    if !rotation.is_finite() || (rotation.length_squared() - 1.0).abs() > 0.00001 {
        return Err("Model quaternion is not normalized".into());
    }
    Ok(rotation)
}
fn material_effects_omitted(material: &lhr_assets::Material) -> bool {
    // Legacy asset-only geometry cannot execute these effects. The assembly
    // owner separately admits animation when it binds actual live materials.
    const UNSUPPORTED_EFFECT_FLAGS: u32 =
        0x80000 | 0x01000000 | 0x04000000 | 0x20000000 | 0x40000000 | 0x80000000;
    material.flags & UNSUPPORTED_EFFECT_FLAGS != 0
        || material.alpha_texture.is_some()
        || material.environment_texture.is_some()
        || material.emission != [0.0; 3]
        || material.opacity != 1.0
        || material.animation.is_some()
}
fn parse_standalone_model(data: &[u8]) -> Result<lhr_assets::Model, lhr_assets::Error> {
    lhr_assets::parse_four_ds(data)
        .or_else(|_| lhr_assets::parse_four_ds_skin(data))
        .or_else(|_| lhr_assets::parse_four_ds_singlemorph(data))
        .or_else(|_| lhr_assets::parse_four_ds_animated_model(data))
}

enum AnimationPlayback {
    Position(Box<lhr_engine::animation_binding::PositionPlayback>),
    Skeletal(Box<lhr_engine::skeletal_playback::SkeletalPlayback>),
}
impl AnimationPlayback {
    fn description(&self) -> &'static str {
        match self {
            Self::Position(_) => "bounded position animation",
            Self::Skeletal(_) => "bounded sequential skeletal animation",
        }
    }
}
struct LoadedScene {
    snapshots: lhr_engine::scene_render::SceneSnapshotSequence,
    canonical: Option<lhr_engine::scene_render::CanonicalSceneOwner>,
    scene_frame: Option<lhr_render::SceneRenderFrame>,
    scene: Scene,
    camera: Camera,
    runtime: lhr_engine::runtime::RetainedScene,
    animation: Option<AnimationPlayback>,
    car: Option<lhr_engine::car_runtime::GuardedCarRuntime>,
}
/// Controllers must release their bindings before the actual model/material
/// owner is closed. This is explicit host cleanup, not a native destructor.
fn close_retained_materials<P>(
    playback: &mut Option<P>,
    runtime: &mut lhr_engine::runtime::RetainedScene,
) -> Result<(), String> {
    drop(playback.take());
    runtime.close_owned_material_draws()
}

/// Keep every post-admission setup error inside the same explicit lifetime
/// boundary, including camera/metadata setup after controller construction.
fn setup_retained_scene<P, T>(
    runtime: &mut lhr_engine::runtime::RetainedScene,
    playback: &mut Option<P>,
    setup: impl FnOnce(&mut lhr_engine::runtime::RetainedScene, &mut Option<P>) -> Result<T, String>,
) -> Result<T, String> {
    match setup(runtime, playback) {
        Ok(value) => Ok(value),
        Err(error) => {
            let cleanup = close_retained_materials(playback, runtime);
            Err(format!("{error}; retained material cleanup: {cleanup:?}"))
        }
    }
}
#[cfg(test)]
fn load(
    options: &Options,
    viewport: [u32; 2],
    driver_time: u32,
    patches: &lhr_engine::program_patch::ProgramPatchStartup,
) -> Result<LoadedScene, String> {
    load_with_installation(options, viewport, driver_time, patches, None)
}

fn load_with_installation(
    options: &Options,
    viewport: [u32; 2],
    driver_time: u32,
    patches: &lhr_engine::program_patch::ProgramPatchStartup,
    cached_installation: Option<&lhr_assets::Installation>,
) -> Result<LoadedScene, String> {
    if options.synthetic {
        let scene = match lab_app::synthetic_preset(options) {
            Some(preset) => preset.build()?,
            None => synthetic(),
        };
        let camera = Camera::fit(&scene)?;
        return Ok(LoadedScene {
            snapshots: Default::default(),
            canonical: None,
            scene_frame: None,
            scene,
            camera,
            runtime: lhr_engine::runtime::RetainedScene::default(),
            animation: None,
            car: None,
        });
    }
    let root = options
        .root
        .as_ref()
        .ok_or("An original scene requires an installation root")?;
    if options.car_inspection || options.car_driving {
        let installation = lhr_assets::Installation::open(root)
            .map_err(|e| format!("Cannot open asset installation: {e}"))?;
        return load_car(
            installation,
            options.model.as_deref().ok_or("Car model absent")?,
            options.steer,
            options.steer_steps,
            options.car_driving,
            viewport,
            driver_time,
            patches,
        );
    }
    let owned_installation;
    let installation = match cached_installation {
        Some(existing) => existing,
        None => {
            owned_installation = lhr_assets::Installation::open(root)
                .map_err(|e| format!("Cannot open asset installation: {e}"))?;
            &owned_installation
        }
    };
    if options.model.is_none() {
        let mission = options.mission.as_deref().unwrap_or("00menu");
        let mut canonical =
            lhr_engine::scene_render::CanonicalSceneOwner::open_at_driver_time_and_patches(
                installation,
                mission,
                viewport,
                driver_time as i32,
                &patches
                    .lease()
                    .map_err(|e| format!("Startup patch owner: {e:?}"))?,
            )?;
        if let Some(frontier) = &canonical.frontier {
            println!(
                "Canonical scene2 retained frontier: cursor {}, entry {:#x}: {}; mission initialization remains incomplete",
                frontier.cursor, frontier.entry, frontier.detail
            );
        }
        let mut camera = canonical.camera_control()?;
        if mission.eq_ignore_ascii_case("00menu") && !options.lab && !options.synthetic {
            let result = (|| -> Result<(), String> {
                let bytes = installation
                    .read(&format!("missions/{mission}/scene2.bin"))
                    .map_err(|e| format!("Menu authored camera input: {e}"))?;
                let metadata = lhr_assets::parse_scene2(&bytes)
                    .map_err(|e| format!("Menu authored camera metadata: {e}"))?;
                if apply_authored_camera_pose(&metadata, "intro_pos", &mut camera)? {
                    canonical.set_inspection_camera_pose(&camera)?;
                    camera = canonical.camera_control()?;
                    println!(
                        "Canonical 00menu camera: intro_pos (eye={:?}, target={:?})",
                        camera.eye.to_array(),
                        camera.target.to_array()
                    );
                }
                Ok(())
            })();
            if let Err(error) = result {
                let cleanup = canonical.close();
                return Err(format!("{error}; canonical Scene cleanup: {cleanup:?}"));
            }
        }
        let mut snapshots = lhr_engine::scene_render::SceneSnapshotSequence::default();
        let snapshot = match canonical.snapshot(viewport, snapshots.next_number()?) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                let cleanup = canonical.close();
                return Err(format!("{error}; canonical Scene cleanup: {cleanup:?}"));
            }
        };
        println!(
            "Canonical Scene active-camera rendering: {} selected material groups; source sector/portal/occluder visibility, main/backdrop/near projections; bounded material support",
            snapshot.scene.meshes.len()
        );
        return Ok(LoadedScene {
            snapshots,
            scene: snapshot.scene,
            camera,
            runtime: Default::default(),
            animation: None,
            car: None,
            canonical: Some(canonical),
            scene_frame: Some(snapshot.frame),
        });
    }
    if options
        .mission
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("mise01"))
    {
        return neighborhood::load(installation, &options.textures);
    }
    let path = options.model.clone().unwrap_or_else(|| {
        format!(
            "missions/{}/scene.4ds",
            options.mission.as_deref().unwrap_or("00menu")
        )
    });
    let data = installation
        .read(&path)
        .map_err(|e| format!("Cannot read selected geometry: {e}"))?;
    let mut animation_sample = None;
    let mut skeletal_source = None;
    let (model, animation_source) = if options.skeletal_animation
        || options.sample_animation_ms.is_some()
    {
        let animation_path = options
            .animation
            .as_ref()
            .ok_or("Missing sample animation")?;
        let bytes = installation
            .read(animation_path)
            .map_err(|error| error.to_string())?;
        let animation =
            lhr_assets::animation::parse_5ds(&bytes).map_err(|error| error.to_string())?;
        let model = parse_standalone_model(&data)
            .map_err(|error| format!("Unsupported skeletal model source: {error}"))?;
        let animation = Arc::new(animation);
        if options.skeletal_animation {
            skeletal_source = Some(animation);
        } else if let Some(sample_ms) = options.sample_animation_ms {
            animation_sample = Some((animation, sample_ms));
        }
        (Arc::new(model), None)
    } else if let Some(animation_path) = &options.animation {
        let animation_bytes = installation
            .read(animation_path)
            .map_err(|error| format!("Cannot read selected animation: {error}"))?;
        let source = lhr_assets::parse_four_ds_position_animation(&data, &animation_bytes)
            .map_err(|error| format!("Unsupported position animation source: {error}"))?;
        let (model, count, animation) = source.into_parts();
        let model = Arc::new(model);
        let source = lhr_engine::animation_binding::PositionSource::new(&model, count, animation)
            .map_err(|error| format!("Unsupported position binding: {error:?}"))?;
        (model, Some(source))
    } else {
        let model = if options.model.is_some() {
            parse_standalone_model(&data)
        } else {
            lhr_assets::parse_four_ds_scene(&data)
        }
        .map_err(|error| format!("Selected geometry is unsupported or malformed: {error}"))?;
        (Arc::new(model), None)
    };
    if options.model.is_none() {
        let omitted = model
            .materials
            .iter()
            .filter(|material| material_effects_omitted(material))
            .count();
        println!(
            "Static scene subset: {} frames; {omitted} materials have effects not rendered; animation, lighting and mission scripts are not executed",
            model.frames.len()
        );
    }
    let mut builder = assembly::SceneBuilder::new(installation, &options.textures);
    builder.set_material_driver_time(driver_time as i32);
    if options.model.is_some() && animation_source.is_none() {
        builder.use_original_model_loading();
    }
    if let Some((animation, milliseconds)) = animation_sample {
        builder.sample_original_animation(animation, milliseconds);
    }
    builder.append_retained(
        &path,
        model,
        Mat4::IDENTITY,
        None,
        options.model.is_some(),
        None,
    )?;
    let (scene, mut runtime) = builder.finish()?;
    let mut animation = None;
    let camera = setup_retained_scene(&mut runtime, &mut animation, |runtime, animation| {
        *animation = animation_source
            .map(|source| {
                lhr_engine::animation_binding::PositionPlayback::new(
                    source,
                    runtime.models[0].identity,
                    &mut runtime.models[0].native,
                )
                .map(|playback| AnimationPlayback::Position(Box::new(playback)))
                .map_err(|error| format!("Position initialization failed: {error:?}"))
            })
            .transpose()?;
        if let Some(AnimationPlayback::Position(playback)) = &*animation {
            runtime.charge_position_binding(playback)?;
        }
        if let Some(source) = skeletal_source {
            let playback = runtime.bind_skeletal(0, source)?;
            println!(
                "Bound original skeletal controller: slot0 mode2, {} ms; position/rotation, Target, morph and first-LOD CPU skin; host inspection initialization, camera and rendering; no mission integration",
                playback.duration_ms()
            );
            *animation = Some(AnimationPlayback::Skeletal(Box::new(playback)));
        }
        if matches!(&*animation, Some(AnimationPlayback::Position(_))) {
            println!(
                "Bound original position-only animation: slot0 mode2; one model wrapper and root mesh; native control flow, pose, frame caches and matrix/point arithmetic; host camera, handedness and rendering, no mission integration"
            );
        }
        if options.model.is_some() {
            Camera::fit(&scene)
        } else {
            authored_camera(
                installation,
                &scene,
                options.mission.as_deref().unwrap_or("00menu"),
                "intro_pos",
                runtime,
            )
        }
    })?;
    Ok(LoadedScene {
        snapshots: Default::default(),
        canonical: None,
        scene_frame: None,
        scene,
        camera,
        runtime,
        animation,
        car: None,
    })
}
/// Triangle soup of one render-scene mesh for the walk probes.
fn scene_mesh_tris(meshes: &[Mesh], index: usize) -> Option<Vec<[[f32; 3]; 3]>> {
    let mesh = meshes.get(index)?;
    let mut tris = Vec::new();
    for face in mesh.indices.as_chunks::<3>().0 {
        let mut tri = [[0.0; 3]; 3];
        for (slot, corner) in tri.iter_mut().zip(face.iter()) {
            *slot = mesh.vertices.get(*corner as usize)?.position;
        }
        tris.push(tri);
    }
    if tris.is_empty() {
        None
    } else {
        Some(tris)
    }
}

/// Highest real-geometry ground under `(x, z)` in a render scene.
fn scene_ground_at(
    space: &lhr_engine::mission_play::MeshGroundSpace,
    meshes: &[Mesh],
    x: f32,
    z: f32,
    top_y: f32,
    drop: f32,
) -> Option<f32> {
    space.ground_below(&|index| scene_mesh_tris(meshes, index), x, z, top_y, drop)
}

type DrivingWorldView = ([i32; 2], u64);

fn live_draw_state(
    car: &mut Option<lhr_engine::car_runtime::GuardedCarRuntime>,
    driving: bool,
    camera: &Camera,
    viewport: [u32; 2],
    snapshots: &mut lhr_engine::scene_render::SceneSnapshotSequence,
) -> Result<(usize, Option<DrivingWorldView>), String> {
    let Some(owner) = car.as_mut() else {
        return Ok((0, None));
    };
    let snapshot = driving_view::snapshot_scene(owner, camera, viewport, snapshots.next_number()?)?;
    let _ = driving;
    Ok((snapshot.scene.meshes.len(), None))
}
fn close_car(car: &mut Option<lhr_engine::car_runtime::GuardedCarRuntime>) -> Result<(), String> {
    if let Some(owner) = car.as_mut() {
        let cleanup = owner.close()?;
        println!(
            "CPU car/model/scene resources released; actor registrations {}, CPU heap blocks {}, visual buffers {}, textures {}, retained scene frames {}, driver scene registrations {}, driver scene capacity {}; native device discard unexecuted (CPU projection)",
            cleanup.actor_registry_entries,
            cleanup.heap_allocations,
            cleanup.graphics,
            cleanup.textures,
            cleanup.retained_scene_prefix_frames,
            cleanup.driver_scene_registrations,
            cleanup.driver_scene_capacity
        );
    }
    *car = None;
    Ok(())
}
#[allow(clippy::too_many_arguments)] // Existing driving inputs plus the actual startup owner.
fn load_car(
    installation: lhr_assets::Installation,
    path: &str,
    steer: Option<f32>,
    steer_steps: u32,
    driving: bool,
    viewport: [u32; 2],
    driver_time: u32,
    patches: &lhr_engine::program_patch::ProgramPatchStartup,
) -> Result<LoadedScene, String> {
    let runtime_options = lhr_engine::car_runtime::CarRuntimeOptions {
        material_driver_time: driver_time as i32,
        ..Default::default()
    };
    let opened = if driving {
        lhr_engine::car_runtime::GuardedCarRuntime::open_driving_scene_with_patches(
            installation,
            path,
            runtime_options,
            "mise01",
            &patches
                .lease()
                .map_err(|e| format!("Startup patch owner: {e:?}"))?,
        )
    } else {
        lhr_engine::car_runtime::GuardedCarRuntime::open(installation, path, runtime_options)
    };
    let mut owner = opened?;
    if let Some(frontier) = owner.scene2_frontier() {
        println!(
            "Canonical driving scene2 retained frontier: cursor {}, entry {:#x}: {}; mission initialization remains incomplete",
            frontier.cursor, frontier.entry, frontier.detail
        );
    }
    let mut snapshots = lhr_engine::scene_render::SceneSnapshotSequence::default();
    let result: Result<(Scene, Camera, lhr_render::SceneRenderFrame), String> = (|| {
        if driving {
            let _ = owner.start_driving("mise01")?;
        }
        if let Some(request) = steer {
            for _ in 0..steer_steps {
                owner.preview_wheel_steering(request, 0.016)?;
            }
        }
        let root = owner.model().ok_or("Car model absent")?.root();
        let camera = if driving {
            driving_view::chase_camera(owner.arena_mut(), root)?
        } else {
            lhr_engine::car_inspection::camera_from_arena_bounds(owner.arena_mut(), root)?
        };
        let snapshot =
            driving_view::snapshot_scene(&mut owner, &camera, viewport, snapshots.next_number()?)?;
        if driving {
            driving_view::sync_audio_listener(&mut owner, &camera)?;
        }
        println!(
            "Canonical car Scene: {} seats, {} cached animation tracks; {} selected material groups; actual active camera, source visibility and owned LOD buffers",
            owner.summary().seats,
            owner.summary().cached_tracks,
            snapshot.scene.meshes.len()
        );
        if driving {
            println!(
                "Driving controls: W throttle, S brake, A/D steer, Space handbrake; R reload, Escape exit. Fixed 16 ms simulation, same canonical car/world Scene; host chase controller authors its active camera. Mission scripts and traffic are not executed."
            );
        }
        Ok((snapshot.scene, camera, snapshot.frame))
    })();
    match result {
        Ok((scene, camera, scene_frame)) => Ok(LoadedScene {
            snapshots,
            canonical: None,
            scene_frame: Some(scene_frame),
            scene,
            camera,
            runtime: Default::default(),
            animation: None,
            car: Some(owner),
        }),
        Err(error) => {
            let cleanup = owner.close();
            Err(format!("{error}; explicit inspection cleanup: {cleanup:?}"))
        }
    }
}

fn apply_authored_camera_pose(
    metadata: &lhr_assets::Scene,
    name: &str,
    camera: &mut Camera,
) -> Result<bool, String> {
    let Some(object) = metadata
        .objects
        .iter()
        .find(|o| o.name.eq_ignore_ascii_case(name))
    else {
        return Ok(false);
    };
    let (Some(p), Some(q)) = (object.position, object.rotation_wxyz) else {
        return Ok(false);
    };
    let rotation = source_rotation(q)?;
    let forward = rotation * Vec3::Z;
    let up = rotation * Vec3::Y;
    camera.eye = Vec3::new(p[0], p[1], -p[2]);
    camera.target = camera.eye + Vec3::new(forward.x, forward.y, -forward.z);
    // I3D_camera::UpdateV uses the complete frame basis. Preserve the
    // authored roll through the same PC-to-host reflection as forward.
    // This host metadata view does not resolve original camera ownership.
    camera.up = Vec3::new(up.x, up.y, -up.z);
    camera.validate()?;
    Ok(true)
}

fn authored_camera(
    installation: &lhr_assets::Installation,
    scene: &Scene,
    mission: &str,
    name: &str,
    runtime: &mut lhr_engine::runtime::RetainedScene,
) -> Result<Camera, String> {
    let mut camera = Camera::fit(scene)?;
    let bytes = installation
        .read(&format!("missions/{mission}/scene2.bin"))
        .map_err(|e| e.to_string())?;
    let metadata = lhr_assets::parse_scene2(&bytes).map_err(|e| e.to_string())?;
    println!(
        "Scene metadata: {} objects, {} actors, {} parsed script programs; actors and mission scripts are not executed",
        metadata.objects.len(),
        metadata.actors.len(),
        metadata.scripts.len()
    );
    if apply_authored_camera_pose(&metadata, name, &mut camera)? {
        println!("Authored camera: {name}; provisional 50-degree field of view");
    } else {
        println!("Authored camera {name} unavailable; fitted inspection camera");
    }
    camera.validate()?;
    runtime.retain_metadata(metadata)?;
    Ok(camera)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppMode {
    Menu,
    IntroScene,
    FirstMissionScene,
    Inspection,
}
thread_local! {
    static CACHED_INSTALLATION: std::cell::RefCell<Option<(PathBuf, Arc<lhr_assets::Installation>)>> =
        const { std::cell::RefCell::new(None) };
    static APP_NEXT_FRAME_AT: std::cell::Cell<Option<std::time::Instant>> =
        const { std::cell::Cell::new(None) };
}

fn cached_installation_for_root(
    root: &std::path::Path,
) -> Result<Arc<lhr_assets::Installation>, String> {
    if let Some(existing) = CACHED_INSTALLATION.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|(cached_root, _)| cached_root == root)
            .map(|(_, inst)| Arc::clone(inst))
    }) {
        return Ok(existing);
    }
    let inst = Arc::new(
        lhr_assets::Installation::open(root)
            .map_err(|e| format!("Cannot open asset installation: {e}"))?,
    );
    CACHED_INSTALLATION.with(|slot| {
        *slot.borrow_mut() = Some((root.to_path_buf(), Arc::clone(&inst)));
    });
    Ok(inst)
}

fn clear_cached_installation() {
    CACHED_INSTALLATION.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

struct App {
    snapshots: lhr_engine::scene_render::SceneSnapshotSequence,
    canonical: Option<lhr_engine::scene_render::CanonicalSceneOwner>,
    startup_patches: lhr_engine::program_patch::ProgramPatchStartup,
    scene_frame: Option<lhr_render::SceneRenderFrame>,
    mode: AppMode,
    ui: Option<menu::MenuUi>,
    pointer: menu::Pointer,
    menu_shift: bool,
    adapter: Option<wgpu::Adapter>,
    scene: Scene,
    camera: Camera,
    runtime: lhr_engine::runtime::RetainedScene,
    animation: Option<AnimationPlayback>,
    car: Option<lhr_engine::car_runtime::GuardedCarRuntime>,
    runtime_engine: lhr_engine::runtime::RuntimeEngine,
    clock_backend: lhr_engine::runtime::PlatformClock,
    options: Options,
    window: Option<Arc<Window>>,
    swapchain: Option<LoadingSwapchain<'static>>,
    renderer: Option<Renderer>,
    lab: Option<engine_lab::State>,
    native_lab: Option<engine_lab::NativeLab>,
    last_lab_redraw: std::time::Instant,
    lab_camera_home: lab_camera::Bookmark,
    lab_bookmark: Option<lab_camera::Bookmark>,
    lab_pivot: Vec3,
    lab_draw_labels: Vec<String>,
    lab_preview_seconds: f32,
    lab_turntable_degrees: f32,
    lab_delta_seconds: f32,
    lab_pointer: Option<[f64; 2]>,
    lab_drag: Option<MouseButton>,
    config: Option<wgpu::SurfaceConfiguration>,
    keys: driving_view::KeyboardInput,
    steering_preview_active: bool,
    driving_clock: driving_view::FixedClock,
    driving_controls: driving_view::Controls,
    walk_player: Option<lhr_engine::mission_play::OnFootPlayer>,
    walk_ground: lhr_engine::mission_play::MeshGroundSpace,
    roads: Option<lhr_engine::road_network::RoadNetwork>,
    dabing: lhr_engine::dabing::DabingOwner,
    dabing_audio: lhr_engine::mission_play::SilentDabingAudio,
    dabing_faces: lhr_engine::mission_play::FaceWeightLog,
    cutscene: lhr_engine::mission_play::CutscenePlayback,
    cutscene_show: lhr_engine::cutscene_owner::CutsceneShowStart,
    recorder: lhr_engine::cutscene_owner::CutsceneOwner,
    last_taxi_pos: [f32; 3],
    mise01: lhr_engine::mission_play::Mise01Progress,
    driving_taxi: bool,
    taxi_odometer_m: f32,
    last_drive_speed: f32,
    car_draws: usize,
    world_bucket: Option<DrivingWorldView>,
    audio_capture: Option<lhr_engine::runtime_audio::StereoWavCapture>,
    audio_output: Option<lhr_engine::runtime_audio::DeviceAudioOutput>,
    count: u32,
    error: Option<String>,
}
impl App {
    fn cached_installation(&self) -> Result<Option<Arc<lhr_assets::Installation>>, String> {
        let Some(root) = self.options.root.as_deref() else {
            return Ok(None);
        };
        Ok(Some(cached_installation_for_root(root)?))
    }

    fn refresh_menu(&self) -> Result<(), String> {
        if let (Some(ui), Some(renderer)) = (&self.ui, &self.renderer) {
            renderer.update_texture(self.scene.meshes.len() - 1, &ui.pixels())?;
        }
        Ok(())
    }
    fn activate(&mut self, event_loop: &ActiveEventLoop) {
        if self.mode != AppMode::Menu {
            return;
        }
        let Some(action) = self.ui.as_ref().map(menu::MenuUi::activate) else {
            return;
        };
        println!("Menu activate: {action:?}");
        match action {
            menu::Action::NewGame => {
                if let Err(error) = self.transition(AppMode::IntroScene) {
                    self.fail(event_loop, &error);
                }
            }
            menu::Action::Quit => event_loop.exit(),
            _ => println!("Selected original menu action is not implemented; menu retained"),
        }
    }
    fn transition(&mut self, mode: AppMode) -> Result<(), String> {
        let mut candidate = self.options.clone();
        // Returning from a Lab model/demo to the original menu must clear the
        // previous selection. Inspection reloads retain every selected option.
        if mode != AppMode::Inspection {
            candidate = lab_app::candidate_options(
                &candidate,
                &lab_state::SceneRequest::Mission("00menu".into()),
            )?;
            candidate.mission = match mode {
                AppMode::IntroScene => Some("intro".into()),
                AppMode::FirstMissionScene => Some("mise01".into()),
                _ => None,
            };
        }
        self.transition_with_options(mode, candidate)
    }
    fn transition_with_options(&mut self, mode: AppMode, candidate: Options) -> Result<(), String> {
        let viewport = self
            .config
            .as_ref()
            .map_or(INITIAL_CAR_VIEWPORT, |c| [c.width, c.height]);
        let cached_installation = if !candidate.synthetic {
            candidate
                .root
                .as_deref()
                .map(cached_installation_for_root)
                .transpose()?
        } else {
            None
        };
        let LoadedScene {
            mut snapshots,
            canonical,
            scene_frame,
            mut scene,
            camera,
            mut runtime,
            mut animation,
            mut car,
        } = load_with_installation(
            &candidate,
            viewport,
            self.runtime_engine.driver_time(),
            &self.startup_patches,
            cached_installation.as_deref(),
        )?;
        let (car_draws, world_bucket) = match live_draw_state(
            &mut car,
            candidate.car_driving,
            &camera,
            viewport,
            &mut snapshots,
        ) {
            Ok(draws) => draws,
            Err(error) => {
                let cleanup = close_car(&mut car);
                let material_cleanup = close_retained_materials(&mut animation, &mut runtime);
                return Err(format!(
                    "{error}; new car cleanup: {cleanup:?}; new material cleanup: {material_cleanup:?}"
                ));
            }
        };
        if mode == AppMode::Menu {
            let ui = self.ui.as_ref().ok_or("Menu UI absent")?;
            scene.meshes.push(menu::quad(ui.pixels()));
        }
        // Stage the scene, target format and lighting before touching active
        // owners. Unsupported source content leaves the current view usable.
        let prepared = (|| -> Result<_, String> {
            let adapter = self.adapter.as_ref().ok_or("Graphics adapter absent")?;
            let swapchain = self
                .swapchain
                .as_ref()
                .ok_or("Presentation swapchain absent")?;
            let mut config = self
                .config
                .clone()
                .ok_or("Presentation configuration absent")?;
            let desired = if canonical.is_some() || car.is_some() {
                config.format.remove_srgb_suffix()
            } else {
                config.format.add_srgb_suffix()
            };
            if swapchain.supports_format(adapter, desired) {
                config.format = desired;
            } else if canonical.is_some() || car.is_some() {
                return Err("Canonical Scene requires an unorm presentation target".into());
            }
            let gpu = self
                .renderer
                .as_ref()
                .ok_or("Graphics device absent")?
                .render_device();
            let mut renderer = Renderer::with_device(gpu, &scene, config.format, candidate.linear)?;
            if let Some(owner) = &canonical {
                owner.upload_lighting(&mut renderer)?;
            }
            renderer.set_inspection_alpha_cutout(candidate.car_inspection || candidate.car_driving);
            if let Some(lab) = &self.lab {
                renderer.set_lab_environment(
                    lab.settings.environment,
                    camera.eye.to_array(),
                    0.,
                )?;
            }
            self.clear_lab_audio_queue()?;
            Ok((renderer, config))
        })();
        let (renderer, config) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                let cleanup = close_car(&mut car);
                let material_cleanup = close_retained_materials(&mut animation, &mut runtime);
                return Err(format!(
                    "{error}; car cleanup: {cleanup:?}; material cleanup: {material_cleanup:?}"
                ));
            }
        };
        if let Some(old) = &self.renderer {
            old.device.poll(wgpu::Maintain::Wait);
        }
        if let Err(error) = close_car(&mut self.car) {
            self.error = Some(error.clone());
            renderer.device.poll(wgpu::Maintain::Wait);
            let cleanup = close_car(&mut car);
            let material_cleanup = close_retained_materials(&mut animation, &mut runtime);
            return Err(format!(
                "{error}; new car cleanup: {cleanup:?}; new material cleanup: {material_cleanup:?}"
            ));
        }
        if let Some(owner) = &mut self.canonical {
            if let Err(error) = owner.close() {
                self.error = Some(error.clone());
                let cleanup = close_car(&mut car);
                let material_cleanup = close_retained_materials(&mut animation, &mut runtime);
                return Err(format!(
                    "{error}; new car cleanup: {cleanup:?}; new material cleanup: {material_cleanup:?}"
                ));
            }
        }
        self.animation = None;
        if let Err(error) = self.runtime.close_owned_material_draws() {
            self.error = Some(error.clone());
            let cleanup = close_retained_materials(&mut animation, &mut runtime);
            return Err(format!("{error}; new material cleanup: {cleanup:?}"));
        }
        if let Err(error) = self
            .swapchain
            .as_mut()
            .expect("presentation swapchain checked during preparation")
            .configure_for_device(&renderer.device, &config)
        {
            self.error = Some(error.clone());
            let cleanup = close_car(&mut car);
            let material_cleanup = close_retained_materials(&mut animation, &mut runtime);
            return Err(format!(
                "{error}; new car cleanup: {cleanup:?}; new material cleanup: {material_cleanup:?}"
            ));
        }
        self.native_lab = match (&self.lab, &self.window) {
            (Some(_), Some(window)) => {
                let format = config.format;
                Some(match &self.native_lab {
                    Some(previous) => previous.recreate(window, &renderer, format),
                    None => engine_lab::NativeLab::new(window, &renderer, format),
                })
            }
            _ => None,
        };
        self.config = Some(config);
        self.renderer = Some(renderer);
        self.snapshots = snapshots;
        self.canonical = canonical;
        self.scene_frame = scene_frame;
        self.lab_camera_home = lab_camera::Bookmark::capture(&camera);
        self.lab_pivot = Camera::fit(&scene).map_or(camera.target, |fit| fit.target);
        self.lab_draw_labels = if candidate.synthetic {
            lab_app::synthetic_preset(&candidate)
                .map(|preset| preset.mesh_labels())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        self.lab_bookmark = None;
        self.lab_pointer = None;
        self.lab_drag = None;
        self.lab_preview_seconds = 0.;
        self.lab_turntable_degrees = 0.;
        self.lab_delta_seconds = 0.;
        self.scene = scene;
        self.camera = camera;
        self.runtime = runtime;
        self.animation = animation;
        self.car = car;
        self.car_draws = car_draws;
        self.world_bucket = world_bucket;
        self.options = candidate;
        if self.options.car_driving {
            if self.audio_output.is_none() {
                match lhr_engine::runtime_audio::DeviceAudioOutput::open_default(48_000) {
                    Ok(output) => self.audio_output = Some(output),
                    Err(error) => println!(
                        "Driving native audio unavailable: {error}; PCM mixing remains active"
                    ),
                }
            }
        } else {
            self.audio_output = None;
        }
        // Preserve the driver timeline used to admit the replacement owners;
        // only rebase the host sampling clock after a potentially slow load.
        self.runtime_engine.reset_clock(&mut self.clock_backend);
        self.mode = mode;
        self.keys.clear();
        self.steering_preview_active = false;
        self.driving_clock.reset();
        self.driving_controls = driving_view::Controls::default();
        if mode == AppMode::FirstMissionScene {
            self.spawn_mission_walk();
        } else {
            self.walk_player = None;
            self.walk_ground = lhr_engine::mission_play::MeshGroundSpace::default();
            self.roads = None;
            self.dabing = lhr_engine::dabing::DabingOwner::new();
            self.dabing_faces = lhr_engine::mission_play::FaceWeightLog::default();
            self.cutscene = lhr_engine::mission_play::CutscenePlayback::idle();
            self.cutscene_show = lhr_engine::cutscene_owner::CutsceneShowStart::default();
            self.recorder = lhr_engine::cutscene_owner::CutsceneOwner::constructed(
                lhr_engine::cutscene_owner::CutsceneConstructorSeed {
                    outer_allocator_byte: 0,
                    manager_address_high_byte: 0,
                },
            );
            self.last_taxi_pos = [0.0; 3];
            self.mise01 = lhr_engine::mission_play::Mise01Progress::fresh();
            self.driving_taxi = false;
            self.taxi_odometer_m = 0.0;
            self.last_drive_speed = 0.0;
        }
        if let Some(lab) = &mut self.lab {
            lab.scene_reloaded();
        }
        self.last_lab_redraw = std::time::Instant::now();
        if self.options.car_driving {
            println!(
                "Application state: {mode:?}; driving car and original static world loaded; mission scripts and traffic are not executed"
            );
        } else {
            println!(
                "Application state: {mode:?}; scene assets loaded; host stand-ins active in MISE01 (on-foot walk, intro timer, taxi boarding, 150 m completion); mission scripts and traffic are not executed"
            );
        }
        Ok(())
    }
    fn fail(&mut self, event_loop: &ActiveEventLoop, message: &str) {
        self.error = Some(message.into());
        event_loop.exit();
    }
    fn reload_car(&mut self) -> Result<(), String> {
        self.transition(AppMode::Inspection)
    }
    /// True while the on-foot mission slice owns WASD in the mission scene.
    fn walk_mode(&self) -> bool {
        self.mode == AppMode::FirstMissionScene && self.walk_player.is_some()
    }
    /// Refresh the window title with the current MISE01 objective.
    fn show_objective(&self) {
        if let Some(window) = &self.window {
            window.set_title(self.mise01.hud_line());
        }
    }
    /// Mirror of the `C_recorder::Close` dubbing hook (GAME 0x59c6a0,
    /// `game/mission/C_recorder.cpp:585`): reset faces, data and sounds
    /// through the real `DabingReset` callee.
    fn recorder_close_dabing(&mut self) {
        let (faces, audio) = (&mut self.dabing_faces, &self.dabing_audio);
        self.dabing.recorder_close_reset(faces, audio);
    }
    /// Spawn the on-foot player at the real MISE01 actor position after the
    /// scene loads (player/taxi from scene2 metadata; the camera-focus 25 m
    /// marker is only the degraded fallback). The drivable taxi is the real
    /// `models/taxi00.4ds` driving world for `mise01`; if it fails to open,
    /// walking and the cutscene stand-in still work and boarding reports it.
    /// Ground heights come from the loaded static scene geometry through
    /// `MeshGroundSpace`; wall sweeps stay deferred.
    fn spawn_mission_walk(&mut self) {
        let focus = self.camera.target;
        let mut forward = [focus.x - self.camera.eye.x, focus.z - self.camera.eye.z];
        let length = forward[0].hypot(forward[1]).max(1e-3);
        forward[0] /= length;
        forward[1] /= length;
        // Snapshot the static scene geometry once; later-merged car draws sit
        // past the covered prefix and are ignored by the probe.
        self.walk_ground =
            lhr_engine::mission_play::MeshGroundSpace::build(self.scene.meshes.len(), &|index| {
                self.scene.meshes.get(index).and_then(|mesh| {
                    let verts: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
                    lhr_engine::mission_play::mesh_aabb(&verts)
                })
            });
        // Real spawn positions from the MISE01 scene2 actor metadata. The
        // camera-focus fallback only runs when the metadata is absent.
        let cached_installation = self.cached_installation();
        let (spawn_xz, stand_xz) = match &cached_installation {
            Ok(Some(installation)) => {
                match lhr_engine::mission_play::mission_actor_spawn(installation, "mise01") {
                    Ok((player, taxi)) => {
                        println!(
                            "MISE01 actors from scene2: player [{:.1}, {:.1}, {:.1}], taxi [{:.1}, {:.1}, {:.1}]",
                            player[0], player[1], player[2], taxi[0], taxi[1], taxi[2]
                        );
                        ([player[0], player[2]], [taxi[0], taxi[2]])
                    }
                    Err(error) => {
                        println!("MISE01 actor metadata unavailable ({error}); focus fallback");
                        (
                            [focus.x, focus.z],
                            [focus.x + forward[0] * 25.0, focus.z + forward[1] * 25.0],
                        )
                    }
                }
            }
            Ok(None) => (
                [focus.x, focus.z],
                [focus.x + forward[0] * 25.0, focus.z + forward[1] * 25.0],
            ),
            Err(error) => {
                println!("MISE01 actor metadata unavailable ({error}); focus fallback");
                (
                    [focus.x, focus.z],
                    [focus.x + forward[0] * 25.0, focus.z + forward[1] * 25.0],
                )
            }
        };
        // The scene2 actor height can sit far below the static geometry, so
        // the spawn snap casts a high ray once; per-frame probes keep the
        // tight step-up window above the feet.
        let spawn_y = scene_ground_at(
            &self.walk_ground,
            &self.scene.meshes,
            spawn_xz[0],
            spawn_xz[1],
            focus.y + 100.0,
            200.0,
        )
        .or_else(|| {
            scene_ground_at(
                &self.walk_ground,
                &self.scene.meshes,
                spawn_xz[0],
                spawn_xz[1],
                focus.y + 2.0,
                10.0,
            )
        })
        .unwrap_or(focus.y);
        self.walk_player = Some(lhr_engine::mission_play::OnFootPlayer::spawn(
            [spawn_xz[0], spawn_y, spawn_xz[1]],
            forward[0].atan2(forward[1]),
        ));
        // Frame the real spawn.
        let to_player = Vec3::new(
            spawn_xz[0] - self.camera.target.x,
            0.0,
            spawn_xz[1] - self.camera.target.z,
        );
        self.camera.target += to_player;
        self.camera.eye += to_player;
        self.cutscene = lhr_engine::mission_play::CutscenePlayback::idle();
        self.cutscene_show = lhr_engine::cutscene_owner::CutsceneShowStart::default();
        self.dabing.dabing_init();
        self.dabing_faces = lhr_engine::mission_play::FaceWeightLog::default();
        self.recorder = lhr_engine::cutscene_owner::CutsceneOwner::constructed(
            lhr_engine::cutscene_owner::CutsceneConstructorSeed {
                outer_allocator_byte: 0,
                manager_address_high_byte: 0,
            },
        );
        self.mise01 = lhr_engine::mission_play::Mise01Progress::fresh();
        self.driving_taxi = false;
        self.taxi_odometer_m = 0.0;
        self.last_drive_speed = 0.0;
        self.last_taxi_pos = [0.0; 3];
        self.mise01
            .stage_taxi_stand([stand_xz[0], spawn_y, stand_xz[1]], 3.0);
        if let Ok(Some(installation)) = &cached_installation {
            // Real MISE01 road graph for the driving destination.
            match installation.read_optional("missions/mise01/road.bin") {
                Ok(Some(bytes)) => match lhr_engine::road_network::parse_road_network(&bytes) {
                    Ok(network) => {
                        println!(
                            "MISE01 roads: {} nodes loaded for the destination",
                            network.nodes.len()
                        );
                        self.roads = Some(network);
                    }
                    Err(error) => {
                        println!("MISE01 roads parse stopped: {error:?}");
                    }
                },
                Ok(None) => println!("MISE01 roads: road.bin absent"),
                Err(error) => println!("MISE01 roads unavailable: {error}"),
            }
        }
        let taxi = self.options.root.as_ref().map(|root| {
            lhr_assets::Installation::open(root)
                .map_err(|e| e.to_string())
                .and_then(|installation| {
                    let lease = self
                        .startup_patches
                        .lease()
                        .map_err(|e| format!("Startup patch owner: {e:?}"))?;
                    lhr_engine::car_runtime::GuardedCarRuntime::open_driving_scene_with_patches(
                        installation,
                        "models/taxi00.4ds",
                        lhr_engine::car_runtime::CarRuntimeOptions {
                            material_driver_time: self.runtime_engine.driver_time() as i32,
                            ..Default::default()
                        },
                        "mise01",
                        &lease,
                    )
                    .map_err(|e| e.to_string())
                })
                .and_then(|mut taxi| taxi.start_driving("mise01").map(|_| taxi))
        });
        match taxi {
            Some(Ok(taxi)) => {
                self.car = Some(taxi);
                println!("MISE01 taxi staged: models/taxi00.4ds driving world ready");
            }
            Some(Err(error)) => {
                println!("MISE01 taxi unavailable: {error}; walking still works");
            }
            None => {}
        }
        println!(
            "MISE01 on foot: spawn [{:.1}, {:.1}, {:.1}]; stand [{:.1}, {:.1}, {:.1}]; {}",
            spawn_xz[0],
            spawn_y,
            spawn_xz[1],
            stand_xz[0],
            spawn_y,
            stand_xz[1],
            self.mise01.hud_line()
        );
        self.show_objective();
    }
    /// Advance walking, cutscene playback, taxi driving and objectives.
    fn walk_mission(&mut self, elapsed_ms: u32) {
        if !self.walk_mode() {
            return;
        }
        if self.driving_taxi {
            self.taxi_odometer_m += self.last_drive_speed.abs() * elapsed_ms.max(1) as f32 * 0.001;
            // Real destination: the road node nearest the mission end
            // detector (detector_konec from scene2 metadata). Falls back to
            // the odometer threshold when the graph or metadata is
            // unavailable.
            if self.mise01.destination().is_none() {
                let konec = self
                    .cached_installation()
                    .ok()
                    .flatten()
                    .and_then(|installation| {
                        lhr_engine::mission_play::mission_end_detector(&installation, "mise01").ok()
                    });
                if let (Some(network), Some(konec)) = (&self.roads, konec) {
                    let mut best: Option<(usize, [f32; 3])> = None;
                    let mut best_gap = f32::INFINITY;
                    for (i, record) in network.nodes.iter().enumerate() {
                        let p = record.position();
                        let gap = (p[0] - konec[0]).hypot(p[2] - konec[2]);
                        if gap < best_gap {
                            best_gap = gap;
                            best = Some((i, p));
                        }
                    }
                    if let Some((node, pos)) = best {
                        if self.mise01.stage_destination(pos, 12.0) {
                            println!(
                                "Destination: detector_konec road node {node} at [{:.1}, {:.1}, {:.1}]; drive into the 12 m marker",
                                pos[0], pos[1], pos[2]
                            );
                            self.show_objective();
                        }
                    }
                }
            }
            let before = self.mise01.stage();
            self.mise01.taxi_moved(self.last_taxi_pos);
            self.mise01.drive_distance(self.taxi_odometer_m);
            if self.mise01.stage() != before {
                println!(
                    "Objective: {} (odometer {:.0} m)",
                    self.mise01.hud_line(),
                    self.taxi_odometer_m
                );
                self.show_objective();
            }
            return;
        }
        if self.recorder.recorder_is_playing() {
            // Host clock driver: the native play-ticks decrement point stays
            // unrecovered, so the staged word counts down here while the real
            // IsPlaying predicate holds the lock. Dubbing runs the real
            // DabingTick each frame like vfunc_49 does.
            let left = self.recorder.play_ticks().saturating_sub(elapsed_ms);
            self.recorder.stage_play_ticks(left);
            let finished = self.cutscene.advance(elapsed_ms);
            let (faces, audio) = (&mut self.dabing_faces, &self.dabing_audio);
            self.dabing.dabing_tick(audio, faces, elapsed_ms);
            // Slow cinematic pan while the cutscene holds the player.
            let offset = self.camera.eye - self.camera.target;
            let rotated = Quat::from_rotation_y(0.002) * offset;
            self.camera.eye = self.camera.target + rotated;
            if finished || left == 0 {
                self.recorder.stage_play_ticks(0);
                self.recorder.recorder_set_state(
                    lhr_engine::cutscene_owner::CUTSCENE_STOPPED,
                    &mut [],
                    &mut [],
                );
                self.recorder_close_dabing();
                self.cutscene_show.set_show_start(0);
                self.mise01.cutscene_done();
                println!(
                    "Cutscene finished (state {}); {}",
                    self.recorder.recorder_get_state(),
                    self.mise01.hud_line()
                );
                self.show_objective();
            }
            return;
        }
        let forward = u8::from(self.keys.contains(&KeyCode::KeyW)) as f32
            - u8::from(self.keys.contains(&KeyCode::KeyS)) as f32;
        let strafe = u8::from(self.keys.contains(&KeyCode::KeyD)) as f32
            - u8::from(self.keys.contains(&KeyCode::KeyA)) as f32;
        let run =
            self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
        if forward != 0.0 || strafe != 0.0 {
            let offset = self.camera.eye - self.camera.target;
            let cam_yaw = (-offset.x).atan2(-offset.z);
            let before = self.mise01.stage();
            // Real-geometry ground under the feet and wall sweep against the
            // static scene; the void means a fall. One slide bounce; corners
            // stop the step.
            if let Some(player) = &mut self.walk_player {
                let ground_here = scene_ground_at(
                    &self.walk_ground,
                    &self.scene.meshes,
                    player.pos()[0],
                    player.pos()[2],
                    player.pos()[1] + 0.6,
                    4.0,
                );
                player.step(
                    elapsed_ms,
                    lhr_engine::mission_play::WalkInput {
                        forward,
                        strafe,
                        run,
                    },
                    cam_yaw,
                    ground_here,
                    |from, delta| {
                        let (rest, blocked) = self.walk_ground.sweep_walls(
                            &|index| scene_mesh_tris(&self.scene.meshes, index),
                            from,
                            delta,
                        );
                        blocked.then_some(lhr_engine::human_move_coll::StepContact {
                            newpos: rest,
                            material: 0,
                            owner_arm: false,
                        })
                    },
                );
                let pos = player.pos();
                // Hard camera follow on the ground plane; orbit kept.
                let delta = Vec3::new(
                    pos[0] - self.camera.target.x,
                    0.0,
                    pos[2] - self.camera.target.z,
                );
                self.camera.target += delta;
                self.camera.eye += delta;
                self.mise01.player_moved(pos);
            }
            if self.mise01.stage() != before {
                println!("Objective: {}", self.mise01.hud_line());
                self.show_objective();
            }
        }
    }
    fn drive_car(&mut self, elapsed_ms: u32) -> Result<(), String> {
        if !self.options.car_driving && !self.driving_taxi {
            return Ok(());
        }
        let old_ticks = self.driving_clock.ticks;
        let ticks = self.driving_clock.advance(elapsed_ms);
        if ticks == 0 {
            return Ok(());
        }
        let settings = self
            .lab
            .as_ref()
            .map_or_else(engine_lab::Settings::default, |lab| lab.settings);
        let viewport = self
            .config
            .as_ref()
            .map_or(INITIAL_CAR_VIEWPORT, |c| [c.width, c.height]);
        let owner = self.car.as_mut().ok_or("Driving car owner absent")?;
        let mut state = None;
        let mut steering_limit_at_input = None;
        let mut last_controls = None;
        for _ in 0..ticks {
            let keyboard = self.keys.take_driving_controls();
            let controls = self
                .lab
                .as_ref()
                .map_or(keyboard, |lab| lab.controls(keyboard));
            steering_limit_at_input =
                Some(owner.driving_control_feedback()?.steering_limit_radians);
            state = Some(owner.driving_step(
                driving_view::STEP_MS,
                lhr_engine::car_runtime::CarDrivingInput {
                    throttle: controls.throttle,
                    brake: controls.brake,
                    steer: controls.steer,
                    handbrake: controls.handbrake,
                    // Interactive driving stays forward-only; reverse gear
                    // is a probe choreography input for now.
                    reverse: false,
                },
            )?);
            last_controls = Some(controls);
            let root = owner.model().ok_or("Driving car model absent")?.root();
            self.camera =
                driving_view::chase_camera_with_settings(owner.arena_mut(), root, settings.chase)?;
            self.camera.vertical_fov_radians = settings.fov_degrees.to_radians();
            driving_view::control_scene_camera(owner, &self.camera, viewport)?;
            driving_view::sync_audio_listener(owner, &self.camera)?;
            let mut samples = [0.0_f32; 1536];
            owner.driving_mix_audio(48_000, &mut samples)?;
            if let Some(capture) = &mut self.audio_capture {
                capture.push(&samples).map_err(|e| e.to_string())?;
            }
            if let Some(output) = &mut self.audio_output {
                output.push(&samples).map_err(|e| e.to_string())?;
            }
        }
        let state = state.ok_or("Driving scheduler dispatched no tick")?;
        self.last_drive_speed = state.speed;
        self.last_taxi_pos = state.position;
        let controls = last_controls.ok_or("Driving scheduler dispatched no input")?;
        if self.audio_capture.is_some()
            || controls != self.driving_controls
            || old_ticks / 63 != self.driving_clock.ticks / 63
        {
            let audio_frames = self
                .audio_capture
                .as_ref()
                .map_or(0, |capture| capture.frames());
            let host_unix_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_millis();
            let feedback = owner.driving_control_feedback()?;
            let steering_limit_at_input =
                steering_limit_at_input.ok_or("Driving scheduler dispatched no input feedback")?;
            println!(
                "Driving state: {{\"tick\":{},\"position\":{:?},\"speed\":{},\"contacts\":{},\"throttle\":{},\"brake\":{},\"steer\":{},\"handbrake\":{},\"audio_frames\":{},\"host_unix_ms\":{},\"actual_throttle\":{},\"actual_brake\":{},\"steering_requested_radians\":{},\"steering_applied_radians\":{},\"steering_limit_radians\":{},\"steering_limit_at_input_radians\":{},\"handbrake_force\":{},\"gear\":{}}}",
                self.driving_clock.ticks,
                state.position,
                state.speed,
                state.contacts,
                controls.throttle,
                controls.brake,
                controls.steer,
                controls.handbrake,
                audio_frames,
                host_unix_ms,
                feedback.throttle,
                feedback.brake,
                feedback.steering_requested_radians,
                feedback.steering_applied_radians,
                feedback.steering_limit_radians,
                steering_limit_at_input,
                feedback.handbrake_force,
                feedback.gear
            );
        }
        self.driving_controls = controls;
        if owner.has_canonical_scene_world() {
            return Ok(());
        }
        let renderer = self.renderer.as_mut().ok_or("Driving renderer absent")?;
        let bucket = driving_view::world_bucket(state.position)?;
        let revision = owner.driving_world_render_revision()?;
        if self.world_bucket != Some((bucket, revision)) {
            let world = owner.driving_render_world_near(state.position, 200.)?;
            renderer.replace_meshes(self.car_draws..self.scene.meshes.len(), &world.meshes)?;
            self.scene.meshes.truncate(self.car_draws);
            self.scene.meshes.extend(world.meshes);
            self.world_bucket = Some((bucket, owner.driving_world_render_revision()?));
            println!(
                "Driving world presentation refreshed at source bucket {bucket:?}; {} actual static draws",
                self.scene.meshes.len() - self.car_draws
            );
        }
        Ok(())
    }
    /// Refresh after current camera/orbit/chase/resize and pose updates, so
    /// selected owned levels and fade reach the actual draw list every redraw.
    fn refresh_car_presentation(&mut self) -> Result<(), String> {
        let viewport = self
            .config
            .as_ref()
            .map_or(INITIAL_CAR_VIEWPORT, |c| [c.width, c.height]);
        let Some(owner) = self.car.as_mut() else {
            return Ok(());
        };
        owner
            .arena_mut()
            .set_material_driver_time(self.runtime_engine.driver_time() as i32)
            .map_err(|error| error.to_string())?;
        let snapshot = driving_view::snapshot_scene(
            owner,
            &self.camera,
            viewport,
            self.snapshots.next_number()?,
        )?;
        let renderer = self.renderer.as_mut().ok_or("Car renderer absent")?;
        let mut count = self.scene.meshes.len();
        driving_view::refresh_car_draws(
            renderer,
            &mut self.scene,
            &mut count,
            snapshot.scene.meshes,
        )?;
        for (i, lighting) in snapshot.lighting.iter().enumerate() {
            if let Some(lighting) = lighting {
                renderer.set_mesh_lighting(i, lighting)?;
            } else {
                renderer.clear_mesh_lighting(i)?;
            }
        }
        self.car_draws = count;
        self.scene_frame = Some(snapshot.frame);
        Ok(())
    }
    fn preview_car_steering(&mut self, elapsed_ms: u32) -> Result<(), String> {
        if !self.steering_preview_active {
            return Ok(());
        }
        let owner = self.car.as_mut().ok_or("Wheel steering owner absent")?;
        let request = u8::from(self.keys.contains(&KeyCode::KeyD)) as f32
            - u8::from(self.keys.contains(&KeyCode::KeyA)) as f32;
        // The original C_car AI/Update callers cap elapsed time at 83 ms.
        owner.preview_wheel_steering(request, elapsed_ms.min(83) as f32 * 0.001)?;
        Ok(())
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Ok(window) = event_loop.create_window(
            Window::default_attributes()
                .with_title(if self.options.car_driving {
                    "Lost Heaven Reborn — original-data driving"
                } else if self.options.car_inspection {
                    "Lost Heaven Reborn — car inspection / wheel steering preview"
                } else if self.lab.is_some() {
                    "Lost Heaven Reborn — Engine Lab"
                } else {
                    "Lost Heaven Reborn — original menu / static scene inspection"
                })
                .with_inner_size(winit::dpi::LogicalSize::new(
                    if self.lab.is_some() {
                        1280
                    } else if self.mode == AppMode::Menu {
                        640
                    } else {
                        960
                    },
                    if self.lab.is_some() {
                        800
                    } else if self.mode == AppMode::Menu {
                        480
                    } else {
                        640
                    },
                )),
        ) else {
            self.fail(event_loop, "Cannot create inspection window");
            return;
        };
        let window = Arc::new(window);
        let instance = lhr_render::instance();
        let Ok(surface) = instance.create_surface(window.clone()) else {
            self.fail(event_loop, "Cannot create presentation surface");
            return;
        };
        let Some(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            }))
        else {
            self.fail(event_loop, "No presentation adapter");
            return;
        };
        let size = window.inner_size();
        let Some(mut config) =
            surface.get_default_config(&adapter, size.width.max(1), size.height.max(1))
        else {
            self.fail(event_loop, "No presentation configuration");
            return;
        };
        if self.canonical.is_some() || self.car.is_some() {
            let linear_format = config.format.remove_srgb_suffix();
            if !surface
                .get_capabilities(&adapter)
                .formats
                .contains(&linear_format)
            {
                self.fail(
                    event_loop,
                    "Canonical Scene requires an unorm presentation target",
                );
                return;
            }
            config.format = linear_format;
        }
        let mut renderer = match pollster::block_on(Renderer::with_adapter(
            &adapter,
            &self.scene,
            config.format,
            self.options.linear,
        )) {
            Ok(r) => r,
            Err(e) => {
                self.fail(event_loop, &e);
                return;
            }
        };
        if let Some(owner) = &self.canonical {
            if let Err(error) = owner.upload_lighting(&mut renderer) {
                self.fail(event_loop, &error);
                return;
            }
        }
        renderer
            .set_inspection_alpha_cutout(self.options.car_inspection || self.options.car_driving);
        let swapchain = LoadingSwapchain::new(surface, &renderer.device);
        if let Err(error) = swapchain.configure(&config) {
            self.fail(event_loop, &error);
            return;
        }
        self.native_lab = self
            .lab
            .as_ref()
            .map(|_| engine_lab::NativeLab::new(&window, &renderer, config.format));
        self.adapter = Some(adapter);
        self.window = Some(window);
        self.swapchain = Some(swapchain);
        self.renderer = Some(renderer);
        self.config = Some(config);
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let Err(error) = self.lab_window_event(&event) {
            self.fail(event_loop, &error);
            return;
        }
        // Always track the real location, including motion captured by the
        // Lab. Only admitted events below may change menu hover or activate it.
        match &event {
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer.observe([position.x as f32, position.y as f32]);
            }
            WindowEvent::CursorLeft { .. } => self.pointer.leave(),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.menu_shift = modifiers.state().shift_key();
            }
            _ => {}
        }
        let consumed = match (&mut self.native_lab, &self.window, &self.lab) {
            (Some(native), Some(window), Some(lab)) => {
                native.on_window_event(window, &event, lab.visible)
            }
            _ => false,
        };
        if let Err(error) = self.lab_pointer_event(&event, consumed) {
            self.lab_status(format!("Camera motion rejected: {error}"));
        }
        // Releases must reach the gameplay key set even while a numeric UI
        // field owns keyboard focus; otherwise W/A/D can stay latched.
        if let WindowEvent::KeyboardInput { event, .. } = &event {
            if let PhysicalKey::Code(code) = event.physical_key {
                if event.state == ElementState::Released {
                    self.keys.remove(&code);
                }
                if self.lab.is_some()
                    && matches!(code, KeyCode::F1 | KeyCode::F2 | KeyCode::F3 | KeyCode::F4)
                {
                    return;
                }
            }
        }
        if consumed
            && matches!(
                &event,
                WindowEvent::KeyboardInput { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::CursorMoved { .. }
            )
        {
            if matches!(
                &event,
                WindowEvent::KeyboardInput { .. }
                    | WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        ..
                    }
            ) {
                self.keys.clear();
            }
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.menu_shift = false;
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if let Some(code) = application_key(
                    self.lab.is_some() || self.options.car_driving,
                    event.physical_key,
                    event.state,
                    is_synthetic,
                ) {
                    if event.state == ElementState::Pressed {
                        if self.mode == AppMode::Menu {
                            if let Some(navigation) = menu_navigation(code, self.menu_shift) {
                                let navigated_focus = self.ui.as_mut().and_then(|ui| {
                                    ui.navigate(navigation).then(|| ui.focus_id().to_string())
                                });
                                if let Some(focus_id) = navigated_focus {
                                    println!("Menu focus: {focus_id}");
                                    if let Err(error) = self.refresh_menu() {
                                        self.fail(event_loop, &error);
                                    }
                                }
                            } else if !event.repeat {
                                match code {
                                    KeyCode::Enter | KeyCode::NumpadEnter => {
                                        self.activate(event_loop)
                                    }
                                    KeyCode::Escape => event_loop.exit(),
                                    _ => {}
                                }
                            }
                        } else if code == KeyCode::KeyR
                            && !event.repeat
                            && (self.options.car_inspection || self.options.car_driving)
                        {
                            if let Err(error) = self.reload_car() {
                                if self.lab.is_some() && self.error.is_none() {
                                    self.lab_status(format!("Reload failed: {error}"));
                                } else {
                                    self.fail(event_loop, &error);
                                }
                            }
                        } else if self.walk_mode() && !event.repeat {
                            match code {
                                KeyCode::KeyC => {
                                    if self.recorder.recorder_is_playing() {
                                        self.recorder.stage_play_ticks(0);
                                        self.recorder.recorder_set_state(
                                            lhr_engine::cutscene_owner::CUTSCENE_STATE_0,
                                            &mut [],
                                            &mut [],
                                        );
                                        self.recorder_close_dabing();
                                        self.cutscene_show.set_show_start(0);
                                        self.cutscene =
                                            lhr_engine::mission_play::CutscenePlayback::idle();
                                        println!("Cutscene stopped");
                                    } else if self.mise01.stage()
                                        == lhr_engine::mission_play::Mise01Stage::WatchIntro
                                    {
                                        self.cutscene.start(8000);
                                        // Real recorder binding: the native state
                                        // machine and show-start global stage the
                                        // playback; the recorded-actor Tick and the
                                        // play-ticks decrement point stay deferred,
                                        // so the host counts the staged word down.
                                        // Dubbing runs the real DabingTick on a
                                        // staged subtitle channel; vfunc_49 calls
                                        // DabingTick(time) the same way.
                                        self.recorder.recorder_set_state(
                                            lhr_engine::cutscene_owner::CUTSCENE_STATE_1,
                                            &mut [],
                                            &mut [],
                                        );
                                        self.recorder.stage_play_ticks(8000);
                                        self.cutscene_show.set_show_start(1);
                                        self.dabing.dabing_init();
                                        if self.dabing.begin_subtitle_only(0, 48).is_err() {
                                            println!("Cutscene subtitle channel unavailable");
                                        }
                                        println!("Intro cutscene playing (8 s host stand-in)");
                                    } else {
                                        println!("No cutscene staged at this objective");
                                    }
                                }
                                KeyCode::Enter | KeyCode::NumpadEnter => {
                                    self.recorder.stage_play_ticks(0);
                                    self.recorder.recorder_set_state(
                                        lhr_engine::cutscene_owner::CUTSCENE_STATE_0,
                                        &mut [],
                                        &mut [],
                                    );
                                    self.recorder_close_dabing();
                                    self.cutscene_show.set_show_start(0);
                                    self.cutscene =
                                        lhr_engine::mission_play::CutscenePlayback::idle();
                                    self.mise01.cutscene_done();
                                    println!("Intro skipped; {}", self.mise01.hud_line());
                                    self.show_objective();
                                }
                                KeyCode::KeyE => {
                                    if self.mise01.stage()
                                        == lhr_engine::mission_play::Mise01Stage::BoardTaxi
                                    {
                                        if self.car.is_some() {
                                            self.mise01.boarded_taxi();
                                            self.driving_taxi = true;
                                            self.taxi_odometer_m = 0.0;
                                            println!(
                                                "Boarded the taxi; {}",
                                                self.mise01.hud_line()
                                            );
                                            self.show_objective();
                                        } else {
                                            println!("Taxi failed to stage; walking still works");
                                        }
                                    } else {
                                        println!(
                                            "No taxi to board here; {}",
                                            self.mise01.hud_line()
                                        );
                                    }
                                }
                                _ => {}
                            }
                        } else if code == KeyCode::Escape && !event.repeat {
                            let next = if self.mode == AppMode::IntroScene {
                                AppMode::FirstMissionScene
                            } else {
                                AppMode::Menu
                            };
                            if self.ui.is_some() {
                                if let Err(error) = self.transition(next) {
                                    self.fail(event_loop, &error);
                                }
                            } else {
                                event_loop.exit();
                            }
                        }
                    }
                    if self.mode != AppMode::Menu {
                        if self.options.car_inspection
                            && matches!(code, KeyCode::KeyA | KeyCode::KeyD)
                            && event.state == ElementState::Pressed
                        {
                            self.steering_preview_active = true;
                        }
                        if event.state == ElementState::Pressed {
                            self.keys.press(code, event.repeat);
                        } else {
                            self.keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { .. } if self.mode == AppMode::Menu => {
                let (Some(window), Some(ui)) = (&self.window, &mut self.ui) else {
                    return;
                };
                let size = window.inner_size();
                if self.pointer.hover(ui, [size.width, size.height]) {
                    println!("Menu pointer focus: {}", ui.focus_id());
                    if let Err(error) = self.refresh_menu() {
                        self.fail(event_loop, &error);
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.mode == AppMode::Menu => {
                let (Some(window), Some(ui)) = (&self.window, &mut self.ui) else {
                    return;
                };
                let size = window.inner_size();
                if self.pointer.select_for_click(ui, [size.width, size.height]) {
                    self.activate(event_loop);
                }
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    if let (Some(config), Some(swapchain)) = (&mut self.config, &self.swapchain) {
                        config.width = size.width;
                        config.height = size.height;
                        if let Err(error) = swapchain.configure(config) {
                            self.fail(event_loop, &error);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if self.window.as_ref().is_some_and(|w| {
                    let size = w.inner_size();
                    size.width == 0 || size.height == 0
                }) {
                    return;
                }
                let mut lab_frame = None;
                if self.lab.is_some() {
                    let diagnostics = match self.lab_diagnostics() {
                        Ok(diagnostics) => diagnostics,
                        Err(error) => {
                            self.fail(event_loop, &error);
                            return;
                        }
                    };
                    let (commands, frame) = match (&mut self.native_lab, &self.window, &self.lab) {
                        (Some(native), Some(window), Some(lab)) => {
                            native.run(window, lab, &diagnostics)
                        }
                        _ => return,
                    };
                    let (was_paused, paused) = {
                        let Some(lab) = self.lab.as_mut() else {
                            return;
                        };
                        let was_paused = lab.playback.paused();
                        if let Err(error) = lab.apply(&commands) {
                            self.fail(event_loop, &error);
                            return;
                        }
                        (was_paused, lab.playback.paused())
                    };
                    if (paused && !was_paused) || commands.step {
                        if let Err(error) = self.clear_lab_audio_queue() {
                            self.fail(event_loop, &error);
                            return;
                        }
                    }
                    if was_paused != paused {
                        self.keys.clear();
                        println!(
                            "Engine Lab: paused={paused}; driver_time_ms={}; driving_ticks={}",
                            self.runtime_engine.driver_time(),
                            self.driving_clock.ticks
                        );
                    }
                    match self.apply_lab_actions(&commands) {
                        // The new device has a new egui context/font atlas.
                        // Never submit old-device jobs after publication.
                        Ok(true) => return,
                        Ok(false) => {}
                        Err(error) if self.error.is_some() => {
                            self.fail(event_loop, &error);
                            return;
                        }
                        Err(error) => self.lab_status(format!("Action failed: {error}")),
                    }
                    if let (Some(native), Some(lab)) = (&self.native_lab, &self.lab) {
                        if native.wants_keyboard_input(lab.visible) {
                            self.keys.clear();
                        }
                    }
                    lab_frame = Some(frame);
                }
                let runtime_available = self.lab_runtime_available();
                let step = match advance_lab_frame(
                    &mut self.runtime_engine,
                    &mut self.runtime,
                    &mut self.animation,
                    &mut self.clock_backend,
                    self.lab.as_mut().map(|lab| &mut lab.playback),
                    runtime_available,
                ) {
                    Ok(step) => step,
                    Err(error) => {
                        self.fail(event_loop, &format!("Bound runtime failed: {error:?}"));
                        return;
                    }
                };
                if let Err(error) = self.advance_lab_preview(step.as_ref()) {
                    self.lab_status(format!("Preview motion rejected: {error}"));
                }
                if let Some(step) = step {
                    if self.count == 0 && self.car.is_none() {
                        println!(
                            "Bound runtime: raw delta {}, modified {}, driver time {}, {} retained model ticks dispatched; authored actors/scripts remain unbound",
                            step.raw_delta,
                            step.modified_delta,
                            step.driver_time,
                            step.models_dispatched
                        );
                    }
                    if let Err(error) = self.drive_car(step.raw_delta) {
                        self.fail(event_loop, &error);
                        return;
                    }
                    if let Err(error) = self.preview_car_steering(step.modified_delta) {
                        self.fail(event_loop, &error);
                        return;
                    }
                    self.walk_mission(step.raw_delta);
                    if let Some(lab) = &mut self.lab {
                        lab.completed_frames += 1;
                        if lab.playback.paused() {
                            println!(
                                "Engine Lab: single step {} ms; driver_time_ms={}; driving_ticks={}",
                                step.raw_delta, step.driver_time, self.driving_clock.ticks
                            );
                        }
                    }
                }

                if let Some(renderer) = &self.renderer {
                    if let Err(error) =
                        upload_bound(&mut self.runtime, &mut self.animation, renderer)
                    {
                        self.fail(event_loop, &error);
                        return;
                    }
                }
                let offset = self.camera.eye - self.camera.target;
                let mut yaw = 0.0;
                let mut pitch = 0.0;
                let mut zoom = 1.0;
                let motion_scale = self.lab.as_ref().map_or(1., |lab| {
                    self.lab_delta_seconds * 60. * lab.settings.camera_speed
                });
                let mut pan = [0.; 2];
                for key in self.keys.held_keys() {
                    match key {
                        KeyCode::ArrowLeft if !self.options.car_driving => {
                            yaw += 0.025 * motion_scale
                        }
                        KeyCode::ArrowRight if !self.options.car_driving => {
                            yaw -= 0.025 * motion_scale
                        }
                        KeyCode::ArrowUp if !self.options.car_driving => {
                            pitch += 0.025 * motion_scale
                        }
                        KeyCode::ArrowDown if !self.options.car_driving => {
                            pitch -= 0.025 * motion_scale
                        }
                        KeyCode::KeyW if !self.options.car_driving && !self.walk_mode() => {
                            zoom *= 0.98_f32.powf(motion_scale)
                        }
                        KeyCode::KeyS if !self.options.car_driving && !self.walk_mode() => {
                            zoom *= 1.02_f32.powf(motion_scale)
                        }
                        KeyCode::KeyR if self.walk_mode() => zoom *= 0.98_f32.powf(motion_scale),
                        KeyCode::KeyF if self.walk_mode() => zoom *= 1.02_f32.powf(motion_scale),
                        KeyCode::KeyJ if self.lab.is_some() && !self.options.car_driving => {
                            pan[0] -= 0.01 * motion_scale
                        }
                        KeyCode::KeyL if self.lab.is_some() && !self.options.car_driving => {
                            pan[0] += 0.01 * motion_scale
                        }
                        KeyCode::KeyI if self.lab.is_some() && !self.options.car_driving => {
                            pan[1] += 0.01 * motion_scale
                        }
                        KeyCode::KeyK if self.lab.is_some() && !self.options.car_driving => {
                            pan[1] -= 0.01 * motion_scale
                        }
                        _ => {}
                    }
                }
                let rotated = Quat::from_rotation_y(yaw)
                    * Quat::from_axis_angle(offset.cross(Vec3::Y).normalize_or_zero(), pitch)
                    * offset
                    * zoom;
                if self.lab.is_some() {
                    if let Err(error) = lab_camera::orbit(&mut self.camera, yaw, pitch, zoom)
                        .and_then(|_| lab_camera::pan(&mut self.camera, pan[0], pan[1]))
                    {
                        self.lab_status(format!("Camera motion rejected: {error}"));
                    }
                } else if rotated.normalize().dot(Vec3::Y).abs() < 0.995
                    && rotated.length() > self.camera.near * 2.0
                    && rotated.length() < self.camera.far * 0.8
                {
                    self.camera.eye = self.camera.target + rotated;
                }
                if let Err(error) = self.apply_lab_camera() {
                    self.fail(event_loop, &error);
                    return;
                }
                if let Some(owner) = &mut self.canonical {
                    let viewport = self
                        .config
                        .as_ref()
                        .map_or(INITIAL_CAR_VIEWPORT, |c| [c.width, c.height]);
                    let result = (|| -> Result<(), String> {
                        owner
                            .arena
                            .set_material_driver_time(self.runtime_engine.driver_time() as i32)
                            .map_err(|error| error.to_string())?;
                        owner.set_inspection_camera_pose(&self.camera)?;
                        if self.lab.is_some() {
                            owner.set_inspection_camera_fov(&self.camera, viewport)?;
                        }
                        let snapshot = owner.snapshot(viewport, self.snapshots.next_number()?)?;
                        let renderer = self
                            .renderer
                            .as_mut()
                            .ok_or("Canonical Scene renderer absent")?;
                        let count = self
                            .scene
                            .meshes
                            .len()
                            .saturating_sub(usize::from(self.mode == AppMode::Menu));
                        let mut count = count;
                        driving_view::refresh_car_draws(
                            renderer,
                            &mut self.scene,
                            &mut count,
                            snapshot.scene.meshes,
                        )?;
                        owner.upload_lighting(renderer)?;
                        self.scene_frame = Some(snapshot.frame);
                        Ok(())
                    })();
                    if let Err(error) = result {
                        self.fail(event_loop, &error);
                        return;
                    }
                }
                if let Err(error) = self.refresh_car_presentation() {
                    self.fail(event_loop, &error);
                    return;
                }
                if let Some(renderer) = &mut self.renderer {
                    if let Err(error) = refresh_owned_material_draws(
                        &mut self.runtime,
                        &mut self.scene,
                        renderer,
                        self.runtime_engine.driver_time(),
                    ) {
                        self.fail(event_loop, &error);
                        return;
                    }
                }
                if let Err(error) = self.apply_lab_presentation() {
                    self.fail(event_loop, &error);
                    return;
                }
                if let (Some(native), Some(renderer), Some(ui)) =
                    (&mut self.native_lab, &self.renderer, &lab_frame)
                {
                    native.prepare_textures(renderer, ui);
                }
                if let (Some(window), Some(swapchain), Some(renderer), Some(config)) =
                    (&self.window, &self.swapchain, &self.renderer, &self.config)
                {
                    let result = swapchain.present_redraw(window, renderer, config, |texture| {
                        let view = texture.create_view(&Default::default());
                        let mut encoder = if let Some(scene_frame) = &self.scene_frame {
                            if self.mode == AppMode::Menu {
                                renderer.render_scene_frame_with_overlay(
                                    &view,
                                    config.width,
                                    config.height,
                                    scene_frame,
                                    menu::DESIGN,
                                )
                            } else {
                                renderer.render_scene_frame(
                                    &view,
                                    config.width,
                                    config.height,
                                    scene_frame,
                                )
                            }?
                        } else if self.mode == AppMode::Menu {
                            renderer.render_with_overlay(
                                &view,
                                config.width,
                                config.height,
                                &self.camera,
                                menu::DESIGN,
                            )
                        } else {
                            renderer.render(&view, config.width, config.height, &self.camera)
                        };
                        let mut commands = match (&mut self.native_lab, &lab_frame) {
                            (Some(native), Some(ui)) => {
                                native.paint(renderer, &mut encoder, &view, ui)
                            }
                            _ => Vec::new(),
                        };
                        commands.push(encoder.finish());
                        Ok(commands)
                    });
                    match result {
                        Ok(true) => {
                            if let (Some(native), Some(_)) = (&mut self.native_lab, &lab_frame) {
                                native.frame_presented();
                            }
                            self.count += 1;
                        }
                        Ok(false) => {}
                        Err(error) => {
                            self.fail(event_loop, &error);
                            return;
                        }
                    }
                }
                if let (Some(native), Some(renderer), Some(ui)) =
                    (&mut self.native_lab, &self.renderer, lab_frame)
                {
                    native.finish(renderer, ui);
                }
                if self.options.frames > 0 && self.count >= self.options.frames {
                    if let Some(path) = &self.options.capture {
                        let (Some(renderer), Some(window)) = (&self.renderer, &self.window) else {
                            self.fail(event_loop, "Capture renderer or window absent");
                            return;
                        };
                        let size = window.inner_size();
                        let result = if let Some(frame) = &self.scene_frame {
                            if self.mode == AppMode::Menu {
                                renderer.capture_scene_frame_with_overlay(
                                    size.width,
                                    size.height,
                                    frame,
                                    menu::DESIGN,
                                    path,
                                )
                            } else {
                                renderer.capture_scene_frame(size.width, size.height, frame, path)
                            }
                        } else if self.mode == AppMode::Menu {
                            renderer.capture_with_overlay(
                                size.width,
                                size.height,
                                &self.camera,
                                menu::DESIGN,
                                path,
                            )
                        } else {
                            renderer.capture(size.width, size.height, &self.camera, path)
                        };
                        if result.is_err() {
                            self.fail(event_loop, "Capture failed");
                            return;
                        }
                    }
                    event_loop.exit();
                }
                APP_NEXT_FRAME_AT.with(|slot| {
                    slot.set(Some(
                        std::time::Instant::now() + std::time::Duration::from_millis(16),
                    ))
                });
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.options.frames > 0 {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        let now = std::time::Instant::now();
        let target = APP_NEXT_FRAME_AT.with(|slot| slot.get()).unwrap_or(now);
        if now >= target {
            let next = now + std::time::Duration::from_millis(16);
            APP_NEXT_FRAME_AT.with(|slot| slot.set(Some(next)));
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next));
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        } else {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(target));
        }
    }
}

const MENU_WINDOW_TITLE: &str = "Lost Heaven Reborn — original menu / static scene inspection";

/// Verified real Mafia (2002) scenes selectable from the Czech Main Menu (`3` / `S`) —
/// all 79/79 original PC scenes from `a1.dta` + `a8.dta` verified in DX12 with `zero_leaks=true`.
pub const VERIFIED_SCENES: &[(&str, &str)] = &[
    ("MISE01", "Mise 01 — Nabídka, která se neodmítá"),
    ("00menu", "00menu — 3D Hlavní menu"),
    ("TUTORIAL", "Výuka — Sklad (Tutorial)"),
    ("EXTREME", "Volná jízda — Extrémní"),
    ("autosalon", "Autosalon (Encyklopedie aut)"),
    ("intro", "Intro — Lost Heaven"),
    ("02NORMANCELA", "Prolog — Kavárna (Detektiv Norman)"),
    ("intermezzo02", "Intermezzo 02"),
    ("intermezzo03", "Intermezzo 03"),
    ("intermezzo4", "Intermezzo 04"),
    ("fmv intermezzo05", "Intermezzo 05"),
    ("fmv konec", "Konec hry (FMV)"),
    ("mise02-ulicka", "Mise 02 — Uprchlík (Ulička)"),
    ("mise02a-taxi", "Mise 02a — Uprchlík (Taxikář)"),
    ("MISE02-SALIERY", "Mise 02 — Salieriho bar"),
    ("MISE03-SALIERY", "Mise 03 — Molotov Party (Salieriho bar)"),
    ("mise03-morello", "Mise 03 — Molotov Party (Morellův dvůr)"),
    ("MISE03-SALIERYKONEC", "Mise 03 — Molotov Party (Návrat)"),
    ("MISE04-SALIERY", "Mise 04 — Běžná rutina (Salieriho bar)"),
    ("mise04-mesto", "Mise 04 — Běžná rutina (Město)"),
    ("mise04-krajina", "Mise 04 — Běžná rutina (Venkov)"),
    (
        "MISE04-MOTOREST",
        "Mise 04 — Běžná rutina (Clarkův motorest)",
    ),
    ("MISE05-SALIERY", "Mise 05 — Fairplay (Salieriho bar)"),
    ("mise05-mesto", "Mise 05 — Fairplay (Město)"),
    ("MISE06-SALIERY", "Mise 06 — Fairplay (Závod — Bar)"),
    ("mise06-autodrom", "Mise 06 — Fairplay (Autodrom)"),
    ("mise06-mesto", "Mise 06 — Fairplay (Závod — Město)"),
    ("mise06-oslava", "Mise 06 — Oslava"),
    ("MISE07-SALIERY", "Mise 07 — Sára (Salieriho bar)"),
    ("MISE07-SARA", "Mise 07 — Sára (Noční doprovod)"),
    ("MISE07B-SALIERY", "Mise 07b — Radši si zvykej (Bar)"),
    (
        "MISE07B-CHULIGANI",
        "Mise 07b — Radši si zvykej (Chuligáni)",
    ),
    ("mise08-mesto", "Mise 08 — Kněz (Město)"),
    ("mise08-hotel", "Mise 08 — Kněz (Hotel Corleone)"),
    ("mise08-kostel", "Mise 08 — Kněz (Kostel)"),
    ("MISE09-SALIERY", "Mise 09 — Výlet do přírody (Bar)"),
    ("MISE09-MESTO", "Mise 09 — Výlet do přírody (Město)"),
    ("mise09-krajina", "Mise 09 — Výlet do přírody (Farma)"),
    ("MISE09-PREJIMKA", "Mise 09 — Výlet do přírody (Přejímka)"),
    ("MISE10-SALIERY", "Mise 10 — Omerta (Salieriho bar)"),
    ("MISE10-MESTO", "Mise 10 — Omerta (Město)"),
    ("MISE10-LETISTE", "Mise 10 — Omerta (Letiště)"),
    ("MISE11-SALIERY", "Mise 11 — Návštěva lepších lidí (Bar)"),
    ("mise11-mesto", "Mise 11 — Návštěva lepších lidí (Město)"),
    ("MISE11-VILA", "Mise 11 — Návštěva lepších lidí (Vila)"),
    ("MISE12-SALIERY", "Mise 12 — Skvělý obchod (Salieriho bar)"),
    ("MISE12-MESTO", "Mise 12 — Skvělý obchod (Město)"),
    ("mise12-garage", "Mise 12 — Skvělý obchod (Garáž)"),
    ("mise13-mesto", "Mise 13 — Bon Appétit (Město)"),
    (
        "MISE13-RESTAURACE",
        "Mise 13 — Bon Appétit (Pepeho restaurace)",
    ),
    ("MISE13-MESTO2", "Mise 13 — Bon Appétit (Útok)"),
    ("MISE13-ZRADCE", "Mise 13 — Bon Appétit (Zrádce Carlo)"),
    ("MISE14-SALIERY", "Mise 14 — Všechno nejlepší (Bar)"),
    ("mise14-mesto", "Mise 14 — Všechno nejlepší (Město)"),
    ("mise14-parnik", "Mise 14 — Všechno nejlepší (Parník)"),
    ("mise15-saliery", "Mise 15 — Bastard se štěstím (Bar)"),
    ("mise15-mesto", "Mise 15 — Bastard se štěstím (Město)"),
    ("MISE15-PRISTAV", "Mise 15 — Bastard se štěstím (Přístav)"),
    ("MISE16-SALIERY", "Mise 16 — Smetánka (Salieriho bar)"),
    ("mise16-mesto", "Mise 16 — Smetánka (Město)"),
    ("mise16-krajina", "Mise 16 — Smetánka (Venkov)"),
    ("MISE16-LETISTE", "Mise 16 — Smetánka (Letiště)"),
    ("mise17-saliery", "Mise 17 — Volební kampaň (Bar)"),
    ("mise17-mesto", "Mise 17 — Volební kampaň (Město)"),
    ("mise17-vezeni", "Mise 17 — Volební kampaň (Stará věznice)"),
    ("MISE18-SALIERY", "Mise 18 — Jen tak pro radost (Bar)"),
    ("mise18-mesto", "Mise 18 — Jen tak pro radost (Město)"),
    ("mise18-pristav", "Mise 18 — Jen tak pro radost (Přístav)"),
    ("MISE19-PAULI", "Mise 19 — Melouch (Paulieho byt)"),
    ("mise19-mesto", "Mise 19 — Melouch (Město)"),
    ("mise19-banka", "Mise 19 — Melouch (Banka)"),
    ("MISE20-PAULI", "Mise 20 — Smrt umění (Paulieho byt)"),
    ("MISE20-MESTO", "Mise 20 — Smrt umění (Město)"),
    ("MISE20-GALERY", "Mise 20 — Smrt umění (Galerie)"),
    ("freeride", "Volná jízda — Město (Den)"),
    ("freeridenoc", "Volná jízda — Město (Noc)"),
    ("freeitaly", "Volná jízda — Malá Itálie"),
    ("freekrajina", "Volná jízda — Venkov (Den)"),
    ("freekrajinanoc", "Volná jízda — Venkov (Noc)"),
    ("championship", "Závodní šampionát — Velká cena Lost Heaven"),
];

/// Freeride location/time-of-day presets cycled via `4` / `N` in the Czech Main Menu.
pub const FREERIDE_PRESETS: &[(&str, &str)] = &[
    ("freeride", "Město — Den"),
    ("freeridenoc", "Město — Noc"),
    ("freeitaly", "Malá Itálie"),
    ("freekrajina", "Venkov — Den"),
    ("freekrajinanoc", "Venkov — Noc"),
];

/// Live gameplay mission target launched directly from the Czech Main Menu.
#[derive(Clone, Debug, Eq, PartialEq)]
enum MenuGameplayLaunch {
    NewGameMise01,
    FreeRide,
    RacingChampionship,
    CustomMission(String),
}

impl MenuGameplayLaunch {
    fn mission_name(&self) -> &str {
        match self {
            Self::NewGameMise01 => "MISE01",
            Self::FreeRide => lhr_engine::mission_load_session::FREERIDE_MISSION,
            Self::RacingChampionship => "mise06-autodrom",
            Self::CustomMission(name) if name.eq_ignore_ascii_case("championship") => {
                "mise06-autodrom"
            }
            Self::CustomMission(name) => name.as_str(),
        }
    }

    fn is_racing_championship(&self) -> bool {
        matches!(self, Self::RacingChampionship)
            || matches!(
                self,
                Self::CustomMission(name) if name.eq_ignore_ascii_case("championship")
            )
    }

    fn resolved_with_freeride_preset(self, preset_index: usize) -> Self {
        match self {
            Self::FreeRide => {
                let idx = preset_index % FREERIDE_PRESETS.len();
                let preset_mission = FREERIDE_PRESETS[idx].0;
                if preset_mission
                    .eq_ignore_ascii_case(lhr_engine::mission_load_session::FREERIDE_MISSION)
                {
                    Self::FreeRide
                } else {
                    Self::CustomMission(preset_mission.to_string())
                }
            }
            other => other,
        }
    }

    fn build_config(
        &self,
        root: PathBuf,
        viewport: [u32; 2],
        linear_filtering: bool,
    ) -> live_gameplay_host::InteractiveGameplayConfig {
        let mut config =
            live_gameplay_host::InteractiveGameplayConfig::new(root, self.mission_name());
        config.viewport = viewport;
        config.linear_filtering = linear_filtering;
        config.championship_mode = self.is_racing_championship();
        if matches!(self, Self::FreeRide)
            || self
                .mission_name()
                .eq_ignore_ascii_case(lhr_engine::mission_load_session::FREERIDE_MISSION)
        {
            config.freeride_selection = Some(live_gameplay_host::default_freeride_selection());
        }
        config
    }
}

/// Top-level phase of the single-window Czech Main Menu <-> Live Gameplay loop.
#[derive(Clone, Debug, Eq, PartialEq)]
enum MenuShellPhase {
    MainMenu,
    PlayingFmv { video: String },
    Credits,
    ProfileSelect,
    LoadGameBrowser,
    LiveGameplay { mission: String },
}

/// Discrete menu/gameplay transition triggers handled by [`resolve_menu_shell_transition`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MenuShellInput {
    ActivateAction(menu::Action),
    ClickFreeRideButton,
    ClickLoadGameButton,
    ClickOptionsButton,
    ClickCreditsButton,
    ClickProfileButton,
    #[allow(dead_code)]
    FmvMouseClick,
    ShortcutKey(KeyCode),
    GameplayEscape,
}

/// Pure transition decision for the Czech Main Menu <-> Live Gameplay shell.
#[derive(Clone, Debug, Eq, PartialEq)]
enum MenuShellTransition {
    NoOp,
    ExitApp,
    EnterLiveGameplay(MenuGameplayLaunch),
    LoadSavedGame,
    OpenOptions,
    OpenCredits,
    OpenProfileSelect,
    ReturnToMainMenu,
}

fn resolve_menu_shell_transition(
    phase: &MenuShellPhase,
    input: MenuShellInput,
) -> MenuShellTransition {
    match (phase, input) {
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::NewGame))
        | (MenuShellPhase::MainMenu, MenuShellInput::ShortcutKey(KeyCode::Digit1)) => {
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::NewGameMise01)
        }
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::FreeRide))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickFreeRideButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyF | KeyCode::Digit2),
        ) => MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::FreeRide),
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Tutorial))
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyT | KeyCode::Digit7),
        ) => MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
            "TUTORIAL".to_string(),
        )),
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Extreme))
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyX | KeyCode::Digit8),
        ) => MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
            "EXTREME".to_string(),
        )),
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Racing))
        | (MenuShellPhase::MainMenu, MenuShellInput::ShortcutKey(KeyCode::KeyG)) => {
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::RacingChampionship)
        }
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Intro)) => {
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "intro".to_string(),
            ))
        }
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Carcyclopedia)) => {
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "autosalon".to_string(),
            ))
        }
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::LoadGame))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickLoadGameButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyL | KeyCode::Digit5),
        ) => MenuShellTransition::LoadSavedGame,
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Options))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickOptionsButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyO | KeyCode::Digit6),
        ) => MenuShellTransition::OpenOptions,
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Credits))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickCreditsButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyC | KeyCode::Digit9),
        ) => MenuShellTransition::OpenCredits,
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Profile))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickProfileButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyP | KeyCode::Digit0),
        ) => MenuShellTransition::OpenProfileSelect,
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Quit))
        | (MenuShellPhase::MainMenu, MenuShellInput::ShortcutKey(KeyCode::Escape)) => {
            MenuShellTransition::ExitApp
        }
        (
            MenuShellPhase::PlayingFmv { .. },
            MenuShellInput::ShortcutKey(
                KeyCode::Escape | KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter,
            )
            | MenuShellInput::FmvMouseClick,
        )
        | (
            MenuShellPhase::Credits,
            MenuShellInput::ShortcutKey(KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter),
        )
        | (MenuShellPhase::ProfileSelect, MenuShellInput::ShortcutKey(KeyCode::Escape))
        | (MenuShellPhase::LoadGameBrowser, MenuShellInput::ShortcutKey(KeyCode::Escape))
        | (MenuShellPhase::LiveGameplay { .. }, MenuShellInput::GameplayEscape) => {
            MenuShellTransition::ReturnToMainMenu
        }
        _ => MenuShellTransition::NoOp,
    }
}

/// Generic owner for the Main Menu <-> Live Gameplay session lifecycle.
///
/// Guarantees that at most one live session exists at a time, failed launches
/// leave the shell safely on the Main Menu, and every teardown asserts zero
/// leaked session owners before restoring [`MenuShellPhase::MainMenu`].
struct MenuGameplayStateMachine<S> {
    active: Option<(String, S)>,
}

impl<S> Default for MenuGameplayStateMachine<S> {
    fn default() -> Self {
        Self { active: None }
    }
}

impl<S> MenuGameplayStateMachine<S> {
    fn phase(&self) -> MenuShellPhase {
        match &self.active {
            Some((mission, _)) => MenuShellPhase::LiveGameplay {
                mission: mission.clone(),
            },
            None => MenuShellPhase::MainMenu,
        }
    }

    fn active(&self) -> Option<&S> {
        self.active.as_ref().map(|(_, session)| session)
    }

    fn active_mut(&mut self) -> Option<&mut S> {
        self.active.as_mut().map(|(_, session)| session)
    }

    fn launch(
        &mut self,
        launch: MenuGameplayLaunch,
        start: impl FnOnce(&MenuGameplayLaunch) -> Result<S, String>,
    ) -> Result<(), String> {
        if let Some((current, _)) = &self.active {
            return Err(format!(
                "Cannot launch '{}' while live gameplay '{}' is active",
                launch.mission_name(),
                current
            ));
        }
        let mission_name = launch.mission_name().to_string();
        let session = start(&launch)?;
        self.active = Some((mission_name, session));
        Ok(())
    }

    fn teardown_to_menu(
        &mut self,
        shutdown: impl FnOnce(S) -> Result<live_gameplay_host::LiveGameplayShutdownReport, String>,
    ) -> Result<Option<live_gameplay_host::LiveGameplayShutdownReport>, String> {
        let Some((mission, session)) = self.active.take() else {
            return Ok(None);
        };
        let report = shutdown(session)?;
        if !report.zero_leaks
            || report.owned_counts_after_disposal
                != lhr_engine::mission_load_session::MissionOwnedCounts::default()
        {
            return Err(format!(
                "Live gameplay '{mission}' leaked session owners after Esc teardown: {:?}",
                report.owned_counts_after_disposal
            ));
        }
        Ok(Some(report))
    }

    #[cfg(test)]
    fn transition_to_next_mission(
        &mut self,
        next_scene: String,
        shutdown: impl FnOnce(S) -> Result<live_gameplay_host::LiveGameplayShutdownReport, String>,
        start: impl FnOnce(&MenuGameplayLaunch) -> Result<S, String>,
    ) -> Result<Option<live_gameplay_host::LiveGameplayShutdownReport>, String> {
        let report = self.teardown_to_menu(shutdown)?;
        self.launch(MenuGameplayLaunch::CustomMission(next_scene), start)?;
        Ok(report)
    }
}

/// Resolve one button's 800x600 design-space hit rectangle from `mainmenu.mnu`
/// using the exact layout offset used by `lhr_engine::menu::MenuUi`.
fn load_menu_item_rect(installation: &lhr_assets::Installation, item_id: u32) -> Option<[f32; 4]> {
    let bytes = installation.read("tables/menu/mainmenu.mnu").ok()?;
    let definition = lhr_assets::parse_menu_definition(&bytes).ok()?;
    let root = definition.items.first()?.rect;
    let item = definition
        .items
        .iter()
        .find(|item| item.kind == *b"ttub" && item.id == item_id)?;
    Some([
        root[0] + item.rect[0],
        root[1] + 40.0 + item.rect[1],
        item.rect[2],
        item.rect[3],
    ])
}

fn hit_menu_design_rect(
    rect: Option<[f32; 4]>,
    physical_pos: Option<[f32; 2]>,
    viewport: [u32; 2],
) -> bool {
    let (Some(rect), Some(physical)) = (rect, physical_pos) else {
        return false;
    };
    if viewport.contains(&0) || !physical.into_iter().all(f32::is_finite) {
        return false;
    }
    let design = menu::design_position(physical, viewport);
    design[0] >= rect[0]
        && design[0] < rect[0] + rect[2]
        && design[1] >= rect[1]
        && design[1] < rect[1] + rect[3]
}

fn build_scene_selector_overlay(
    selected_index: usize,
) -> lhr_engine::session_hud_overlay::SceneSelectorOverlay {
    let items = VERIFIED_SCENES
        .iter()
        .map(|(_, label)| (*label).to_string())
        .collect();
    lhr_engine::session_hud_overlay::SceneSelectorOverlay {
        title: "Výběr scény / mise".to_string(),
        items,
        selected_index: selected_index.min(VERIFIED_SCENES.len().saturating_sub(1)),
        footer_hint: "Šipky: Výběr  |  Enter: Spustit  |  Esc: Zavřít".to_string(),
    }
}

/// Outcome of feeding a key press into the Main Menu Scene Selector (`3` / `S`).
#[derive(Clone, Debug, Eq, PartialEq)]
enum SceneSelectorKeyOutcome {
    /// Key was not handled by the scene selector.
    Ignored,
    /// Selector opened, closed, or moved selection; menu overlay should refresh.
    RefreshOverlay,
    /// User pressed `Enter` on a verified scene; launch it as a live mission.
    Launch(MenuGameplayLaunch),
}

fn handle_scene_selector_key(
    open: &mut bool,
    selected_index: &mut usize,
    code: KeyCode,
) -> SceneSelectorKeyOutcome {
    if !*open {
        if matches!(code, KeyCode::KeyS | KeyCode::Digit3) {
            *open = true;
            *selected_index = (*selected_index).min(VERIFIED_SCENES.len().saturating_sub(1));
            return SceneSelectorKeyOutcome::RefreshOverlay;
        }
        return SceneSelectorKeyOutcome::Ignored;
    }
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            *selected_index = (*selected_index + VERIFIED_SCENES.len() - 1) % VERIFIED_SCENES.len();
            SceneSelectorKeyOutcome::RefreshOverlay
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            *selected_index = (*selected_index + 1) % VERIFIED_SCENES.len();
            SceneSelectorKeyOutcome::RefreshOverlay
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            let (scene_id, _) = VERIFIED_SCENES[*selected_index % VERIFIED_SCENES.len()];
            *open = false;
            if scene_id.eq_ignore_ascii_case("championship") {
                SceneSelectorKeyOutcome::Launch(MenuGameplayLaunch::RacingChampionship)
            } else {
                SceneSelectorKeyOutcome::Launch(MenuGameplayLaunch::CustomMission(
                    scene_id.to_string(),
                ))
            }
        }
        KeyCode::Escape | KeyCode::Digit3 => {
            *open = false;
            SceneSelectorKeyOutcome::RefreshOverlay
        }
        _ => SceneSelectorKeyOutcome::RefreshOverlay,
    }
}

fn cycle_freeride_preset(index: &mut usize) -> (&'static str, &'static str) {
    *index = (*index + 1) % FREERIDE_PRESETS.len();
    FREERIDE_PRESETS[*index]
}

/// Interactive Czech Main Menu Load Game Slot Browser (`Autosave` + `Slot 1..=5`)
/// backed by live metadata from `save_profile::list_profile_save_slots`.
#[derive(Clone, Debug)]
struct LoadGameBrowserState {
    profile_idx: u32,
    profile_name: String,
    slots: Vec<lhr_engine::save_profile::SaveSlotMetadata>,
    selected_index: usize,
    status_message: Option<String>,
}

impl LoadGameBrowserState {
    fn open(save_dir: &std::path::Path, profile_idx: u32, profile_name: String) -> Self {
        let slots = lhr_engine::save_profile::list_profile_save_slots(save_dir, profile_idx);
        let selected_index = slots.iter().position(|meta| meta.occupied).unwrap_or(0);
        Self {
            profile_idx,
            profile_name,
            slots,
            selected_index,
            status_message: None,
        }
    }

    fn refresh(&mut self, save_dir: &std::path::Path) {
        self.slots = lhr_engine::save_profile::list_profile_save_slots(save_dir, self.profile_idx);
        let total = self.slots.len() + 1;
        if self.selected_index >= total {
            self.selected_index = total.saturating_sub(1);
        }
    }

    fn to_overlay(&self) -> lhr_engine::session_hud_overlay::PauseMenuOverlay {
        let mut items: Vec<String> = self
            .slots
            .iter()
            .map(|meta| {
                if meta.occupied && meta.cash_usd > 0 {
                    format!("{} | ${}", meta.display_label, meta.cash_usd)
                } else {
                    meta.display_label.clone()
                }
            })
            .collect();
        items.push("Zpět".to_string());
        let footer_hint = if let Some(msg) = &self.status_message {
            format!("{msg}  |  Šipky: Výběr  |  Enter: Načíst  |  Del: Smazat  |  Esc: Zpět")
        } else {
            "Šipky / WASD: Výběr  |  Enter: Načíst  |  Del: Smazat  |  Esc: Zpět".to_string()
        };
        lhr_engine::session_hud_overlay::PauseMenuOverlay {
            title: format!("NAHRÁT HRU — {}", self.profile_name),
            selected_index: self.selected_index.min(items.len().saturating_sub(1)),
            items,
            footer_hint,
        }
    }
}

/// Outcome of feeding a key press into [`LoadGameBrowserState`].
#[derive(Clone, Debug, PartialEq)]
enum LoadGameBrowserKeyOutcome {
    RefreshOverlay,
    LoadSnapshot {
        slot_index: u32,
        snapshot: Box<lhr_engine::binary_savegame::BinarySaveSnapshot>,
    },
    CloseToMainMenu,
}

fn handle_load_game_browser_key(
    state: &mut LoadGameBrowserState,
    save_dir: &std::path::Path,
    code: KeyCode,
) -> LoadGameBrowserKeyOutcome {
    let total = state.slots.len() + 1;
    match code {
        KeyCode::Escape => LoadGameBrowserKeyOutcome::CloseToMainMenu,
        KeyCode::ArrowUp | KeyCode::KeyW => {
            state.selected_index = (state.selected_index + total - 1) % total;
            state.status_message = None;
            LoadGameBrowserKeyOutcome::RefreshOverlay
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            state.selected_index = (state.selected_index + 1) % total;
            state.status_message = None;
            LoadGameBrowserKeyOutcome::RefreshOverlay
        }
        KeyCode::Delete | KeyCode::Backspace => {
            if let Some(meta) = state.slots.get(state.selected_index) {
                let slot_index = meta.slot_index;
                match lhr_engine::save_profile::delete_profile_save_slot(
                    save_dir,
                    state.profile_idx,
                    slot_index,
                ) {
                    Ok(true) => {
                        state.refresh(save_dir);
                        state.status_message = Some(
                            if slot_index == lhr_engine::save_profile::AUTOSAVE_SLOT_INDEX {
                                "Autosave smazán".to_string()
                            } else {
                                format!("Slot {slot_index} smazán")
                            },
                        );
                    }
                    Ok(false) => {
                        state.status_message = Some("Pozice je již prázdná".to_string());
                    }
                    Err(err) => {
                        state.status_message = Some(format!("Chyba mazání: {err}"));
                    }
                }
            }
            LoadGameBrowserKeyOutcome::RefreshOverlay
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            let Some(meta) = state.slots.get(state.selected_index) else {
                return LoadGameBrowserKeyOutcome::CloseToMainMenu;
            };
            let slot_index = meta.slot_index;
            if !meta.occupied {
                state.status_message = Some("Vybraná pozice je prázdná".to_string());
                return LoadGameBrowserKeyOutcome::RefreshOverlay;
            }
            match lhr_engine::save_profile::load_binary_slot(
                save_dir,
                state.profile_idx,
                slot_index,
            )
            .and_then(|snapshot| {
                snapshot.validate_gameplay_restore()?;
                Ok(snapshot)
            }) {
                Ok(snapshot) => LoadGameBrowserKeyOutcome::LoadSnapshot {
                    slot_index,
                    snapshot: Box::new(snapshot),
                },
                Err(error) => {
                    eprintln!("Nepodařilo se načíst uloženou hru (slot {slot_index}): {error}");
                    state.status_message = Some("Chyba načtení uložené pozice".to_string());
                    LoadGameBrowserKeyOutcome::RefreshOverlay
                }
            }
        }
        _ => LoadGameBrowserKeyOutcome::RefreshOverlay,
    }
}

fn build_options_menu_overlay(
    options: &lhr_engine::game_options::GameOptions,
    selected_index: usize,
) -> lhr_engine::session_hud_overlay::PauseMenuOverlay {
    let items = options.menu_items();
    lhr_engine::session_hud_overlay::PauseMenuOverlay {
        title: "NASTAVENÍ".to_string(),
        selected_index: selected_index.min(items.len().saturating_sub(1)),
        items,
        footer_hint: "Šipky / WASD: Výběr / Změnit  |  Enter: Potvrdit  |  Esc: Zpět".to_string(),
    }
}

/// Outcome of feeding a key press into the Main Menu Options modal (`6` / `O` / Nastavení).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OptionsMenuKeyOutcome {
    /// Key was not handled by the options menu.
    Ignored,
    /// Options overlay opened, closed, navigated, or modified a setting.
    RefreshOverlay { save: bool },
}

fn handle_options_menu_key(
    open: &mut bool,
    selected_index: &mut usize,
    options: &mut lhr_engine::game_options::GameOptions,
    code: KeyCode,
) -> OptionsMenuKeyOutcome {
    let item_count = options.menu_items().len().max(1);
    if !*open {
        if matches!(code, KeyCode::KeyO | KeyCode::Digit6) {
            *open = true;
            *selected_index = (*selected_index).min(item_count - 1);
            return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
        }
        return OptionsMenuKeyOutcome::Ignored;
    }
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            *selected_index = (*selected_index + item_count - 1) % item_count;
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            *selected_index = (*selected_index + 1) % item_count;
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        }
        KeyCode::ArrowLeft | KeyCode::KeyA => {
            let _ = options.adjust_item(*selected_index, -1);
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        KeyCode::ArrowRight | KeyCode::KeyD => {
            let _ = options.adjust_item(*selected_index, 1);
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            if options.adjust_item(*selected_index, 0) {
                *open = false;
            }
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        KeyCode::Escape | KeyCode::KeyO | KeyCode::Digit6 => {
            *open = false;
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        _ => OptionsMenuKeyOutcome::RefreshOverlay { save: false },
    }
}

/// Safe filesystem + localized text database adapter implementing
/// [`lhr_engine::load_save_ui::LoadSaveHost`] for `parse_credits` and native
/// encrypted binary `savegame/mafiaNNN.sav` `GStream` I/O.
struct DiskLoadSaveHost<'a> {
    base_dir: &'a std::path::Path,
    text_db: Option<&'a lhr_assets::TextDb>,
}

impl<'a> DiskLoadSaveHost<'a> {
    fn resolve(&self, rel: &str) -> PathBuf {
        self.base_dir.join(rel.replace('\\', "/"))
    }
}

impl lhr_engine::load_save_ui::LoadSaveHost for DiskLoadSaveHost<'_> {
    fn ensure_dir(&mut self, dir: &str) {
        let _ = std::fs::create_dir_all(self.resolve(dir));
    }

    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.resolve(path)).ok()
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> bool {
        let full = self.resolve(path);
        if let Some(parent) = full.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return false;
            }
        }
        std::fs::write(full, data).is_ok()
    }

    fn remove_file(&mut self, path: &str) -> bool {
        std::fs::remove_file(self.resolve(path)).is_ok()
    }

    fn dta_read_file(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }

    fn text_db_get_or_none(&self, id: u32) -> Option<String> {
        if id == 0 {
            return None;
        }
        self.text_db.and_then(|db| db.get(id)).map(str::to_string)
    }

    fn text_db_load(&mut self, _path: &str) {}
    fn text_db_unload(&mut self) {}
    fn indicators_destroy(&mut self) {}
    fn indicators_language_select(&mut self, _language: u32) {}
    fn indicators_play_time(&self) -> u32 {
        0
    }
    fn indicators_radar_add_car(
        &mut self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
        _color: u32,
    ) {
    }
    fn indicators_radar_remove_car(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn indicators_fade_in_out(&mut self, _fade_in: bool, _duration_ms: u32, _color: u32) {}
    fn indicators_load_font(&mut self, _credits: bool, _mode: u32) {}
    fn indicators_out_text(&mut self, _params: &lhr_engine::load_save_ui::TextDrawParams) {}
    fn indicators_out_text_scaled(&mut self, _params: &lhr_engine::load_save_ui::TextDrawParams) {}
    fn indicators_screen_scale(&self) -> lhr_engine::load_save_ui::Vec2 {
        [1.0, 1.0]
    }
    fn indicators_left_margin(&self) -> lhr_engine::load_save_ui::Vec2 {
        [0.0, 0.0]
    }
    fn unload_materials(&mut self) {}
    fn controls_clear(&mut self) {}
    fn controls_set(&mut self, _index: usize, _binding: &lhr_engine::load_save_ui::ControlBinding) {
    }
    fn controls_set_mouse_scale(&mut self, _x: i32, _y: i32, _z: i32) {}
    fn sound_available(&self) -> bool {
        false
    }
    fn sound_set_volume(&mut self, _volume: f32) {}
    fn music_set_volume(&mut self) {}
    fn vehicle_set_sound_volume(&mut self, _volume: f32) {}
    fn car_set_force_feedback(&mut self, _params: &lhr_engine::load_save_ui::ForceFeedbackParams) {}
    fn igraph_set_gamma_ramp(&mut self, _ramp: &lhr_engine::load_save_ui::GammaRamp, _flags: u32) {}
    fn igraph_process_win_messages(&mut self) {}
    fn igraph_update_mouse_data(&mut self) {}
    fn igraph_update_keyboard_data(&mut self) {}
    fn igraph_read_key(&mut self) -> u32 {
        0
    }
    fn igraph_get_timer(&mut self, _min_ms: i32, _max_ms: i32) -> i32 {
        16
    }
    fn igraph_begin_frame_clear_blend(&mut self) {}
    fn igraph_end_and_present(&mut self) {}
    fn car_db_init(&mut self) {}
    fn car_db_close(&mut self) {}
    fn car_db_load_details(&mut self) {}
    fn car_db_unload_details(&mut self) {}
    fn car_db_repair_index(&self, _car: &mut u32) {}
    fn car_db_get_car_params(&self, _car: u32) -> (bool, u32, u32, u32) {
        (false, 0, 0, 0)
    }
    fn car_db_get_car_model(&self, _car: u32, _second: bool) -> Option<String> {
        None
    }
    fn car_db_get_idx_by_model(&self, _model: &str) -> u32 {
        0
    }
    fn car_db_get_id_by_actor(&self, _actor_id: lhr_engine::load_save_ui::ActorId) -> u32 {
        0
    }
    fn car_db_get_race_cars(&self, _car: u32) -> u32 {
        0
    }
    fn car_db_get_steal_mask(&self, _car: u32) -> u32 {
        0
    }
    fn racing_load_replay(&mut self, _data: &[u8]) {}
    fn local_system_time(&self) -> lhr_engine::load_save_ui::LocalDateTime {
        lhr_engine::load_save_ui::LocalDateTime::default()
    }
    fn execute_profile_select_menu(
        &mut self,
        _profiles: &[lhr_engine::load_save_ui::ProfileFileHead],
    ) -> lhr_engine::load_save_ui::ProfileMenuResult {
        lhr_engine::load_save_ui::ProfileMenuResult {
            choice: lhr_engine::load_save_ui::PROFILESELECT_QUIT,
            selected_index: None,
        }
    }
    fn execute_garage_end_of_mission_menu(
        &mut self,
        _items: &[lhr_engine::load_save_ui::GarageItem],
        _discard: &mut Vec<usize>,
        _mission_cars: Option<&[lhr_engine::load_save_ui::ActorId]>,
    ) {
    }
    fn execute_garage_manager_menu(
        &mut self,
        _items: &[lhr_engine::load_save_ui::GarageItem],
        _destroy: &mut Vec<usize>,
        _active: &mut u32,
        _cant_get_out: Option<lhr_engine::load_save_ui::ActorId>,
    ) -> i32 {
        lhr_engine::load_save_ui::GARAGEMANAGER_DONE
    }
    fn execute_garage_summary_menu(&mut self, _added: &[u32], _removed: &[u32]) {}
    fn mission_name(&self) -> String {
        String::new()
    }
    fn mission_is_game_initialized(&self) -> bool {
        false
    }
    fn mission_is_passed(&self) -> bool {
        false
    }
    fn mission_game_done(&mut self) {}
    fn mission_game_init(&mut self) {}
    fn mission_game_change_act_state(&mut self) {}
    fn mission_close(&mut self) {}
    fn mission_open(&mut self, _name: &str, _flag1: bool, _param: u32, _flag2: bool) {}
    fn mission_load_collision(&mut self, _klz_path: &str, _flag: bool) {}
    fn mission_global_program_run(&mut self, _name: &str) {}
    fn mission_game_save_get_size(&self, _full: bool) -> u32 {
        0
    }
    fn mission_game_save(&self, _full: bool) -> Vec<u8> {
        Vec::new()
    }
    fn mission_game_load_before(&mut self, _data: &[u8]) {}
    fn mission_game_load(&mut self, _data: &[u8]) {}
    fn mission_player_energy(&self) -> Option<(f32, f32, bool)> {
        None
    }
    fn mission_has_player(&self) -> bool {
        false
    }
    fn mission_set_player(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn ai_groups_size(&self) -> u32 {
        0
    }
    fn ai_groups_save(&self) -> Vec<u8> {
        Vec::new()
    }
    fn ai_groups_load(&mut self, _data: &[u8]) {}
    fn ai_follow_size(&self) -> u32 {
        0
    }
    fn ai_follow_save(&self) -> Vec<u8> {
        Vec::new()
    }
    fn ai_follow_load(&mut self, _data: &[u8]) {}
    fn scene_find_frame(&self, _name: &str) -> Option<lhr_engine::load_save_ui::SceneFrameInfo> {
        None
    }
    fn scene_find_child_frame(
        &self,
        _name: &str,
    ) -> Option<lhr_engine::load_save_ui::SceneFrameInfo> {
        None
    }
    fn mission_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorInfo> {
        Vec::new()
    }
    fn mission_global_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorId> {
        Vec::new()
    }
    fn mission_carried_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorId> {
        Vec::new()
    }
    fn mission_active_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorId> {
        Vec::new()
    }
    fn mission_inactive_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorId> {
        Vec::new()
    }
    fn mission_remove_active_actor(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn mission_remove_inactive_actor(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn mission_push_inactive_actor(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn mission_invalidate_actor(
        &mut self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
        _flag: bool,
    ) {
    }
    fn mission_is_own_actor(&self, _actor_id: lhr_engine::load_save_ui::ActorId) -> bool {
        false
    }
    fn mission_unload_actor(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn mission_frm_act_buff_get_actor(
        &mut self,
        _model_name: &str,
        _actor_type: i32,
    ) -> Option<lhr_engine::load_save_ui::ActorId> {
        None
    }
    fn mission_frm_act_buff_store_actor(
        &mut self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
        _flag: bool,
    ) {
    }
    fn mission_create_and_init_actor(
        &mut self,
        _actor_type: i32,
        _frame_name: &str,
        _model_name: &str,
        _add_to_garage: bool,
    ) -> Option<lhr_engine::load_save_ui::ActorId> {
        None
    }
    fn mission_spawn_garage_car(
        &mut self,
        _slot: usize,
        _model_name: &str,
        _level: u32,
        _park_frame: &lhr_engine::load_save_ui::SceneFrameInfo,
    ) -> Option<lhr_engine::load_save_ui::ActorId> {
        None
    }
    fn mission_reuse_garage_car(
        &mut self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
        _slot: usize,
        _park_frame: &lhr_engine::load_save_ui::SceneFrameInfo,
    ) {
    }
    fn mission_spawn_freeride_actors(
        &mut self,
        _car_model: &str,
        _start_frame: Option<lhr_engine::load_save_ui::SceneFrameInfo>,
        _roof_off: bool,
    ) {
    }
    fn actor_info(
        &self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
    ) -> Option<lhr_engine::load_save_ui::ActorInfo> {
        None
    }
    fn actor_save_get_size(&self, _actor_id: lhr_engine::load_save_ui::ActorId) -> u32 {
        0
    }
    fn actor_save(&self, _actor_id: lhr_engine::load_save_ui::ActorId) -> Vec<u8> {
        Vec::new()
    }
    fn actor_load_guid(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId, _data: &[u8]) {}
    fn actor_load(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId, _data: &[u8]) {}
    fn actor_set_temporary(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId, _temp: bool) {}
    fn actor_human_from_car(
        &mut self,
        _human_id: lhr_engine::load_save_ui::ActorId,
        _car_id: lhr_engine::load_save_ui::ActorId,
    ) {
    }
    fn actor_deactivate_and_hide_car(&mut self, _car_id: lhr_engine::load_save_ui::ActorId) {}
    fn actor_game_done_and_release(&mut self, _car_id: lhr_engine::load_save_ui::ActorId) {}
}

/// Selecting an existing profile leaves its unlocks and native settings intact.
fn write_native_profile_sav(
    base_dir: &std::path::Path,
    profile_number: u32,
    profile_name: &str,
) -> Result<PathBuf, String> {
    if profile_name.trim().is_empty() {
        return Err("Profile name must not be empty".into());
    }
    lhr_engine::binary_savegame::profile::ensure_profile(base_dir, profile_number, profile_name)
}

fn sanitize_profile_name_text(raw: &str) -> String {
    let max_bytes = lhr_engine::load_save_ui::PROFILE_NAME_LENGTH;
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if !is_allowed_profile_name_char(ch) {
            continue;
        }
        if out.len() + ch.len_utf8() > max_bytes {
            break;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

fn is_allowed_profile_name_char(ch: char) -> bool {
    !ch.is_control() && (ch.is_alphanumeric() || matches!(ch, ' ' | '-' | '_' | '.' | '\''))
}

fn rename_native_profile_sav(
    base_dir: &std::path::Path,
    profile_number: u32,
    new_name: &str,
) -> Result<PathBuf, String> {
    use lhr_engine::load_save_ui::{
        GStream, ProfileFileHead, PROFILE_HEAD_BYTES, PROFILE_MAGIC, PROFILE_NAME_LENGTH,
        PROFILE_VERSION, STREAM_HEAD_BYTES,
    };

    let clean_name = sanitize_profile_name_text(new_name);
    if clean_name.is_empty() {
        return Err("Název profilu nesmí být prázdný".into());
    }
    let path = lhr_engine::binary_savegame::binary_profile_path(base_dir, profile_number)?;
    if !path.exists() {
        return write_native_profile_sav(base_dir, profile_number, &clean_name);
    }
    let raw = std::fs::read(&path)
        .map_err(|err| format!("Nepodařilo se přečíst profil '{}': {err}", path.display()))?;
    if raw.len() < STREAM_HEAD_BYTES + PROFILE_HEAD_BYTES
        || !(raw.len() - STREAM_HEAD_BYTES).is_multiple_of(4)
    {
        return Err(format!("Poškozený soubor profilu '{}'", path.display()));
    }
    let mut header = [0u8; STREAM_HEAD_BYTES];
    header.copy_from_slice(&raw[..STREAM_HEAD_BYTES]);
    let mut dec_stream = GStream::new();
    dec_stream.set_params(PROFILE_MAGIC, true, false);
    let mut payload = raw[STREAM_HEAD_BYTES..].to_vec();
    dec_stream.decrypt_in_place(&mut payload);

    let mut head = ProfileFileHead::from_bytes(&payload)
        .ok_or_else(|| format!("Neplatná hlavička profilu '{}'", path.display()))?;
    if head.magic != PROFILE_MAGIC
        || head.version != PROFILE_VERSION
        || head.number != profile_number
    {
        return Err(format!("Neplatná hlavička profilu '{}'", path.display()));
    }
    head.name.fill(0);
    let name_bytes = clean_name.as_bytes();
    let copy_len = name_bytes.len().min(PROFILE_NAME_LENGTH);
    head.name[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
    payload[..PROFILE_HEAD_BYTES].copy_from_slice(&head.to_bytes());

    let mut enc_stream = GStream::new();
    enc_stream.set_params(PROFILE_MAGIC, true, false);
    let _ = enc_stream.open_write();
    enc_stream.crypt_in_place(&mut payload);

    let mut out = Vec::with_capacity(STREAM_HEAD_BYTES + payload.len());
    out.extend_from_slice(&header);
    out.extend_from_slice(&payload);
    std::fs::write(&path, &out)
        .map_err(|err| format!("Nepodařilo se uložit profil '{}': {err}", path.display()))?;
    Ok(path)
}

fn remove_file_if_present(path: &std::path::Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Nepodařilo se smazat '{}': {err}", path.display())),
    }
}

fn delete_native_profile_files(
    base_dir: &std::path::Path,
    profile_number: u32,
) -> Result<(), String> {
    let sav_path = lhr_engine::binary_savegame::binary_profile_path(base_dir, profile_number)?;
    for slot in 0..lhr_engine::load_save_ui::PROFILE_SAVE_FILES as u32 {
        let _ = lhr_engine::save_profile::delete_profile_save_slot(base_dir, profile_number, slot)?;
        let slot_path =
            lhr_engine::binary_savegame::binary_slot_path(base_dir, profile_number, slot)?;
        remove_file_if_present(&slot_path.with_added_extension("lhrsave"))?;
    }
    let legacy_profile_txt = base_dir.join(format!("profile_{profile_number:03}.txt"));
    remove_file_if_present(&legacy_profile_txt)?;
    let profile_txt = base_dir.join("profile.txt");
    if let Ok(contents) = std::fs::read_to_string(&profile_txt) {
        let first_line = contents.lines().next().map(str::trim).unwrap_or("");
        if first_line == profile_number.to_string() {
            remove_file_if_present(&profile_txt)?;
        }
    }
    remove_file_if_present(&sav_path)?;
    Ok(())
}

fn read_native_profile_sav(
    base_dir: &std::path::Path,
    profile_number: u32,
) -> Option<lhr_engine::load_save_ui::ProfileFileHead> {
    lhr_engine::binary_savegame::profile::read_profile_head(base_dir, profile_number)
        .ok()
        .flatten()
}

/// Discover all valid encrypted `savegame/mafiaNNN.sav` profiles in `base_dir`.
fn discover_native_profiles(
    base_dir: &std::path::Path,
) -> Vec<lhr_engine::load_save_ui::ProfileFileHead> {
    let mut found = Vec::new();
    for number in 0..lhr_engine::load_save_ui::MAX_PROFILES as u32 {
        if let Some(head) = read_native_profile_sav(base_dir, number) {
            found.push(head);
        }
    }
    found
}

/// Live auto-scrolling 1930s Credits state parsed from `tables/credits.def` via
/// [`lhr_engine::load_save_ui::parse_credits`].
#[derive(Clone, Debug)]
struct CreditsScreenState {
    lines: Vec<lhr_engine::session_hud_overlay::CreditsOverlayLine>,
    scroll_y: f32,
    total_height: f32,
    last_tick: Option<std::time::Instant>,
}

impl CreditsScreenState {
    fn from_raw_bytes(raw: &[u8], text_db: Option<&lhr_assets::TextDb>) -> Self {
        use lhr_engine::load_save_ui::{parse_credits, CreditEntry, CREDIT_ENTRY_BYTES};
        let count = raw.len() / CREDIT_ENTRY_BYTES;
        let mut parsed = Vec::with_capacity(count);
        for i in 0..count {
            let off = i * CREDIT_ENTRY_BYTES;
            if let Some(entry) = CreditEntry::from_bytes(&raw[off..off + CREDIT_ENTRY_BYTES]) {
                parsed.push(entry);
            }
        }
        let host = DiskLoadSaveHost {
            base_dir: std::path::Path::new("."),
            text_db,
        };
        parse_credits(&mut parsed, &host);

        let lines: Vec<lhr_engine::session_hud_overlay::CreditsOverlayLine> = parsed
            .into_iter()
            .map(
                |entry| lhr_engine::session_hud_overlay::CreditsOverlayLine {
                    credit_type: entry.credit_type,
                    y: entry.y,
                    title: entry.title.unwrap_or_default(),
                    text: entry.text,
                    text2: entry.text2,
                },
            )
            .collect();

        if lines.is_empty() {
            return Self::fallback();
        }
        let total_height = lines
            .last()
            .map(|l| l.y + 120.0)
            .filter(|v| v.is_finite())
            .unwrap_or(720.0);
        Self {
            lines,
            scroll_y: 480.0,
            total_height,
            last_tick: Some(std::time::Instant::now()),
        }
    }

    fn fallback() -> Self {
        use lhr_engine::load_save_ui::{CREDIT_HEADING, CREDIT_TITLE_BESIDE};
        let lines = vec![
            lhr_engine::session_hud_overlay::CreditsOverlayLine {
                credit_type: CREDIT_HEADING,
                y: 600.0,
                title: "MAFIA — THE CITY OF LOST HEAVEN".to_string(),
                text: String::new(),
                text2: String::new(),
            },
            lhr_engine::session_hud_overlay::CreditsOverlayLine {
                credit_type: CREDIT_TITLE_BESIDE,
                y: 670.0,
                title: "ILLUSION SOFTWORKS".to_string(),
                text: "Lost Heaven Reborn".to_string(),
                text2: String::new(),
            },
        ];
        Self {
            lines,
            scroll_y: 480.0,
            total_height: 820.0,
            last_tick: Some(std::time::Instant::now()),
        }
    }

    fn load_from_installation(installation: Option<&lhr_assets::Installation>) -> Self {
        let Some(installation) = installation else {
            return Self::fallback();
        };
        let text_db = lhr_engine::session_hud_overlay::load_localized_text_db(installation);
        match installation.read_optional("tables/credits.def") {
            Ok(Some(bytes)) if !bytes.is_empty() => Self::from_raw_bytes(&bytes, text_db.as_ref()),
            _ => Self::fallback(),
        }
    }

    fn advance(&mut self, dt_s: f32) {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return;
        }
        self.scroll_y += dt_s.min(0.25) * 42.0;
        if self.scroll_y > self.total_height {
            self.scroll_y = 0.0;
        }
    }

    fn scroll_manual(&mut self, delta: f32) {
        if !delta.is_finite() {
            return;
        }
        self.scroll_y = (self.scroll_y + delta).clamp(0.0, self.total_height.max(600.0));
    }

    fn to_overlay(&self) -> lhr_engine::session_hud_overlay::CreditsOverlay {
        lhr_engine::session_hud_overlay::CreditsOverlay {
            header: "AUTOŘI — MAFIA".to_string(),
            lines: self.lines.clone(),
            scroll_y: self.scroll_y,
            total_height: self.total_height,
            footer_hint: "[Šipky] Posun   [Esc / Enter] Zpět".to_string(),
        }
    }
}

/// Outcome of feeding a key into the Credits screen (`MenuShellPhase::Credits`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CreditsKeyOutcome {
    Stay,
    CloseToMainMenu,
}

fn handle_credits_key(credits: &mut CreditsScreenState, code: KeyCode) -> CreditsKeyOutcome {
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            credits.scroll_manual(-48.0);
            CreditsKeyOutcome::Stay
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            credits.scroll_manual(48.0);
            CreditsKeyOutcome::Stay
        }
        KeyCode::PageUp => {
            credits.scroll_manual(-160.0);
            CreditsKeyOutcome::Stay
        }
        KeyCode::PageDown => {
            credits.scroll_manual(160.0);
            CreditsKeyOutcome::Stay
        }
        KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            CreditsKeyOutcome::CloseToMainMenu
        }
        _ => CreditsKeyOutcome::Stay,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ProfileNameEditKind {
    Create,
    Rename { profile_index: usize },
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ProfileNameEdit {
    kind: ProfileNameEditKind,
    buffer: String,
}

/// Interactive Main Menu Profile Selector (`GM_ProfileSelect`) backed by native
/// encrypted `savegame/mafiaNNN.sav` binary files.
#[derive(Clone, Debug)]
struct ProfileSelectState {
    profiles: Vec<(u32, String)>,
    selected_index: usize,
    active_profile_number: u32,
    active_profile_name: String,
    name_edit: Option<ProfileNameEdit>,
    confirm_delete: Option<usize>,
    status_message: Option<String>,
}

impl ProfileSelectState {
    const DEFAULT_NAMES: [&'static str; 3] = ["Tommy", "Salieri", "Paulie"];

    fn open(save_dir: &std::path::Path, game_root: Option<&std::path::Path>) -> Self {
        let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES;
        let mut profiles: Vec<(u32, String)> = Vec::new();
        for head in discover_native_profiles(save_dir) {
            let name = head.name_str();
            if !name.trim().is_empty() && profiles.len() < max_profiles {
                profiles.push((head.number, name));
            }
        }
        if let Some(root) = game_root {
            for head in discover_native_profiles(root) {
                let name = head.name_str();
                if !name.trim().is_empty()
                    && profiles.len() < max_profiles
                    && !profiles
                        .iter()
                        .any(|(_, existing)| existing.eq_ignore_ascii_case(&name))
                {
                    let next_num = Self::next_free_number(&profiles);
                    if (next_num as usize) < max_profiles {
                        profiles.push((next_num, name));
                    }
                }
            }
        }
        for preset in Self::DEFAULT_NAMES {
            if profiles.len() < max_profiles
                && !profiles
                    .iter()
                    .any(|(_, existing)| existing.eq_ignore_ascii_case(preset))
            {
                let next_num = Self::next_free_number(&profiles);
                if (next_num as usize) < max_profiles {
                    profiles.push((next_num, preset.to_string()));
                }
            }
        }
        profiles.sort_by_key(|(num, _)| *num);
        let persisted = live_gameplay_host::load_active_profile(save_dir);
        let selected_index = persisted
            .as_ref()
            .and_then(|(num, name)| {
                profiles
                    .iter()
                    .position(|(n, nm)| *n == *num && nm.eq_ignore_ascii_case(name))
                    .or_else(|| profiles.iter().position(|(n, _)| *n == *num))
                    .or_else(|| {
                        profiles
                            .iter()
                            .position(|(_, nm)| nm.eq_ignore_ascii_case(name))
                    })
            })
            .unwrap_or(0);
        let (active_profile_number, active_profile_name) = profiles
            .get(selected_index)
            .cloned()
            .or_else(|| profiles.first().cloned())
            .unwrap_or_else(|| (0, "Tommy".to_string()));
        Self {
            profiles,
            selected_index,
            active_profile_number,
            active_profile_name,
            name_edit: None,
            confirm_delete: None,
            status_message: None,
        }
    }

    fn next_free_number(profiles: &[(u32, String)]) -> u32 {
        let mut n = 0u32;
        while profiles.iter().any(|(num, _)| *num == n) {
            n = n.saturating_add(1);
        }
        n
    }

    fn row_count(&self) -> usize {
        self.profiles.len() + 1 // +1 for "+ Nový profil..."
    }

    fn is_editing_name(&self) -> bool {
        self.name_edit.is_some()
    }

    fn begin_create_profile(&mut self) {
        self.confirm_delete = None;
        let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES;
        if self.profiles.len() >= max_profiles {
            self.status_message = Some(format!("Maximální počet profilů ({max_profiles}) dosažen"));
            return;
        }
        self.status_message = None;
        self.name_edit = Some(ProfileNameEdit {
            kind: ProfileNameEditKind::Create,
            buffer: String::new(),
        });
    }

    fn begin_rename_selected(&mut self) {
        self.confirm_delete = None;
        let Some((_, current_name)) = self.profiles.get(self.selected_index) else {
            self.status_message = Some("Vyber profil k přejmenování".to_string());
            return;
        };
        self.status_message = None;
        self.name_edit = Some(ProfileNameEdit {
            kind: ProfileNameEditKind::Rename {
                profile_index: self.selected_index,
            },
            buffer: current_name.clone(),
        });
    }

    fn begin_delete_selected(&mut self) {
        if self.selected_index >= self.profiles.len() {
            self.confirm_delete = None;
            self.status_message = Some("Vyber profil ke smazání".to_string());
            return;
        }
        if self.profiles.len() <= 1 {
            self.confirm_delete = None;
            self.status_message = Some("Poslední profil nelze smazat".to_string());
            return;
        }
        let name = self.profiles[self.selected_index].1.clone();
        self.confirm_delete = Some(self.selected_index);
        self.status_message = Some(format!(
            "Opravdu smazat profil '{name}'? [Enter/Y = Ano, Esc = Ne]"
        ));
    }

    fn cancel_delete_confirmation(&mut self) {
        if self.confirm_delete.take().is_some() {
            self.status_message = Some("Smazání profilu zrušeno".to_string());
        }
    }

    fn push_name_text(&mut self, text: &str) -> bool {
        let Some(edit) = self.name_edit.as_mut() else {
            return false;
        };
        let max_bytes = lhr_engine::load_save_ui::PROFILE_NAME_LENGTH;
        let mut changed = false;
        for ch in text.chars() {
            if !is_allowed_profile_name_char(ch) {
                continue;
            }
            if edit.buffer.len() + ch.len_utf8() > max_bytes {
                break;
            }
            edit.buffer.push(ch);
            changed = true;
        }
        if changed {
            self.status_message = None;
        }
        changed
    }

    fn pop_name_char(&mut self) -> bool {
        let Some(edit) = self.name_edit.as_mut() else {
            return false;
        };
        let popped = edit.buffer.pop().is_some();
        if popped {
            self.status_message = None;
        }
        popped
    }

    fn cancel_name_edit(&mut self) {
        if let Some(edit) = self.name_edit.take() {
            self.status_message = Some(match edit.kind {
                ProfileNameEditKind::Create => "Vytváření profilu zrušeno".to_string(),
                ProfileNameEditKind::Rename { .. } => "Přejmenování profilu zrušeno".to_string(),
            });
        }
    }

    fn create_new_profile(&mut self, save_dir: &std::path::Path) -> Result<(u32, String), String> {
        self.create_new_profile_with_name(save_dir, "")
    }

    fn create_new_profile_with_name(
        &mut self,
        save_dir: &std::path::Path,
        raw_name: &str,
    ) -> Result<(u32, String), String> {
        let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES;
        if self.profiles.len() >= max_profiles {
            return Err(format!("Maximální počet profilů ({max_profiles}) dosažen"));
        }
        let number = Self::next_free_number(&self.profiles);
        if number as usize >= max_profiles {
            return Err(format!("Maximální počet profilů ({max_profiles}) dosažen"));
        }
        let cleaned = sanitize_profile_name_text(raw_name);
        let name = if cleaned.is_empty() {
            format!("Mafián {}", number + 1)
        } else {
            cleaned
        };
        if self
            .profiles
            .iter()
            .any(|(_, existing)| existing.eq_ignore_ascii_case(&name))
        {
            return Err(format!("Profil '{name}' již existuje"));
        }
        let _ = write_native_profile_sav(save_dir, number, &name)?;
        live_gameplay_host::save_active_profile(save_dir, number, &name)?;
        self.profiles.push((number, name.clone()));
        self.selected_index = self.profiles.len().saturating_sub(1);
        self.active_profile_number = number;
        self.active_profile_name = name.clone();
        self.status_message = Some(format!("Profil '{name}' vytvořen"));
        Ok((number, name))
    }

    fn rename_profile(
        &mut self,
        save_dir: &std::path::Path,
        profile_index: usize,
        raw_name: &str,
    ) -> Result<(u32, String), String> {
        let Some(&(number, _)) = self.profiles.get(profile_index) else {
            return Err("Vybraný profil neexistuje".into());
        };
        let name = sanitize_profile_name_text(raw_name);
        if name.is_empty() {
            return Err("Název profilu nesmí být prázdný".into());
        }
        if self
            .profiles
            .iter()
            .enumerate()
            .any(|(idx, (_, existing))| {
                idx != profile_index && existing.eq_ignore_ascii_case(&name)
            })
        {
            return Err(format!("Profil '{name}' již existuje"));
        }
        let _ = rename_native_profile_sav(save_dir, number, &name)?;
        self.profiles[profile_index].1 = name.clone();
        if number == self.active_profile_number {
            self.active_profile_name = name.clone();
            let _ = live_gameplay_host::save_active_profile(save_dir, number, &name)?;
        }
        self.status_message = Some(format!("Profil přejmenován na '{name}'"));
        Ok((number, name))
    }

    fn delete_selected_profile(
        &mut self,
        save_dir: &std::path::Path,
    ) -> Result<(u32, String), String> {
        if self.selected_index >= self.profiles.len() {
            return Err("Vyber profil ke smazání".into());
        }
        if self.profiles.len() <= 1 {
            return Err("Poslední profil nelze smazat".into());
        }
        let (number, name) = self.profiles[self.selected_index].clone();
        delete_native_profile_files(save_dir, number)?;
        self.profiles.remove(self.selected_index);
        self.selected_index = self
            .selected_index
            .min(self.profiles.len().saturating_sub(1));
        if number == self.active_profile_number
            || live_gameplay_host::load_active_profile(save_dir)
                .is_some_and(|(active_num, _)| active_num == number)
        {
            if let Some((next_num, next_name)) = self.profiles.get(self.selected_index).cloned() {
                self.active_profile_number = next_num;
                self.active_profile_name = next_name.clone();
                let _ = live_gameplay_host::save_active_profile(save_dir, next_num, &next_name);
            }
        }
        self.status_message = Some(format!("Profil '{name}' smazán"));
        Ok((number, name))
    }

    fn confirm_name_edit(&mut self, save_dir: &std::path::Path) {
        let Some(edit) = self.name_edit.take() else {
            return;
        };
        let result = match edit.kind {
            ProfileNameEditKind::Create => {
                self.create_new_profile_with_name(save_dir, &edit.buffer)
            }
            ProfileNameEditKind::Rename { profile_index } => {
                self.rename_profile(save_dir, profile_index, &edit.buffer)
            }
        };
        if let Err(err) = result {
            self.status_message = Some(err);
            self.name_edit = Some(edit);
        }
    }

    fn select_current(&mut self, save_dir: &std::path::Path) -> Result<(u32, String), String> {
        if self.selected_index >= self.profiles.len() {
            return self.create_new_profile(save_dir);
        }
        let (number, name) = self.profiles[self.selected_index].clone();
        let _ = write_native_profile_sav(save_dir, number, &name)?;
        live_gameplay_host::save_active_profile(save_dir, number, &name)?;
        self.active_profile_number = number;
        self.active_profile_name = name.clone();
        self.status_message = None;
        Ok((number, name))
    }

    fn to_overlay(&self) -> lhr_engine::session_hud_overlay::PauseMenuOverlay {
        if let Some(edit) = &self.name_edit {
            let (title, input_row, confirm_row) = match edit.kind {
                ProfileNameEditKind::Create => {
                    let preview = if edit.buffer.is_empty() {
                        let next_num = Self::next_free_number(&self.profiles) + 1;
                        format!("Název: _ (Enter = Mafián {next_num})")
                    } else {
                        format!("Název: {}_", edit.buffer)
                    };
                    (
                        "NOVÝ PROFIL — ZADEJTE NÁZEV".to_string(),
                        preview,
                        "[Enter] Vytvořit profil".to_string(),
                    )
                }
                ProfileNameEditKind::Rename { .. } => (
                    "PŘEJMENOVAT PROFIL".to_string(),
                    format!("Nový název: {}_", edit.buffer),
                    "[Enter] Uložit název".to_string(),
                ),
            };
            let base_hint = "Pište název (ASCII/ČJ)  |  Backspace: Smazat znak  |  Enter: Potvrdit  |  Esc: Zrušit";
            let footer_hint = if let Some(msg) = &self.status_message {
                format!("{msg}  |  {base_hint}")
            } else {
                base_hint.to_string()
            };
            return lhr_engine::session_hud_overlay::PauseMenuOverlay {
                title,
                selected_index: 0,
                items: vec![input_row, confirm_row, "[Esc] Zrušit".to_string()],
                footer_hint,
            };
        }
        let mut items: Vec<String> = self
            .profiles
            .iter()
            .map(|(num, name)| {
                if *num == self.active_profile_number {
                    format!("{name} [AKTIVNÍ] (mafia{num:03}.sav)")
                } else {
                    format!("{name} (mafia{num:03}.sav)")
                }
            })
            .collect();
        items.push("Nový profil...".to_string());
        let base_hint =
            "Šipky: Výběr  |  Enter: Aktivovat  |  N: Nový  |  F2: Přejmenovat  |  Del: Smazat  |  Esc: Zpět";
        let footer_hint = if self.confirm_delete.is_some() {
            self.status_message
                .clone()
                .unwrap_or_else(|| "Opravdu smazat profil? [Enter/Y = Ano, Esc = Ne]".to_string())
        } else if let Some(msg) = &self.status_message {
            format!("{msg}  |  {base_hint}")
        } else {
            base_hint.to_string()
        };
        lhr_engine::session_hud_overlay::PauseMenuOverlay {
            title: "VÝBĚR PROFILU".to_string(),
            selected_index: self.selected_index.min(items.len().saturating_sub(1)),
            items,
            footer_hint,
        }
    }
}

/// Outcome of feeding a key into the Profile Selector (`MenuShellPhase::ProfileSelect`).
#[derive(Clone, Debug, Eq, PartialEq)]
enum ProfileSelectKeyOutcome {
    RefreshOverlay,
    Selected { number: u32, name: String },
    CloseToMainMenu,
}

fn fallback_char_for_profile_keycode(code: KeyCode) -> Option<char> {
    match code {
        KeyCode::KeyA => Some('a'),
        KeyCode::KeyB => Some('b'),
        KeyCode::KeyC => Some('c'),
        KeyCode::KeyD => Some('d'),
        KeyCode::KeyE => Some('e'),
        KeyCode::KeyF => Some('f'),
        KeyCode::KeyG => Some('g'),
        KeyCode::KeyH => Some('h'),
        KeyCode::KeyI => Some('i'),
        KeyCode::KeyJ => Some('j'),
        KeyCode::KeyK => Some('k'),
        KeyCode::KeyL => Some('l'),
        KeyCode::KeyM => Some('m'),
        KeyCode::KeyN => Some('n'),
        KeyCode::KeyO => Some('o'),
        KeyCode::KeyP => Some('p'),
        KeyCode::KeyQ => Some('q'),
        KeyCode::KeyR => Some('r'),
        KeyCode::KeyS => Some('s'),
        KeyCode::KeyT => Some('t'),
        KeyCode::KeyU => Some('u'),
        KeyCode::KeyV => Some('v'),
        KeyCode::KeyW => Some('w'),
        KeyCode::KeyX => Some('x'),
        KeyCode::KeyY => Some('y'),
        KeyCode::KeyZ => Some('z'),
        KeyCode::Digit0 => Some('0'),
        KeyCode::Digit1 => Some('1'),
        KeyCode::Digit2 => Some('2'),
        KeyCode::Digit3 => Some('3'),
        KeyCode::Digit4 => Some('4'),
        KeyCode::Digit5 => Some('5'),
        KeyCode::Digit6 => Some('6'),
        KeyCode::Digit7 => Some('7'),
        KeyCode::Digit8 => Some('8'),
        KeyCode::Digit9 => Some('9'),
        KeyCode::Space => Some(' '),
        KeyCode::Minus => Some('-'),
        KeyCode::Period => Some('.'),
        _ => None,
    }
}

fn handle_profile_select_key_input(
    profile_state: &mut ProfileSelectState,
    save_dir: &std::path::Path,
    code: KeyCode,
    typed_text: Option<&str>,
) -> ProfileSelectKeyOutcome {
    if profile_state.is_editing_name() {
        match code {
            KeyCode::Escape => {
                profile_state.cancel_name_edit();
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                profile_state.confirm_name_edit(save_dir);
            }
            KeyCode::Backspace => {
                let _ = profile_state.pop_name_char();
            }
            _ => {
                if let Some(text) = typed_text {
                    let _ = profile_state.push_name_text(text);
                } else if let Some(ch) = fallback_char_for_profile_keycode(code) {
                    let mut buf = [0u8; 4];
                    let _ = profile_state.push_name_text(ch.encode_utf8(&mut buf));
                }
            }
        }
        return ProfileSelectKeyOutcome::RefreshOverlay;
    }

    if let Some(pending_idx) = profile_state.confirm_delete {
        let count = profile_state.row_count().max(1);
        let typed_yes = typed_text.is_some_and(|t| t.trim().eq_ignore_ascii_case("y"));
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::KeyY => {
                profile_state.selected_index = pending_idx;
                profile_state.confirm_delete = None;
                if let Err(error) = profile_state.delete_selected_profile(save_dir) {
                    profile_state.status_message = Some(error);
                }
            }
            _ if typed_yes => {
                profile_state.selected_index = pending_idx;
                profile_state.confirm_delete = None;
                if let Err(error) = profile_state.delete_selected_profile(save_dir) {
                    profile_state.status_message = Some(error);
                }
            }
            KeyCode::Escape | KeyCode::KeyN => {
                profile_state.cancel_delete_confirmation();
            }
            KeyCode::ArrowUp | KeyCode::KeyW => {
                profile_state.confirm_delete = None;
                profile_state.selected_index = (profile_state.selected_index + count - 1) % count;
                profile_state.status_message = None;
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                profile_state.confirm_delete = None;
                profile_state.selected_index = (profile_state.selected_index + 1) % count;
                profile_state.status_message = None;
            }
            KeyCode::Delete => {}
            _ => {
                profile_state.cancel_delete_confirmation();
            }
        }
        return ProfileSelectKeyOutcome::RefreshOverlay;
    }

    let count = profile_state.row_count().max(1);
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            profile_state.selected_index = (profile_state.selected_index + count - 1) % count;
            profile_state.status_message = None;
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            profile_state.selected_index = (profile_state.selected_index + 1) % count;
            profile_state.status_message = None;
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::KeyN => {
            profile_state.begin_create_profile();
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::F2 | KeyCode::KeyR => {
            profile_state.begin_rename_selected();
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::Delete => {
            profile_state.begin_delete_selected();
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            if profile_state.selected_index >= profile_state.profiles.len() {
                profile_state.begin_create_profile();
                return ProfileSelectKeyOutcome::RefreshOverlay;
            }
            match profile_state.select_current(save_dir) {
                Ok((number, name)) => ProfileSelectKeyOutcome::Selected { number, name },
                Err(error) => {
                    eprintln!("Nepodařilo se uložit profil: {error}");
                    profile_state.status_message = Some(error);
                    ProfileSelectKeyOutcome::RefreshOverlay
                }
            }
        }
        KeyCode::Escape | KeyCode::KeyP | KeyCode::Digit0 => {
            ProfileSelectKeyOutcome::CloseToMainMenu
        }
        _ => ProfileSelectKeyOutcome::RefreshOverlay,
    }
}

#[cfg(test)]
fn handle_profile_select_key(
    profile_state: &mut ProfileSelectState,
    save_dir: &std::path::Path,
    code: KeyCode,
) -> ProfileSelectKeyOutcome {
    handle_profile_select_key_input(profile_state, save_dir, code, None)
}

const MENU_MUSIC_SAMPLE_RATE: u32 =
    lhr_engine::session_vehicle_audio_bridge::mafia_music::MUSIC_SAMPLE_RATE;
const MENU_MUSIC_TARGET_QUEUED_FRAMES: usize = (MENU_MUSIC_SAMPLE_RATE as usize) / 4;
const MENU_MUSIC_CHUNK_FRAMES: usize = 2048;

/// Lightweight CPAL music player for the Czech Main Menu (`01 - Main Theme.ogg`).
/// Opens audio output only while the interactive Czech Main Menu is active and
/// cleanly drops it before launching any live mission so gameplay owns the
/// audio device exclusively.
struct MenuMusicPlayer {
    bridge: lhr_engine::session_vehicle_audio_bridge::GameplayAudioBridge,
    output: Option<lhr_engine::runtime_audio::DeviceAudioOutput>,
    pcm_buf: Vec<f32>,
}

impl MenuMusicPlayer {
    fn load_from_installation(installation: &lhr_assets::Installation) -> Option<Self> {
        let mut bridge = lhr_engine::session_vehicle_audio_bridge::GameplayAudioBridge::default();
        match bridge.load_and_play_mission_music(installation, "00menu", None, 0.35, 90.0) {
            Ok(true) => Some(Self {
                bridge,
                output: None,
                pcm_buf: vec![0.0; MENU_MUSIC_CHUNK_FRAMES * 2],
            }),
            Ok(false) => None,
            Err(error) => {
                eprintln!("Note: Czech Main Menu music skipped: {error}");
                None
            }
        }
    }

    fn start_output(&mut self) {
        if self.output.is_some() {
            return;
        }
        match lhr_engine::runtime_audio::DeviceAudioOutput::open_default(MENU_MUSIC_SAMPLE_RATE) {
            Ok(output) => {
                self.output = Some(output);
                self.pump();
            }
            Err(error) => {
                eprintln!("Note: Czech Main Menu audio output unavailable: {error}");
            }
        }
    }

    fn stop_output(&mut self) {
        if let Some(mut output) = self.output.take() {
            let _ = output.clear_queue();
            drop(output);
        }
    }

    fn pump(&mut self) {
        let Some(output) = self.output.as_mut() else {
            return;
        };
        let mut queued = output.status().map(|st| st.queued_frames).unwrap_or(0);
        for _ in 0..4 {
            if queued >= MENU_MUSIC_TARGET_QUEUED_FRAMES {
                break;
            }
            self.pcm_buf.fill(0.0);
            let mixed = self.bridge.mix_music_into(&mut self.pcm_buf);
            if mixed == 0 {
                break;
            }
            if let Err(error) = output.push(&self.pcm_buf) {
                eprintln!("Note: Czech Main Menu audio output stopped: {error}");
                let _ = output.clear_queue();
                self.output = None;
                break;
            }
            queued = queued.saturating_add(mixed);
        }
    }
}

/// Pure, finite-guarded 3D `00menu` office camera framing target for the
/// highlighted Czech Main Menu item (`selected_index`), with subtle ambient
/// breathing (`sin(t * 0.45)`).
pub(crate) fn menu_camera_target_for_selection(
    base_eye: [f32; 3],
    base_dir: [f32; 3],
    selected_index: usize,
    elapsed_sec: f32,
) -> ([f32; 3], [f32; 3]) {
    let eye0 = Vec3::from_array(base_eye.map(|v| if v.is_finite() { v } else { 0.0 }));
    let raw_dir = Vec3::from_array(base_dir.map(|v| if v.is_finite() { v } else { 0.0 }));
    let forward = if raw_dir.length_squared() > 1e-8 {
        raw_dir.normalize()
    } else {
        Vec3::Z
    };
    let world_up = if forward.y.abs() > 0.98 {
        Vec3::X
    } else {
        Vec3::Y
    };
    let right_raw = forward.cross(world_up);
    let right = if right_raw.length_squared() > 1e-8 {
        right_raw.normalize()
    } else {
        Vec3::X
    };
    let up_raw = right.cross(forward);
    let up = if up_raw.length_squared() > 1e-8 {
        up_raw.normalize()
    } else {
        Vec3::Y
    };

    // (right_m, up_m, forward_m, yaw_rad, pitch_rad) in local camera space.
    const FRAMING_PRESETS: [(f32, f32, f32, f32, f32); 8] = [
        // 0: Nová hra — classic authored `intro_pos` desk framing.
        (0.00, 0.00, 0.00, 0.00, 0.00),
        // 1: Nahrát hru — slight left pan over the desk dossier / cabinet.
        (-0.28, 0.06, 0.14, 0.09, -0.02),
        // 2: Volná jízda — angled right toward the Lost Heaven office window.
        (0.34, 0.10, 0.18, -0.14, 0.03),
        // 3: Závodní šampionát — lower dynamic angle over the projector & desk.
        (-0.18, -0.09, 0.30, 0.06, 0.04),
        // 4: Výběr scény — close framing over the desk map & projector.
        (0.22, -0.06, 0.34, -0.10, -0.04),
        // 5: Nastavení — elevated framing over the office lamp & bookshelf.
        (-0.36, 0.14, -0.12, 0.15, -0.05),
        // 6: Autoři / Profil — gentle right-side framing over the character file.
        (0.14, 0.08, 0.24, -0.07, -0.03),
        // 7: Konec — pulled-back wide framing toward the office exit.
        (0.04, 0.16, -0.32, 0.04, -0.06),
    ];
    let (rx, ry, rz, yaw, pitch) = FRAMING_PRESETS[selected_index % FRAMING_PRESETS.len()];

    let t = if elapsed_sec.is_finite() {
        elapsed_sec
    } else {
        0.0
    };
    let breath_sin = (t * 0.45).sin();
    let breath_cos = (t * 0.45 * 0.7).cos();

    let target_eye_vec =
        eye0 + right * (rx + breath_cos * 0.025) + up * (ry + breath_sin * 0.018) + forward * rz;
    let target_eye = target_eye_vec
        .to_array()
        .map(|v| if v.is_finite() { v } else { 0.0 });

    let total_yaw = yaw + breath_cos * 0.008;
    let total_pitch = (pitch + breath_sin * 0.006).clamp(-0.45, 0.45);
    let dir_yaw = forward * total_yaw.cos() + right * total_yaw.sin();
    let dir_pitched = dir_yaw * total_pitch.cos() + up * total_pitch.sin();
    let target_dir_vec = if dir_pitched.is_finite() && dir_pitched.length_squared() > 1e-8 {
        dir_pitched.normalize()
    } else {
        forward
    };
    let target_dir = target_dir_vec
        .to_array()
        .map(|v| if v.is_finite() { v } else { 0.0 });

    (target_eye, target_dir)
}

/// Tracks mission teardown leak status across live gameplay restarts, chapter
/// transitions, menu returns, and application exit so `!report.zero_leaks` is
/// never silently ignored.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct TeardownLeakTracker {
    last_teardown_leaked: bool,
    teardown_leak_count: usize,
}

impl TeardownLeakTracker {
    fn record_report(
        &mut self,
        context: &str,
        report: &live_gameplay_host::LiveGameplayShutdownReport,
    ) -> bool {
        if !report.zero_leaks {
            self.last_teardown_leaked = true;
            self.teardown_leak_count = self.teardown_leak_count.saturating_add(1);
            eprintln!(
                "WARNING [LEAK]: live gameplay teardown ({context}) for '{}' leaked mission owners (ticks={}, leak_events={}, owned_counts={:?})",
                report.mission,
                report.ticks_executed,
                self.teardown_leak_count,
                report.owned_counts_after_disposal,
            );
            true
        } else {
            self.last_teardown_leaked = false;
            false
        }
    }

    fn record_error(&mut self, context: &str, error: &str) {
        self.last_teardown_leaked = true;
        self.teardown_leak_count = self.teardown_leak_count.saturating_add(1);
        eprintln!(
            "WARNING [LEAK/TEARDOWN]: live gameplay teardown ({context}) failed (leak_events={}): {error}",
            self.teardown_leak_count,
        );
    }
}

/// Single-`EventLoop` host shell that seamlessly switches the active window
/// between the Czech Main Menu (`App`) and full live playable gameplay
/// (`LiveGameplaySessionController`) without process restarts or nested loops.
struct MainShellApp {
    app: App,
    cached_installation: Option<Arc<lhr_assets::Installation>>,
    state: MenuGameplayStateMachine<live_gameplay_host::LiveGameplaySessionController>,
    menu_freeride_rect: Option<[f32; 4]>,
    menu_loadgame_rect: Option<[f32; 4]>,
    menu_options_rect: Option<[f32; 4]>,
    menu_credits_rect: Option<[f32; 4]>,
    menu_profile_rect: Option<[f32; 4]>,
    hud_assets: Option<lhr_engine::mafia_hud_assets::MafiaHudAssets>,
    menu_music: Option<MenuMusicPlayer>,
    menu_pointer_physical: Option<[f32; 2]>,
    scene_selector_open: bool,
    scene_selector_index: usize,
    options: lhr_engine::game_options::GameOptions,
    options_open: bool,
    options_selected_index: usize,
    credits_screen: Option<CreditsScreenState>,
    profile_select: Option<ProfileSelectState>,
    load_game_browser: Option<LoadGameBrowserState>,
    active_profile_number: u32,
    active_profile_name: String,
    freeride_preset_index: usize,
    active_launch: Option<MenuGameplayLaunch>,
    gameplay_window_focused: bool,
    menu_camera_base_eye: [f32; 3],
    menu_camera_base_dir: [f32; 3],
    menu_camera_focus_dist: f32,
    menu_camera_current_eye: [f32; 3],
    menu_camera_current_dir: [f32; 3],
    menu_camera_started_at: std::time::Instant,
    menu_camera_last_tick: Option<std::time::Instant>,
    fmv: live_gameplay_host::InWindowFmvStateMachine<live_gameplay_host::InWindowFmvPlayer>,
    fmv_next_frame_at: std::time::Instant,
    pending_intro_logos: bool,
    leak_tracker: TeardownLeakTracker,
}

impl MainShellApp {
    #[allow(clippy::too_many_arguments)]
    fn new(
        app: App,
        cached_installation: Option<Arc<lhr_assets::Installation>>,
        menu_freeride_rect: Option<[f32; 4]>,
        menu_loadgame_rect: Option<[f32; 4]>,
        menu_options_rect: Option<[f32; 4]>,
        menu_credits_rect: Option<[f32; 4]>,
        menu_profile_rect: Option<[f32; 4]>,
        hud_assets: Option<lhr_engine::mafia_hud_assets::MafiaHudAssets>,
    ) -> Self {
        let save_dir = lhr_engine::save_profile::default_save_dir();
        let options = lhr_engine::game_options::GameOptions::load_from_dir(&save_dir);
        let initial_profiles = discover_native_profiles(&save_dir);
        let (active_profile_number, active_profile_name) =
            live_gameplay_host::load_active_profile(&save_dir)
                .or_else(|| {
                    initial_profiles.first().and_then(|p| {
                        let name = p.name_str();
                        (!name.trim().is_empty()).then_some((p.number, name))
                    })
                })
                .unwrap_or_else(|| (0, "Tommy".to_string()));
        let mut menu_music = if app.mode == AppMode::Menu
            && !app.options.headless
            && app.options.frames == 0
            && app.lab.is_none()
            && app.ui.is_some()
        {
            cached_installation
                .as_deref()
                .and_then(MenuMusicPlayer::load_from_installation)
        } else {
            None
        };
        if let Some(music) = menu_music.as_mut() {
            music
                .bridge
                .set_volume_levels(options.music_volume, options.sfx_volume);
        }
        let freeride_preset_index = options.freeride_preset_index % FREERIDE_PRESETS.len();
        let menu_camera_base_eye =
            app.camera
                .eye
                .to_array()
                .map(|v| if v.is_finite() { v } else { 0.0 });
        let raw_focus = app.camera.target - app.camera.eye;
        let menu_camera_focus_dist = if raw_focus.is_finite() && raw_focus.length() > 0.05 {
            raw_focus.length()
        } else {
            5.0
        };
        let menu_camera_base_dir = if raw_focus.is_finite() && raw_focus.length_squared() > 1e-8 {
            raw_focus.normalize().to_array()
        } else {
            [0.0, 0.0, 1.0]
        };
        let pending_intro_logos = app.options.play_intro_logos
            && app.mode == AppMode::Menu
            && !app.options.headless
            && app.options.frames == 0
            && app.lab.is_none()
            && app.ui.is_some();
        Self {
            app,
            cached_installation,
            state: MenuGameplayStateMachine::default(),
            menu_freeride_rect,
            menu_loadgame_rect,
            menu_options_rect,
            menu_credits_rect,
            menu_profile_rect,
            hud_assets,
            menu_music,
            menu_pointer_physical: None,
            scene_selector_open: false,
            scene_selector_index: 0,
            options,
            options_open: false,
            options_selected_index: 0,
            credits_screen: None,
            profile_select: None,
            load_game_browser: None,
            active_profile_number,
            active_profile_name,
            freeride_preset_index,
            active_launch: None,
            gameplay_window_focused: true,
            menu_camera_base_eye,
            menu_camera_base_dir,
            menu_camera_focus_dist,
            menu_camera_current_eye: menu_camera_base_eye,
            menu_camera_current_dir: menu_camera_base_dir,
            menu_camera_started_at: std::time::Instant::now(),
            menu_camera_last_tick: None,
            fmv: live_gameplay_host::InWindowFmvStateMachine::new(),
            fmv_next_frame_at: std::time::Instant::now(),
            pending_intro_logos,
            leak_tracker: TeardownLeakTracker::default(),
        }
    }

    fn record_teardown_report(
        &mut self,
        context: &str,
        report: &live_gameplay_host::LiveGameplayShutdownReport,
    ) {
        let _ = self.leak_tracker.record_report(context, report);
    }

    fn record_teardown_error(&mut self, context: &str, error: &str) {
        self.leak_tracker.record_error(context, error);
    }

    fn menu_camera_selection_index(&self) -> usize {
        if self.load_game_browser.is_some() {
            return 1;
        }
        if self.scene_selector_open {
            return 4;
        }
        if self.options_open {
            return 5;
        }
        if self.credits_screen.is_some() || self.profile_select.is_some() {
            return 6;
        }
        match self.app.ui.as_ref().map(|ui| ui.activate()) {
            Some(menu::Action::NewGame | menu::Action::Intro) | None => 0,
            Some(menu::Action::LoadGame | menu::Action::Tutorial) => 1,
            Some(menu::Action::FreeRide | menu::Action::Extreme) => 2,
            Some(
                menu::Action::Racing | menu::Action::Carcyclopedia | menu::Action::Multiplayer,
            ) => 3,
            Some(menu::Action::Options) => 5,
            Some(menu::Action::Credits | menu::Action::Profile) => 6,
            Some(menu::Action::Quit) => 7,
            Some(menu::Action::Unsupported(id)) => (id as usize) % 8,
        }
    }

    fn update_animated_menu_camera(&mut self) {
        if !self.interactive_menu_active()
            || self.app.options.headless
            || self.app.options.frames > 0
        {
            return;
        }
        let now = std::time::Instant::now();
        let dt = self
            .menu_camera_last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.0, 0.1);
        self.menu_camera_last_tick = Some(now);
        let elapsed_sec = now
            .saturating_duration_since(self.menu_camera_started_at)
            .as_secs_f32();
        let selected_index = self.menu_camera_selection_index();
        let (target_eye, target_dir) = menu_camera_target_for_selection(
            self.menu_camera_base_eye,
            self.menu_camera_base_dir,
            selected_index,
            elapsed_sec,
        );
        let alpha = (1.0 - (-dt * 4.5).exp()).clamp(0.0, 1.0);
        for axis in 0..3 {
            let next_eye = self.menu_camera_current_eye[axis]
                + (target_eye[axis] - self.menu_camera_current_eye[axis]) * alpha;
            self.menu_camera_current_eye[axis] = if next_eye.is_finite() {
                next_eye
            } else {
                target_eye[axis]
            };
            let next_dir = self.menu_camera_current_dir[axis]
                + (target_dir[axis] - self.menu_camera_current_dir[axis]) * alpha;
            self.menu_camera_current_dir[axis] = if next_dir.is_finite() {
                next_dir
            } else {
                target_dir[axis]
            };
        }
        let dir_vec = Vec3::from_array(self.menu_camera_current_dir);
        let unit_dir = if dir_vec.is_finite() && dir_vec.length_squared() > 1e-8 {
            dir_vec.normalize()
        } else {
            Vec3::from_array(target_dir)
        };
        self.menu_camera_current_dir = unit_dir.to_array();
        let eye_vec = Vec3::from_array(self.menu_camera_current_eye);
        if eye_vec.is_finite() && unit_dir.is_finite() {
            self.app.camera.eye = eye_vec;
            self.app.camera.target = eye_vec + unit_dir * self.menu_camera_focus_dist;
        }
    }

    fn current_shell_phase(&self) -> MenuShellPhase {
        if let Some(mission_phase) = match self.state.phase() {
            MenuShellPhase::LiveGameplay { mission } => {
                Some(MenuShellPhase::LiveGameplay { mission })
            }
            _ => None,
        } {
            return mission_phase;
        }
        if let live_gameplay_host::InWindowFmvPhase::Playing { name } = self.fmv.phase() {
            return MenuShellPhase::PlayingFmv { video: name };
        }
        if self.credits_screen.is_some() {
            MenuShellPhase::Credits
        } else if self.profile_select.is_some() {
            MenuShellPhase::ProfileSelect
        } else if self.load_game_browser.is_some() {
            MenuShellPhase::LoadGameBrowser
        } else {
            MenuShellPhase::MainMenu
        }
    }

    fn refresh_menu_overlay(&self) -> Result<(), String> {
        if !self.scene_selector_open
            && !self.options_open
            && self.credits_screen.is_none()
            && self.profile_select.is_none()
            && self.load_game_browser.is_none()
        {
            return self.app.refresh_menu();
        }
        if let (Some(ui), Some(renderer)) = (&self.app.ui, &self.app.renderer) {
            let mut pixels = ui.pixels();
            let telemetry = lhr_engine::session_hud_overlay::LiveHudTelemetry {
                credits_screen: self
                    .credits_screen
                    .as_ref()
                    .map(CreditsScreenState::to_overlay),
                options_menu: if self.credits_screen.is_none() {
                    self.profile_select
                        .as_ref()
                        .map(ProfileSelectState::to_overlay)
                        .or_else(|| {
                            self.load_game_browser
                                .as_ref()
                                .map(LoadGameBrowserState::to_overlay)
                        })
                        .or_else(|| {
                            self.options_open.then(|| {
                                build_options_menu_overlay(
                                    &self.options,
                                    self.options_selected_index,
                                )
                            })
                        })
                } else {
                    None
                },
                scene_selector: (self.credits_screen.is_none()
                    && self.profile_select.is_none()
                    && self.load_game_browser.is_none()
                    && !self.options_open
                    && self.scene_selector_open)
                    .then(|| build_scene_selector_overlay(self.scene_selector_index)),
                ..lhr_engine::session_hud_overlay::LiveHudTelemetry::default()
            };
            lhr_engine::session_hud_overlay::composite_hud_rgba8_with_assets(
                &mut pixels.rgba,
                pixels.width,
                pixels.height,
                &telemetry,
                self.hud_assets.as_ref(),
            );
            if let Some(last_mesh) = self.app.scene.meshes.len().checked_sub(1) {
                renderer.update_texture(last_mesh, &pixels)?;
            }
        }
        Ok(())
    }

    fn interactive_menu_active(&self) -> bool {
        !self.fmv.is_active()
            && self.state.active().is_none()
            && self.app.mode == AppMode::Menu
            && self.app.lab.is_none()
            && self.app.ui.is_some()
    }

    fn resume_menu_after_fmv(&mut self, event_loop: &ActiveEventLoop) {
        self.app.keys.clear();
        self.app.menu_shift = false;
        self.app.pointer.leave();
        self.menu_pointer_physical = None;
        self.menu_camera_last_tick = None;
        self.app
            .runtime_engine
            .reset_clock(&mut self.app.clock_backend);
        if let Err(error) = self.refresh_menu_overlay() {
            self.app.fail(event_loop, &error);
            return;
        }
        let next_frame_at = std::time::Instant::now() + std::time::Duration::from_millis(16);
        APP_NEXT_FRAME_AT.with(|slot| slot.set(Some(next_frame_at)));
        event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next_frame_at));
        if let Some(music) = self.menu_music.as_mut() {
            music
                .bridge
                .set_volume_levels(self.options.music_volume, self.options.sfx_volume);
            music.start_output();
        }
        if let Some(window) = self.app.window.as_ref() {
            window.set_title(MENU_WINDOW_TITLE);
            window.request_redraw();
        }
    }

    fn reconfigure_menu_swapchain(&mut self) -> Result<(), String> {
        let size = self
            .app
            .window
            .as_ref()
            .ok_or("Menu window absent")?
            .inner_size();
        let config = self
            .app
            .config
            .as_mut()
            .ok_or("Menu surface configuration absent")?;
        config.width = size.width.max(1);
        config.height = size.height.max(1);
        config.present_mode = live_gameplay_host::present_mode_for_vsync(self.options.vsync);
        let renderer = self.app.renderer.as_ref().ok_or("Menu renderer absent")?;
        let swapchain = self.app.swapchain.as_mut().ok_or("Menu swapchain absent")?;
        swapchain.configure_for_device(&renderer.device, config)
    }

    fn dispatch_menu_transition(
        &mut self,
        event_loop: &ActiveEventLoop,
        transition: MenuShellTransition,
    ) {
        match transition {
            MenuShellTransition::NoOp => {}
            MenuShellTransition::ExitApp => event_loop.exit(),
            MenuShellTransition::EnterLiveGameplay(launch) => {
                self.start_live_gameplay(event_loop, launch);
            }
            MenuShellTransition::LoadSavedGame => {
                self.open_load_game_browser(event_loop);
            }
            MenuShellTransition::OpenOptions => {
                self.scene_selector_open = false;
                self.credits_screen = None;
                self.profile_select = None;
                self.load_game_browser = None;
                self.options_open = true;
                self.options_selected_index = 0;
                if let Err(error) = self.refresh_menu_overlay() {
                    self.app.fail(event_loop, &error);
                }
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            }
            MenuShellTransition::OpenCredits => {
                self.scene_selector_open = false;
                self.options_open = false;
                self.profile_select = None;
                self.load_game_browser = None;
                let cached_inst = self
                    .cached_installation
                    .clone()
                    .or_else(|| self.app.cached_installation().ok().flatten());
                let credits = CreditsScreenState::load_from_installation(cached_inst.as_deref());
                println!(
                    "Opening Credits screen ({} authentic entries from tables/credits.def)",
                    credits.lines.len()
                );
                self.credits_screen = Some(credits);
                if let Err(error) = self.refresh_menu_overlay() {
                    self.app.fail(event_loop, &error);
                }
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            }
            MenuShellTransition::OpenProfileSelect => {
                self.scene_selector_open = false;
                self.options_open = false;
                self.credits_screen = None;
                self.load_game_browser = None;
                let save_dir = lhr_engine::save_profile::default_save_dir();
                let mut selector =
                    ProfileSelectState::open(&save_dir, self.app.options.root.as_deref());
                if let Some(idx) = selector
                    .profiles
                    .iter()
                    .position(|(num, name)| {
                        *num == self.active_profile_number
                            && name.eq_ignore_ascii_case(&self.active_profile_name)
                    })
                    .or_else(|| {
                        selector.profiles.iter().position(|(_, name)| {
                            name.eq_ignore_ascii_case(&self.active_profile_name)
                        })
                    })
                {
                    selector.selected_index = idx;
                    selector.active_profile_number = selector.profiles[idx].0;
                    selector.active_profile_name = selector.profiles[idx].1.clone();
                }
                println!(
                    "Opening Profile Selector (active='{}', {} profiles)",
                    selector.active_profile_name,
                    selector.profiles.len()
                );
                self.profile_select = Some(selector);
                if let Err(error) = self.refresh_menu_overlay() {
                    self.app.fail(event_loop, &error);
                }
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            }
            MenuShellTransition::ReturnToMainMenu => {
                if self.state.active().is_some() {
                    self.return_to_main_menu(event_loop);
                } else {
                    self.credits_screen = None;
                    self.profile_select = None;
                    self.load_game_browser = None;
                    self.options_open = false;
                    self.scene_selector_open = false;
                    if let Err(error) = self.refresh_menu_overlay() {
                        self.app.fail(event_loop, &error);
                    }
                    if let Some(window) = self.app.window.as_ref() {
                        window.request_redraw();
                    }
                }
            }
        }
    }

    fn open_load_game_browser(&mut self, event_loop: &ActiveEventLoop) {
        self.scene_selector_open = false;
        self.options_open = false;
        self.credits_screen = None;
        self.profile_select = None;
        let save_dir = lhr_engine::save_profile::default_save_dir();
        let browser = LoadGameBrowserState::open(
            &save_dir,
            self.active_profile_number,
            self.active_profile_name.clone(),
        );
        let occupied_count = browser.slots.iter().filter(|s| s.occupied).count();
        println!(
            "Opening Load Game Slot Browser for '{}' ({occupied_count}/{} slots occupied)",
            browser.profile_name,
            browser.slots.len()
        );
        self.load_game_browser = Some(browser);
        if let Err(error) = self.refresh_menu_overlay() {
            self.app.fail(event_loop, &error);
        }
        if let Some(window) = self.app.window.as_ref() {
            window.request_redraw();
        }
    }

    fn start_live_gameplay(&mut self, event_loop: &ActiveEventLoop, launch: MenuGameplayLaunch) {
        self.start_live_gameplay_with_state(event_loop, launch, None, None);
    }

    fn start_live_gameplay_with_state(
        &mut self,
        event_loop: &ActiveEventLoop,
        launch: MenuGameplayLaunch,
        pending_binary_save: Option<lhr_engine::binary_savegame::BinarySaveSnapshot>,
        incoming_change: Option<live_gameplay_host::CampaignArrival>,
    ) {
        let launch = launch.resolved_with_freeride_preset(self.freeride_preset_index);
        let Some(root) = self.app.options.root.clone() else {
            eprintln!("Cannot start live gameplay without --root installation directory");
            return;
        };
        if let Some(window) = self.app.window.as_ref() {
            if self.options.display_mode == lhr_engine::game_options::DisplayMode::Windowed {
                let current = window.inner_size();
                let [target_w, target_h] = self.options.resolution_preset.dimensions();
                if current.width < target_w && current.height < target_h {
                    live_gameplay_host::apply_window_display_options(window, &self.options);
                }
            } else {
                live_gameplay_host::apply_window_display_options(window, &self.options);
            }
        }
        let Some(menu_renderer) = &self.app.renderer else {
            self.app
                .fail(event_loop, "Menu graphics device unavailable");
            return;
        };
        menu_renderer.device.poll(wgpu::Maintain::Wait);
        let gpu = menu_renderer.render_device();
        let Some(window) = self.app.window.as_ref() else {
            self.app.fail(event_loop, "Menu window unavailable");
            return;
        };
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);
        let Some(mut surface_config) = self.app.config.clone() else {
            self.app
                .fail(event_loop, "Menu presentation configuration unavailable");
            return;
        };
        surface_config.width = width;
        surface_config.height = height;
        surface_config.present_mode =
            live_gameplay_host::present_mode_for_vsync(self.options.vsync);
        let mut gameplay_config =
            launch.build_config(root, [width, height], self.app.options.linear);
        gameplay_config.active_profile_number = self.active_profile_number;
        gameplay_config.active_profile_name = self.active_profile_name.clone();
        gameplay_config.pending_binary_save = pending_binary_save;
        gameplay_config.incoming_change = incoming_change;
        let Some(adapter) = self.app.adapter.as_ref() else {
            self.app.fail(event_loop, "Graphics adapter unavailable");
            return;
        };
        let Some(swapchain) = self.app.swapchain.as_mut() else {
            self.app
                .fail(event_loop, "Presentation swapchain unavailable");
            return;
        };

        let launch_mission_label = launch.mission_name().to_string();
        if let Some(music) = self.menu_music.as_mut() {
            music.stop_output();
        }
        println!("Czech Main Menu -> launching live playable '{launch_mission_label}'...");
        let launch_result = self.state.launch(launch.clone(), |_| {
            live_gameplay_host::LiveGameplaySessionController::start_on_swapchain(
                gameplay_config,
                adapter,
                gpu,
                swapchain,
                surface_config,
            )
        });
        match launch_result {
            Ok(()) => {
                self.active_launch = Some(launch);
                self.scene_selector_open = false;
                self.options_open = false;
                self.load_game_browser = None;
                self.app.keys.clear();
                self.app.menu_shift = false;
                self.app.pointer.leave();
                self.menu_pointer_physical = None;
                if let (Some(window), Some(controller)) =
                    (self.app.window.as_ref(), self.state.active())
                {
                    window.set_title(&controller.window_title());
                    window.request_redraw();
                }
            }
            Err(error) => {
                eprintln!(
                    "Cannot start live gameplay '{launch_mission_label}': {error}; staying on Czech Main Menu",
                );
                if let Err(reconfig_err) = self.reconfigure_menu_swapchain() {
                    self.app.fail(
                        event_loop,
                        &format!("{error}; menu swapchain recovery failed: {reconfig_err}"),
                    );
                } else {
                    if let Some(music) = self.menu_music.as_mut() {
                        music.start_output();
                    }
                    if let Some(window) = self.app.window.as_ref() {
                        window.set_title(MENU_WINDOW_TITLE);
                        window.request_redraw();
                    }
                }
            }
        }
    }

    fn restart_live_gameplay(&mut self, event_loop: &ActiveEventLoop) {
        let incoming = self
            .state
            .active()
            .and_then(|session| session.initial_mission_change());
        let Some(relaunch) = self.active_launch.clone() else {
            self.return_to_main_menu(event_loop);
            return;
        };
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("restart", &report);
                println!(
                    "Restarting live gameplay '{}': previous ticks={} zero_leaks={} owned_counts={:?}",
                    report.mission,
                    report.ticks_executed,
                    report.zero_leaks,
                    report.owned_counts_after_disposal,
                );
            }
            Ok(None) => return,
            Err(error) => {
                self.record_teardown_error("restart", &error);
                self.app.fail(event_loop, &error);
                return;
            }
        }
        self.active_launch = None;
        self.start_live_gameplay_with_state(event_loop, relaunch, None, incoming);
    }

    fn transition_to_next_mission(&mut self, event_loop: &ActiveEventLoop, next_scene: String) {
        let incoming = match self
            .state
            .active()
            .map(|session| session.campaign_arrival())
            .transpose()
        {
            Ok(arrival) => arrival,
            Err(error) => {
                self.app.fail(event_loop, &error);
                return;
            }
        };
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("next_mission", &report);
                println!(
                    "Campaign chapter complete ('{}', ticks={}, zero_leaks={}, owned_counts={:?}) -> transitioning directly to '{}'",
                    report.mission,
                    report.ticks_executed,
                    report.zero_leaks,
                    report.owned_counts_after_disposal,
                    next_scene,
                );
            }
            Ok(None) => return,
            Err(error) => {
                self.record_teardown_error("next_mission", &error);
                self.app.fail(event_loop, &error);
                return;
            }
        }
        self.active_launch = None;
        self.start_live_gameplay_with_state(
            event_loop,
            MenuGameplayLaunch::CustomMission(next_scene),
            None,
            incoming,
        );
    }

    fn transition_to_saved_mission(
        &mut self,
        event_loop: &ActiveEventLoop,
        mission_name: String,
        snapshot: lhr_engine::binary_savegame::BinarySaveSnapshot,
    ) {
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("load_saved_mission", &report);
                println!(
                    "Cross-mission save load from '{}' (ticks={}, zero_leaks={}, owned_counts={:?}) -> reloading '{}'",
                    report.mission,
                    report.ticks_executed,
                    report.zero_leaks,
                    report.owned_counts_after_disposal,
                    mission_name,
                );
            }
            Ok(None) => {}
            Err(error) => {
                self.record_teardown_error("load_saved_mission", &error);
                self.app.fail(event_loop, &error);
                return;
            }
        }
        self.active_launch = None;
        let launch = if snapshot.restores_championship() {
            MenuGameplayLaunch::RacingChampionship
        } else {
            MenuGameplayLaunch::CustomMission(mission_name)
        };
        self.start_live_gameplay_with_state(event_loop, launch, Some(snapshot), None);
    }

    fn return_to_main_menu(&mut self, event_loop: &ActiveEventLoop) {
        self.active_launch = None;
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("return_to_main_menu", &report);
                println!(
                    "Returned to Czech Main Menu from '{}': ticks={} zero_leaks={} owned_counts={:?}",
                    report.mission,
                    report.ticks_executed,
                    report.zero_leaks,
                    report.owned_counts_after_disposal,
                );
            }
            Ok(None) => return,
            Err(error) => {
                self.record_teardown_error("return_to_main_menu", &error);
                self.app.fail(event_loop, &error);
                return;
            }
        }
        self.options = lhr_engine::game_options::GameOptions::load_from_dir(
            &lhr_engine::save_profile::default_save_dir(),
        );
        if let Err(error) = self.reconfigure_menu_swapchain() {
            self.app.fail(event_loop, &error);
            return;
        }
        self.app.keys.clear();
        self.app.menu_shift = false;
        self.app.pointer.leave();
        self.menu_pointer_physical = None;
        self.menu_camera_last_tick = None;
        self.app
            .runtime_engine
            .reset_clock(&mut self.app.clock_backend);
        if let Err(error) = self.app.refresh_menu() {
            self.app.fail(event_loop, &error);
            return;
        }
        let next_frame_at = std::time::Instant::now() + std::time::Duration::from_millis(16);
        APP_NEXT_FRAME_AT.with(|slot| slot.set(Some(next_frame_at)));
        event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next_frame_at));
        if let Some(music) = self.menu_music.as_mut() {
            music
                .bridge
                .set_volume_levels(self.options.music_volume, self.options.sfx_volume);
            music.start_output();
        }
        if let Some(window) = self.app.window.as_ref() {
            window.set_title(MENU_WINDOW_TITLE);
            window.request_redraw();
        }
    }

    fn teardown_live_gameplay_for_exit(&mut self) {
        self.fmv
            .shutdown(live_gameplay_host::InWindowFmvPlayer::stop);
        if let Some(music) = self.menu_music.as_mut() {
            music.stop_output();
        }
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("exit", &report);
                if !report.zero_leaks && self.app.error.is_none() {
                    self.app.error = Some(format!(
                        "Live gameplay '{}' leaked session owners on exit: {:?}",
                        report.mission, report.owned_counts_after_disposal
                    ));
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.record_teardown_error("exit", &error);
                if self.app.error.is_none() {
                    self.app.error = Some(error);
                }
            }
        }
    }
}

impl ApplicationHandler for MainShellApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.app.resumed(event_loop);
        if self.app.mode == AppMode::Menu
            && !self.app.options.headless
            && self.app.options.frames == 0
            && self.app.lab.is_none()
            && self.app.window.is_some()
        {
            if let Some(window) = self.app.window.as_ref() {
                live_gameplay_host::apply_window_display_options(window, &self.options);
            }
            if let Err(error) = self.reconfigure_menu_swapchain() {
                self.app.fail(event_loop, &error);
                return;
            }
        }
        if std::mem::take(&mut self.pending_intro_logos) {
            for &(name, sx, sy) in &lhr_engine::video_player::STARTUP_LOGO_VIDEOS {
                self.fmv.enqueue(name, Some((sx, sy)));
            }
            let root = self.app.options.root.clone();
            let gpu = self.app.renderer.as_ref().map(|r| r.render_device());
            let format = self.app.config.as_ref().map(|c| c.format);
            let linear = self.app.options.linear;
            self.fmv.start_next_available(|entry| {
                let root = root.as_deref()?;
                let gpu = gpu.clone()?;
                let format = format?;
                live_gameplay_host::InWindowFmvPlayer::try_open(root, entry, gpu, format, linear)
            });
            if self.fmv.is_active() {
                self.fmv_next_frame_at = std::time::Instant::now();
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
                return;
            }
        }
        if self.interactive_menu_active() {
            if let Some(music) = self.menu_music.as_mut() {
                music.start_output();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if let WindowEvent::Focused(focused) = event {
            if self
                .app
                .window
                .as_ref()
                .is_some_and(|window| window.id() == window_id)
            {
                self.gameplay_window_focused = focused;
            }
        }
        if self.state.active().is_some() {
            if let Some(window) = self.app.window.as_ref() {
                if window.id() != window_id {
                    return;
                }
            } else {
                return;
            }
            match event {
                WindowEvent::CloseRequested => {
                    self.teardown_live_gameplay_for_exit();
                    event_loop.exit();
                }
                WindowEvent::Focused(focused) => {
                    self.gameplay_window_focused = focused;
                    if !focused {
                        if let Some(controller) = self.state.active_mut() {
                            controller.on_focus_lost();
                        }
                    }
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    if let Some(controller) = self.state.active_mut() {
                        controller.handle_mouse_button(button, state);
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    if let Some(controller) = self.state.active_mut() {
                        controller.handle_mouse_wheel(delta);
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    if self.gameplay_window_focused {
                        if let Some(controller) = self.state.active_mut() {
                            controller.handle_cursor_moved(position.x, position.y);
                        }
                    }
                }
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic,
                    ..
                } => {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        let (pause_action, display_sync_result) =
                            if let Some(controller) = self.state.active_mut() {
                                let _ = controller.handle_key(
                                    code,
                                    event.state,
                                    event.repeat,
                                    is_synthetic,
                                );
                                let sync_res =
                                    match (self.app.window.as_ref(), self.app.swapchain.as_ref()) {
                                        (Some(window), Some(swapchain)) => {
                                            let res =
                                                controller.sync_display_options(window, swapchain);
                                            if res.is_ok() {
                                                if let Some(cfg) = self.app.config.as_mut() {
                                                    cfg.present_mode =
                                                        live_gameplay_host::present_mode_for_vsync(
                                                            controller.options().vsync,
                                                        );
                                                }
                                            }
                                            res
                                        }
                                        _ => Ok(()),
                                    };
                                (controller.take_pause_action(), sync_res)
                            } else {
                                (None, Ok(()))
                            };
                        if let Err(error) = display_sync_result {
                            self.teardown_live_gameplay_for_exit();
                            self.app.fail(event_loop, &error);
                            return;
                        }
                        match pause_action {
                            Some(live_gameplay_host::PauseMenuAction::RestartMission) => {
                                self.restart_live_gameplay(event_loop);
                            }
                            Some(live_gameplay_host::PauseMenuAction::ReturnToMainMenu) => {
                                let phase = self.state.phase();
                                if let MenuShellPhase::LiveGameplay { mission } = &phase {
                                    println!(
                                        "Returning from live gameplay '{mission}' to Czech Main Menu..."
                                    );
                                }
                                let transition = resolve_menu_shell_transition(
                                    &phase,
                                    MenuShellInput::GameplayEscape,
                                );
                                self.dispatch_menu_transition(event_loop, transition);
                            }
                            Some(live_gameplay_host::PauseMenuAction::QuitApp) => {
                                self.teardown_live_gameplay_for_exit();
                                event_loop.exit();
                            }
                            Some(live_gameplay_host::InteractiveExitReason::NextMission(
                                next_scene,
                            )) => {
                                self.transition_to_next_mission(event_loop, next_scene);
                            }
                            Some(live_gameplay_host::InteractiveExitReason::LoadSavedMission {
                                mission_name,
                                snapshot,
                            }) => {
                                self.transition_to_saved_mission(
                                    event_loop,
                                    mission_name,
                                    *snapshot,
                                );
                            }
                            Some(live_gameplay_host::PauseMenuAction::Resume) | None => {}
                        }
                    }
                }
                WindowEvent::Resized(size) => {
                    let result = match (self.state.active_mut(), self.app.swapchain.as_ref()) {
                        (Some(controller), Some(swapchain)) => {
                            controller.on_resized(swapchain, size.width, size.height)
                        }
                        _ => Ok(()),
                    };
                    if let Err(error) = result {
                        self.teardown_live_gameplay_for_exit();
                        self.app.fail(event_loop, &error);
                    }
                }
                WindowEvent::RedrawRequested => {
                    let result = match (
                        self.state.active_mut(),
                        self.app.window.as_ref(),
                        self.app.swapchain.as_ref(),
                    ) {
                        (Some(controller), Some(window), Some(swapchain)) => {
                            controller.step_and_render(window, swapchain).map(|()| {
                                controller
                                    .pending_mission_change()
                                    .map(|change| change.target().to_owned())
                            })
                        }
                        _ => Ok(None),
                    };
                    match result {
                        Ok(Some(target)) => self.transition_to_next_mission(event_loop, target),
                        Ok(None) if self.state.active().is_some_and(|c| c.campaign_finished()) => {
                            self.return_to_main_menu(event_loop);
                        }
                        Ok(None) => {}
                        Err(error) => {
                            self.teardown_live_gameplay_for_exit();
                            self.app.fail(event_loop, &error);
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        if self.fmv.is_active() {
            if let Some(window) = self.app.window.as_ref() {
                if window.id() != window_id {
                    return;
                }
            } else {
                return;
            }
            match event {
                WindowEvent::CloseRequested => {
                    self.fmv
                        .shutdown(live_gameplay_host::InWindowFmvPlayer::stop);
                    self.teardown_live_gameplay_for_exit();
                    event_loop.exit();
                }
                WindowEvent::KeyboardInput {
                    event: key_event,
                    is_synthetic,
                    ..
                } => {
                    if key_event.state == ElementState::Pressed
                        && !key_event.repeat
                        && !is_synthetic
                    {
                        if let PhysicalKey::Code(code) = key_event.physical_key {
                            let _ = self.fmv.handle_skip_input(
                                live_gameplay_host::FmvSkipInput::Key(code),
                                live_gameplay_host::InWindowFmvPlayer::stop,
                            );
                            if !self.fmv.is_active() {
                                self.resume_menu_after_fmv(event_loop);
                            }
                        }
                    }
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    ..
                } => {
                    let _ = self.fmv.handle_skip_input(
                        live_gameplay_host::FmvSkipInput::MouseClick,
                        live_gameplay_host::InWindowFmvPlayer::stop,
                    );
                    if !self.fmv.is_active() {
                        self.resume_menu_after_fmv(event_loop);
                    }
                }
                WindowEvent::Resized(size) => {
                    if size.width > 0 && size.height > 0 {
                        if let (Some(swapchain), Some(config)) =
                            (&self.app.swapchain, &mut self.app.config)
                        {
                            config.width = size.width;
                            config.height = size.height;
                            if let Err(error) = swapchain.configure(config) {
                                self.fmv
                                    .shutdown(live_gameplay_host::InWindowFmvPlayer::stop);
                                self.app.fail(event_loop, &error);
                            }
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    let step_result = match (
                        self.fmv.active_mut(),
                        self.app.window.as_ref(),
                        self.app.swapchain.as_ref(),
                        self.app.config.as_ref(),
                    ) {
                        (Some(player), Some(window), Some(swapchain), Some(config)) => {
                            player.step_and_present(window, swapchain, config)
                        }
                        _ => Ok(false),
                    };
                    match step_result {
                        Ok(true) => {
                            let interval = self.fmv.active().map_or(
                                std::time::Duration::from_millis(16),
                                live_gameplay_host::InWindowFmvPlayer::frame_interval,
                            );
                            self.fmv_next_frame_at = std::time::Instant::now() + interval;
                        }
                        Ok(false) => {
                            let root = self.app.options.root.clone();
                            let gpu = self.app.renderer.as_ref().map(|r| r.render_device());
                            let format = self.app.config.as_ref().map(|c| c.format);
                            let linear = self.app.options.linear;
                            self.fmv.finish_current_and_advance(
                                live_gameplay_host::InWindowFmvPlayer::stop,
                                |entry| {
                                    let root = root.as_deref()?;
                                    let gpu = gpu.clone()?;
                                    let format = format?;
                                    live_gameplay_host::InWindowFmvPlayer::try_open(
                                        root, entry, gpu, format, linear,
                                    )
                                },
                            );
                            if !self.fmv.is_active() {
                                self.resume_menu_after_fmv(event_loop);
                            } else {
                                self.fmv_next_frame_at = std::time::Instant::now();
                                if let Some(window) = self.app.window.as_ref() {
                                    window.request_redraw();
                                }
                            }
                        }
                        Err(error) => {
                            self.fmv
                                .shutdown(live_gameplay_host::InWindowFmvPlayer::stop);
                            self.app.fail(event_loop, &error);
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        match &event {
            WindowEvent::CursorMoved { position, .. } => {
                self.menu_pointer_physical = Some([position.x as f32, position.y as f32]);
            }
            WindowEvent::CursorLeft { .. } => {
                self.menu_pointer_physical = None;
                self.app.pointer.leave();
                if self.interactive_menu_active() {
                    if let Err(error) = self.refresh_menu_overlay() {
                        self.app.fail(event_loop, &error);
                        return;
                    }
                }
            }
            _ => {}
        }

        if self.interactive_menu_active() {
            if let Some(credits) = self.credits_screen.as_mut() {
                if let WindowEvent::KeyboardInput {
                    event: key_event,
                    is_synthetic,
                    ..
                } = &event
                {
                    if key_event.state == ElementState::Pressed && !*is_synthetic {
                        if let PhysicalKey::Code(code) = key_event.physical_key {
                            let allow_repeat = matches!(
                                code,
                                KeyCode::ArrowUp
                                    | KeyCode::ArrowDown
                                    | KeyCode::KeyW
                                    | KeyCode::KeyS
                                    | KeyCode::PageUp
                                    | KeyCode::PageDown
                            );
                            if !key_event.repeat || allow_repeat {
                                match handle_credits_key(credits, code) {
                                    CreditsKeyOutcome::Stay => {
                                        if let Err(error) = self.refresh_menu_overlay() {
                                            self.app.fail(event_loop, &error);
                                        }
                                        if let Some(window) = self.app.window.as_ref() {
                                            window.request_redraw();
                                        }
                                    }
                                    CreditsKeyOutcome::CloseToMainMenu => {
                                        self.dispatch_menu_transition(
                                            event_loop,
                                            MenuShellTransition::ReturnToMainMenu,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    return;
                }
                if matches!(
                    event,
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        ..
                    }
                ) {
                    self.dispatch_menu_transition(
                        event_loop,
                        MenuShellTransition::ReturnToMainMenu,
                    );
                    return;
                }
            }
            if let Some(profile_state) = self.profile_select.as_mut() {
                if let WindowEvent::KeyboardInput {
                    event: key_event,
                    is_synthetic,
                    ..
                } = &event
                {
                    if key_event.state == ElementState::Pressed && !*is_synthetic {
                        let outcome = match key_event.physical_key {
                            PhysicalKey::Code(code) => {
                                let allow_repeat = if profile_state.is_editing_name() {
                                    !matches!(
                                        code,
                                        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape
                                    )
                                } else if profile_state.confirm_delete.is_some() {
                                    false
                                } else {
                                    matches!(
                                        code,
                                        KeyCode::ArrowUp
                                            | KeyCode::ArrowDown
                                            | KeyCode::KeyW
                                            | KeyCode::KeyS
                                    )
                                };
                                if !key_event.repeat || allow_repeat {
                                    let save_dir = lhr_engine::save_profile::default_save_dir();
                                    Some(handle_profile_select_key_input(
                                        profile_state,
                                        &save_dir,
                                        code,
                                        key_event.text.as_deref(),
                                    ))
                                } else {
                                    None
                                }
                            }
                            _ if profile_state.is_editing_name() => key_event
                                .text
                                .as_deref()
                                .filter(|text| profile_state.push_name_text(text))
                                .map(|_| ProfileSelectKeyOutcome::RefreshOverlay),
                            _ => None,
                        };
                        if let Some(outcome) = outcome {
                            match outcome {
                                ProfileSelectKeyOutcome::RefreshOverlay => {
                                    self.active_profile_number =
                                        profile_state.active_profile_number;
                                    self.active_profile_name =
                                        profile_state.active_profile_name.clone();
                                    if let Err(error) = self.refresh_menu_overlay() {
                                        self.app.fail(event_loop, &error);
                                    }
                                    if let Some(window) = self.app.window.as_ref() {
                                        window.request_redraw();
                                    }
                                }
                                ProfileSelectKeyOutcome::Selected { number, name } => {
                                    println!(
                                        "Active profile selected: '{}' (savegame/mafia{:03}.sav)",
                                        name, number
                                    );
                                    self.active_profile_number = number;
                                    self.active_profile_name = name;
                                    self.dispatch_menu_transition(
                                        event_loop,
                                        MenuShellTransition::ReturnToMainMenu,
                                    );
                                }
                                ProfileSelectKeyOutcome::CloseToMainMenu => {
                                    self.dispatch_menu_transition(
                                        event_loop,
                                        MenuShellTransition::ReturnToMainMenu,
                                    );
                                }
                            }
                        }
                    }
                    return;
                }
            }
            if let Some(browser) = self.load_game_browser.as_mut() {
                if let WindowEvent::KeyboardInput {
                    event: key_event,
                    is_synthetic,
                    ..
                } = &event
                {
                    if key_event.state == ElementState::Pressed && !*is_synthetic {
                        if let PhysicalKey::Code(code) = key_event.physical_key {
                            let allow_repeat = matches!(
                                code,
                                KeyCode::ArrowUp
                                    | KeyCode::ArrowDown
                                    | KeyCode::KeyW
                                    | KeyCode::KeyS
                            );
                            if !key_event.repeat || allow_repeat {
                                let save_dir = lhr_engine::save_profile::default_save_dir();
                                match handle_load_game_browser_key(browser, &save_dir, code) {
                                    LoadGameBrowserKeyOutcome::RefreshOverlay => {
                                        if let Err(error) = self.refresh_menu_overlay() {
                                            self.app.fail(event_loop, &error);
                                        }
                                        if let Some(window) = self.app.window.as_ref() {
                                            window.request_redraw();
                                        }
                                    }
                                    LoadGameBrowserKeyOutcome::LoadSnapshot {
                                        slot_index,
                                        snapshot,
                                    } => {
                                        println!(
                                            "Loaded binary savegame slot {} (profile {}): mission='{}' hp={}/{} cash=${} police_tier={}",
                                            slot_index,
                                            self.active_profile_number,
                                            snapshot.mission_name,
                                            snapshot.player.health,
                                            snapshot.player.max_health,
                                            snapshot.cash_usd,
                                            snapshot.police_tier,
                                        );
                                        self.load_game_browser = None;
                                        let launch = if snapshot.restores_championship() {
                                            MenuGameplayLaunch::RacingChampionship
                                        } else {
                                            MenuGameplayLaunch::CustomMission(
                                                snapshot.mission_name.clone(),
                                            )
                                        };
                                        self.start_live_gameplay_with_state(
                                            event_loop,
                                            launch,
                                            Some(*snapshot),
                                            None,
                                        );
                                    }
                                    LoadGameBrowserKeyOutcome::CloseToMainMenu => {
                                        self.dispatch_menu_transition(
                                            event_loop,
                                            MenuShellTransition::ReturnToMainMenu,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    return;
                }
            }
            if self.options_open {
                if let WindowEvent::KeyboardInput {
                    event: key_event,
                    is_synthetic,
                    ..
                } = &event
                {
                    if key_event.state == ElementState::Pressed && !*is_synthetic {
                        if let PhysicalKey::Code(code) = key_event.physical_key {
                            let allow_repeat = matches!(
                                code,
                                KeyCode::ArrowUp
                                    | KeyCode::ArrowDown
                                    | KeyCode::ArrowLeft
                                    | KeyCode::ArrowRight
                                    | KeyCode::KeyW
                                    | KeyCode::KeyS
                                    | KeyCode::KeyA
                                    | KeyCode::KeyD
                            );
                            if !key_event.repeat || allow_repeat {
                                let prev_display_mode = self.options.display_mode;
                                let prev_resolution = self.options.resolution_preset;
                                let prev_vsync = self.options.vsync;
                                if let OptionsMenuKeyOutcome::RefreshOverlay { save } =
                                    handle_options_menu_key(
                                        &mut self.options_open,
                                        &mut self.options_selected_index,
                                        &mut self.options,
                                        code,
                                    )
                                {
                                    if save {
                                        if let Some(music) = self.menu_music.as_mut() {
                                            music.bridge.set_volume_levels(
                                                self.options.music_volume,
                                                self.options.sfx_volume,
                                            );
                                        }
                                        if self.options.display_mode != prev_display_mode
                                            || self.options.resolution_preset != prev_resolution
                                        {
                                            if let Some(window) = self.app.window.as_ref() {
                                                live_gameplay_host::apply_window_display_options(
                                                    window,
                                                    &self.options,
                                                );
                                            }
                                        }
                                        if self.options.vsync != prev_vsync {
                                            if let Err(error) = self.reconfigure_menu_swapchain() {
                                                eprintln!(
                                                    "Nepodařilo se aplikovat nastavení VSync: {error}"
                                                );
                                            }
                                        }
                                        if let Err(error) = self.options.save_to_dir(
                                            &lhr_engine::save_profile::default_save_dir(),
                                        ) {
                                            eprintln!("Nepodařilo se uložit nastavení: {error}");
                                        }
                                    }
                                    if let Err(error) = self.refresh_menu_overlay() {
                                        self.app.fail(event_loop, &error);
                                    }
                                    if let Some(window) = self.app.window.as_ref() {
                                        window.request_redraw();
                                    }
                                }
                            }
                        }
                    }
                    // Consume all keyboard input while Options modal is open so held
                    // keys never fall through to the underlying Czech Main Menu.
                    return;
                }
            }
            if self.scene_selector_open {
                if let WindowEvent::KeyboardInput {
                    event: key_event,
                    is_synthetic,
                    ..
                } = &event
                {
                    if key_event.state == ElementState::Pressed && !*is_synthetic {
                        if let PhysicalKey::Code(code) = key_event.physical_key {
                            let allow_repeat = matches!(
                                code,
                                KeyCode::ArrowUp
                                    | KeyCode::ArrowDown
                                    | KeyCode::KeyW
                                    | KeyCode::KeyS
                            );
                            if !key_event.repeat || allow_repeat {
                                match handle_scene_selector_key(
                                    &mut self.scene_selector_open,
                                    &mut self.scene_selector_index,
                                    code,
                                ) {
                                    SceneSelectorKeyOutcome::RefreshOverlay => {
                                        if let Err(error) = self.refresh_menu_overlay() {
                                            self.app.fail(event_loop, &error);
                                        }
                                        if let Some(window) = self.app.window.as_ref() {
                                            window.request_redraw();
                                        }
                                    }
                                    SceneSelectorKeyOutcome::Launch(launch) => {
                                        println!(
                                            "Scene selector launching verified scene '{}'...",
                                            launch.mission_name()
                                        );
                                        self.dispatch_menu_transition(
                                            event_loop,
                                            MenuShellTransition::EnterLiveGameplay(launch),
                                        );
                                    }
                                    SceneSelectorKeyOutcome::Ignored => {}
                                }
                            }
                        }
                    }
                    // Consume all keyboard input while Scene Selector modal is open so held
                    // keys never fall through to the underlying Czech Main Menu.
                    return;
                }
            }
            match &event {
                WindowEvent::KeyboardInput {
                    event: key_event,
                    is_synthetic,
                    ..
                } if key_event.state == ElementState::Pressed
                    && !key_event.repeat
                    && !*is_synthetic =>
                {
                    if let PhysicalKey::Code(code) = key_event.physical_key {
                        match handle_scene_selector_key(
                            &mut self.scene_selector_open,
                            &mut self.scene_selector_index,
                            code,
                        ) {
                            SceneSelectorKeyOutcome::RefreshOverlay => {
                                if let Err(error) = self.refresh_menu_overlay() {
                                    self.app.fail(event_loop, &error);
                                }
                                if let Some(window) = self.app.window.as_ref() {
                                    window.request_redraw();
                                }
                                return;
                            }
                            SceneSelectorKeyOutcome::Launch(launch) => {
                                println!(
                                    "Scene selector launching verified scene '{}'...",
                                    launch.mission_name()
                                );
                                self.dispatch_menu_transition(
                                    event_loop,
                                    MenuShellTransition::EnterLiveGameplay(launch),
                                );
                                return;
                            }
                            SceneSelectorKeyOutcome::Ignored => {}
                        }
                        if matches!(code, KeyCode::KeyN | KeyCode::Digit4) {
                            let (preset_id, preset_label) =
                                cycle_freeride_preset(&mut self.freeride_preset_index);
                            println!(
                                "Freeride preset [{}/{}]: {} ({})",
                                self.freeride_preset_index + 1,
                                FREERIDE_PRESETS.len(),
                                preset_id,
                                preset_label,
                            );
                            return;
                        }
                        match code {
                            KeyCode::Enter | KeyCode::NumpadEnter => {
                                let Some(action) = self.app.ui.as_ref().map(menu::MenuUi::activate)
                                else {
                                    return;
                                };
                                println!("Menu activate: {action:?}");
                                let transition = resolve_menu_shell_transition(
                                    &self.state.phase(),
                                    MenuShellInput::ActivateAction(action),
                                );
                                if transition == MenuShellTransition::NoOp {
                                    println!(
                                        "Selected original menu action is not implemented; menu retained"
                                    );
                                } else {
                                    self.dispatch_menu_transition(event_loop, transition);
                                }
                                return;
                            }
                            KeyCode::Digit1
                            | KeyCode::KeyF
                            | KeyCode::Digit2
                            | KeyCode::KeyG
                            | KeyCode::KeyL
                            | KeyCode::Digit5
                            | KeyCode::KeyO
                            | KeyCode::Digit6
                            | KeyCode::KeyT
                            | KeyCode::Digit7
                            | KeyCode::KeyX
                            | KeyCode::Digit8
                            | KeyCode::KeyC
                            | KeyCode::Digit9
                            | KeyCode::KeyP
                            | KeyCode::Digit0
                            | KeyCode::Escape => {
                                let transition = resolve_menu_shell_transition(
                                    &self.current_shell_phase(),
                                    MenuShellInput::ShortcutKey(code),
                                );
                                self.dispatch_menu_transition(event_loop, transition);
                                return;
                            }
                            _ => {}
                        }
                    }
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    button: MouseButton::Left,
                    ..
                } => {
                    if self.scene_selector_open
                        || self.options_open
                        || self.credits_screen.is_some()
                        || self.profile_select.is_some()
                    {
                        return;
                    }
                    let Some(window) = self.app.window.as_ref() else {
                        return;
                    };
                    let size = window.inner_size();
                    let viewport = [size.width, size.height];
                    let clicked_action = self.app.ui.as_mut().and_then(|ui| {
                        self.app
                            .pointer
                            .select_for_click(ui, viewport)
                            .then(|| ui.activate())
                    });
                    if let Some(action) = clicked_action {
                        println!("Menu activate: {action:?}");
                        let transition = resolve_menu_shell_transition(
                            &self.current_shell_phase(),
                            MenuShellInput::ActivateAction(action),
                        );
                        if transition == MenuShellTransition::NoOp {
                            println!(
                                "Selected original menu action is not implemented; menu retained"
                            );
                        } else {
                            self.dispatch_menu_transition(event_loop, transition);
                        }
                    } else if hit_menu_design_rect(
                        self.menu_freeride_rect,
                        self.menu_pointer_physical,
                        viewport,
                    ) {
                        println!("Menu activate: FreeRide (Volná jízda)");
                        let transition = resolve_menu_shell_transition(
                            &self.current_shell_phase(),
                            MenuShellInput::ClickFreeRideButton,
                        );
                        self.dispatch_menu_transition(event_loop, transition);
                    } else if hit_menu_design_rect(
                        self.menu_loadgame_rect,
                        self.menu_pointer_physical,
                        viewport,
                    ) {
                        println!("Menu activate: LoadGame (Nahrát hru)");
                        let transition = resolve_menu_shell_transition(
                            &self.current_shell_phase(),
                            MenuShellInput::ClickLoadGameButton,
                        );
                        self.dispatch_menu_transition(event_loop, transition);
                    } else if hit_menu_design_rect(
                        self.menu_options_rect,
                        self.menu_pointer_physical,
                        viewport,
                    ) {
                        println!("Menu activate: Options (Nastavení)");
                        let transition = resolve_menu_shell_transition(
                            &self.current_shell_phase(),
                            MenuShellInput::ClickOptionsButton,
                        );
                        self.dispatch_menu_transition(event_loop, transition);
                    } else if hit_menu_design_rect(
                        self.menu_credits_rect,
                        self.menu_pointer_physical,
                        viewport,
                    ) {
                        println!("Menu activate: Credits (Autoři)");
                        let transition = resolve_menu_shell_transition(
                            &self.current_shell_phase(),
                            MenuShellInput::ClickCreditsButton,
                        );
                        self.dispatch_menu_transition(event_loop, transition);
                    } else if hit_menu_design_rect(
                        self.menu_profile_rect,
                        self.menu_pointer_physical,
                        viewport,
                    ) {
                        println!("Menu activate: Profile (Změna profilu)");
                        let transition = resolve_menu_shell_transition(
                            &self.current_shell_phase(),
                            MenuShellInput::ClickProfileButton,
                        );
                        self.dispatch_menu_transition(event_loop, transition);
                    }
                    return;
                }
                WindowEvent::CursorMoved { .. } => {
                    if self.scene_selector_open
                        || self.options_open
                        || self.credits_screen.is_some()
                        || self.profile_select.is_some()
                    {
                        return;
                    }
                    self.app.window_event(event_loop, window_id, event);
                    return;
                }
                _ => {}
            }
        }

        self.app.window_event(event_loop, window_id, event);
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        if self.gameplay_window_focused {
            if let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
                if let Some(controller) = self.state.active_mut() {
                    controller.handle_raw_mouse_motion(dx, dy);
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.fmv.is_active() {
            let next_frame_at = self.fmv_next_frame_at;
            if std::time::Instant::now() >= next_frame_at {
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            } else {
                event_loop
                    .set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next_frame_at));
            }
            return;
        }
        if let Some(controller) = self.state.active() {
            let next_frame_at = controller.next_frame_at();
            if std::time::Instant::now() >= next_frame_at {
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            } else {
                event_loop
                    .set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next_frame_at));
            }
            return;
        }
        if self.interactive_menu_active() {
            self.update_animated_menu_camera();
            if let Some(music) = self.menu_music.as_mut() {
                music.pump();
            }
            if let Some(credits) = self.credits_screen.as_mut() {
                let now = std::time::Instant::now();
                let dt_s = credits
                    .last_tick
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                    .unwrap_or(0.0);
                if dt_s >= 0.016 {
                    credits.last_tick = Some(now);
                    credits.advance(dt_s);
                    if let Err(error) = self.refresh_menu_overlay() {
                        self.app.fail(event_loop, &error);
                    }
                    if let Some(window) = self.app.window.as_ref() {
                        window.request_redraw();
                    }
                }
            }
        }
        self.app.about_to_wait(event_loop);
    }
}
/// A paused Lab redraw performs no runtime dispatch. Single-step uses the
/// existing bound runtime with an explicit 16 ms host clock and then restores
/// the platform baseline, so wall time spent paused cannot become a catch-up.
fn advance_lab_frame<B: lhr_engine::clock::ClockBackend + ?Sized>(
    engine: &mut lhr_engine::runtime::RuntimeEngine,
    graph: &mut lhr_engine::runtime::RetainedScene,
    animation: &mut Option<AnimationPlayback>,
    clock: &mut B,
    playback: Option<&mut lab_playback::Playback>,
    runtime_available: bool,
) -> Result<Option<lhr_engine::runtime::RuntimeFrame>, lhr_engine::runtime::RuntimeError> {
    if playback.is_some() && !runtime_available {
        // Keep the platform baseline current without dispatching an empty
        // synthetic "simulation". A later real callback starts without a gap.
        engine.reset_clock(clock);
        return Ok(None);
    }
    let plan = playback.map_or(
        lab_playback::FramePlan {
            advance: lab_playback::Advance::PlatformClock,
            reset_platform_clock: false,
        },
        lab_playback::Playback::take_frame_plan,
    );
    if plan.reset_platform_clock {
        engine.reset_clock(clock);
    }
    match plan.advance {
        lab_playback::Advance::Paused => Ok(None),
        lab_playback::Advance::PlatformClock => {
            advance_bound(engine, graph, animation, clock).map(Some)
        }
        lab_playback::Advance::SingleStep => {
            let mut controlled = lab_playback::SingleStepClock::default();
            engine.reset_clock(&mut controlled);
            let result = advance_bound(engine, graph, animation, &mut controlled);
            engine.reset_clock(clock);
            result.map(Some)
        }
    }
}

#[cfg(test)]
mod lab_runtime_tests {
    use super::*;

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

fn upload_bound(
    graph: &mut lhr_engine::runtime::RetainedScene,
    animation: &mut Option<AnimationPlayback>,
    renderer: &Renderer,
) -> Result<usize, String> {
    match animation {
        Some(AnimationPlayback::Position(playback)) => {
            graph.upload_position_changed(renderer, playback)
        }
        Some(AnimationPlayback::Skeletal(playback)) => {
            graph.upload_skeletal_changed(renderer, 0, playback)
        }
        None => graph.upload_changed(renderer),
    }
}

fn refresh_owned_material_draws(
    runtime: &mut lhr_engine::runtime::RetainedScene,
    scene: &mut Scene,
    renderer: &mut Renderer,
    driver_time: u32,
) -> Result<(), String> {
    for update in runtime.snapshot_animated_material_draws(driver_time as i32)? {
        let range = update.draw_range;
        if range.end > scene.meshes.len() || range.len() != update.snapshot.scene.meshes.len() {
            return Err("Owned animated material draw range no longer matches the scene".into());
        }
        renderer.replace_meshes(range.clone(), &update.snapshot.scene.meshes)?;
        for (index, lighting) in update.snapshot.lighting.iter().enumerate() {
            if let Some(lighting) = lighting {
                renderer.set_mesh_lighting(range.start + index, lighting)?;
            } else {
                renderer.clear_mesh_lighting(range.start + index)?;
            }
        }
        scene.meshes.splice(range, update.snapshot.scene.meshes);
    }
    Ok(())
}
fn advance_bound<B: lhr_engine::clock::ClockBackend + ?Sized>(
    engine: &mut lhr_engine::runtime::RuntimeEngine,
    graph: &mut lhr_engine::runtime::RetainedScene,
    animation: &mut Option<AnimationPlayback>,
    clock: &mut B,
) -> Result<lhr_engine::runtime::RuntimeFrame, lhr_engine::runtime::RuntimeError> {
    match animation {
        Some(AnimationPlayback::Position(playback)) => {
            engine.advance_position(graph, 0, playback, clock)
        }
        Some(AnimationPlayback::Skeletal(playback)) => {
            engine.advance_skeletal(graph, 0, playback, clock)
        }
        None => engine.advance_static(graph, clock),
    }
}
/// Deterministic headless inspection clock; not original wall-clock execution.
struct InspectionClock(u32);
impl lhr_engine::clock::ClockBackend for InspectionClock {
    fn sample_ms(&mut self) -> u32 {
        self.0 += 16;
        self.0
    }
    fn sleep_ms(&mut self, milliseconds: u32) {
        self.0 += milliseconds;
    }
}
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

fn run_play_video_capture(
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

fn run_play_video_interactive(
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

fn run() -> Result<(), String> {
    let options = options()?;
    if let Some(video_target) = options.play_video.as_deref() {
        if let Some(capture_path) = options.play_video_capture.as_deref() {
            return run_play_video_capture(options.root.as_deref(), video_target, capture_path);
        }
        return run_play_video_interactive(options.root.as_deref(), video_target, options.linear);
    }
    if let Some(output_path) = options.gameplay_capture.clone() {
        let root = options
            .root
            .clone()
            .ok_or("--gameplay-capture requires --root")?;
        let mission = options.mission.clone().unwrap_or_else(|| "MISE01".into());
        let mut cfg = live_gameplay_host::ScriptedCaptureConfig::new(
            root,
            mission,
            options.gameplay_script,
            options.gameplay_ticks,
            output_path,
        );
        cfg.freeride_selection = options.freeride_selection;
        cfg.linear_filtering = options.linear;
        cfg.audio_out_path = options.gameplay_audio_out.clone();
        if let Some(seq_dir) = options.gameplay_sequence_dir.as_ref() {
            std::fs::create_dir_all(seq_dir).map_err(|error| {
                format!(
                    "Failed to create gameplay sequence directory {}: {error}",
                    seq_dir.display()
                )
            })?;
            let stride = options.gameplay_sequence_stride.max(1);
            let mut frame_index = 0u32;
            let mut tick = stride;
            while tick <= options.gameplay_ticks {
                cfg.extra_captures
                    .push((tick, seq_dir.join(format!("frame_{frame_index:04}.png"))));
                frame_index += 1;
                tick = match tick.checked_add(stride) {
                    Some(next) => next,
                    None => break,
                };
            }
        }
        let report = live_gameplay_host::run_scripted_gameplay_capture(cfg)?;
        println!(
            "Gameplay capture complete: mission={} script={:?} ticks={} in_car={} speed={:.1}km/h pos={:?} anim_ticks={} captures={:?} zero_leaks={}",
            report.mission,
            report.script,
            report.ticks_executed,
            report.final_in_car,
            report.final_car_speed_kmh,
            report.final_player_pos,
            report.player_anim_ticked_frames,
            report.captured_paths,
            report.zero_leaks,
        );
        return Ok(());
    }
    if options.play_mission {
        let root = options
            .root
            .clone()
            .ok_or("--play-mission requires --root")?;
        let raw_mission = options.mission.clone().unwrap_or_else(|| "MISE01".into());
        let is_championship = raw_mission.eq_ignore_ascii_case("championship");
        let mission = if is_championship {
            "mise06-autodrom".to_string()
        } else {
            raw_mission
        };
        let mut cfg = live_gameplay_host::InteractiveGameplayConfig::new(root, mission);
        cfg.championship_mode = is_championship;
        cfg.freeride_selection = options.freeride_selection;
        cfg.linear_filtering = options.linear;
        return live_gameplay_host::run_interactive_gameplay_window(cfg);
    }
    if options.freeride_start_probe {
        use mission_load_probe::FreerideProbePresentation;
        let root = options
            .root
            .as_deref()
            .ok_or("Freeride probe needs --root")?;
        if let Some(layout) = options.probe_window_layout {
            return freeride_window::run("Freeride startup diagnostic", |host| {
                mission_load_probe::run_freeride_start(
                    root,
                    &options.probe_model_directories,
                    options.freeride_selection,
                    FreerideProbePresentation::Window { host, layout },
                    options.probe_post_init_capture.as_deref(),
                )
            });
        }
        return mission_load_probe::run_freeride_start(
            root,
            &options.probe_model_directories,
            options.freeride_selection,
            options.probe_render_capture.as_deref().map_or(
                FreerideProbePresentation::Headless,
                FreerideProbePresentation::Capture,
            ),
            options.probe_post_init_capture.as_deref(),
        );
    }
    if options.mission_load_probe {
        let root = options
            .root
            .as_deref()
            .ok_or("--mission-load-probe requires --root")?;
        let mission = options
            .mission
            .as_deref()
            .ok_or("--mission-load-probe requires --mission")?;
        if let Some(layout) = options.probe_window_layout {
            return freeride_window::run("Mission start diagnostic", |host| {
                mission_load_probe::run(
                    root,
                    mission,
                    &options.probe_model_directories,
                    None,
                    options.probe_post_init_capture.as_deref(),
                    None,
                    Some((host, layout)),
                )
            });
        }
        return mission_load_probe::run(
            root,
            mission,
            &options.probe_model_directories,
            options.probe_render_capture.as_deref(),
            options.probe_post_init_capture.as_deref(),
            options.probe_refuse_loading_present,
            None,
        );
    }
    // These optional startup files are read once, before any Scene/source owner.
    // Keep their actual table across App transitions and inspection reloads, and
    // retain one Arc<Installation> across menu UI, music, credits, and reloads.
    let mut startup_patches = lhr_engine::program_patch::ProgramPatchStartup::default();
    let cached_installation = if let Some(root) = &options.root {
        let installation = cached_installation_for_root(root)?;
        startup_patches
            .initialize(&installation)
            .map_err(|e| format!("Startup program patches: {e:?}"))?;
        Some(installation)
    } else {
        None
    };
    let startup_settings = options
        .lab_preset
        .as_deref()
        .map(lab_files::load)
        .transpose()?;
    let LoadedScene {
        mut snapshots,
        mut canonical,
        mut scene_frame,
        mut scene,
        mut camera,
        mut runtime,
        mut animation,
        mut car,
    } = load_with_installation(
        &options,
        INITIAL_CAR_VIEWPORT,
        0,
        &startup_patches,
        cached_installation.as_deref(),
    )?;
    if let Some(settings) = startup_settings {
        camera.vertical_fov_radians = settings.fov_degrees.to_radians();
        camera.validate()?;
        if let Some(owner) = &mut canonical {
            owner.set_inspection_camera_fov(&camera, INITIAL_CAR_VIEWPORT)?;
            let snapshot = owner.snapshot(INITIAL_CAR_VIEWPORT, snapshots.next_number()?)?;
            scene = snapshot.scene;
            scene_frame = Some(snapshot.frame);
        }
    }
    let (
        ui,
        menu_freeride_rect,
        menu_loadgame_rect,
        menu_options_rect,
        menu_credits_rect,
        menu_profile_rect,
        menu_hud_assets,
    ) = match cached_installation.as_deref() {
        Some(installation)
            if !options.synthetic && options.model.is_none() && options.mission.is_none() =>
        {
            let mut ui = menu::MenuUi::load(installation)?;
            ui.set_extreme_enabled(true);
            let freeride_rect =
                load_menu_item_rect(installation, lhr_engine::main_menu::MAINMENU_ITEM_FREE_RIDE);
            let loadgame_rect =
                load_menu_item_rect(installation, lhr_engine::main_menu::MAINMENU_ITEM_LOAD_GAME);
            let options_rect =
                load_menu_item_rect(installation, lhr_engine::main_menu::MAINMENU_ITEM_OPTIONS);
            let credits_rect =
                load_menu_item_rect(installation, lhr_engine::main_menu::MAINMENU_ITEM_CREDITS);
            let profile_rect = load_menu_item_rect(
                installation,
                lhr_engine::main_menu::MAINMENU_ITEM_CHANGE_PROFILE,
            );
            let hud_assets = lhr_engine::mafia_hud_assets::MafiaHudAssets::load(installation);
            (
                Some(ui),
                freeride_rect,
                loadgame_rect,
                options_rect,
                credits_rect,
                profile_rect,
                Some(hud_assets),
            )
        }
        _ => (None, None, None, None, None, None, None),
    };
    let mode = if ui.is_some() {
        AppMode::Menu
    } else {
        AppMode::Inspection
    };
    if let Some(ui) = &ui {
        scene.meshes.push(menu::quad(ui.pixels()));
    }
    println!("Application state: {mode:?}");
    if ui.is_some() {
        println!(
            "Czech Main Menu ready: 1 = Nová hra (MISE01), 2/F = Volná jízda, 3/S = Výběr scény (79/79 scén), 4/N = Režim Volné jízdy, 5/L = Nahrát hru (Slot 1), 6/O = Nastavení, 7/T = Výuka (Tutorial), 8/X = Extrémní jízda, 9/C = Autoři (Credits), 0/P = Výběr profilu, Tab/M = Mapa Lost Heaven, F5 = Omezovač 60 km/h, Esc = Pauza / Konec"
        );
    }
    println!(
        "Original-data {} inspection; provisional {} texture sampling; {} indexed mesh groups",
        if options.car_driving {
            "driving car and world"
        } else if options.car_inspection {
            "initialized car"
        } else {
            animation
                .as_ref()
                .map_or("menu/static scene", AnimationPlayback::description)
        },
        if options.linear { "linear" } else { "nearest" },
        scene.meshes.len()
    );
    println!(
        "Mode: {}",
        if options.headless {
            "offscreen single-frame capture"
        } else if options.frames > 0 {
            "window with bounded presented frames"
        } else {
            "interactive window"
        }
    );
    let mut clock_backend = lhr_engine::runtime::PlatformClock::default();
    let initial_sample = lhr_engine::clock::ClockBackend::sample_ms(&mut clock_backend);
    let mut runtime_engine = lhr_engine::runtime::RuntimeEngine::from_sample(initial_sample);
    println!(
        "Retained runtime binding: {} placements, {} source frames; {}; host inspection population/order (not original mission initialization)",
        runtime.models.len(),
        runtime
            .models
            .iter()
            .map(|model| model.pose().len())
            .sum::<usize>(),
        animation
            .as_ref()
            .map_or("static model guards only", AnimationPlayback::description)
    );
    if options.headless {
        if let Some(owner) = &mut canonical {
            let result = (|| {
                let instance = lhr_render::instance();
                let mut renderer = pollster::block_on(Renderer::new(
                    &instance,
                    None,
                    &scene,
                    wgpu::TextureFormat::Rgba8Unorm,
                    options.linear,
                ))?;
                owner.upload_lighting(&mut renderer)?;
                if let Some(settings) = startup_settings {
                    renderer.set_lab_environment(
                        settings.environment,
                        camera.eye.to_array(),
                        0.,
                    )?;
                }
                let frame = scene_frame.as_ref().ok_or("Canonical Scene frame absent")?;
                let capture_path = options
                    .capture
                    .as_deref()
                    .ok_or("Headless capture path absent")?;
                if mode == AppMode::Menu {
                    renderer.capture_scene_frame_with_overlay(
                        INITIAL_CAR_VIEWPORT[0],
                        INITIAL_CAR_VIEWPORT[1],
                        frame,
                        menu::DESIGN,
                        capture_path,
                    )
                } else {
                    renderer.capture_scene_frame(
                        INITIAL_CAR_VIEWPORT[0],
                        INITIAL_CAR_VIEWPORT[1],
                        frame,
                        capture_path,
                    )
                }
            })();
            let cleanup = owner.close();
            result?;
            cleanup?;
            startup_patches
                .unload_after_sources()
                .map_err(|e| format!("Startup patch cleanup: {e:?}"))?;
            println!("Canonical active-camera Scene GPU readback complete");
            return Ok(());
        }
        if car.is_some() {
            let result = (|| {
                let owner = car.as_mut().ok_or("Canonical car owner absent")?;
                let snapshot = driving_view::snapshot_scene(
                    owner,
                    &camera,
                    INITIAL_CAR_VIEWPORT,
                    snapshots.next_number()?,
                )?;
                let instance = lhr_render::instance();
                let mut renderer = pollster::block_on(Renderer::new(
                    &instance,
                    None,
                    &snapshot.scene,
                    wgpu::TextureFormat::Rgba8Unorm,
                    options.linear,
                ))?;
                renderer.set_inspection_alpha_cutout(true);
                if let Some(settings) = startup_settings {
                    renderer.set_lab_environment(
                        settings.environment,
                        camera.eye.to_array(),
                        0.,
                    )?;
                }
                for (i, lighting) in snapshot.lighting.iter().enumerate() {
                    if let Some(lighting) = lighting {
                        renderer.set_mesh_lighting(i, lighting)?;
                    } else {
                        renderer.clear_mesh_lighting(i)?;
                    }
                }
                let capture_path = options
                    .capture
                    .as_deref()
                    .ok_or("Headless capture path absent")?;
                let result = renderer.capture_scene_frame(
                    INITIAL_CAR_VIEWPORT[0],
                    INITIAL_CAR_VIEWPORT[1],
                    &snapshot.frame,
                    capture_path,
                );
                renderer.device.poll(wgpu::Maintain::Wait);
                result
            })();
            let cleanup = close_car(&mut car);
            result?;
            cleanup?;
            startup_patches
                .unload_after_sources()
                .map_err(|e| format!("Startup patch cleanup: {e:?}"))?;
            println!("Initialized car GPU readback capture complete");
            return Ok(());
        }
        let result = (|| -> Result<(), String> {
            if let Some(steps) = options.animation_steps {
                runtime_engine = lhr_engine::runtime::RuntimeEngine::from_sample(0);
                let mut inspection_clock = InspectionClock(0);
                for _ in 0..steps {
                    advance_bound(
                        &mut runtime_engine,
                        &mut runtime,
                        &mut animation,
                        &mut inspection_clock,
                    )
                    .map_err(|error| format!("Bound inspection runtime failed: {error:?}"))?;
                }
                println!(
                    "Headless animation inspection: {steps} controlled clock steps, {} ms; host time policy, not native wall-clock execution",
                    steps * 16
                );
            } else {
                let step = advance_bound(
                    &mut runtime_engine,
                    &mut runtime,
                    &mut animation,
                    &mut clock_backend,
                )
                .map_err(|error| format!("Bound runtime failed: {error:?}"))?;
                println!(
                    "Bound runtime: raw delta {}, driver time {}, {} retained model ticks dispatched",
                    step.raw_delta, step.driver_time, step.models_dispatched
                );
            }
            let instance = lhr_render::instance();
            let mut renderer = pollster::block_on(Renderer::new(
                &instance,
                None,
                &scene,
                wgpu::TextureFormat::Rgba8UnormSrgb,
                options.linear,
            ))?;
            if let Some(settings) = startup_settings {
                renderer.set_lab_environment(settings.environment, camera.eye.to_array(), 0.)?;
                if mode != AppMode::Menu {
                    let pivot = Camera::fit(&scene)?.target;
                    renderer.set_lab_model_transform(lab_camera::model_matrix(
                        settings.transform,
                        pivot,
                        0.,
                    ))?;
                }
            }
            upload_bound(&mut runtime, &mut animation, &renderer)?;
            refresh_owned_material_draws(
                &mut runtime,
                &mut scene,
                &mut renderer,
                runtime_engine.driver_time(),
            )?;
            let capture_path = options
                .capture
                .as_deref()
                .ok_or("Headless capture path absent")?;
            if mode == AppMode::Menu {
                renderer.capture_with_overlay(640, 480, &camera, menu::DESIGN, capture_path)?;
            } else {
                renderer.capture(
                    INITIAL_CAR_VIEWPORT[0],
                    INITIAL_CAR_VIEWPORT[1],
                    &camera,
                    capture_path,
                )?;
            }
            println!("GPU readback capture complete");
            Ok(())
        })();
        drop(animation);
        let cleanup = runtime.close_owned_material_draws();
        result?;
        cleanup?;
        startup_patches
            .unload_after_sources()
            .map_err(|e| format!("Startup patch cleanup: {e:?}"))?;
        return Ok(());
    }
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(_) => {
            let cleanup = close_car(&mut car);
            let material_cleanup = close_retained_materials(&mut animation, &mut runtime);
            return Err(format!(
                "Cannot initialize window event loop; car cleanup: {cleanup:?}; material cleanup: {material_cleanup:?}"
            ));
        }
    };
    let (car_draws, world_bucket) = match live_draw_state(
        &mut car,
        options.car_driving,
        &camera,
        INITIAL_CAR_VIEWPORT,
        &mut snapshots,
    ) {
        Ok(draws) => draws,
        Err(error) => {
            let cleanup = close_car(&mut car);
            let material_cleanup = close_retained_materials(&mut animation, &mut runtime);
            return Err(format!(
                "{error}; car cleanup: {cleanup:?}; material cleanup: {material_cleanup:?}"
            ));
        }
    };
    let audio_capture = match options.audio_capture.as_ref() {
        Some(path) => match lhr_engine::runtime_audio::StereoWavCapture::create(path, 48_000) {
            Ok(capture) => Some(capture),
            Err(error) => {
                let cleanup = close_car(&mut car);
                let material_cleanup = close_retained_materials(&mut animation, &mut runtime);
                return Err(format!(
                    "{error}; car cleanup: {cleanup:?}; material cleanup: {material_cleanup:?}"
                ));
            }
        },
        None => None,
    };
    let audio_output = if options.car_driving {
        match lhr_engine::runtime_audio::DeviceAudioOutput::open_default(48_000) {
            Ok(output) => {
                println!(
                    "Driving native audio output: {} at 48000 Hz; same PCM as capture",
                    output.device_name()
                );
                Some(output)
            }
            Err(error) => {
                println!(
                    "Driving native audio output unavailable: {error}; actual PCM mixing remains active"
                );
                None
            }
        }
    } else {
        None
    };
    let lab = options.lab.then(|| {
        let mut lab = engine_lab::State::default();
        if let Some(settings) = startup_settings {
            lab.settings = settings;
        }
        if let Some(path) = &options.lab_preset {
            lab.drafts.preset_path = path.to_string_lossy().into_owned();
        }
        if let Some(model) = &options.model {
            lab.drafts.model_path = model.clone();
        }
        if let Some(mission) = &options.mission {
            lab.drafts.mission_path = mission.clone();
        }
        if let Some(root) = &options.root {
            match lab_catalog::LabCatalog::discover(root) {
                Ok(catalog) => lab.catalog = catalog,
                Err(error) => {
                    lab.status =
                        format!("Asset scan failed: {error}; direct paths remain available")
                }
            }
        }
        lab
    });
    let lab_camera_home = lab_camera::Bookmark::capture(&camera);
    let lab_pivot = Camera::fit(&scene).map_or(camera.target, |fit| fit.target);
    let lab_draw_labels = if options.synthetic {
        lab_app::synthetic_preset(&options)
            .map(|preset| preset.mesh_labels())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let app = App {
        snapshots,
        canonical,
        startup_patches,
        scene_frame,
        mode,
        ui,
        pointer: menu::Pointer::default(),
        menu_shift: false,
        adapter: None,
        scene,
        camera,
        runtime,
        runtime_engine,
        animation,
        car,
        clock_backend,
        options,
        window: None,
        swapchain: None,
        renderer: None,
        lab,
        native_lab: None,
        last_lab_redraw: std::time::Instant::now(),
        lab_camera_home,
        lab_bookmark: None,
        lab_pivot,
        lab_draw_labels,
        lab_preview_seconds: 0.,
        lab_turntable_degrees: 0.,
        lab_delta_seconds: 0.,
        lab_pointer: None,
        lab_drag: None,
        config: None,
        keys: driving_view::KeyboardInput::default(),
        steering_preview_active: false,
        driving_clock: driving_view::FixedClock::default(),
        driving_controls: driving_view::Controls::default(),
        walk_player: None,
        walk_ground: lhr_engine::mission_play::MeshGroundSpace::default(),
        roads: None,
        dabing: lhr_engine::dabing::DabingOwner::new(),
        dabing_audio: lhr_engine::mission_play::SilentDabingAudio,
        dabing_faces: lhr_engine::mission_play::FaceWeightLog::default(),
        cutscene: lhr_engine::mission_play::CutscenePlayback::idle(),
        cutscene_show: lhr_engine::cutscene_owner::CutsceneShowStart::default(),
        recorder: lhr_engine::cutscene_owner::CutsceneOwner::constructed(
            lhr_engine::cutscene_owner::CutsceneConstructorSeed {
                outer_allocator_byte: 0,
                manager_address_high_byte: 0,
            },
        ),
        last_taxi_pos: [0.0; 3],
        mise01: lhr_engine::mission_play::Mise01Progress::fresh(),
        driving_taxi: false,
        taxi_odometer_m: 0.0,
        last_drive_speed: 0.0,
        car_draws,
        world_bucket,
        audio_capture,
        audio_output,
        count: 0,
        error: None,
    };
    let mut shell = MainShellApp::new(
        app,
        cached_installation,
        menu_freeride_rect,
        menu_loadgame_rect,
        menu_options_rect,
        menu_credits_rect,
        menu_profile_rect,
        menu_hud_assets,
    );
    let event_result = event_loop
        .run_app(&mut shell)
        .map_err(|_| "Window event loop failed");
    shell.teardown_live_gameplay_for_exit();
    clear_cached_installation();
    let mut app = shell.app;
    if let Some(renderer) = &app.renderer {
        renderer.device.poll(wgpu::Maintain::Wait);
    }
    if let Some(output) = &app.audio_output {
        println!("Driving native audio output status: {:?}", output.status());
    }
    app.audio_output = None;
    let cleanup = close_car(&mut app.car);
    let scene_cleanup = app.canonical.as_mut().map_or(Ok(()), |owner| owner.close());
    app.animation = None;
    let material_cleanup = app.runtime.close_owned_material_draws();
    let audio_result = match app.audio_capture.take() {
        Some(capture) => {
            println!(
                "Driving audio capture: {} actual mixed stereo frames at 48000 Hz",
                capture.frames()
            );
            capture.finish().map_err(|e| e.to_string())
        }
        None => Ok(()),
    };
    event_result?;
    cleanup?;
    scene_cleanup?;
    material_cleanup?;
    audio_result?;
    if let Some(error) = app.error {
        return Err(error);
    }
    // Failed transitions can retain a distinct Scene in the cleanup registry.
    // Do not unload startup source data while any such owner remains retained.
    if !lhr_engine::scene_render::cleanup_failure_slots().is_empty() {
        return Err("Canonical Scene source cleanup remains interrupted".into());
    }
    app.startup_patches
        .unload_after_sources()
        .map_err(|e| format!("Startup patch cleanup: {e:?}"))?;
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

#[cfg(test)]
mod mission_probe_option_tests {
    use super::*;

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

#[cfg(test)]
mod menu_live_gameplay_state_machine_tests {
    use super::*;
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

        let mut open = false;
        let mut idx = 0usize;
        let mut options = lhr_engine::game_options::GameOptions::default();

        // Ignored while closed unless KeyO / Digit6.
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::KeyA),
            OptionsMenuKeyOutcome::Ignored
        );
        assert!(!open);

        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::KeyO),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(open);
        assert_eq!(idx, 0);

        // ArrowRight increments music_volume (0.75 -> 0.85), ArrowLeft decrements back.
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::ArrowRight),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!((options.music_volume - 0.85).abs() < 1e-6);
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::ArrowLeft),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!((options.music_volume - 0.75).abs() < 1e-6);

        // ArrowDown twice selects row 2 (speedometer_mph), Enter toggles KM/H -> MPH without closing.
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::ArrowDown),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::ArrowDown),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(idx, 2);
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::Enter),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(open);
        assert!(options.speedometer_mph);

        let overlay = build_options_menu_overlay(&options, idx);
        assert_eq!(overlay.title, "NASTAVENÍ");
        assert_eq!(overlay.items.len(), options.menu_items().len());
        assert_eq!(overlay.items.len(), 18);
        assert_eq!(overlay.selected_index, 2);
        assert_eq!(overlay.items[2], "Jednotky rychlosti: MPH");
        assert_eq!(overlay.items[17], "Zpět");

        // Toggle row 11 (sun_shadows) and row 12 (planar_reflections) via KeyD / Enter.
        idx = 11;
        let shadows_before = options.sun_shadows;
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::KeyD),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(options.sun_shadows, !shadows_before);
        assert!(open);
        idx = 12;
        let refl_before = options.planar_reflections;
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::Enter),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(options.planar_reflections, !refl_before);
        assert!(open);

        // Adjust rows 13..=16 (display_mode, resolution_preset, vsync, key_bindings).
        idx = 13;
        let mode_before = options.display_mode;
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::ArrowRight),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_ne!(options.display_mode, mode_before);
        idx = 14;
        let res_before = options.resolution_preset;
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::ArrowRight),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_ne!(options.resolution_preset, res_before);
        idx = 15;
        let vsync_before = options.vsync;
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::Enter),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(options.vsync, !vsync_before);
        idx = 16;
        let preset_before = options.key_bindings.preset_label();
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::ArrowRight),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_ne!(options.key_bindings.preset_label(), preset_before);

        // Wrap ArrowUp from 0 -> 17 ("Zpět"), then Enter closes modal.
        idx = 0;
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::ArrowUp),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(idx, 17);
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::Enter),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!open);

        // Reopen with Digit6 and close with Escape.
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::Digit6),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(open);
        assert_eq!(
            handle_options_menu_key(&mut open, &mut idx, &mut options, KeyCode::Escape),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!open);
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
