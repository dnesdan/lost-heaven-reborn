//! Automated E2E Smoke Harness (Milestone 49).
//!
//! - Synthetic E2E smoke tests run in `cargo test --workspace --locked` with
//!   zero retail assets.
//! - Retail E2E smoke test boots 5 representative Mafia 1 scenes (`00menu`,
//!   `freeride`, `MISE01`, `mise06-autodrom`, `autosalon`) through
//!   [`lhr_engine::mission_load_session::MissionLoadSession`], runs headless
//!   ticks, tears down cleanly, and asserts `zero_leaks=true`
//!   (`MissionOwnedCounts::default()`) on every scene.
#![forbid(unsafe_code)]

use std::f32::consts::SQRT_2;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use lhr_engine::binary_savegame::{
    decode_binary_savegame_bytes, load_binary_slot, save_binary_slot, BinaryCarState,
    BinaryEnemyState, BinaryPlayerState, BinarySaveExtensions, BinarySaveSnapshot,
    BinaryStandaloneHostileState, LHRG_VERSION_V1, LHRG_VERSION_V2,
};
use lhr_engine::driver_scene::DriverSceneScreen;
use lhr_engine::game_camera_projection::GameCameraProjection;
use lhr_engine::load_save_ui::{
    GStream, SaveGameGameHead, SAVEGAME_GAME_HEAD_BYTES, SAVEGAME_HEAD_BYTES, SAVEGAME_INFO_BYTES,
    SAVEGAME_MAGIC, STREAM_HEAD_BYTES,
};
use lhr_engine::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
use lhr_engine::mission_load_session::{
    GameplayInputState, MissionLoadSession, MissionOwnedCounts,
};
use lhr_engine::mission_open_order::{OpenAttempt, OpenResult};
use lhr_engine::model_loading::{ModelArena, ModelError};
use lhr_engine::native_precision::Pc24PrecisionState;
use lhr_engine::police_pursuit::{
    PolicePursuitInput, PolicePursuitState, PoliceTier, ARREST_EVASION_DISTANCE_M,
    ARREST_EVASION_DURATION_MS, ARREST_FILL_DURATION_MS, SHOOTOUT_EVASION_DISTANCE_M,
    SHOOTOUT_EVASION_DURATION_MS, SPEEDING_SUSTAIN_MS, TICKET_FINE_USD, TICKET_STOP_HOLD_MS,
};
use lhr_engine::racing_championship::{
    ChampionshipPhase, RacingChampionshipState, CHAMPIONSHIP_CHECKPOINTS_PER_LAP,
    CHAMPIONSHIP_ROUND_COUNT,
};
use lhr_engine::scene_ownership::SceneKey;
use lhr_engine::scene_projection::SceneRenderBackend;
use lhr_engine::scene_resources::SceneScreen;
use lhr_engine::session_vehicle_audio_bridge::mafia_music::{
    cycle_city_radio_track, CITY_RADIO_TRACKS,
};
use lhr_engine::session_vehicle_audio_bridge::{
    stereo_pan_gains, GameplayAudioBridge, SpatialAudioSources,
};

static E2E_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_temp_dir(label: &str) -> PathBuf {
    let seq = E2E_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "lhr-e2e-smoke-{label}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create e2e temp dir");
    dir
}

fn decode_gstream_payload(magic: u32, raw: &[u8]) -> Vec<u8> {
    assert!(raw.len() >= STREAM_HEAD_BYTES);
    let actual_magic = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    assert_eq!(actual_magic, magic);
    let mut stream = GStream::new();
    stream.set_params(magic, true, false);
    let mut decrypted = raw[STREAM_HEAD_BYTES..].to_vec();
    stream.decrypt_in_place(&mut decrypted);
    decrypted
}

fn encode_gstream_payload(magic: u32, plaintext: &[u8]) -> Vec<u8> {
    let mut stream = GStream::new();
    stream.set_params(magic, true, false);
    let _ = stream.open_write();
    let head = [magic, 0u32, 1u32, 0u32, 0u32, 0u32];
    let mut encrypted = plaintext.to_vec();
    stream.crypt_in_place(&mut encrypted);
    let mut out = Vec::with_capacity(STREAM_HEAD_BYTES + encrypted.len());
    for word in head {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&encrypted);
    out
}

#[test]
fn e2e_synthetic_binary_save_roundtrip() {
    let dir = unique_temp_dir("binary-save");

    let original = BinarySaveSnapshot {
        mission_name: "mise06-autodrom".to_string(),
        elapsed_ms: 412_345,
        chapter_phase: 2,
        cash_usd: 14_750,
        fares_completed: 9,
        fines_paid: 3,
        extreme_current_index: 5,
        extreme_completed_mask: 0b0001_0111,
        extreme_challenge_accepted: true,
        police_tier: PoliceTier::Arrest.as_u8(),
        police_progress: 0.625,
        championship_active: true,
        championship_round: 2,
        championship_points: [20, 14, 10, 6],
        completed_missions: vec![
            "MISE01".to_string(),
            "MISE02".to_string(),
            "MISE03".to_string(),
        ],
        player: BinaryPlayerState {
            pos: [128.5, 4.25, -310.75],
            yaw: 1.35,
            health: 86,
            max_health: 100,
            active_slot: 2,
            holstered: false,
            in_car: true,
            weapon_slots: [(1, 0), (7, 28), (50, 150), (0, 0), (6, 24), (2, 0)],
        },
        car: Some(BinaryCarState {
            pos: [129.0, 4.25, -310.5],
            yaw: 1.35,
            car_health: 0.84,
            car_fuel: 0.67,
            speed_mps: 24.5,
            headlights_on: true,
            speed_limiter_on: false,
        }),
        enemies: vec![BinaryEnemyState {
            index: 1,
            anchor_xz: [150.0, -290.0],
            pos_xz: [148.25, -292.5],
            hp: 45.0,
            max_hp: 100.0,
            alive: true,
        }],
        standalone_hostiles: vec![BinaryStandaloneHostileState {
            hostile_id: 300_001,
            pos: [160.0, 4.25, -280.0],
            health: 75.0,
        }],
        extensions: BinarySaveExtensions::default(),
    };

    // 1. Current format roundtrip via save_binary_slot / load_binary_slot.
    let saved_path =
        save_binary_slot(&dir, 0, "Tommy Angelo", 1, &original).expect("save_binary_slot");
    let loaded = load_binary_slot(&dir, 0, 1).expect("load_binary_slot");
    assert_eq!(loaded, original);

    // 2. Verify backwards-compatible v2 and v1 LHRG decode parity.
    let saved_bytes = std::fs::read(&saved_path).expect("read saved slot");
    let mut without_champ = original.clone();
    without_champ.championship_active = false;
    let path_no_champ = save_binary_slot(&dir, 0, "Tommy Angelo", 2, &without_champ)
        .expect("save_binary_slot without championship_active");
    let bytes_no_champ = std::fs::read(&path_no_champ).expect("read second slot");

    let payload_v3 = decode_gstream_payload(SAVEGAME_MAGIC, &saved_bytes);
    let payload_no_champ = decode_gstream_payload(SAVEGAME_MAGIC, &bytes_no_champ);

    let header_at = SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES;
    let blob_at = header_at + SAVEGAME_GAME_HEAD_BYTES;
    let mut game_head =
        SaveGameGameHead::from_bytes(&payload_v3[header_at..blob_at]).expect("SaveGameGameHead");
    let blob_v3 = &payload_v3[blob_at..blob_at + game_head.size as usize];
    let blob_no_champ = &payload_no_champ[blob_at..blob_at + game_head.size as usize];
    let actors = &payload_v3[blob_at + game_head.size as usize..];

    let flag_offset = blob_v3
        .iter()
        .zip(blob_no_champ)
        .position(|(a, b)| a != b)
        .expect("championship_active byte offset");

    for version in [LHRG_VERSION_V1, LHRG_VERSION_V2] {
        let mut legacy_blob =
            blob_v3[..flag_offset + usize::from(version >= LHRG_VERSION_V2)].to_vec();
        legacy_blob[4..8].copy_from_slice(&version.to_le_bytes());
        while !legacy_blob.len().is_multiple_of(4) {
            legacy_blob.push(0);
        }
        game_head.size = legacy_blob.len() as u32;
        let mut legacy_payload = payload_v3[..header_at].to_vec();
        legacy_payload.extend_from_slice(&game_head.to_bytes());
        legacy_payload.extend_from_slice(&legacy_blob);
        legacy_payload.extend_from_slice(actors);

        let encrypted = encode_gstream_payload(SAVEGAME_MAGIC, &legacy_payload);
        let decoded = decode_binary_savegame_bytes(&encrypted)
            .unwrap_or_else(|e| panic!("v{version} decode failed: {e}"));

        let mut expected = original.clone();
        expected.championship_active = version >= LHRG_VERSION_V2;
        assert_eq!(decoded, expected, "v{version} snapshot parity mismatch");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e2e_synthetic_championship_full_season() {
    let start_pos = [0.0, 0.0, 0.0];
    let mut champ = RacingChampionshipState::new(start_pos, 0.0);
    assert_eq!(champ.phase, ChampionshipPhase::PreRaceSetup);

    let mut saw_reversed_round2 = false;

    for round_idx in 0..CHAMPIONSHIP_ROUND_COUNT {
        if round_idx == 0 {
            champ.start_race();
        } else {
            assert!(
                champ.advance_to_next_round(),
                "advance_to_next_round failed at round {round_idx}"
            );
        }
        assert_eq!(champ.phase, ChampionshipPhase::Racing);
        let spec = champ.current_round_spec();
        assert_eq!(spec.round_index, round_idx);
        if round_idx == 1 {
            assert!(spec.reversed, "Round 2 must be reversed");
            saw_reversed_round2 = true;
        } else {
            assert!(!spec.reversed, "Round {} must be forward", round_idx + 1);
        }

        // Clear every checkpoint for every lap of the round.
        let total_cps = (spec.laps as usize) * CHAMPIONSHIP_CHECKPOINTS_PER_LAP;
        for _ in 0..total_cps {
            let cp = champ
                .next_checkpoint_xz()
                .expect("active racing round must expose next checkpoint");
            champ.tick(250, [cp[0], 0.0, cp[1]], 110.0);
        }

        if round_idx + 1 < CHAMPIONSHIP_ROUND_COUNT {
            assert_eq!(champ.phase, ChampionshipPhase::RoundStandings);
        } else {
            assert_eq!(champ.phase, ChampionshipPhase::PodiumFinish);
        }
    }

    assert!(saw_reversed_round2);
    assert!(champ.podium_trophy().is_some());

    let standings = champ.standings();
    assert_eq!(standings.len(), 4);
    assert!(
        standings[0].points > 0,
        "season leader must have positive points"
    );
    // Standings must be sorted descending by points.
    for pair in standings.windows(2) {
        assert!(pair[0].points >= pair[1].points);
    }
    // Tommy's best lap record should be recorded and positive.
    let tommy = standings
        .iter()
        .find(|s| s.is_player)
        .expect("player in standings");
    assert!(
        tommy.best_lap_ms.is_some_and(|ms| ms > 0),
        "expected recorded best lap time for player"
    );
}

#[test]
fn e2e_synthetic_police_three_tier_lifecycle() {
    let mut police = PolicePursuitState::new();
    assert_eq!(police.tier(), PoliceTier::Clear);

    // --- Tier 1: Speeding Ticket -> pull over and pay $20 fine peacefully ---
    let mut cash = 500;
    let ev_speed = police.tick(PolicePursuitInput {
        dt_ms: SPEEDING_SUSTAIN_MS + 100,
        enabled: true,
        in_car: true,
        speed_kmh: 58.0,
        player_pos: [10.0, 0.0, 10.0],
        cash_usd: cash,
        ..PolicePursuitInput::default()
    });
    assert_eq!(police.tier(), PoliceTier::Ticket);
    assert_eq!(ev_speed.escalated_to, Some(PoliceTier::Ticket));

    let ev_paid = police.tick(PolicePursuitInput {
        dt_ms: TICKET_STOP_HOLD_MS + 100,
        enabled: true,
        in_car: true,
        speed_kmh: 0.0,
        player_pos: [10.0, 0.0, 10.0],
        cash_usd: cash,
        ..PolicePursuitInput::default()
    });
    assert!(ev_paid.fine_paid);
    assert_eq!(ev_paid.fine_deducted_usd, TICKET_FINE_USD);
    cash -= ev_paid.fine_deducted_usd;
    assert_eq!(cash, 480);
    assert_eq!(police.tier(), PoliceTier::Clear);
    assert_eq!(police.fines_paid_count(), 1);

    // --- Tier 2a: Arrest -> officer closes in and busts slow player ---
    let ev_ram = police.tick(PolicePursuitInput {
        dt_ms: 100,
        enabled: true,
        in_car: true,
        speed_kmh: 35.0,
        rammed_police: true,
        nearest_officer_dist_m: Some(5.0),
        cash_usd: cash,
        ..PolicePursuitInput::default()
    });
    assert_eq!(police.tier(), PoliceTier::Arrest);
    assert_eq!(ev_ram.escalated_to, Some(PoliceTier::Arrest));

    let ev_bust = police.tick(PolicePursuitInput {
        dt_ms: ARREST_FILL_DURATION_MS + 100,
        enabled: true,
        in_car: true,
        speed_kmh: 0.0,
        nearest_officer_dist_m: Some(3.0),
        cash_usd: cash,
        ..PolicePursuitInput::default()
    });
    assert!(ev_bust.busted);
    assert!(police.is_busted());

    // --- Tier 2b: Arrest -> evasion clears wanted status ---
    police.reset();
    let _ = police.tick(PolicePursuitInput {
        dt_ms: 100,
        enabled: true,
        in_car: true,
        speed_kmh: 40.0,
        rammed_police: true,
        nearest_officer_dist_m: Some(15.0),
        cash_usd: cash,
        ..PolicePursuitInput::default()
    });
    assert_eq!(police.tier(), PoliceTier::Arrest);

    let _ = police.tick(PolicePursuitInput {
        dt_ms: ARREST_EVASION_DURATION_MS + 100,
        enabled: true,
        in_car: true,
        speed_kmh: 70.0,
        nearest_officer_dist_m: Some(ARREST_EVASION_DISTANCE_M + 10.0),
        cash_usd: cash,
        ..PolicePursuitInput::default()
    });
    assert_eq!(police.tier(), PoliceTier::Clear);

    // --- Tier 3: Shootout -> roadblock spawn request + evasion teardown ---
    let ev_shoot = police.tick(PolicePursuitInput {
        dt_ms: 100,
        enabled: true,
        in_car: false,
        fired_weapon: true,
        nearest_officer_dist_m: Some(20.0),
        cash_usd: cash,
        ..PolicePursuitInput::default()
    });
    assert_eq!(police.tier(), PoliceTier::Shootout);
    assert_eq!(ev_shoot.escalated_to, Some(PoliceTier::Shootout));
    assert!(ev_shoot.spawn_roadblock_requested);
    police.set_roadblock_active(true);

    let ev_clear = police.tick(PolicePursuitInput {
        dt_ms: SHOOTOUT_EVASION_DURATION_MS + 100,
        enabled: true,
        in_car: true,
        speed_kmh: 85.0,
        nearest_officer_dist_m: Some(SHOOTOUT_EVASION_DISTANCE_M + 15.0),
        cash_usd: cash,
        ..PolicePursuitInput::default()
    });
    assert_eq!(police.tier(), PoliceTier::Clear);
    assert!(ev_clear.clear_roadblock_requested);
}

#[test]
fn e2e_synthetic_stereo_audio_and_radio_cycle() {
    let cam_pos = [0.0, 0.0, 0.0];
    let cam_right = [1.0, 0.0, 0.0];

    // Left / Center / Right stereo panning & attenuation.
    let (ll, lr) = stereo_pan_gains([-6.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0);
    assert!((ll - SQRT_2).abs() < 1e-5 && lr == 0.0);

    let (cl, cr) = stereo_pan_gains([0.0, 0.0, 6.0], cam_pos, cam_right, 6.0, 48.0);
    assert!((cl - 1.0).abs() < 1e-5 && (cr - 1.0).abs() < 1e-5);

    let (rl, rr) = stereo_pan_gains([6.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0);
    assert!(rl == 0.0 && (rr - SQRT_2).abs() < 1e-5);

    assert_eq!(
        stereo_pan_gains([60.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0),
        (0.0, 0.0)
    );
    assert_eq!(
        stereo_pan_gains([f32::NAN, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0),
        (0.0, 0.0)
    );

    // Bridge spatial mix smoke check (hard-left traffic + explosion boom).
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_spatial_sources(SpatialAudioSources {
        listener_pos: cam_pos,
        listener_right: cam_right,
        nearest_traffic_pos: Some([-5.0, 0.0, 0.0]),
        ..SpatialAudioSources::default()
    });
    bridge.trigger_explosion_boom(Some([8.0, 0.0, 0.0]));
    let mut pcm = vec![0.0_f32; 512];
    assert_eq!(bridge.mix_music_into(&mut pcm), 256);
    assert!(pcm.iter().all(|s| s.is_finite()));

    // City radio track wrap-around across all 14 tracks (N / B).
    assert_eq!(CITY_RADIO_TRACKS.len(), 14);
    let (first, _) = cycle_city_radio_track(None, 1);
    assert_eq!(first, CITY_RADIO_TRACKS[0].0);
    let (wrapped_back, _) = cycle_city_radio_track(Some(first), -1);
    assert_eq!(wrapped_back, CITY_RADIO_TRACKS[13].0);
    let (wrapped_fwd, _) = cycle_city_radio_track(Some(wrapped_back), 1);
    assert_eq!(wrapped_fwd, CITY_RADIO_TRACKS[0].0);
}

// ============================================================================
// Headless Retail E2E Smoke Harness (requires retail Mafia installation)
// ============================================================================

struct HeadlessScreen;

impl SceneScreen for HeadlessScreen {
    type Error = String;
    fn screen_sy(&mut self) -> Result<i32, Self::Error> {
        Ok(720)
    }
    fn screen_sx(&mut self) -> Result<i32, Self::Error> {
        Ok(1280)
    }
}

impl DriverSceneScreen for HeadlessScreen {
    fn viewport_rectangle(&mut self) -> Result<[i32; 4], Self::Error> {
        Ok([0, 0, 1280, 720])
    }
}

struct HeadlessRenderer;

impl SceneRenderBackend for HeadlessRenderer {
    fn render_scene(&mut self, _arena: &ModelArena, _scene: SceneKey) -> Result<u32, ModelError> {
        Ok(0)
    }
}

impl LoadingScreenDevice for HeadlessRenderer {
    fn set_alpha_blend_state(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn present_loading_screen(&mut self, _frame: LoadingScreenFrame<'_>) -> Result<(), String> {
        Ok(())
    }
}

#[test]
#[ignore = "requires retail Mafia installation via LHR_GAME_ROOT"]
fn e2e_retail_scenes_boot_tick_and_zero_leaks() {
    let mafia_root = std::env::var_os("LHR_GAME_ROOT")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("LHR_MAFIA_ROOT").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"F:\LH-Fresh-Start\game-data\hra"));
    assert!(
        mafia_root.is_dir(),
        "retail Mafia root not found at {}",
        mafia_root.display()
    );

    let scenes = [
        "00menu",
        "freeride",
        "MISE01",
        "mise06-autodrom",
        "autosalon",
    ];
    let projection = GameCameraProjection {
        global_mode: 0,
        screen_flag_46f4: false,
    };

    for scene_name in scenes {
        let installation = lhr_assets::Installation::open(&mafia_root)
            .unwrap_or_else(|e| panic!("open installation for {scene_name}: {e:?}"));
        let mut session = MissionLoadSession::new(installation, Pc24PrecisionState::default())
            .unwrap_or_else(|e| panic!("MissionLoadSession::new for {scene_name}: {e:?}"));
        session.set_permissive_original_data(true);
        session
            .install_indicators(lhr_engine::indicators::IndicatorsState::constructed(
                lhr_engine::indicators::TimerClock {
                    hour: 12,
                    minute: 0,
                    second: 0,
                },
            ))
            .unwrap_or_else(|e| panic!("install_indicators for {scene_name}: {e:?}"));

        let mut attempt = OpenAttempt::default();
        let mut screen = HeadlessScreen;
        let mut renderer = HeadlessRenderer;
        let open_result = session
            .open_source_in_order(
                &mut attempt,
                scene_name,
                false,
                &[b"models"],
                projection,
                &mut screen,
                &mut renderer,
            )
            .unwrap_or_else(|e| panic!("open_source_in_order({scene_name}) failed: {e:?}"));
        assert_eq!(
            open_result,
            OpenResult::Opened,
            "expected Opened for {scene_name}"
        );

        // Run a handful of headless gameplay ticks (when the scene has a live loader).
        let input = GameplayInputState::default();
        for _ in 0..5 {
            let _ = session.tick_gameplay(16, &input);
        }

        // Teardown and verify zero leaks across all MissionOwnedCounts.
        session
            .release_gameplay_tick_host()
            .unwrap_or_else(|e| panic!("release_gameplay_tick_host({scene_name}) failed: {e:?}"));
        session
            .discard_terminal()
            .unwrap_or_else(|e| panic!("discard_terminal({scene_name}) failed: {e:?}"));
        assert_eq!(
            session
                .owned_counts()
                .unwrap_or_else(|e| panic!("owned_counts({scene_name}) failed: {e:?}")),
            MissionOwnedCounts::default(),
            "resource leak detected after tearing down {scene_name}"
        );
    }
}
