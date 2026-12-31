//! Interactive gameplay and scripted capture share MissionLoadSession,
//! its fixed 16 ms ticks, audio bridge, streamed world, HUD and disposal.
//! The window handles keyboard and mouse input, script menus, scene
//! changes and retries. F12 captures the current frame with its HUD.
#![forbid(unsafe_code)]

#[cfg(test)]
#[path = "live_gameplay_host/campaign_tests.rs"]
mod campaign_tests;
#[path = "live_gameplay_host/carcyclopedia_host.rs"]
mod carcyclopedia_host;
#[path = "live_gameplay_host/first_mission_capture.rs"]
mod first_mission_capture;
#[path = "live_gameplay_host/fmv_host.rs"]
mod fmv_host;
#[path = "live_gameplay_host/gpu_sync.rs"]
mod gpu_sync;
#[path = "live_gameplay_host/key_dispatch.rs"]
mod key_dispatch;
#[path = "live_gameplay_host/playback.rs"]
mod playback;
#[path = "live_gameplay_host/race_capture.rs"]
mod race_capture;
#[path = "live_gameplay_host/script_menu.rs"]
mod script_menu;
#[path = "live_gameplay_host/scripted_capture.rs"]
mod scripted_capture;
#[path = "session_visual_environment.rs"]
pub(crate) mod session_visual_environment;
#[path = "live_gameplay_host/shared_bridge.rs"]
pub mod shared_bridge;
#[cfg(test)]
#[path = "live_gameplay_host/inline_tests.rs"]
mod tests;
#[cfg(all(test, target_os = "windows"))]
#[path = "live_gameplay_host/window_tests.rs"]
mod window_tests;

pub use carcyclopedia_host::{CarcyclopediaHostState, CarcyclopediaKeyOutcome};
pub(crate) use fmv_host::{
    advance_fmv_clock_ms, blit_video_frame_letterboxed_into, clear_fmv_canvas_opaque_black,
    fmv_frame_interval, resolve_mission_fmv_video, FmvOpenOutcome, FmvSkipInput, InWindowFmvPhase,
    InWindowFmvPlayer, InWindowFmvStateMachine,
};
#[cfg(test)]
use fmv_host::{
    fmv_video_candidates_for_mission, QueuedFmvEntry, FMV_MISSING_FFMPEG_TOAST,
    MAX_FMV_STEP_DELTA_MS,
};
use gpu_sync::SceneGpuSync;
#[cfg(test)]
use gpu_sync::{
    evict_stale_resident_entries, hud_overlay_slot_action, mesh_lighting_fingerprint,
    mesh_normals_fingerprint, mesh_replacement_ranges, mesh_vertices_fingerprint,
    HudOverlaySlotAction, ResidentPoolEntry, RESIDENT_POOL_EVICT_AFTER_FRAMES,
    RESIDENT_POOL_MAX_ENTRIES,
};
use key_dispatch::{
    apply_renderer_graphics_options, resolve_planar_reflection_config, SaveSlotPickerMode,
};
#[cfg(test)]
use key_dispatch::{
    check_city_service_access, failure_key, handle_full_map_key, handle_next_chapter_enter_key,
    handle_options_menu_key, handle_pause_menu_key, resolve_city_service_hotkey, CityServiceKind,
    OptionsMenuKeyResult, PauseMenuCommand, PAUSE_MENU_ITEM_COUNT,
};
pub use key_dispatch::{InteractiveExitReason, PauseMenuAction};
#[cfg(test)]
use scripted_capture::build_cutscene_hud_telemetry;
pub use scripted_capture::{
    apply_saved_profile_to_session, default_freeride_selection, run_scripted_gameplay_capture,
    ScriptedAction, ScriptedCaptureConfig,
};
use scripted_capture::{
    build_cutscene_hud_telemetry_with_host, build_live_hud_telemetry,
    build_save_profile_from_session, ensure_parent_dir,
};
pub(crate) use shared_bridge::{apply_window_display_options, present_mode_for_vsync};
pub use shared_bridge::{BridgedWindowEventOutcome, LiveControllerEventBridge, WindowDisplaySync};

use self::session_visual_environment::{
    apply_session_visual_environment, apply_session_visual_environment_with_draw_distance,
};
use crate::loading_surface::LoadingSwapchain;
use lhr_engine::binary_savegame::profile::ProfileProgress;
#[cfg(test)]
use lhr_engine::car_inspection::StaticMeshKey;
#[cfg(test)]
use lhr_engine::city_services::{SALIERI_GARAGE_ANCHOR, YELLOW_PETE_ANCHOR};
#[cfg(test)]
use lhr_engine::load_save_ui::{ProfileFileHead, PROFILE_MAGIC, PROFILE_VERSION};
use lhr_engine::save_profile::GameSaveProfile;
#[cfg(test)]
use lhr_engine::save_profile::SAVE_PROFILE_VERSION;
#[cfg(test)]
use lhr_engine::session_hud_overlay::LiveHudTelemetry;
#[cfg(test)]
use lhr_engine::session_hud_overlay::{
    telemetry_from_session_with_text, CarcyclopediaHudCard, ChampionshipHudOverlay, CreditsOverlay,
    SceneSelectorOverlay,
};
use lhr_engine::{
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
    mafia_hud_assets::MafiaHudAssets,
    menu_gpu_widgets::{
        build_carcyclopedia_gpu_batch, build_load_game_gpu_batch, build_pause_menu_gpu_batch,
        MenuCarcyclopediaView, MenuLoadGameView, MenuPauseView, RetailMenuCatalog,
    },
    mise01_mission::Mise01Phase,
    mission_load_session::is_freeride_mission,
    mission_load_session::{
        FreerideAttempt, FreeridePresentation, FreerideRequest, FreerideResult, FreerideRunError,
        FreerideStep, GameTickReport, GameplayInputState, MissionDestination, MissionLoadSession,
        MissionOwnedCounts, MissionTransition,
    },
    mission_new_game_order::{NewMissionAttempt, NewMissionRequest, NewMissionResult},
    model_loading::{ModelArena, ModelError},
    native_precision::Pc24PrecisionState,
    runtime_audio::DeviceAudioOutput,
    save_profile::{self, ACTIVE_PROFILE_FILE},
    scene_ownership::SceneKey,
    scene_projection::SceneRenderBackend,
    scene_render::SceneSnapshotSequence,
    session_cutscene_host::CutsceneCameraPose as HostCutsceneCameraPose,
    session_hud_overlay::{
        build_gpu_hud_sprite_batch, encode_rgba8_to_png_bytes, hud_uses_cpu_fallback,
        load_localized_text_db, GpuHudAtlasCache, HudTextLookup, PauseMenuOverlay,
    },
    session_input::KeyboardMouseInput,
    session_vehicle_audio_bridge::{
        mafia_music, release_gameplay_audio_bridge, sync_gameplay_audio, FootstepSurface,
        GameplayAudioBridge, SpatialAudioSources,
    },
    session_world_fx,
};
#[cfg(test)]
use lhr_render::{Mesh, MeshLighting, RenderMaterial, ResidentMeshId, Vertex};
use lhr_render::{Renderer, Scene, ShadowMapConfig};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::KeyCode,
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

/// Returns `true` for night missions (delegating to
/// [`session_visual_environment::is_night_mission`]) that should render the
/// illuminated night speedometer (`2intnoc.tga`).
pub fn is_night_mission(mission: &str) -> bool {
    self::session_visual_environment::is_night_mission(mission)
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

#[cfg(test)]
fn accumulate_mesh_bounds(mesh: &Mesh, min: &mut glam::Vec3, max: &mut glam::Vec3) {
    for vertex in &mesh.vertices {
        let p = glam::Vec3::from_array(vertex.position);
        if p.is_finite() {
            *min = min.min(p);
            *max = max.max(p);
        }
    }
}

#[cfg(test)]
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

fn pose_eye_is_near_bounds_gpu(
    pose: &SceneCameraPose,
    bounds: Option<(glam::Vec3, glam::Vec3)>,
) -> bool {
    let Some((min_gpu, max_gpu)) = bounds else {
        return true;
    };
    let extent = (max_gpu - min_gpu).max(glam::Vec3::splat(2.0));
    let margin = extent * 0.5;
    let eye_gpu = glam::Vec3::new(pose.eye_pc[0], pose.eye_pc[1], -pose.eye_pc[2]);
    eye_gpu.cmpge(min_gpu - margin).all() && eye_gpu.cmple(max_gpu + margin).all()
}

#[cfg(test)]
fn pose_eye_is_near_room_bounds(
    pose: &SceneCameraPose,
    meshes: &[Mesh],
    main_draws: &[usize],
) -> bool {
    pose_eye_is_near_bounds_gpu(pose, static_mesh_bounds_gpu(meshes, main_draws))
}

fn compute_interior_room_camera_from_bounds(
    bounds: Option<(glam::Vec3, glam::Vec3)>,
) -> Option<SceneCameraPose> {
    let (min_gpu, max_gpu) = bounds?;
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

/// Compute a clean interior camera pose strictly inside the room's static-mesh
/// bounding box, looking toward the desk/room center (never floating outside at
/// `[10.0, 5.0, 10.0]`).
#[cfg(test)]
fn compute_interior_room_camera(meshes: &[Mesh], main_draws: &[usize]) -> Option<SceneCameraPose> {
    compute_interior_room_camera_from_bounds(static_mesh_bounds_gpu(meshes, main_draws))
}

fn apply_scene_camera_to_passes(
    pose: &SceneCameraPose,
    viewport: [u32; 2],
    backdrop: &mut lhr_render::SceneRenderPass,
    main: &mut lhr_render::SceneRenderPass,
    near: &mut lhr_render::SceneRenderPass,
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
        main.view_projection = vp;
        near.view_projection = vp;
    }
    let backdrop_view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, fwd_gpu, up_gpu);
    let backdrop_vp = proj * backdrop_view;
    if backdrop_vp.is_finite() {
        backdrop.view_projection = backdrop_vp;
    }
}

fn apply_scene_camera_to_resident_snapshot(
    pose: &SceneCameraPose,
    viewport: [u32; 2],
    snapshot: &mut lhr_engine::car_inspection::ResidentSceneSnapshot,
) {
    apply_scene_camera_to_passes(
        pose,
        viewport,
        &mut snapshot.backdrop,
        &mut snapshot.main,
        &mut snapshot.near,
    );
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

fn resolve_scene_camera_for_resident_snapshot(
    boot_camera: Option<&SceneCameraPose>,
    session: &MissionLoadSession,
    snapshot: &mut lhr_engine::car_inspection::ResidentSceneSnapshot,
    viewport: [u32; 2],
    summary: &mut TickSummary,
) {
    let cutscene_host = &session.gameplay_tick_state().cutscene_host;
    if let Some(pose) = cutscene_host.active_camera_pose {
        let mut scene_pose = scene_camera_from_cutscene_pose("cutscene_rep_camera", pose);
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
        apply_scene_camera_to_resident_snapshot(&scene_pose, viewport, snapshot);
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
        apply_scene_camera_to_resident_snapshot(&scene_pose, viewport, snapshot);
        summary.camera_pos = scene_pose.eye_pc;
        summary.camera_target = [
            scene_pose.eye_pc[0] + scene_pose.forward_pc[0] * 10.0,
            scene_pose.eye_pc[1] + scene_pose.forward_pc[1] * 10.0,
            scene_pose.eye_pc[2] + scene_pose.forward_pc[2] * 10.0,
        ];
        return;
    }

    let bounds = snapshot.world_bounds_gpu.and_then(|(min_arr, max_arr)| {
        let min = glam::Vec3::from_array(min_arr);
        let max = glam::Vec3::from_array(max_arr);
        (min.is_finite() && max.is_finite() && min.cmple(max).all()).then_some((min, max))
    });
    let chosen = boot_camera
        .filter(|pose| pose_eye_is_near_bounds_gpu(pose, bounds))
        .cloned()
        .or_else(|| compute_interior_room_camera_from_bounds(bounds))
        .or_else(|| boot_camera.cloned());

    if let Some(pose) = chosen {
        apply_scene_camera_to_resident_snapshot(&pose, viewport, snapshot);
        summary.camera_pos = pose.eye_pc;
        summary.camera_target = [
            pose.eye_pc[0] + pose.forward_pc[0] * 10.0,
            pose.eye_pc[1] + pose.forward_pc[1] * 10.0,
            pose.eye_pc[2] + pose.forward_pc[2] * 10.0,
        ];
    }
}

fn capture_resident_scene_frame_with_overlay_png(
    renderer: &Renderer,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    frame: &lhr_render::ResidentSceneFrame,
    design: [f32; 2],
    path: &Path,
) -> Result<(), String> {
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err("Capture size outside supported range".into());
    }
    let texture = renderer.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Resident overlay screenshot target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let row = (width * 4 + 255) & !255;
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Resident overlay screenshot readback"),
        size: u64::from(row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let view = texture.create_view(&Default::default());
    let mut encoder =
        renderer.render_resident_scene_frame_with_overlay(&view, width, height, frame, design)?;
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        texture.size(),
    );
    renderer.queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    renderer.device.poll(wgpu::Maintain::Wait);
    rx.recv()
        .map_err(|_| "Capture readback disconnected")?
        .map_err(|_| "Capture readback failed")?;
    let mapped = slice.get_mapped_range();
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for bytes in mapped.chunks_exact(row as usize) {
        rgba.extend_from_slice(&bytes[..width as usize * 4]);
    }
    drop(mapped);
    buffer.unmap();
    if matches!(
        format,
        wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
    ) {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    let png_bytes = encode_rgba8_to_png_bytes(width, height, &rgba)?;
    std::fs::write(path, png_bytes).map_err(|error| format!("Cannot write capture output: {error}"))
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
            linear_filtering: true,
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
        KeyCode::NumpadAdd => Some("NumpadAdd"),
        KeyCode::NumpadSubtract => Some("NumpadSubtract"),
        KeyCode::NumpadMultiply => Some("NumpadMultiply"),
        KeyCode::NumpadDivide => Some("NumpadDivide"),
        KeyCode::NumpadDecimal => Some("NumpadDecimal"),
        KeyCode::CapsLock => Some("CapsLock"),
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

/// Tracks held movement/orbit/crouch keys, mouse-look camera deltas, and single-tick
/// edge-triggered actions (`Space` jump, `E` enter/exit car, `C` cycle camera, `L` headlights,
/// `F4` mouse-look lock, `F5` speed limiter, `1`..`6`/`Q`/`F`/LMB/`R`/`G`
/// weapons, throwables, medkit & retry, `F12` screenshot) for the interactive DX12 window loop.
#[derive(Clone, Debug, Default)]
pub struct InteractiveInputTracker {
    held: HashSet<KeyCode>,
    held_mouse_buttons: HashSet<MouseButton>,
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

    fn trigger_edge_actions_for_token(&mut self, bindings: &KeyBindings, token: &str) -> bool {
        let mut matched_bindable = false;
        if bindings.matches_token(BindableAction::MoveForward, token)
            || bindings.matches_token(BindableAction::MoveBackward, token)
            || bindings.matches_token(BindableAction::MoveLeft, token)
            || bindings.matches_token(BindableAction::MoveRight, token)
            || bindings.matches_token(BindableAction::Aim, token)
            || bindings.matches_token(BindableAction::Crouch, token)
            || bindings.matches_token(BindableAction::MeleeBlock, token)
            || bindings.matches_token(BindableAction::Garage, token)
            || bindings.matches_token(BindableAction::Gunshop, token)
        {
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::Fire, token) {
            self.pending_fire_weapon = true;
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::HandbrakeJump, token) {
            self.pending_jump = true;
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::Interact, token) {
            self.pending_enter_exit_car = true;
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::Reload, token) {
            self.pending_reload = true;
            self.pending_retry = true;
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::SniperScope, token) {
            self.pending_toggle_sniper_scope = true;
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::PoliceSiren, token) {
            self.pending_siren_toggle = true;
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::RadioNext, token) {
            self.pending_radio_delta = 1;
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::RadioPrev, token) {
            self.pending_radio_delta = -1;
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::ShiftUp, token) {
            self.pending_manual_shift_delta = self
                .pending_manual_shift_delta
                .saturating_add(1)
                .clamp(-1, 1);
            matched_bindable = true;
        }
        if bindings.matches_token(BindableAction::ShiftDown, token) {
            self.pending_manual_shift_delta = self
                .pending_manual_shift_delta
                .saturating_sub(1)
                .clamp(-1, 1);
            matched_bindable = true;
        }
        matched_bindable
    }

    fn sync_aim_hold_state(&mut self, bindings: &KeyBindings) {
        let aim_now = self.is_action_held(bindings, BindableAction::Aim);
        if self.right_mouse_held && !aim_now {
            self.last_cursor_pos = None;
        }
        self.right_mouse_held = aim_now;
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
            self.sync_aim_hold_state(bindings);
            return false;
        }
        if is_synthetic {
            return false;
        }
        self.held.insert(code);
        self.sync_aim_hold_state(bindings);
        if !repeat {
            let mut matched_bindable = key_code_to_token(code)
                .is_some_and(|token| self.trigger_edge_actions_for_token(bindings, token));
            let shift_up_is_default = bindings.matches_token(
                BindableAction::ShiftUp,
                BindableAction::ShiftUp.default_key(),
            );
            let shift_down_is_default = bindings.matches_token(
                BindableAction::ShiftDown,
                BindableAction::ShiftDown.default_key(),
            );
            if shift_up_is_default
                && code == KeyCode::PageUp
                && !matches_key_binding(bindings, BindableAction::ShiftDown, code)
            {
                self.pending_manual_shift_delta = self
                    .pending_manual_shift_delta
                    .saturating_add(1)
                    .clamp(-1, 1);
                matched_bindable = true;
            }
            if shift_down_is_default
                && code == KeyCode::PageDown
                && !matches_key_binding(bindings, BindableAction::ShiftUp, code)
            {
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
                let fire_is_default = bindings
                    .matches_token(BindableAction::Fire, BindableAction::Fire.default_key());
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
                    KeyCode::KeyF if fire_is_default => self.pending_fire_weapon = true,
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
            || self.held_mouse_buttons.iter().any(|&button| {
                shared_bridge::mouse_button_to_token(button)
                    .is_some_and(|token| bindings.matches_token(action, token))
            })
    }

    /// Process a mouse button event using classic default key bindings.
    #[cfg(test)]
    pub fn on_mouse_button(&mut self, button: MouseButton, state: ElementState) {
        self.on_mouse_button_with_bindings(button, state, &KeyBindings::default());
    }

    /// Process a mouse button event honoring remappable `bindings` across
    /// `Fire`, `Aim`, and any other held or edge-triggered [`BindableAction`].
    pub fn on_mouse_button_with_bindings(
        &mut self,
        button: MouseButton,
        state: ElementState,
        bindings: &KeyBindings,
    ) {
        let pressed = state == ElementState::Pressed;
        if pressed {
            self.held_mouse_buttons.insert(button);
        } else {
            self.held_mouse_buttons.remove(&button);
        }
        self.sync_aim_hold_state(bindings);
        if !pressed {
            return;
        }
        let Some(token) = shared_bridge::mouse_button_to_token(button) else {
            return;
        };
        let _ = self.trigger_edge_actions_for_token(bindings, token);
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

    /// Explicitly enable or disable continuous mouse-look (equivalent to `F4` lock).
    /// Resets `last_cursor_pos` on transitions so cursor re-entry never jumps.
    pub fn set_mouse_look_locked(&mut self, locked: bool) {
        if self.mouse_look_locked != locked {
            self.mouse_look_locked = locked;
            self.last_cursor_pos = None;
        }
    }

    /// Returns `true` when continuous mouse-look (without holding RMB) is active.
    #[must_use]
    pub const fn is_mouse_look_locked(&self) -> bool {
        self.mouse_look_locked
    }

    /// Consume a pending city radio cycle delta (`+1` for `N`, `-1` for `B`, `0` if none).
    pub fn take_radio_delta(&mut self) -> i8 {
        std::mem::take(&mut self.pending_radio_delta)
    }

    /// Process absolute cursor coordinates `(x, y)` from `WindowEvent::CursorMoved`.
    /// When `enabled` and either `Aim` is held or `F4` mouse-look lock is active,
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
    /// When `enabled` and either `Aim` is held or `F4` mouse-look lock is active,
    /// accumulates finite clamped yaw/pitch deltas.
    pub fn on_raw_mouse_motion(&mut self, dx: f64, dy: f64, enabled: bool) {
        if enabled && (self.right_mouse_held || self.mouse_look_locked) {
            self.accumulate_mouse_delta(dx, dy);
        }
    }

    /// Clear all held keys, held mouse buttons, unconsumed edge triggers, and
    /// mouse-look drag state on focus loss so no movement, camera drag, or
    /// vehicle action stays latched across window switches.
    pub fn on_focus_lost(&mut self) {
        self.held.clear();
        self.held_mouse_buttons.clear();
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
    /// `manual_transmission`, and remappable `key_bindings`).
    pub fn take_tick_input_with_options(&mut self, options: &GameOptions) -> GameplayInputState {
        let bindings = &options.key_bindings;
        let forward = f32::from(u8::from(
            self.is_action_held(bindings, BindableAction::MoveForward),
        ));
        let backward = f32::from(u8::from(
            self.is_action_held(bindings, BindableAction::MoveBackward),
        ));
        let left = f32::from(u8::from(
            self.is_action_held(bindings, BindableAction::MoveLeft),
        ));
        let right = f32::from(u8::from(
            self.is_action_held(bindings, BindableAction::MoveRight),
        ));
        let arrows_bound_to_movement = [
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
        ]
        .into_iter()
        .any(|code| {
            matches_key_binding(bindings, BindableAction::MoveForward, code)
                || matches_key_binding(bindings, BindableAction::MoveBackward, code)
                || matches_key_binding(bindings, BindableAction::MoveLeft, code)
                || matches_key_binding(bindings, BindableAction::MoveRight, code)
        });
        let (yaw_dir, pitch_dir) = if arrows_bound_to_movement {
            let wasd_bound_to_movement =
                [KeyCode::KeyW, KeyCode::KeyS, KeyCode::KeyA, KeyCode::KeyD]
                    .into_iter()
                    .any(|code| {
                        matches_key_binding(bindings, BindableAction::MoveForward, code)
                            || matches_key_binding(bindings, BindableAction::MoveBackward, code)
                            || matches_key_binding(bindings, BindableAction::MoveLeft, code)
                            || matches_key_binding(bindings, BindableAction::MoveRight, code)
                    });
            if wasd_bound_to_movement {
                (0.0, 0.0)
            } else {
                (
                    f32::from(u8::from(self.held.contains(&KeyCode::KeyD)))
                        - f32::from(u8::from(self.held.contains(&KeyCode::KeyA))),
                    f32::from(u8::from(self.held.contains(&KeyCode::KeyW)))
                        - f32::from(u8::from(self.held.contains(&KeyCode::KeyS))),
                )
            }
        } else {
            (
                f32::from(u8::from(self.held.contains(&KeyCode::ArrowRight)))
                    - f32::from(u8::from(self.held.contains(&KeyCode::ArrowLeft))),
                f32::from(u8::from(self.held.contains(&KeyCode::ArrowUp)))
                    - f32::from(u8::from(self.held.contains(&KeyCode::ArrowDown))),
            )
        };
        let is_code_bound = |code: KeyCode| {
            BindableAction::ALL
                .iter()
                .any(|&action| matches_key_binding(bindings, action, code))
        };
        let sprint_or_handbrake = (self.held.contains(&KeyCode::ShiftLeft)
            && !is_code_bound(KeyCode::ShiftLeft))
            || (self.held.contains(&KeyCode::ShiftRight) && !is_code_bound(KeyCode::ShiftRight));
        let handbrake = self.is_action_held(bindings, BindableAction::HandbrakeJump);
        let crouch_is_default =
            bindings.matches_token(BindableAction::Crouch, BindableAction::Crouch.default_key());
        let crouch = self.is_action_held(bindings, BindableAction::Crouch)
            || (crouch_is_default
                && self.held.contains(&KeyCode::ControlRight)
                && !is_code_bound(KeyCode::ControlRight));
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
        let fire_is_default =
            bindings.matches_token(BindableAction::Fire, BindableAction::Fire.default_key());
        let fire_held = self.is_action_held(bindings, BindableAction::Fire)
            || (fire_is_default
                && self.held.contains(&KeyCode::KeyF)
                && !is_code_bound(KeyCode::KeyF));
        let aim_held = self.is_action_held(bindings, BindableAction::Aim);
        let reload_weapon = std::mem::take(&mut self.pending_reload);
        let use_medkit_pressed = std::mem::take(&mut self.pending_use_medkit);
        let retry_game_over = std::mem::take(&mut self.pending_retry);
        let manual_shift_delta = std::mem::take(&mut self.pending_manual_shift_delta).clamp(-1, 1);
        let siren_toggle_pressed = std::mem::take(&mut self.pending_siren_toggle);
        let turn_signal_delta = std::mem::take(&mut self.pending_turn_signal_delta).clamp(-1, 1);
        let melee_block_held = self.is_action_held(bindings, BindableAction::MeleeBlock)
            || self.is_action_held(bindings, BindableAction::Aim);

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
            horn_pressed: self.horn_pressed() && !is_code_bound(KeyCode::KeyH),
            enter_exit_car_pressed,
            camera_cycle_pressed,
            toggle_headlights,
            toggle_speed_limiter,
            select_weapon_slot,
            cycle_weapon_delta,
            toggle_holster,
            toggle_sniper_scope_pressed,
            fire_weapon,
            fire_held,
            aim_held,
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
    pub brake_input: f32,
    pub handbrake: bool,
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
            brake_input: report.audio_input.brake_input,
            handbrake: report.audio_input.handbrake,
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
    let is_freeride = is_freeride_mission(mission);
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
        let start_result = session.start_freeride_mission_presented(
            mission,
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
    gpu_hud_atlas: GpuHudAtlasCache,
    retail_menus: RetailMenuCatalog,
    audio: playback::Playback,
    attached_sounds: usize,
    carcyclopedia: Option<CarcyclopediaHostState>,
}

/// Returns `true` for interactive playable missions where Mafia 1 default
/// continuous mouse-look and cursor capture should engage automatically
/// (excludes `00menu`, cutscenes/FMVs, and `autosalon` Carcyclopedia).
#[must_use]
pub fn mission_uses_default_mouse_look(mission: &str) -> bool {
    !is_menu_or_cutscene_mission(mission) && !is_carcyclopedia_mission(mission)
}

/// Snapshot of modal, focus, and session flags governing whether the live
/// gameplay window should confine and hide the OS cursor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CursorCaptureInputs {
    pub window_focused: bool,
    pub mouse_look_locked: bool,
    pub mission_allows_mouse_look: bool,
    pub carcyclopedia_active: bool,
    pub use_scene_camera: bool,
    pub fmv_active: bool,
    pub pause_menu_open: bool,
    pub save_slot_picker_open: bool,
    pub options_menu_open: bool,
    pub full_map_open: bool,
    pub garage_modal_open: bool,
    pub gunshop_modal_open: bool,
    pub championship_modal_open: bool,
    pub script_menu_open: bool,
    pub game_over: bool,
    pub campaign_failed: bool,
    pub campaign_finished: bool,
}

/// Pure predicate deciding whether the interactive gameplay window should grab
/// (`CursorGrabMode::Confined`) and hide the cursor for continuous mouse-look.
#[must_use]
pub const fn should_capture_cursor_for(state: &CursorCaptureInputs) -> bool {
    state.window_focused
        && state.mouse_look_locked
        && state.mission_allows_mouse_look
        && !state.carcyclopedia_active
        && !state.use_scene_camera
        && !state.fmv_active
        && !state.pause_menu_open
        && !state.save_slot_picker_open
        && !state.options_menu_open
        && !state.full_map_open
        && !state.garage_modal_open
        && !state.gunshop_modal_open
        && !state.championship_modal_open
        && !state.script_menu_open
        && !state.game_over
        && !state.campaign_failed
        && !state.campaign_finished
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
    gpu_hud_atlas: GpuHudAtlasCache,
    retail_menus: RetailMenuCatalog,
    audio: playback::Playback,
    audio_output: Option<DeviceAudioOutput>,
    sequence: SceneSnapshotSequence,
    input: InteractiveInputTracker,
    gamepad: crate::host_gamepad::HostGamepad,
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
    window_focused: bool,
    cursor_captured: bool,
    options_state: shared_bridge::OptionsModalState,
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
        let gpu_hud_atlas = GpuHudAtlasCache::from_assets(hud_assets.as_ref());
        let retail_menus = RetailMenuCatalog::load_with_assets(&installation, hud_assets.as_ref());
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
            gpu_hud_atlas,
            retail_menus,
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
        let (eff_music, eff_sfx) = options.effective_volume_levels();
        bundle.audio.bridge.set_volume_levels(eff_music, eff_sfx);
        {
            let tick_state = bundle.session.gameplay_tick_state_mut();
            tick_state
                .audio_bridge
                .set_volume_levels(eff_music, eff_sfx);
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
                        || is_freeride_mission(&config.mission),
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
                InWindowFmvPlayer::try_open_typed(&config.root, entry, gpu.clone(), format, linear)
            }) {
                if let Some(output) = audio_output.as_mut() {
                    let _ = output.clear_queue();
                }
            } else if let Some(toast) = fmv.take_status_toast() {
                bundle
                    .session
                    .gameplay_tick_state_mut()
                    .combat
                    .set_toast(toast, 3500);
            }
        }
        let mut input = InteractiveInputTracker::default();
        if mission_uses_default_mouse_look(&config.mission) {
            input.set_mouse_look_locked(true);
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
            gpu_hud_atlas: bundle.gpu_hud_atlas,
            retail_menus: bundle.retail_menus,
            audio: bundle.audio,
            audio_output,
            sequence: bundle.sequence,
            input,
            gamepad: crate::host_gamepad::HostGamepad::new(),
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
            window_focused: true,
            cursor_captured: false,
            options,
            options_state: shared_bridge::OptionsModalState::default(),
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
        self.gpu_sync.clear_resident_pool(&mut self.renderer);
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

    /// Whether the in-game Options/Controls modal is currently open.
    #[allow(dead_code)]
    pub fn options_menu_open(&self) -> bool {
        self.options_state.open
    }

    /// Shared Options/Controls modal state for tests and diagnostics.
    #[allow(dead_code)]
    pub fn options_state(&self) -> &shared_bridge::OptionsModalState {
        &self.options_state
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
                    self.gpu_sync.clear_resident_pool(&mut self.renderer);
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
        let (eff_music, eff_sfx) = self.options.effective_volume_levels();
        self.audio.bridge.set_volume_levels(eff_music, eff_sfx);
        {
            let tick_state = self.session.gameplay_tick_state_mut();
            tick_state
                .audio_bridge
                .set_volume_levels(eff_music, eff_sfx);
            tick_state.rain_effects_enabled = self.options.rain_effects_enabled;
        }
        if !self.options.audio_enabled {
            if let Some(output) = self.audio_output.as_mut() {
                let _ = output.clear_queue();
            }
        }
        let _ = self.options.save_to_dir(&save_profile::default_save_dir());
    }

    fn build_options_menu_overlay(&self) -> PauseMenuOverlay {
        shared_bridge::build_options_menu_overlay(&self.options, &self.options_state)
    }

    fn build_active_gpu_modal_batch(
        &self,
        viewport: [u32; 2],
    ) -> Option<lhr_render::HudSpriteBatch> {
        if self.options_state.open {
            return Some(shared_bridge::build_options_or_controls_gpu_batch(
                &self.retail_menus,
                &self.options,
                &self.options_state,
                viewport,
            ));
        }
        if let Some(mode) = self.save_slot_picker {
            let (title, footer_hint) = match mode {
                SaveSlotPickerMode::Save => (
                    "ULOŽIT HRU",
                    "Šipky: Výběr  |  Enter: Uložit  |  Del: Smazat  |  Esc: Zpět",
                ),
                SaveSlotPickerMode::Load => (
                    "NAČÍST HRU",
                    "Šipky: Výběr  |  Enter: Načíst  |  Del: Smazat  |  Esc: Zpět",
                ),
            };
            let view = MenuLoadGameView {
                title: title.to_string(),
                profile_name: self.config.active_profile_name.clone(),
                slots: self
                    .save_slot_entries
                    .iter()
                    .map(shared_bridge::save_slot_metadata_to_gpu_view)
                    .collect(),
                include_back_row: true,
                selected_index: self.save_slot_picker_selected,
                status_message: None,
                footer_hint: footer_hint.to_string(),
            };
            return Some(build_load_game_gpu_batch(
                &self.retail_menus,
                &view,
                viewport,
            ));
        }
        if self.pause_menu_open {
            let view = MenuPauseView::czech_default(self.pause_selected);
            return Some(build_pause_menu_gpu_batch(
                &self.retail_menus,
                &view,
                viewport,
            ));
        }
        None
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
            && self.save_slot_picker.is_none()
            && !self.options_state.open
            && !self.full_map_open
            && !tick.salieri_garage.modal_open
            && !tick.yellow_pete_gunshop.modal_open
            && !tick.championship_modal_open()
            && !self.script_menu.is_open()
            && !tick.combat.game_over
            && !self.session.campaign_failed()
            && !self.session.campaign_finished()
    }

    /// Snapshot of modal, focus, and mission flags governing cursor capture.
    #[must_use]
    pub fn cursor_capture_inputs(&self) -> CursorCaptureInputs {
        let tick = self.session.gameplay_tick_state();
        CursorCaptureInputs {
            window_focused: self.window_focused,
            mouse_look_locked: self.input.is_mouse_look_locked(),
            mission_allows_mouse_look: mission_uses_default_mouse_look(&self.config.mission),
            carcyclopedia_active: self.carcyclopedia.is_some(),
            use_scene_camera: self.use_scene_camera,
            fmv_active: self.fmv.is_active(),
            pause_menu_open: self.pause_menu_open,
            save_slot_picker_open: self.save_slot_picker.is_some(),
            options_menu_open: self.options_state.open,
            full_map_open: self.full_map_open,
            garage_modal_open: tick.salieri_garage.modal_open,
            gunshop_modal_open: tick.yellow_pete_gunshop.modal_open,
            championship_modal_open: tick.championship_modal_open(),
            script_menu_open: self.script_menu.is_open(),
            game_over: tick.combat.game_over,
            campaign_failed: self.session.campaign_failed(),
            campaign_finished: self.session.campaign_finished(),
        }
    }

    /// Whether OS cursor confinement + hiding should currently be engaged.
    #[must_use]
    pub fn should_capture_cursor(&self) -> bool {
        should_capture_cursor_for(&self.cursor_capture_inputs())
    }

    /// Synchronize the host window's cursor grab mode and cursor visibility
    /// with the current mouse-look / modal / focus state.
    pub fn sync_cursor_capture(&mut self, window: &Window) {
        let desired = self.should_capture_cursor();
        if desired == self.cursor_captured {
            return;
        }
        shared_bridge::apply_window_cursor_capture(window, desired);
        self.cursor_captured = desired;
    }

    /// Forward a mouse wheel scroll event to Carcyclopedia zoom or cycle owned
    /// weapons when no modal is open.
    pub fn handle_mouse_wheel(&mut self, delta: MouseScrollDelta) {
        if !self.mouse_look_enabled() {
            return;
        }
        let delta_y = match delta {
            MouseScrollDelta::LineDelta(_, y) => y,
            MouseScrollDelta::PixelDelta(pos) => pos.y as f32,
        };
        if let Some(cc) = self.carcyclopedia.as_mut() {
            let _ = cc.handle_mouse_wheel(delta_y);
            return;
        }
        self.input.on_mouse_wheel(delta_y);
    }

    /// Forward one mouse button event to the active FMV, Options rebind modal,
    /// Carcyclopedia showroom, or live gameplay input tracker.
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
        if self.options_state.open {
            if state == ElementState::Pressed {
                if let shared_bridge::OptionsMenuKeyOutcome::RefreshOverlay { save } =
                    shared_bridge::handle_options_modal_mouse(
                        &mut self.options_state,
                        &mut self.options,
                        button,
                    )
                {
                    if save {
                        self.apply_and_save_options();
                    }
                }
            } else {
                self.input
                    .on_mouse_button_with_bindings(button, state, &self.options.key_bindings);
            }
            return;
        }
        if self.carcyclopedia.is_some() {
            let enabled = self.mouse_look_enabled();
            if let Some(cc) = self.carcyclopedia.as_mut() {
                if enabled {
                    let outcome = cc.handle_mouse_button(button, state == ElementState::Pressed);
                    if outcome == CarcyclopediaKeyOutcome::ExitToMainMenu {
                        self.pending_pause_action = Some(PauseMenuAction::ReturnToMainMenu);
                    }
                } else if state == ElementState::Released && button == MouseButton::Left {
                    let _ = cc.handle_mouse_button(button, false);
                }
            }
            return;
        }
        if !self.mouse_look_enabled() {
            if state == ElementState::Released {
                self.input
                    .on_mouse_button_with_bindings(button, state, &self.options.key_bindings);
            }
            return;
        }
        self.input
            .on_mouse_button_with_bindings(button, state, &self.options.key_bindings);
    }

    /// Forward a window cursor-position update to Carcyclopedia drag-to-orbit
    /// or the live mouse-look tracker.
    /// Automatically suppressed once relative raw mouse motion events are active
    /// so physical mouse movement is never double-counted.
    pub fn handle_cursor_moved(&mut self, x: f64, y: f64) {
        if self.raw_mouse_motion_seen {
            return;
        }
        let enabled = self.mouse_look_enabled();
        if self.carcyclopedia.is_some() {
            if enabled {
                if let Some(cc) = self.carcyclopedia.as_mut() {
                    if cc.handle_cursor_moved([x as f32, y as f32]) {
                        if let Some(card) = cc.selected_card() {
                            self.session.sync_carcyclopedia_car_model(
                                &card.model_id,
                                0,
                                cc.turntable_yaw,
                            );
                        }
                    }
                }
            }
            return;
        }
        self.input.on_cursor_moved(x, y, enabled);
    }

    /// Forward relative raw mouse motion (`DeviceEvent::MouseMotion`) to
    /// Carcyclopedia drag-to-orbit or the live mouse-look tracker.
    pub fn handle_raw_mouse_motion(&mut self, dx: f64, dy: f64) {
        self.raw_mouse_motion_seen = true;
        let enabled = self.mouse_look_enabled();
        if self.carcyclopedia.is_some() {
            if enabled && dx.is_finite() && dx != 0.0 {
                if let Some(cc) = self.carcyclopedia.as_mut() {
                    if cc.dragging {
                        cc.turntable_yaw = (cc.turntable_yaw + (dx as f32) * 0.008)
                            .rem_euclid(std::f32::consts::TAU);
                        if let Some(card) = cc.selected_card() {
                            self.session.sync_carcyclopedia_car_model(
                                &card.model_id,
                                0,
                                cc.turntable_yaw,
                            );
                        }
                    }
                }
            }
            return;
        }
        self.input.on_raw_mouse_motion(dx, dy, enabled);
    }

    /// Clear held movement/vehicle keys when the host window loses focus, and
    /// drain queued audio if `suspend_when_inactive` is enabled.
    pub fn on_focus_lost(&mut self) {
        self.window_focused = false;
        self.input.on_focus_lost();
        if let Some(cc) = self.carcyclopedia.as_mut() {
            cc.dragging = false;
            cc.last_cursor = None;
        }
        self.gamepad.stop_rumble();
        if self.options.suspend_when_inactive {
            if let Some(output) = self.audio_output.as_mut() {
                let _ = output.clear_queue();
            }
        }
    }

    /// Restore focus tracking when the host window regains focus without
    /// releasing a burst of catch-up ticks.
    pub fn on_focus_gained(&mut self) {
        self.window_focused = true;
        self.last_redraw = Some(Instant::now());
        self.accumulated_ms = 0;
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
            InWindowFmvPlayer::try_open_typed(root, entry, gpu.clone(), format, linear)
        }) {
            self.input.on_focus_lost();
            if let Some(output) = self.audio_output.as_mut() {
                let _ = output.clear_queue();
            }
            self.last_redraw = None;
            self.accumulated_ms = 0;
        } else if let Some(toast) = self.fmv.take_status_toast() {
            self.session
                .gameplay_tick_state_mut()
                .combat
                .set_toast(toast, 3500);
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
                    InWindowFmvPlayer::try_open_typed(root, entry, gpu.clone(), format, linear)
                });
            if let Some(toast) = self.fmv.take_status_toast() {
                self.session
                    .gameplay_tick_state_mut()
                    .combat
                    .set_toast(toast, 3500);
            }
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
        self.sync_cursor_capture(window);
        if self.fmv.is_active() {
            self.gamepad.stop_rumble();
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
        let suspended_inactive = !self.window_focused && self.options.suspend_when_inactive;
        let now = Instant::now();
        if self.pause_menu_open
            || self.options_state.open
            || city_service_modal_open
            || self.gameplay_stopped()
            || suspended_inactive
        {
            // A modal return, inactive suspension, or scene change must not release a burst of old ticks.
            self.gamepad.stop_rumble();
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
                    let mut input = self.input.take_tick_input_with_options(&self.options);
                    let in_car_now = self.session.gameplay_tick_state().in_car.is_some();
                    let gamepad_outcome = self.gamepad.poll_and_merge(&mut input, in_car_now);
                    if gamepad_outcome.pause_pressed {
                        self.pause_menu_open = true;
                        self.full_map_open = false;
                        self.input.on_focus_lost();
                        self.gamepad.stop_rumble();
                        break;
                    }
                    let prev_shots_fired = self.summary.shots_fired;
                    let report = self
                        .session
                        .tick_gameplay(FIXED_TICK_MS, &input)
                        .map_err(|error| format!("tick_gameplay failed: {error}"))?;
                    if report.shots_fired > prev_shots_fired {
                        self.gamepad.trigger_rumble(0.35, 0.75, 90);
                    }
                    let crash_intensity = self.session.gameplay_tick_state().crash_audio_intensity;
                    if crash_intensity > 0.0 {
                        let rumble = crash_intensity.clamp(0.2, 1.0);
                        self.gamepad.trigger_rumble(rumble, rumble * 0.7, 180);
                    }
                    self.gamepad.step_rumble(report.dt_ms);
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
            self.gamepad.stop_rumble();
            self.step_and_present_active_fmv(window, swapchain)?;
            let interval = self.fmv.active().map_or(
                Duration::from_millis(u64::from(FIXED_TICK_MS)),
                InWindowFmvPlayer::frame_interval,
            );
            self.next_frame_at = Instant::now() + interval;
            return Ok(());
        }

        let gpu_sync = &self.gpu_sync;
        let mut snapshot = self
            .session
            .snapshot_loaded_resident_scene(
                viewport,
                &mut self.sequence,
                self.options.draw_distance_multiplier,
                &mut |key| gpu_sync.is_resident(key),
            )
            .map_err(|error| format!("Resident scene snapshot failed: {error}"))?;
        // `snapshot_loaded_resident_scene` already applies
        // `shade_resident_vehicle_wrecks` internally.
        if let Some(cc) = self.carcyclopedia.as_ref() {
            let (turntable_anchor_pc, showroom_camera_pc) =
                self.session.carcyclopedia_showroom_anchors();
            let orbit_pose = cc.compute_orbit_camera_pose(
                turntable_anchor_pc,
                showroom_camera_pc,
                self.boot_scene_camera.as_ref(),
            );
            apply_scene_camera_to_resident_snapshot(&orbit_pose, viewport, &mut snapshot);
            self.summary.camera_pos = orbit_pose.eye_pc;
            self.summary.camera_target = [
                orbit_pose.eye_pc[0] + orbit_pose.forward_pc[0] * 10.0,
                orbit_pose.eye_pc[1] + orbit_pose.forward_pc[1] * 10.0,
                orbit_pose.eye_pc[2] + orbit_pose.forward_pc[2] * 10.0,
            ];
        } else if self.use_scene_camera {
            resolve_scene_camera_for_resident_snapshot(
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
            resolve_scene_camera_for_resident_snapshot(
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
        self.gpu_sync
            .load_default_headlight_projector_texture(&self.installation);
        let (session_projectors, projector_textures) =
            session_world_fx::build_session_projectors_for_summary(
                &self.session,
                &world_fx_summary,
                self.summary.in_car,
                self.summary.car_gear,
                self.summary.brake_input,
                self.summary.handbrake,
                &snapshot.projectors,
                self.gpu_sync.default_headlight_projector_texture(),
            );
        self.gpu_sync.sync_projectors(
            &mut self.renderer,
            &session_projectors,
            &projector_textures,
        )?;
        let mesh_ids = self
            .gpu_sync
            .sync_resident(&mut self.renderer, &mut snapshot)?;
        self.session
            .gameplay_tick_state_mut()
            .set_detected_water_plane_y(snapshot.detected_water_plane_y);
        let planar_cfg = if snapshot.detected_mirror_plane.is_some() {
            gpu_sync::resolve_planar_reflection_from_mirror_or_water(
                snapshot.detected_mirror_plane,
                snapshot.detected_water_plane_y,
                self.options.planar_reflections,
            )
        } else {
            resolve_planar_reflection_config(
                &self.options,
                snapshot.detected_water_plane_y,
                &self.config.mission,
            )
        };
        self.renderer.set_planar_reflection(planar_cfg);
        let resident_frame = snapshot.into_resident_scene_frame(&mesh_ids)?;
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
        let use_gpu_hud = if self.script_menu.is_open() {
            let menu = self
                .script_menu
                .overlay(&self.session, self.text_db.as_ref())?;
            let texture = menu.build_texture(viewport, self.hud_assets.as_ref());
            self.gpu_sync.clear_gpu_hud(&mut self.renderer);
            self.gpu_sync
                .sync_hud_overlay_texture(&mut self.renderer, viewport, texture)?;
            false
        } else if let Some(cc) = self.carcyclopedia.as_ref() {
            let card = cc.to_hud_card();
            let cc_view = MenuCarcyclopediaView {
                car_name: card.car_name,
                manufacturer_class: card.manufacturer_class,
                index_label: card.index_label,
                color_count: card.color_count,
                description_lines: card.description_lines,
                auto_rotate: card.auto_rotate,
                footer_hint: card.footer_hint,
            };
            let mut batch = build_carcyclopedia_gpu_batch(&self.retail_menus, &cc_view, viewport);
            if let Some(modal_batch) = self.build_active_gpu_modal_batch(viewport) {
                shared_bridge::append_hud_sprite_batch(&mut batch, modal_batch);
            }
            if !self.gpu_sync.is_gpu_hud_active() {
                self.gpu_sync.sync_empty_gpu_hud(&mut self.renderer);
            }
            self.renderer.upload_hud_batch(&batch)?;
            true
        } else if self.cutscene.active {
            let mut telemetry = build_cutscene_hud_telemetry_with_host(
                &self.session,
                self.text_db.as_ref(),
                &self.cutscene,
                None,
            );
            telemetry.cutscene_overlay_texture = cutscene_overlay_texture;
            telemetry.cutscene_overlay_opaque = cutscene_overlay_opaque;
            if hud_uses_cpu_fallback(&telemetry, false) {
                if self.pause_menu_open {
                    telemetry.pause_menu = Some(self.build_pause_or_slot_picker_overlay());
                }
                if self.options_state.open {
                    telemetry.options_menu = Some(self.build_options_menu_overlay());
                }
                self.gpu_sync.sync_gpu_hud_or_fallback(
                    &mut self.renderer,
                    viewport,
                    &telemetry,
                    false,
                    self.hud_assets.as_ref(),
                    &self.gpu_hud_atlas,
                )?
            } else {
                let mut batch = build_gpu_hud_sprite_batch(
                    &telemetry,
                    viewport[0],
                    viewport[1],
                    self.hud_assets.as_ref(),
                    &self.gpu_hud_atlas,
                );
                if let Some(modal_batch) = self.build_active_gpu_modal_batch(viewport) {
                    shared_bridge::append_hud_sprite_batch(&mut batch, modal_batch);
                }
                if !self.gpu_sync.is_gpu_hud_active() {
                    self.gpu_sync.sync_empty_gpu_hud(&mut self.renderer);
                }
                self.renderer.upload_hud_batch(&batch)?;
                true
            }
        } else if is_menu_or_cutscene_mission(&self.config.mission)
            && !self.pause_menu_open
            && !self.options_state.open
            && cutscene_overlay_texture.is_none()
        {
            self.gpu_sync.sync_empty_gpu_hud(&mut self.renderer);
            true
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
            telemetry.manual_transmission = self.options.manual_transmission;
            telemetry.full_map_open = self.full_map_open
                && !self.pause_menu_open
                && !self.options_state.open
                && !city_service_modal_open;
            if !self.pause_menu_open && !self.options_state.open {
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
            if hud_uses_cpu_fallback(&telemetry, false) {
                if self.pause_menu_open {
                    telemetry.pause_menu = Some(self.build_pause_or_slot_picker_overlay());
                }
                if self.options_state.open {
                    telemetry.options_menu = Some(self.build_options_menu_overlay());
                }
                self.gpu_sync.sync_gpu_hud_or_fallback(
                    &mut self.renderer,
                    viewport,
                    &telemetry,
                    false,
                    self.hud_assets.as_ref(),
                    &self.gpu_hud_atlas,
                )?
            } else {
                let mut batch = build_gpu_hud_sprite_batch(
                    &telemetry,
                    viewport[0],
                    viewport[1],
                    self.hud_assets.as_ref(),
                    &self.gpu_hud_atlas,
                );
                if let Some(modal_batch) = self.build_active_gpu_modal_batch(viewport) {
                    shared_bridge::append_hud_sprite_batch(&mut batch, modal_batch);
                }
                if !self.gpu_sync.is_gpu_hud_active() {
                    self.gpu_sync.sync_empty_gpu_hud(&mut self.renderer);
                }
                self.renderer.upload_hud_batch(&batch)?;
                true
            }
        };
        let hud_design = self.gpu_sync.hud_design(viewport);
        let hud_canvas = [viewport[0] as f32, viewport[1] as f32];

        // One rendered frame, even when it needed several fixed updates.
        // Never hide a blocking menu, or consume mission frames while paused.
        if self.carcyclopedia.is_none()
            && !self.pause_menu_open
            && !self.options_state.open
            && !city_service_modal_open
            && !self.gameplay_stopped()
            && !suspended_inactive
            && !self.session.present_mission_frame()?
        {
            self.next_frame_at = Instant::now() + Duration::from_millis(u64::from(FIXED_TICK_MS));
            return Ok(());
        }
        self.sync_cursor_capture(window);
        let frame = &resident_frame;
        let renderer = &self.renderer;
        let surface_config = &self.surface_config;
        let presented = swapchain.present_redraw(window, renderer, surface_config, |texture| {
            let view = texture.create_view(&Default::default());
            let encoder = if use_gpu_hud {
                renderer.render_resident_scene_frame_with_hud_batch(
                    &view,
                    viewport[0],
                    viewport[1],
                    frame,
                    hud_canvas,
                )?
            } else {
                renderer.render_resident_scene_frame_with_overlay(
                    &view,
                    viewport[0],
                    viewport[1],
                    frame,
                    hud_design,
                )?
            };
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
            let capture_result = if use_gpu_hud {
                self.renderer.capture_resident_scene_frame_with_hud_batch(
                    viewport[0],
                    viewport[1],
                    &resident_frame,
                    hud_canvas,
                    &screenshot_path,
                )
            } else {
                capture_resident_scene_frame_with_overlay_png(
                    &self.renderer,
                    self.surface_config.format,
                    viewport[0],
                    viewport[1],
                    &resident_frame,
                    hud_design,
                    &screenshot_path,
                )
            };
            capture_result.map_err(|error| {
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
        self.gamepad.stop_rumble();
        self.fmv.shutdown(InWindowFmvPlayer::stop);
        self.renderer.device.poll(wgpu::Maintain::Wait);
        self.gpu_sync.clear_resident_pool(&mut self.renderer);
        if self.gpu_sync.is_gpu_hud_active() {
            self.gpu_sync.clear_gpu_hud(&mut self.renderer);
        }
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
    event_bridge: LiveControllerEventBridge,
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
            event_bridge: LiveControllerEventBridge::new(),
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

    fn handle_pause_action(&mut self, event_loop: &ActiveEventLoop, action: PauseMenuAction) {
        match action {
            PauseMenuAction::ReturnToMainMenu | PauseMenuAction::QuitApp => {
                if let Some(window) = self.window.as_ref() {
                    shared_bridge::apply_window_cursor_capture(window, false);
                }
                self.exit_requested = true;
                event_loop.exit();
            }
            PauseMenuAction::RestartMission => self.reload_scene(event_loop, None),
            PauseMenuAction::NextMission(next_scene) => {
                self.reload_scene(event_loop, Some(next_scene));
            }
            PauseMenuAction::LoadSavedMission {
                mission_name,
                snapshot,
            } => {
                if let Err(error) = self.replace_session_with_snapshot(mission_name, *snapshot) {
                    self.fail(event_loop, error);
                }
            }
            PauseMenuAction::Resume => {}
        }
    }

    #[cfg_attr(not(all(test, target_os = "windows")), allow(dead_code))]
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
        match self.event_bridge.forward_key_event(
            controller,
            self.window.as_deref(),
            self.swapchain.as_ref(),
            self.surface_config.as_mut(),
            code,
            state,
            repeat,
            is_synthetic,
        ) {
            Ok(Some(action)) => self.handle_pause_action(event_loop, action),
            Ok(None) => {}
            Err(error) => self.fail(event_loop, error),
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
        self.config.freeride_selection =
            is_freeride_mission(&mission_name).then(default_freeride_selection);
        self.config.mission = mission_name;
        self.config.pending_binary_save = Some(snapshot);
        let gpu = old.renderer.render_device();
        if let Some(window) = self.window.as_ref() {
            shared_bridge::apply_window_cursor_capture(window, false);
        }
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
        let mut fresh = LiveGameplaySessionController::start_on_swapchain(
            self.config.clone(),
            self.adapter.as_ref().ok_or("no gameplay adapter")?,
            gpu,
            self.swapchain.as_ref().ok_or("no gameplay swapchain")?,
            surface.clone(),
        )?;
        surface.present_mode = present_mode_for_vsync(fresh.options().vsync);
        window.set_title(&fresh.window_title());
        fresh.sync_cursor_capture(window);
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
            self.config.freeride_selection =
                is_freeride_mission(&scene).then(default_freeride_selection);
            self.config.mission = scene;
        } else {
            self.config.incoming_change = old.initial_mission_change();
            self.config.pending_binary_save = None;
        }
        // Keep only the presentation device across a restart. Closing a
        // mission still releases all of its meshes, audio and game owners.
        let gpu = old.renderer.render_device();
        if let Some(window) = self.window.as_ref() {
            shared_bridge::apply_window_cursor_capture(window, false);
        }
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
        let mut fresh = LiveGameplaySessionController::start_on_swapchain(
            self.config.clone(),
            self.adapter.as_ref().ok_or("no gameplay adapter")?,
            gpu,
            self.swapchain.as_ref().ok_or("no gameplay swapchain")?,
            surface.clone(),
        )?;
        surface.present_mode = present_mode_for_vsync(fresh.options().vsync);
        window.set_title(&fresh.window_title());
        fresh.sync_cursor_capture(window);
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

        let (mut controller, swapchain) = LiveGameplaySessionController::start_with_surface(
            self.config.clone(),
            &adapter,
            surface,
            surface_config.clone(),
        )?;
        controller.sync_cursor_capture(&window);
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
        if matches!(event, WindowEvent::CloseRequested) {
            shared_bridge::apply_window_cursor_capture(window, false);
            self.exit_requested = true;
            event_loop.exit();
            return;
        }
        if let WindowEvent::Focused(focused) = event {
            self.event_bridge.set_focused(focused);
        }
        let (Some(controller), Some(swapchain)) =
            (self.controller.as_mut(), self.swapchain.as_ref())
        else {
            return;
        };
        let outcome = self.event_bridge.forward_window_event(
            controller,
            window,
            swapchain,
            self.surface_config.as_mut(),
            event,
        );
        match outcome {
            Ok(BridgedWindowEventOutcome::CloseRequested) => {
                self.exit_requested = true;
                event_loop.exit();
            }
            Ok(BridgedWindowEventOutcome::PauseAction(action)) => {
                self.handle_pause_action(event_loop, action);
            }
            Ok(BridgedWindowEventOutcome::MissionChange(target)) => {
                self.reload_scene(event_loop, Some(target));
            }
            Ok(BridgedWindowEventOutcome::CampaignFinished) => {
                event_loop.exit();
            }
            Ok(BridgedWindowEventOutcome::Handled | BridgedWindowEventOutcome::Unhandled) => {
                if let Some(action) = self
                    .controller
                    .as_mut()
                    .and_then(LiveGameplaySessionController::take_pause_action)
                {
                    self.handle_pause_action(event_loop, action);
                }
            }
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if self.exit_requested {
            return;
        }
        self.event_bridge
            .forward_device_event(self.controller.as_mut(), event);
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
mod tick_summary_tests {
    use super::*;

    #[test]
    fn tick_summary_propagates_brake_input_and_handbrake_from_report() {
        let default_summary = TickSummary::default();
        assert_eq!(default_summary.brake_input, 0.0);
        assert!(!default_summary.handbrake);

        let report = GameTickReport {
            in_car: true,
            car_gear: 2,
            audio_input: lhr_engine::session_vehicle_audio_bridge::AudioCueInput {
                brake_input: 0.85,
                handbrake: true,
                ..lhr_engine::session_vehicle_audio_bridge::AudioCueInput::default()
            },
            ..GameTickReport::default()
        };

        let summary = TickSummary::from_report(&report);
        assert!((summary.brake_input - 0.85).abs() < 1e-6);
        assert!(summary.handbrake);
    }
}
