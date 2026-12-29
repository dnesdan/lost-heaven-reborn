//! Czech Main Menu CPAL theme music player (`01 - Main Theme.ogg`) and
//! finite-guarded animated 3D office menu camera framing.

use glam::Vec3;

const MENU_MUSIC_SAMPLE_RATE: u32 =
    lhr_engine::session_vehicle_audio_bridge::mafia_music::MUSIC_SAMPLE_RATE;
const MENU_MUSIC_TARGET_QUEUED_FRAMES: usize = (MENU_MUSIC_SAMPLE_RATE as usize) / 4;
const MENU_MUSIC_CHUNK_FRAMES: usize = 2048;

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
