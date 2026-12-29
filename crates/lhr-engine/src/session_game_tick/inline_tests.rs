//! Inline gameplay tick regression test harness and included suites.
#![forbid(unsafe_code)]

use super::*;
use crate::animation_set_keys::ANIMF_ROT;
use crate::game_camera_projection::GameCameraProjection;
use crate::host_message_pump::HostMessagePumpMode;
use crate::host_scene_adapters::InspectionScreen;
use crate::indicators::{IndicatorsState, TimerClock};
use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
use crate::mission_load_session::MissionOwnedCounts;
use crate::mission_open_order::{OpenAttempt, OpenResult};
use crate::model_loading::ModelError;
use crate::scene_projection::SceneRenderBackend;
use std::f32::consts::FRAC_PI_2;

pub(super) struct TestFixture(pub(super) std::path::PathBuf);

impl TestFixture {
    pub(super) fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "lhr-game-tick-{tag}-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(path.join("missions/mise01")).unwrap();
        std::fs::create_dir_all(path.join("Models")).unwrap();
        std::fs::create_dir_all(path.join("Anims")).unwrap();
        Self(path)
    }

    pub(super) fn write(&self, rel: &str, bytes: &[u8]) {
        let full = self.0.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, bytes).unwrap();
    }
}

impl Drop for TestFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct DummyDevice;

impl SceneRenderBackend for DummyDevice {
    fn render_scene(&mut self, _arena: &ModelArena, _scene: SceneKey) -> Result<u32, ModelError> {
        Ok(0)
    }
}

impl LoadingScreenDevice for DummyDevice {
    fn set_alpha_blend_state(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn present_loading_screen(&mut self, _frame: LoadingScreenFrame<'_>) -> Result<(), String> {
        Ok(())
    }
}

fn frame_prefix(kind: u8, parent: u16, name: &[u8]) -> Vec<u8> {
    let mut bytes = vec![kind];
    bytes.extend(parent.to_le_bytes());
    for value in [0.0f32, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.push(0); // culling
    bytes.push(u8::try_from(name.len()).unwrap());
    bytes.extend(name);
    bytes.push(0); // properties
    bytes
}

fn dummy_frame_bytes(name: &[u8]) -> Vec<u8> {
    let mut bytes = frame_prefix(6, 0, name);
    bytes.extend([0u8; 24]);
    bytes
}

fn four_ds(frames: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = b"4DS\0".to_vec();
    bytes.extend(29u16.to_le_bytes());
    bytes.extend([0u8; 8]);
    bytes.extend(0u16.to_le_bytes()); // materials
    bytes.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
    for frame in frames {
        bytes.extend(frame);
    }
    bytes.push(0); // LoadAnimCount
    bytes
}

fn minimal_scene2() -> Vec<u8> {
    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
            payload,
        ]
        .concat()
    }
    chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]))
}

pub(in crate::mission_load_session) fn synthetic_5ds(bone_name: &[u8]) -> Vec<u8> {
    let mut key_words: Vec<u16> = vec![ANIMF_ROT as u16, 0, 1, 0];
    for bits in [1.0f32.to_bits(), 0u32, 0u32, 0u32] {
        key_words.push((bits & 0xffff) as u16);
        key_words.push((bits >> 16) as u16);
    }
    let mut payload = Vec::new();
    payload.extend_from_slice(&1u16.to_le_bytes()); // num_anims
    payload.extend_from_slice(&10u16.to_le_bytes()); // end_time (400 ms)
    let table = payload.len();
    payload.resize(table + 8, 0);
    let name_at = payload.len() as u32;
    payload.extend_from_slice(bone_name);
    payload.push(0);
    if !payload.len().is_multiple_of(2) {
        payload.push(0);
    }
    let keys_at = payload.len() as u32;
    for word in key_words {
        payload.extend_from_slice(&word.to_le_bytes());
    }
    payload[table..table + 4].copy_from_slice(&name_at.to_le_bytes());
    payload[table + 4..table + 8].copy_from_slice(&keys_at.to_le_bytes());

    let mut bytes = b"5DS\0".to_vec();
    bytes.extend_from_slice(&20u16.to_le_bytes());
    bytes.extend_from_slice(&[0u8; 8]);
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&payload);
    bytes
}

pub(super) fn open_gameplay_test_session(
    fixture: &TestFixture,
) -> (MissionLoadSession, SceneKey, CameraKey) {
    fixture.write("tables/version.txt", b"en");
    let mut language = vec![0; 56 + 256 * 2];
    language[..4].copy_from_slice(b"Lang");
    language[4..6].copy_from_slice(b"en");
    fixture.write("tables/lang_en.def", &language);
    fixture.write("missions/mise01/scene.4ds", &four_ds(&[]));
    fixture.write("missions/mise01/scene2.bin", &minimal_scene2());
    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    session
        .install_indicators(IndicatorsState::constructed(TimerClock {
            hour: 9,
            minute: 0,
            second: 0,
        }))
        .unwrap();
    session.select_loading_menu_startup_language().unwrap();
    session.create_loading_indicator_assets().unwrap();
    let mut screen = InspectionScreen {
        size: [800, 600],
        viewport: [0, 0, 800, 600],
    };
    assert_eq!(
        session.open_source_in_order(
            &mut OpenAttempt::default(),
            "mise01",
            false,
            &[b"Models"],
            GameCameraProjection {
                global_mode: 0,
                screen_flag_46f4: false,
            },
            &mut screen,
            &mut DummyDevice,
        ),
        Ok(OpenResult::Opened)
    );
    let scene = session.scene().unwrap().unwrap();
    let cam = session
        .driver
        .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
        .unwrap();
    session
        .arena
        .scene_set_active_camera(scene, Some(cam))
        .unwrap();
    session.arena.release(cam.frame()).unwrap();
    (session, scene, cam)
}

pub(in crate::mission_load_session) fn spawn_dummy_actor(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    actor_kind: u32,
    pos: [f32; 3],
    dir: [f32; 3],
) -> (ActorReferenceId, FrameKey) {
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let actor = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(actor_kind);
    let frame = session.arena.create_dummy_frame().unwrap();
    session.arena.link_frame(frame, Some(primary), 0).unwrap();
    session.arena.set_frame_position(frame, pos).unwrap();
    session.arena.set_frame_direction(frame, dir, 0.0).unwrap();
    session.arena.update_frame(frame).unwrap();
    session.arena.scene_add_frame(scene, frame).unwrap();
    session.arena.release(frame).unwrap();
    let frame_ref = session.arena.lookup_reference(frame);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(actor)
        .frame = Some(frame_ref);
    (actor, frame)
}

include!("inline_tests_core.rs");
include!("inline_tests_combat.rs");
include!("inline_tests_missions.rs");
