//! Command-line argument parsing and validation for `lhr-engine`.

use crate::{freeride_window, lab_scene, live_gameplay_host, menu, mission_load_probe};
use std::path::PathBuf;

#[derive(Clone)]
pub(crate) struct Options {
    pub(crate) freeride_start_probe: bool,
    pub(crate) freeride_selection: Option<lhr_engine::game_loadsave_lifecycle::FreerideState>,
    pub(crate) probe_window_layout: Option<menu::MenuComponentCreateContext>,
    pub(crate) mission_load_probe: bool,
    pub(crate) probe_model_directories: Vec<String>,
    pub(crate) probe_render_capture: Option<PathBuf>,
    pub(crate) probe_post_init_capture: Option<PathBuf>,
    pub(crate) play_mission: bool,
    pub(crate) play_intro_logos: bool,
    pub(crate) play_video: Option<String>,
    pub(crate) play_video_capture: Option<PathBuf>,
    pub(crate) gameplay_capture: Option<PathBuf>,
    pub(crate) gameplay_audio_out: Option<PathBuf>,
    pub(crate) gameplay_script: live_gameplay_host::ScriptedAction,
    pub(crate) gameplay_ticks: u32,
    pub(crate) gameplay_sequence_dir: Option<PathBuf>,
    pub(crate) gameplay_sequence_stride: u32,
    /// Diagnostic: the probe's Open device refuses this loading-screen
    /// Present (0-based), to exercise the stop and its disposal.
    pub(crate) probe_refuse_loading_present: Option<usize>,
    pub(crate) root: Option<PathBuf>,
    pub(crate) model: Option<String>,
    pub(crate) animation: Option<String>,
    pub(crate) animation_steps: Option<u32>,
    pub(crate) sample_animation_ms: Option<u32>,
    pub(crate) skeletal_animation: bool,
    pub(crate) capture: Option<PathBuf>,
    pub(crate) headless: bool,
    pub(crate) frames: u32,
    pub(crate) linear: bool,
    pub(crate) textures: String,
    pub(crate) synthetic: bool,
    pub(crate) lab: bool,
    pub(crate) lab_scene: Option<lab_scene::SyntheticPreset>,
    pub(crate) lab_preset: Option<PathBuf>,
    pub(crate) mission: Option<String>,
    pub(crate) car_inspection: bool,
    pub(crate) car_driving: bool,
    pub(crate) audio_capture: Option<PathBuf>,
    pub(crate) steer: Option<f32>,
    pub(crate) steer_steps: u32,
}
pub(crate) fn options() -> Result<Options, String> {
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
pub(crate) fn parse_options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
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
        linear: true,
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
            "--nearest" => result.linear = false,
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
                "[--car-driving | --car-inspection [--steer VALUE [--steer-steps N]]] [--textures RELATIVE_DIRECTORY] [--headless --capture PNG [--animation-steps N]] [--frames N] [--linear | --nearest]. ",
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
                "Texture sampling defaults to bilinear filtering (pass --nearest for nearest-neighbor; --linear is accepted for compatibility)."
            ).into()),
            _ => return Err("Unknown command option".into()),
        }
    }
    if result.play_video.is_some() {
        for option in &provided_options {
            if !matches!(
                option.as_str(),
                "--play-video" | "--play-video-capture" | "--root" | "--linear" | "--nearest"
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
                "--play-mission"
                    | "--root"
                    | "--mission"
                    | "--freeride-selection"
                    | "--linear"
                    | "--nearest"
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
                    | "--nearest"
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
