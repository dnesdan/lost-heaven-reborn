// Original-data menu and static scene inspection; mission scripts are not executed.
#[path = "assembly.rs"]
mod assembly;
#[path = "main_shell/cli_options.rs"]
mod cli_options;
#[path = "main_shell/credits_screen.rs"]
mod credits_screen;
#[path = "driving_view.rs"]
mod driving_view;
#[cfg(feature = "engine-lab")]
#[path = "engine_lab.rs"]
mod engine_lab;
#[cfg(not(feature = "engine-lab"))]
#[path = "engine_lab_disabled.rs"]
mod engine_lab;
mod freeride_window;
mod host_gamepad;
mod host_local_time;
#[cfg(test)]
#[path = "main_shell/inline_tests.rs"]
mod inline_tests;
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
#[path = "main_shell/load_game_browser.rs"]
mod load_game_browser;
mod loading_surface;
#[path = "main_shell/menu_music.rs"]
mod menu_music;
#[path = "mission_load_probe.rs"]
mod mission_load_probe;
#[path = "main_shell/profile_select.rs"]
mod profile_select;
#[path = "main_shell/shell_events.rs"]
mod shell_events;
#[path = "main_shell/video_app.rs"]
mod video_app;
use crate::loading_surface::LoadingSwapchain;
use lhr_engine::menu;
#[path = "neighborhood.rs"]
mod neighborhood;

#[cfg(test)]
use cli_options::parse_options;
use cli_options::{options, Options};
use credits_screen::{handle_credits_key, CreditsKeyOutcome, CreditsScreenState};
use live_gameplay_host::shared_bridge::{
    build_options_menu_overlay, handle_options_menu_key, OptionsMenuKeyOutcome,
};
use load_game_browser::{
    build_scene_selector_overlay, cycle_freeride_preset, handle_load_game_browser_key,
    handle_scene_selector_key, hit_menu_design_rect, load_menu_item_rect,
    LoadGameBrowserKeyOutcome, LoadGameBrowserState, SceneSelectorKeyOutcome,
};
use menu_music::{
    menu_camera_target_for_selection, AuthoredMenuCameraPose, MenuCameraSpring, MenuCameraTargets,
    MenuMusicPlayer, DEFAULT_MAIN_MENU_CAMERA_FRAMES, RACING_SINGLE_RACE_ID,
};
#[cfg(test)]
use profile_select::{
    delete_native_profile_files, handle_profile_select_key, read_native_profile_sav,
    write_native_profile_sav,
};
use profile_select::{
    discover_native_profiles, handle_profile_select_key_input, DiskLoadSaveHost,
    ProfileSelectKeyOutcome, ProfileSelectState,
};
#[cfg(test)]
use shell_events::{
    resolve_menu_shell_transition, MenuGameplayStateMachine, MenuShellInput, MenuShellPhase,
    MenuShellTransition, TeardownLeakTracker,
};
use shell_events::{MainShellApp, MenuGameplayLaunch};
pub use shell_events::{FREERIDE_PRESETS, VERIFIED_SCENES};
use video_app::{run_play_video_capture, run_play_video_interactive};

use glam::{Mat4, Quat, Vec3};
use lhr_render::{Camera, Mesh, Renderer, Scene, Texture, Vertex};
use std::{path::PathBuf, sync::Arc};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::Window,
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
                if let Some(frame_name) = apply_default_menu_camera_pose(&metadata, &mut camera)? {
                    canonical.set_inspection_camera_pose(&camera)?;
                    camera = canonical.camera_control()?;
                    println!(
                        "Canonical 00menu camera: {frame_name} (eye={:?}, target={:?})",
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
            let mission_name = options.mission.as_deref().unwrap_or("00menu");
            if mission_name.eq_ignore_ascii_case("00menu") {
                authored_camera_candidates(
                    installation,
                    &scene,
                    mission_name,
                    &DEFAULT_MAIN_MENU_CAMERA_FRAMES,
                    runtime,
                )
            } else {
                authored_camera(installation, &scene, mission_name, "intro_pos", runtime)
            }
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

fn apply_default_menu_camera_pose(
    metadata: &lhr_assets::Scene,
    camera: &mut Camera,
) -> Result<Option<&'static str>, String> {
    for &name in &DEFAULT_MAIN_MENU_CAMERA_FRAMES {
        if apply_authored_camera_pose(metadata, name, camera)? {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

fn authored_camera_candidates(
    installation: &lhr_assets::Installation,
    scene: &Scene,
    mission: &str,
    candidates: &[&str],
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
    let mut matched = None;
    for &name in candidates {
        if apply_authored_camera_pose(&metadata, name, &mut camera)? {
            matched = Some(name);
            break;
        }
    }
    if let Some(name) = matched {
        println!("Authored camera: {name}; provisional 50-degree field of view");
    } else {
        println!(
            "Authored camera {:?} unavailable; fitted inspection camera",
            candidates
        );
    }
    camera.validate()?;
    runtime.retain_metadata(metadata)?;
    Ok(camera)
}

fn authored_camera(
    installation: &lhr_assets::Installation,
    scene: &Scene,
    mission: &str,
    name: &str,
    runtime: &mut lhr_engine::runtime::RetainedScene,
) -> Result<Camera, String> {
    authored_camera_candidates(installation, scene, mission, &[name], runtime)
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
    static MENU_PARCHMENT: std::cell::RefCell<
        Option<lhr_engine::menu_gpu_widgets::MainMenuParchmentRenderer>,
    > = const { std::cell::RefCell::new(None) };
    static APP_NEXT_FRAME_AT: std::cell::Cell<Option<std::time::Instant>> =
        const { std::cell::Cell::new(None) };
}

fn set_menu_parchment(renderer: Option<lhr_engine::menu_gpu_widgets::MainMenuParchmentRenderer>) {
    MENU_PARCHMENT.with(|slot| {
        *slot.borrow_mut() = renderer;
    });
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
    MENU_PARCHMENT.with(|slot| {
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

    fn render_menu_texture(&self) -> Option<Texture> {
        let ui = self.ui.as_ref()?;
        let rendered = MENU_PARCHMENT.with(|slot| {
            slot.borrow()
                .as_ref()
                .map(|parchment| parchment.render(ui.focus_id(), true))
        });
        Some(rendered.unwrap_or_else(|| ui.pixels()))
    }

    fn refresh_menu(&self) -> Result<(), String> {
        if let (Some(pixels), Some(renderer)) = (self.render_menu_texture(), &self.renderer) {
            renderer.update_texture(self.scene.meshes.len() - 1, &pixels)?;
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
            let pixels = self.render_menu_texture().ok_or("Menu UI absent")?;
            scene.meshes.push(menu::quad(pixels));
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
        menu_parchment,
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
            let menu_parchment = lhr_engine::menu_gpu_widgets::MainMenuParchmentRenderer::load(
                installation,
                Some(&hud_assets),
            );
            (
                Some(ui),
                menu_parchment,
                freeride_rect,
                loadgame_rect,
                options_rect,
                credits_rect,
                profile_rect,
                Some(hud_assets),
            )
        }
        _ => (None, None, None, None, None, None, None, None),
    };
    let mode = if ui.is_some() {
        AppMode::Menu
    } else {
        AppMode::Inspection
    };
    if let Some(ui) = &ui {
        let pixels = match menu_parchment.as_ref() {
            Some(parchment) => parchment.render(ui.focus_id(), true),
            None => ui.pixels(),
        };
        scene.meshes.push(menu::quad(pixels));
    }
    set_menu_parchment(menu_parchment);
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
