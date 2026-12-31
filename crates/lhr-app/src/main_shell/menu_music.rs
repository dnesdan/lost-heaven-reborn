//! Czech Main Menu CPAL theme music player (`01 - Main Theme.ogg`),
//! authentic `00menu` `_GM_MainMenuTargets` camera lookup table, and
//! `GM_Menu::TickCamera` spring-damped 3D office camera motion.

use glam::{Quat, Vec3};
use lhr_engine::main_menu;
use std::collections::HashMap;
use std::f32::consts::TAU;

const MENU_MUSIC_SAMPLE_RATE: u32 =
    lhr_engine::session_vehicle_audio_bridge::mafia_music::MUSIC_SAMPLE_RATE;
const MENU_MUSIC_TARGET_QUEUED_FRAMES: usize = (MENU_MUSIC_SAMPLE_RATE as usize) / 4;
const MENU_MUSIC_CHUNK_FRAMES: usize = 2048;

/// `GM_Menu` racing-submenu item IDs from `_GM_MainMenuTargets` (`g_menu.cpp:110-113`).
pub(crate) const MAINMENU_CAMERA_START_ID: u32 = 990001;
pub(crate) const RACING_SINGLE_RACE_ID: u32 = 990201;
pub(crate) const RACING_CHAMPIONSHIP_ID: u32 = 990202;

/// Preferred initial `00menu` camera frame order: opens on the iconic Mafia 1
/// office desk view (`new_game_pos`), falling back to `camera_start`, then `intro_pos`.
pub(crate) const DEFAULT_MAIN_MENU_CAMERA_FRAMES: [&str; 3] =
    ["new_game_pos", "camera_start", "intro_pos"];

/// All authored `_GM_MainMenuTargets` frame names parsed from `missions/00menu/scene2.bin`
/// (`g_menu.cpp:96-114`).
pub(crate) const ALL_MAIN_MENU_TARGET_FRAMES: [&str; 15] = [
    "camera_start",
    "intro_pos",
    "training_pos",
    "new_game_pos",
    "load_game_pos",
    "free_ride_pos",
    "racing_pos",
    "multiplayer_pos",
    "carcyclopedia_pos",
    "options_pos",
    "credits_pos",
    "profile_pos",
    "exit_pos",
    "single_pos",
    "champion_pos",
];

/// Maps a `mainmenu.mnu` / racing-submenu component ID directly to its
/// `_GM_MainMenuTargets` scene2 camera frame name (`g_menu.cpp:96-114`).
pub(crate) fn main_menu_target_frame_name(item_id: u32) -> Option<&'static str> {
    match item_id {
        MAINMENU_CAMERA_START_ID => Some("camera_start"),
        main_menu::MAINMENU_ITEM_INTRO => Some("intro_pos"),
        main_menu::MAINMENU_ITEM_TUTORIAL => Some("training_pos"),
        main_menu::MAINMENU_ITEM_NEW_GAME => Some("new_game_pos"),
        main_menu::MAINMENU_ITEM_LOAD_GAME => Some("load_game_pos"),
        main_menu::MAINMENU_ITEM_FREE_RIDE | main_menu::MAINMENU_ITEM_FREE_RIDE_EXTREME => {
            Some("free_ride_pos")
        }
        main_menu::MAINMENU_ITEM_RACING => Some("racing_pos"),
        main_menu::MAINMENU_ITEM_MULTIPLAYER => Some("multiplayer_pos"),
        main_menu::MAINMENU_ITEM_CARCYCLOPEDIA => Some("carcyclopedia_pos"),
        main_menu::MAINMENU_ITEM_OPTIONS => Some("options_pos"),
        main_menu::MAINMENU_ITEM_CREDITS => Some("credits_pos"),
        main_menu::MAINMENU_ITEM_CHANGE_PROFILE => Some("profile_pos"),
        main_menu::MAINMENU_ITEM_QUIT => Some("exit_pos"),
        RACING_SINGLE_RACE_ID => Some("single_pos"),
        RACING_CHAMPIONSHIP_ID => Some("champion_pos"),
        _ => None,
    }
}

/// Host-space (`[x, y, -z]`) authored camera pose parsed from `00menu/scene2.bin`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AuthoredMenuCameraPose {
    pub(crate) eye: [f32; 3],
    pub(crate) dir: [f32; 3],
    pub(crate) up: [f32; 3],
}

/// Lookup table of all authored `_GM_MainMenuTargets` camera poses parsed from
/// `missions/00menu/scene2.bin`.
#[derive(Clone, Debug, Default)]
pub(crate) struct MenuCameraTargets {
    poses: HashMap<String, AuthoredMenuCameraPose>,
}

impl MenuCameraTargets {
    pub(crate) fn from_scene2(metadata: &lhr_assets::Scene) -> Self {
        let mut poses = HashMap::new();
        for &frame_name in &ALL_MAIN_MENU_TARGET_FRAMES {
            if let Some(pose) = extract_authored_pose(metadata, frame_name) {
                poses.insert(frame_name.to_ascii_lowercase(), pose);
            }
        }
        Self { poses }
    }

    pub(crate) fn load_from_installation(installation: &lhr_assets::Installation) -> Self {
        let Ok(bytes) = installation.read("missions/00menu/scene2.bin") else {
            return Self::default();
        };
        let Ok(metadata) = lhr_assets::parse_scene2(&bytes) else {
            return Self::default();
        };
        Self::from_scene2(&metadata)
    }

    pub(crate) fn pose_for_name(&self, name: &str) -> Option<AuthoredMenuCameraPose> {
        self.poses.get(&name.to_ascii_lowercase()).copied()
    }

    pub(crate) fn pose_for_item_id(&self, item_id: u32) -> Option<AuthoredMenuCameraPose> {
        let frame_name = main_menu_target_frame_name(item_id)?;
        self.pose_for_name(frame_name)
    }

    #[cfg(test)]
    pub(crate) fn default_pose(&self) -> Option<(&'static str, AuthoredMenuCameraPose)> {
        for &frame_name in &DEFAULT_MAIN_MENU_CAMERA_FRAMES {
            if let Some(pose) = self.pose_for_name(frame_name) {
                return Some((frame_name, pose));
            }
        }
        None
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.poses.is_empty()
    }
}

fn extract_authored_pose(
    metadata: &lhr_assets::Scene,
    name: &str,
) -> Option<AuthoredMenuCameraPose> {
    let object = metadata
        .objects
        .iter()
        .find(|o| o.name.eq_ignore_ascii_case(name))?;
    let (Some(p), Some(q)) = (object.position, object.rotation_wxyz) else {
        return None;
    };
    if !p.iter().all(|v| v.is_finite()) || !q.iter().all(|v| v.is_finite()) {
        return None;
    }
    let rotation = Quat::from_xyzw(-q[1], -q[2], -q[3], q[0]);
    if !rotation.is_finite() || (rotation.length_squared() - 1.0).abs() > 0.001 {
        return None;
    }
    let forward_pc = rotation * Vec3::Z;
    let up_pc = rotation * Vec3::Y;
    let eye = Vec3::new(p[0], p[1], -p[2]);
    let dir = Vec3::new(forward_pc.x, forward_pc.y, -forward_pc.z).try_normalize()?;
    let up = Vec3::new(up_pc.x, up_pc.y, -up_pc.z)
        .try_normalize()
        .unwrap_or(Vec3::Y);
    if !eye.is_finite() || !dir.is_finite() || !up.is_finite() {
        return None;
    }
    Some(AuthoredMenuCameraPose {
        eye: eye.to_array(),
        dir: dir.to_array(),
        up: up.to_array(),
    })
}

/// Faithful spring-damped `00menu` camera controller matching
/// `GM_Menu::TickCamera` (`g_menu.cpp:1675-1703`):
/// - `tc_speedCamera = tc_speedCamera * 0.98 + (dest - act) * 0.02` (normalized at 60 Hz)
/// - `tc_actCamera += tc_speedCamera * dt * 0.3`
/// - Subtle 10-second-ramping sinusoidal breathing `circlePos`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MenuCameraSpring {
    pub(crate) act_camera: Vec3,
    pub(crate) act_target: Vec3,
    pub(crate) dest_camera: Vec3,
    pub(crate) dest_target: Vec3,
    pub(crate) speed_camera: Vec3,
    pub(crate) speed_target: Vec3,
    pub(crate) circle_time: f32,
    pub(crate) circle_scale: f32,
}

impl MenuCameraSpring {
    pub(crate) fn new(eye: [f32; 3], dir: [f32; 3]) -> Self {
        let act_camera = sanitize_vec3(eye, Vec3::ZERO);
        let unit_dir = sanitize_dir(dir, Vec3::Z);
        let act_target = act_camera + unit_dir;
        Self {
            act_camera,
            act_target,
            dest_camera: act_camera,
            dest_target: act_target,
            speed_camera: Vec3::ZERO,
            speed_target: Vec3::ZERO,
            circle_time: 0.0,
            circle_scale: 0.0,
        }
    }

    pub(crate) fn set_target(&mut self, eye: [f32; 3], dir: [f32; 3]) {
        let dest_camera = sanitize_vec3(eye, self.dest_camera);
        let unit_dir = sanitize_dir(dir, Vec3::Z);
        self.dest_camera = dest_camera;
        self.dest_target = dest_camera + unit_dir;
    }

    /// Advances the spring camera by `dt_sec` and returns `(eye, unit_dir)`.
    pub(crate) fn tick(&mut self, dt_sec: f32) -> ([f32; 3], [f32; 3]) {
        let dt = if dt_sec.is_finite() {
            dt_sec.clamp(0.0, 0.1)
        } else {
            0.0
        };

        // 10s ramp for `circleScale`, 5s angular speed for `circleTime` (`g_menu.cpp:1677-1683`).
        self.circle_scale = (self.circle_scale + dt / 10.0).min(1.0);
        self.circle_time = (self.circle_time + dt / 5.0).rem_euclid(TAU);

        let cur_dir = (self.act_target - self.act_camera)
            .try_normalize()
            .unwrap_or(Vec3::Z);
        // Host-space reflection of `S_vector(dir.z, 0, -dir.x)` is `(-dir.z, 0, dir.x)`.
        let circle_pos = (Vec3::new(-cur_dir.z, 0.0, cur_dir.x) * self.circle_time.sin() * 0.1
            + Vec3::Y * self.circle_time.cos() * 0.05)
            * self.circle_scale;

        // `tc_actTarget += tc_speedTarget * t * 0.3f; tc_actCamera += tc_speedCamera * t * 0.3f;`
        self.act_target += self.speed_target * dt * 0.3;
        self.act_camera += self.speed_camera * dt * 0.3;

        if !self.act_camera.is_finite() {
            self.act_camera = self.dest_camera;
            self.speed_camera = Vec3::ZERO;
        }
        if !self.act_target.is_finite() {
            self.act_target = self.dest_target;
            self.speed_target = Vec3::ZERO;
        }

        let rendered_eye = self.act_camera + circle_pos;
        let rendered_dir = (self.act_target - self.act_camera)
            .try_normalize()
            .unwrap_or(cur_dir);

        // `tc_speedCamera = tc_speedCamera * 0.98f + (dest - act) * 0.02f` normalized for 60 Hz.
        let damp = 0.98_f32.powf(dt * 60.0);
        let gain = 1.0 - damp;
        self.speed_camera = self.speed_camera * damp + (self.dest_camera - self.act_camera) * gain;
        self.speed_target = self.speed_target * damp + (self.dest_target - self.act_target) * gain;

        (rendered_eye.to_array(), rendered_dir.to_array())
    }
}

fn sanitize_vec3(v: [f32; 3], fallback: Vec3) -> Vec3 {
    let out = Vec3::from_array(v);
    if out.is_finite() {
        out
    } else {
        fallback
    }
}

fn sanitize_dir(v: [f32; 3], fallback: Vec3) -> Vec3 {
    let out = Vec3::from_array(v);
    if out.is_finite() {
        out.try_normalize().unwrap_or(fallback)
    } else {
        fallback
    }
}

/// Lightweight CPAL music player for the Czech Main Menu (`01 - Main Theme.ogg`).
/// Opens audio output only while the interactive Czech Main Menu is active and
/// cleanly drops it before launching any live mission so gameplay owns the
/// audio device exclusively.
pub(crate) struct MenuMusicPlayer {
    pub(crate) bridge: lhr_engine::session_vehicle_audio_bridge::GameplayAudioBridge,
    output: Option<lhr_engine::runtime_audio::DeviceAudioOutput>,
    pcm_buf: Vec<f32>,
}

impl MenuMusicPlayer {
    pub(crate) fn load_from_installation(installation: &lhr_assets::Installation) -> Option<Self> {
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

    pub(crate) fn start_output(&mut self) {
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

    pub(crate) fn stop_output(&mut self) {
        if let Some(mut output) = self.output.take() {
            let _ = output.clear_queue();
            drop(output);
        }
    }

    pub(crate) fn pump(&mut self) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_scene_with_targets(names_and_pos: &[(&str, [f32; 3])]) -> lhr_assets::Scene {
        let mut scene = lhr_assets::Scene::default();
        for &(name, pos) in names_and_pos {
            scene.objects.push(lhr_assets::SceneObject {
                name: name.to_string(),
                position: Some(pos),
                rotation_wxyz: Some([1.0, 0.0, 0.0, 0.0]),
                ..Default::default()
            });
        }
        scene
    }

    #[test]
    fn main_menu_target_table_matches_mafia1_gm_main_menu_targets() {
        assert_eq!(
            main_menu_target_frame_name(MAINMENU_CAMERA_START_ID),
            Some("camera_start")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_INTRO),
            Some("intro_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_TUTORIAL),
            Some("training_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_NEW_GAME),
            Some("new_game_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_LOAD_GAME),
            Some("load_game_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_FREE_RIDE),
            Some("free_ride_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_FREE_RIDE_EXTREME),
            Some("free_ride_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_CARCYCLOPEDIA),
            Some("carcyclopedia_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_OPTIONS),
            Some("options_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_CREDITS),
            Some("credits_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_CHANGE_PROFILE),
            Some("profile_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_QUIT),
            Some("exit_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(main_menu::MAINMENU_ITEM_RACING),
            Some("racing_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(RACING_SINGLE_RACE_ID),
            Some("single_pos")
        );
        assert_eq!(
            main_menu_target_frame_name(RACING_CHAMPIONSHIP_ID),
            Some("champion_pos")
        );
    }

    #[test]
    fn menu_camera_targets_default_prefers_new_game_pos_then_camera_start_then_intro_pos() {
        let all = synthetic_scene_with_targets(&[
            ("intro_pos", [1.0, 2.0, 3.0]),
            ("camera_start", [4.0, 5.0, 6.0]),
            ("new_game_pos", [7.0, 8.0, 9.0]),
            ("carcyclopedia_pos", [10.0, 11.0, 12.0]),
        ]);
        let table = MenuCameraTargets::from_scene2(&all);
        let (name, pose) = table.default_pose().expect("default pose");
        assert_eq!(name, "new_game_pos");
        assert_eq!(pose.eye, [7.0, 8.0, -9.0]);
        let carc = table
            .pose_for_item_id(main_menu::MAINMENU_ITEM_CARCYCLOPEDIA)
            .expect("carcyclopedia_pos");
        assert_eq!(carc.eye, [10.0, 11.0, -12.0]);

        let no_new_game = synthetic_scene_with_targets(&[
            ("intro_pos", [1.0, 2.0, 3.0]),
            ("camera_start", [4.0, 5.0, 6.0]),
        ]);
        let (fallback1, _) = MenuCameraTargets::from_scene2(&no_new_game)
            .default_pose()
            .expect("camera_start fallback");
        assert_eq!(fallback1, "camera_start");

        let only_intro = synthetic_scene_with_targets(&[("intro_pos", [1.0, 2.0, 3.0])]);
        let (fallback2, _) = MenuCameraTargets::from_scene2(&only_intro)
            .default_pose()
            .expect("intro_pos fallback");
        assert_eq!(fallback2, "intro_pos");
    }

    #[test]
    fn menu_camera_spring_converges_smoothly_with_10s_ramping_breathing() {
        let mut spring = MenuCameraSpring::new([0.0, 1.5, 0.0], [0.0, 0.0, -1.0]);
        spring.set_target([4.0, 2.0, -3.0], [1.0, 0.0, 0.0]);

        let dt = 1.0 / 60.0;
        let (eye0, _) = spring.tick(dt);
        let dist0 = (Vec3::from_array(eye0) - Vec3::new(4.0, 2.0, -3.0)).length();
        assert!(spring.circle_scale > 0.0 && spring.circle_scale < 0.01);

        // Step 12 seconds (720 ticks at 60 Hz): spring converges and circle_scale saturates at 1.0.
        let mut last_eye = eye0;
        let mut last_dir = [0.0, 0.0, -1.0];
        for _ in 0..720 {
            let (e, d) = spring.tick(dt);
            assert!(e.iter().all(|v| v.is_finite()));
            assert!(d.iter().all(|v| v.is_finite()));
            last_eye = e;
            last_dir = d;
        }
        assert!((spring.circle_scale - 1.0).abs() < 1e-5);
        let final_act_dist = (spring.act_camera - Vec3::new(4.0, 2.0, -3.0)).length();
        assert!(
            final_act_dist < 0.05 && final_act_dist < dist0 * 0.02,
            "spring did not converge: final_act_dist={final_act_dist}"
        );
        // Rendered eye stays within the subtle 0.12m breathing envelope of dest_camera.
        let rendered_dist = (Vec3::from_array(last_eye) - Vec3::new(4.0, 2.0, -3.0)).length();
        assert!(rendered_dist < 0.20, "rendered_dist={rendered_dist}");
        assert!((Vec3::from_array(last_dir).dot(Vec3::X) - 1.0).abs() < 0.05);
    }
}
