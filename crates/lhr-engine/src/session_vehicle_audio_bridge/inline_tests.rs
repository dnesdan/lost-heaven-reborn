//! Unit tests for `session_vehicle_audio_bridge`.
#![forbid(unsafe_code)]

use super::*;
use crate::mission_load_session::MissionOwnedCounts;
use crate::native_precision::Pc24PrecisionState;
use crate::native_transform::SMatrix;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static FIXTURE_SEQ: AtomicU64 = AtomicU64::new(1);

pub(crate) fn make_pcm16_wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let byte_rate = sample_rate * 2;
    let mut out = Vec::with_capacity((riff_size + 8) as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn make_sine_wav(sample_rate: u32, freq_hz: f32, duration_ms: u32) -> Vec<u8> {
    let count = ((sample_rate as u64 * u64::from(duration_ms)) / 1000).max(64) as usize;
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let t = (i as f32) / (sample_rate as f32);
        let s = ((TAU * freq_hz * t).sin() * 14_000.0) as i16;
        samples.push(s);
    }
    make_pcm16_wav(sample_rate, &samples)
}

struct TempAudioFixture(PathBuf);

impl TempAudioFixture {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "lhr-veh-audio-{tag}-{}-{}",
            std::process::id(),
            FIXTURE_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(path.join("Sounds")).unwrap();
        Self(path)
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let full = self.0.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, bytes).unwrap();
    }
}

impl Drop for TempAudioFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn accelerates_through_gears_1_2_3_with_rev_match_smoothing() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut state = VehicleDriveState::new(&params);
    assert_eq!(state.gear, 0);

    let mut seen_gears = Vec::new();
    let mut shift_count = 0usize;
    let mut max_speed = 0.0_f32;
    let mut min_clutch = 1.0_f32;

    // Full throttle for 16 seconds at 60 Hz.
    for _ in 0..(16 * 60) {
        let out = step_vehicle_drive(&mut state, &params, 1.0, 0.0, false, 0.0, 1.0 / 60.0);
        if seen_gears.last().copied() != Some(out.gear) {
            seen_gears.push(out.gear);
        }
        if out.just_shifted {
            shift_count += 1;
        }
        max_speed = max_speed.max(out.speed_mps);
        min_clutch = min_clutch.min(out.clutch_engagement);
        assert!(out.rpm >= params.idle_rpm - 1.0);
        assert!(out.rpm <= params.redline_rpm + 1.0);
        assert!((0.0..=1.0).contains(&out.rpm_norm));
    }

    assert_eq!(seen_gears, vec![1, 2, 3]);
    assert!(shift_count >= 3, "expected 0->1, 1->2, 2->3 shifts");
    assert!(
        min_clutch < 0.5,
        "clutch should dip during upshift transition, got {min_clutch}"
    );
    assert!(
        max_speed > 24.0 && max_speed <= params.max_forward_speed_mps + 0.01,
        "expected realistic 1930s top speed, got {max_speed} m/s"
    );
}

#[test]
fn reverse_gear_engages_and_returns_to_first_gear() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut state = VehicleDriveState::new(&params);

    // Hold brake/reverse from neutral -> engages reverse (-1) and accelerates backward.
    let mut last = VehicleDriveStepOutput::default();
    for _ in 0..180 {
        last = step_vehicle_drive(&mut state, &params, 0.0, 1.0, false, 0.0, 1.0 / 60.0);
    }
    assert_eq!(last.gear, -1);
    assert!(
        last.speed_mps < -4.0 && last.speed_mps >= -params.max_reverse_speed_mps - 0.01,
        "expected reverse speed, got {}",
        last.speed_mps
    );

    // Now press forward throttle -> brakes reverse speed down and shifts to gear 1.
    for _ in 0..180 {
        last = step_vehicle_drive(&mut state, &params, 1.0, 0.0, false, 0.0, 1.0 / 60.0);
    }
    assert!(last.gear >= 1, "expected forward gear, got {}", last.gear);
    assert!(last.speed_mps > 3.0, "expected positive forward speed");
}

#[test]
fn braking_and_handbrake_deceleration_and_drift_yaw_boost() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut state_brake = VehicleDriveState::new(&params);
    state_brake.gear = 2;
    state_brake.speed_mps = 18.0;
    state_brake.rpm = 3400.0;

    let mut state_handbrake = state_brake.clone();

    // Compare braking vs handbrake + cornering over 0.5 seconds.
    let mut max_skid_handbrake = 0.0_f32;
    let rear_spin_before = state_handbrake.rear_wheel_spin_rad;
    let front_spin_before = state_handbrake.wheel_spin_rad;

    // First measure yaw rate with and without handbrake at the same speed & steer.
    let mut state_normal_turn = state_brake.clone();
    let mut state_hb_turn = state_brake.clone();
    let mut normal_yaw = 0.0_f32;
    let mut hb_yaw = 0.0_f32;
    for _ in 0..10 {
        // Keep speeds comparable for a pure yaw-boost check.
        state_normal_turn.speed_mps = 14.0;
        state_hb_turn.speed_mps = 14.0;
        let n = step_vehicle_drive(
            &mut state_normal_turn,
            &params,
            0.2,
            0.0,
            false,
            1.0,
            1.0 / 60.0,
        );
        let h = step_vehicle_drive(&mut state_hb_turn, &params, 0.0, 0.0, true, 1.0, 1.0 / 60.0);
        normal_yaw = n.yaw_rate_rad_s;
        hb_yaw = h.yaw_rate_rad_s;
    }
    assert!(
        hb_yaw > normal_yaw * 1.15,
        "handbrake cornering should boost yaw rate: hb={hb_yaw} vs normal={normal_yaw}"
    );

    for _ in 0..30 {
        step_vehicle_drive(&mut state_brake, &params, 0.0, 1.0, false, 0.0, 1.0 / 60.0);
        let out_hb = step_vehicle_drive(
            &mut state_handbrake,
            &params,
            0.0,
            0.0,
            true,
            0.6,
            1.0 / 60.0,
        );
        max_skid_handbrake = max_skid_handbrake.max(out_hb.skid_intensity);
    }

    assert!(
        state_brake.speed_mps < 12.0,
        "service brake must decelerate strongly, got {}",
        state_brake.speed_mps
    );
    assert!(
        state_handbrake.speed_mps < state_brake.speed_mps,
        "handbrake must decelerate even faster than service brake"
    );
    assert!(
        max_skid_handbrake > SKID_AUDIO_THRESHOLD,
        "handbrake at speed should exceed skid audio threshold"
    );
    assert!(
        (state_handbrake.rear_wheel_spin_rad - rear_spin_before).abs() < 1e-6,
        "handbrake must lock rear wheel spin"
    );
    assert!(
        (state_handbrake.wheel_spin_rad - front_spin_before).abs() > 0.1,
        "front wheels should keep rolling during handbrake slide"
    );
}

#[test]
fn suspension_squat_dive_and_roll_signs_and_bounds() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut state = VehicleDriveState::new(&params);

    // 1. Hard acceleration -> squat (positive body_pitch_rad).
    let mut max_squat = 0.0_f32;
    for _ in 0..60 {
        let out = step_vehicle_drive(&mut state, &params, 1.0, 0.0, false, 0.0, 1.0 / 60.0);
        max_squat = max_squat.max(out.body_pitch_rad);
        assert!(out.body_pitch_rad.abs() <= params.max_pitch_rad + 1e-5);
    }
    assert!(
        max_squat > 0.01,
        "accelerating must produce positive squat pitch, got {max_squat}"
    );

    // 2. Hard braking -> nose dive (negative body_pitch_rad).
    state.speed_mps = 20.0;
    let mut min_dive = 0.0_f32;
    for _ in 0..45 {
        let out = step_vehicle_drive(&mut state, &params, 0.0, 1.0, false, 0.0, 1.0 / 60.0);
        min_dive = min_dive.min(out.body_pitch_rad);
        assert!(out.body_pitch_rad.abs() <= params.max_pitch_rad + 1e-5);
    }
    assert!(
        min_dive < -0.02,
        "hard braking must produce negative nose-dive pitch, got {min_dive}"
    );

    // 3. Right turn -> positive roll (lean outward left); left turn -> negative roll.
    state.speed_mps = 15.0;
    state.body_roll_rad = 0.0;
    state.body_roll_vel = 0.0;
    let mut right_turn_roll = 0.0_f32;
    for _ in 0..45 {
        state.speed_mps = 15.0;
        let out = step_vehicle_drive(&mut state, &params, 0.3, 0.0, false, 1.0, 1.0 / 60.0);
        right_turn_roll = out.body_roll_rad;
        assert!(out.body_roll_rad.abs() <= params.max_roll_rad + 1e-5);
    }
    assert!(
        right_turn_roll > 0.02,
        "right turn must lean outward left (+roll), got {right_turn_roll}"
    );

    let mut left_turn_roll = 0.0_f32;
    for _ in 0..75 {
        state.speed_mps = 15.0;
        let out = step_vehicle_drive(&mut state, &params, 0.3, 0.0, false, -1.0, 1.0 / 60.0);
        left_turn_roll = out.body_roll_rad;
        assert!(out.body_roll_rad.abs() <= params.max_roll_rad + 1e-5);
    }
    assert!(
        left_turn_roll < -0.02,
        "left turn must lean outward right (-roll), got {left_turn_roll}"
    );

    // 4. At rest, suspension settles back toward 0.
    state.speed_mps = 0.0;
    state.gear = 0;
    for _ in 0..180 {
        step_vehicle_drive(&mut state, &params, 0.0, 0.0, false, 0.0, 1.0 / 60.0);
    }
    assert!(state.body_pitch_rad.abs() < 1e-3);
    assert!(state.body_roll_rad.abs() < 1e-3);
}

#[test]
fn wheel_spin_rate_and_rotation_quaternion_axes() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut state = VehicleDriveState::new(&params);
    state.gear = 2;
    state.speed_mps = 10.0;
    state.wheel_spin_rad = 0.0;

    let dt = 0.05;
    let out = step_vehicle_drive(&mut state, &params, 0.3, 0.0, false, 0.0, dt);
    let expected_spin = (out.speed_mps * dt) / params.wheel_radius_m;
    assert!(
        (out.wheel_spin_rad - expected_spin).abs() < 1e-3,
        "wheel spin rate mismatch: got {}, expected {}",
        out.wheel_spin_rad,
        expected_spin
    );

    // Pure steer right (+0.4 rad): forward (+Z row 2) points right (+X > 0), up stays +Y.
    let mut mat_steer = SMatrix::identity();
    mat_steer.set_rot3(wheel_local_rotation_quat(0.4, 0.0));
    assert!(
        mat_steer.elements[8] > 0.35,
        "steered forward X should be positive"
    );
    assert!(
        (mat_steer.elements[5] - 1.0).abs() < 1e-4,
        "up Y should stay 1"
    );

    // Pure forward roll (+0.5 rad): top (+Y row 1) tilts forward (+Z > 0), axle stays +X.
    let mut mat_spin = SMatrix::identity();
    mat_spin.set_rot3(wheel_local_rotation_quat(0.0, 0.5));
    assert!(
        (mat_spin.elements[0] - 1.0).abs() < 1e-4,
        "axle X should stay 1"
    );
    assert!(
        mat_spin.elements[6] > 0.45,
        "top of rolling wheel should move forward (+Z)"
    );

    // Combined steer + roll: wheel axle stays horizontal (row 0 Y == 0).
    let mut mat_both = SMatrix::identity();
    mat_both.set_rot3(wheel_local_rotation_quat(0.35, 1.2));
    assert!(
        mat_both.elements[1].abs() < 1e-4,
        "steered+rolling axle must remain horizontal"
    );
}

#[test]
fn extracts_valid_vehicle_owner_params_and_falls_back_on_garbage() {
    let raw = VehicleSpecBuilder::filled(0xaa).build();
    let mut owner = VehicleOwnerState::from_bytes(raw);
    let _ = owner.construct(0x1000_0000);
    // Uninitialized floats filled with 0xaa should safely yield Bolt Taxi defaults.
    let defaults = VehicleDriveParams::bolt_taxi_defaults();
    let fallback = VehicleDriveParams::from_vehicle_owner(&owner);
    assert_eq!(fallback.mass_kg, defaults.mass_kg);
    assert_eq!(fallback.max_gear, defaults.max_gear);

    // Populate authentic 4-gear coupe parameters via typed `VehicleSpecBuilder`.
    let spec = VehicleSpecBuilder::new()
        .mass(1450.0)
        .drive_wheel_radius(0.39)
        .front_axle_pos([0.0, 0.0, 1.55])
        .rear_axle_pos([0.0, 0.0, -1.45])
        .min_rotations(15.0) // 900 RPM
        .max_rotations(90.0) // 5400 RPM
        .num_gears(4)
        .reverse_gear_ratio(12.5)
        .gear_ratio(1, 11.8)
        .gear_ratio(2, 7.6)
        .gear_ratio(3, 5.2)
        .gear_ratio(4, 3.8)
        .max_speed(44.0)
        .steer_max_slow(0.50)
        .steer_max_fast(0.18);

    let extracted = VehicleDriveParams::from_vehicle_bytes(spec.as_bytes());
    assert!((extracted.mass_kg - 1450.0).abs() < 1e-3);
    assert!((extracted.wheel_radius_m - 0.39).abs() < 1e-4);
    assert!((extracted.wheelbase_m - 3.0).abs() < 1e-3);
    assert!((extracted.idle_rpm - 900.0).abs() < 1e-2);
    assert!((extracted.redline_rpm - 5400.0).abs() < 1e-2);
    assert_eq!(extracted.max_gear, 4);
    assert!((extracted.gear_ratio(4) - 3.8).abs() < 1e-3);
    assert!((extracted.max_forward_speed_mps - 44.0).abs() < 1e-3);
    assert!((extracted.steer_max_slow_rad - 0.50).abs() < 1e-4);
    assert!((extracted.steer_max_fast_rad - 0.18).abs() < 1e-4);
}

#[test]
fn tuned_gearbox_can_shift_past_the_constructor_speed() {
    let spec = VehicleSpecBuilder::new()
        .max_speed(35.0 / 3.6)
        .top_gear_speed(46.0);
    let params = VehicleDriveParams::from_vehicle_bytes(spec.as_bytes());
    assert_eq!(params.max_forward_speed_mps, 46.0);
    let mut drive = VehicleDriveState::default();
    for _ in 0..1200 {
        step_vehicle_drive(&mut drive, &params, 1.0, 0.0, false, 0.0, 0.016);
    }
    assert!(drive.gear > 1, "failed to upshift: {drive:?}");
    assert!(drive.speed_mps > 15.0 && drive.speed_mps <= 46.0);
    let spec = spec.top_gear_speed(f32::NAN);
    assert_eq!(
        VehicleDriveParams::from_vehicle_bytes(spec.as_bytes()).max_forward_speed_mps,
        35.0 / 3.6
    );
}

#[test]
fn footstep_cadence_synchronizes_to_walk_and_sprint_distance() {
    let mut bridge = GameplayAudioBridge::default();
    let mut walk_steps = 0usize;
    let mut feet = Vec::new();

    // Walk 3.9 meters at 2.6 m/s (1.5 seconds -> 3.9 / 0.78 = 5 footsteps).
    let dt = 1.0 / 60.0;
    for _ in 0..90 {
        let cue = bridge.evaluate_cues(&AudioCueInput {
            dt_s: dt,
            in_car: false,
            on_foot_speed_mps: 2.6,
            ..AudioCueInput::default()
        });
        if cue.footstep_triggered {
            walk_steps += 1;
            feet.push(cue.footstep_left_foot);
            assert!(cue.footstep_gain > 0.3);
            assert!((0.85..=1.25).contains(&cue.footstep_pitch));
        }
    }
    assert!(
        (4..=5).contains(&walk_steps),
        "expected ~5 walk footsteps over 3.9m, got {walk_steps}"
    );
    // Verify strict left/right alternation.
    for pair in feet.windows(2) {
        assert_ne!(pair[0], pair[1], "footsteps must alternate left/right");
    }

    // Sprint at 5.2 m/s for 1.5 seconds (7.8 m / 1.12 m = ~7 footsteps, faster cadence than walk).
    let mut sprint_steps = 0usize;
    for _ in 0..90 {
        let cue = bridge.evaluate_cues(&AudioCueInput {
            dt_s: dt,
            in_car: false,
            on_foot_speed_mps: 5.2,
            ..AudioCueInput::default()
        });
        if cue.footstep_triggered {
            sprint_steps += 1;
        }
    }
    assert!(
        sprint_steps > walk_steps,
        "sprinting cadence ({sprint_steps}) should exceed walking cadence ({walk_steps})"
    );

    // Standing still or driving produces zero footsteps.
    let still = bridge.evaluate_cues(&AudioCueInput {
        dt_s: dt,
        in_car: false,
        on_foot_speed_mps: 0.0,
        ..AudioCueInput::default()
    });
    assert!(!still.footstep_triggered);
    assert_eq!(still.footstep_phase, 0.0);
}

#[test]
fn audio_cues_modulate_engine_skid_horn_and_gear_shift() {
    let mut bridge = GameplayAudioBridge::default();

    // Idle vs redline full-load pitch and gain.
    let mut idle_cue = AudioCueSnapshot::default();
    for _ in 0..40 {
        idle_cue = bridge.evaluate_cues(&AudioCueInput {
            dt_s: 1.0 / 60.0,
            in_car: true,
            engine_running: true,
            car_gear: 1,
            car_rpm_norm: 0.0,
            engine_load: 0.0,
            ..AudioCueInput::default()
        });
    }
    let mut high_cue = AudioCueSnapshot::default();
    for _ in 0..40 {
        high_cue = bridge.evaluate_cues(&AudioCueInput {
            dt_s: 1.0 / 60.0,
            in_car: true,
            engine_running: true,
            car_gear: 2,
            car_rpm_norm: 0.92,
            engine_load: 1.0,
            skid_intensity: 0.85,
            horn_pressed: true,
            ..AudioCueInput::default()
        });
    }

    assert!(idle_cue.engine_active);
    assert!(high_cue.engine_active);
    assert!(
        high_cue.engine_pitch > idle_cue.engine_pitch + 0.8,
        "redline pitch ({}) should be much higher than idle ({})",
        high_cue.engine_pitch,
        idle_cue.engine_pitch
    );
    assert!(high_cue.engine_gain > idle_cue.engine_gain + 0.3);
    assert!(high_cue.skid_active && high_cue.skid_gain > 0.3);
    assert!(high_cue.horn_active && high_cue.horn_gain > 0.5);

    // Release horn -> horn_stopped edge fires.
    let released = bridge.evaluate_cues(&AudioCueInput {
        dt_s: 1.0 / 60.0,
        in_car: true,
        engine_running: true,
        car_gear: 2,
        horn_pressed: false,
        ..AudioCueInput::default()
    });
    assert!(!released.horn_active);
    assert!(released.horn_stopped);
}

#[test]
fn sync_gameplay_audio_and_clean_release_preserve_zero_mission_owned_counts() {
    let fixture = TempAudioFixture::new("zero-leak");
    fixture.write("Sounds/engine_loop.wav", &make_sine_wav(22_050, 110.0, 250));
    fixture.write("Sounds/horn.wav", &make_sine_wav(22_050, 440.0, 200));
    fixture.write("Sounds/footstep.wav", &make_sine_wav(22_050, 220.0, 120));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();

    // Attach bridge-owned sounds from the installation.
    assert!(bridge
        .attach_owned_sound_from_installation(
            GameplayAudioSlot::Engine,
            session.audio(),
            &installation,
            "Sounds/engine_loop.wav",
        )
        .unwrap());
    assert!(bridge
        .attach_owned_sound_from_installation(
            GameplayAudioSlot::Horn,
            session.audio(),
            &installation,
            "Sounds/horn.wav",
        )
        .unwrap());
    assert!(bridge
        .attach_owned_sound_from_installation(
            GameplayAudioSlot::Footstep,
            session.audio(),
            &installation,
            "Sounds/footstep.wav",
        )
        .unwrap());
    // Missing optional file returns Ok(false) and leaks zero sounds.
    assert!(!bridge
        .attach_owned_sound_from_installation(
            GameplayAudioSlot::Skid,
            session.audio(),
            &installation,
            "Sounds/does_not_exist.wav",
        )
        .unwrap());
    assert_eq!(bridge.owned_sound_count(), 3);
    assert_eq!(session.audio().live_sound_count().unwrap(), 3);

    // Sync driving audio (engine + horn) and verify live PCM mixing produces output.
    let report = sync_gameplay_audio(
        &mut session,
        &mut bridge,
        &AudioCueInput {
            dt_s: 0.05,
            in_car: true,
            engine_running: true,
            car_speed_mps: 12.0,
            car_gear: 2,
            car_rpm_norm: 0.75,
            engine_load: 0.85,
            horn_pressed: true,
            player_pos: [0.0, 0.0, 0.0],
            camera_pos: [0.0, 2.0, -5.0],
            camera_target: [0.0, 1.0, 0.0],
            ..AudioCueInput::default()
        },
    )
    .unwrap();
    assert!(report.listener_updated);
    assert!(report.engine_synced);
    assert!(report.horn_synced);
    assert!(session.audio().listener_present().unwrap());

    let mut pcm = vec![0.0_f32; 512];
    session.audio().mix_stereo(22_050, &mut pcm).unwrap();
    let energy: f32 = pcm.iter().map(|s| s * s).sum();
    assert!(
        energy > 1e-4,
        "expected audible mixed engine/horn PCM, got {energy}"
    );

    // Sync on-foot walking to trigger footstep audio.
    let mut footstep_synced = false;
    for _ in 0..30 {
        let r = sync_gameplay_audio(
            &mut session,
            &mut bridge,
            &AudioCueInput {
                dt_s: 1.0 / 30.0,
                in_car: false,
                on_foot_speed_mps: 2.6,
                player_pos: [1.0, 0.0, 2.0],
                camera_pos: [1.0, 1.8, -1.5],
                camera_target: [1.0, 1.4, 2.0],
                ..AudioCueInput::default()
            },
        )
        .unwrap();
        if r.footstep_synced {
            footstep_synced = true;
        }
    }
    assert!(
        footstep_synced,
        "expected on-foot footstep sound to trigger"
    );

    // Clean release must free all bridge-owned sounds and clear listener pose.
    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(bridge.owned_sound_count(), 0);
    assert!(!bridge.has_slot(GameplayAudioSlot::Engine));

    let counts = session.owned_counts().unwrap();
    assert_eq!(counts.audio_sounds, 0);
    assert_eq!(counts.audio_voices, 0);
    assert_eq!(counts.audio_sources, 0);
    assert!(!counts.audio_listener_pose);
    assert_eq!(counts, MissionOwnedCounts::default());

    // Terminal session disposal must succeed with zero leaks across all 44 counts.
    session.discard_terminal().unwrap();
}

#[test]
fn borrowed_session_sounds_are_silenced_without_double_release() {
    let fixture = TempAudioFixture::new("borrowed");
    fixture.write("Sounds/motor_taxi.wav", &make_sine_wav(22_050, 95.0, 200));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();

    // Pre-populate an externally-owned sound inside `session.audio()`.
    let external_handle = 0x0042_0001;
    session.audio().create_sound_at(external_handle).unwrap();
    let external_id = session
        .audio()
        .sound_id_from_handle(external_handle)
        .unwrap();
    assert_eq!(
        session
            .audio()
            .open_original_sound(external_handle, "Sounds/motor_taxi.wav", 0, &installation)
            .unwrap(),
        0
    );
    session
        .audio()
        .set_sound_kind(&external_id, SoundKind::Point)
        .unwrap();
    session
        .audio()
        .set_sound_range(&external_id, [4.0, 60.0, 0.3, 0.2])
        .unwrap();

    let mut bridge = GameplayAudioBridge::default();
    let report = sync_gameplay_audio(
        &mut session,
        &mut bridge,
        &AudioCueInput {
            dt_s: 0.05,
            in_car: true,
            engine_running: true,
            car_gear: 1,
            car_rpm_norm: 0.6,
            engine_load: 0.7,
            ..AudioCueInput::default()
        },
    )
    .unwrap();
    assert!(report.engine_synced);
    assert_eq!(bridge.owned_sound_count(), 0);
    assert!(session
        .audio()
        .sound_is_playing(&external_id, PlaybackQuery::Logical)
        .unwrap());

    // Releasing the bridge silences the borrowed sound without releasing it.
    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert!(session.audio().owns(external_handle));
    assert!(!session
        .audio()
        .sound_is_playing(&external_id, PlaybackQuery::Logical)
        .unwrap());

    // External owner still cleanly releases its own sound, leaving 0 leaks.
    session.audio().release_sound(&external_id).unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
    session.discard_terminal().unwrap();
}

#[test]
fn downshifts_cleanly_while_coasting_and_chassis_pose_is_bounded() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut state = VehicleDriveState::new(&params);
    state.gear = 3;
    state.target_gear = 3;
    state.speed_mps = 22.0;
    state.rpm = 3100.0;

    // Coast and gently brake until stopped: must downshift 3 -> 2 -> 1.
    let mut seen = vec![state.gear];
    for _ in 0..(8 * 60) {
        let out = step_vehicle_drive(&mut state, &params, 0.0, 0.25, false, 0.0, 1.0 / 60.0);
        if seen.last().copied() != Some(out.gear) {
            seen.push(out.gear);
        }
        if out.speed_mps <= 0.5 && out.gear == 1 {
            break;
        }
    }
    assert!(
        seen.contains(&3) && seen.contains(&2) && seen.contains(&1),
        "expected clean 3->2->1 downshift sequence, got {seen:?}"
    );

    let (dir, roll) = chassis_direction_and_roll(0.0, 0.1, 0.08, -0.10);
    assert!(dir[1] > 0.12 && dir[2] > 0.9);
    assert!((roll - (-0.10)).abs() < 1e-5);
}

#[test]
fn music_mixing_applies_gain_wraps_around_and_clears() {
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(1.0, 1.0);
    assert!(!bridge.has_music());

    // 2 stereo frames: (0.4, -0.4), (0.8, -0.2), plus an extra trailing odd sample
    // that `set_music_pcm` must drop cleanly.
    bridge.set_music_pcm(vec![0.4, -0.4, 0.8, -0.2, 0.99], 0.5);
    assert!(bridge.has_music());
    assert!((bridge.music_gain() - 0.5).abs() < 1e-6);

    // Mix 3 stereo frames (wraps around after frame 2) on top of existing engine audio.
    let mut out = vec![0.1, 0.1, -0.1, 0.0, 0.9, -0.9];
    let mixed = bridge.mix_music_into(&mut out);
    assert_eq!(mixed, 3);
    assert!((out[0] - 0.3).abs() < 1e-5); // 0.1 + 0.4 * 0.5
    assert!((out[1] - (-0.1)).abs() < 1e-5); // 0.1 + (-0.4) * 0.5
    assert!((out[2] - 0.3).abs() < 1e-5); // -0.1 + 0.8 * 0.5
    assert!((out[3] - (-0.1)).abs() < 1e-5); // 0.0 + (-0.2) * 0.5
    assert!((out[4] - 1.0).abs() < 1e-5); // 0.9 + 0.4 * 0.5 -> clamped to 1.0
    assert!((out[5] - (-1.0)).abs() < 1e-5); // -0.9 + (-0.4) * 0.5 -> clamped to -1.0

    bridge.clear_music();
    assert!(!bridge.has_music());
    let mut silent = vec![0.0_f32; 4];
    assert_eq!(bridge.mix_music_into(&mut silent), 0);
    assert_eq!(silent, vec![0.0_f32; 4]);
}

#[test]
fn voice_oneshot_ducks_music_auto_finishes_and_clears() {
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(1.0, 1.0);
    assert!(!bridge.has_voice());

    // Steady looping music (0.4, -0.4) at gain 1.0.
    bridge.set_music_pcm(vec![0.4, -0.4], 1.0);
    // Two-frame one-shot voice clip (plus trailing odd sample dropped cleanly).
    bridge.play_voice_pcm(vec![0.3, -0.2, 0.5, -0.1, 0.99], 1.0);
    assert!(bridge.has_voice());

    // Mix 3 stereo frames: frames 0..2 duck music to 0.45 + add voice; frame 2 resumes full music.
    let mut out = vec![0.0_f32; 6];
    let mixed = bridge.mix_music_into(&mut out);
    assert_eq!(mixed, 3);
    assert!(!bridge.has_voice(), "voice must auto-finish at end of PCM");

    // Frame 0: 0.4 * 0.45 + 0.3 = 0.48, -0.4 * 0.45 - 0.2 = -0.38
    assert!((out[0] - 0.48).abs() < 1e-5);
    assert!((out[1] - (-0.38)).abs() < 1e-5);
    // Frame 1: 0.4 * 0.45 + 0.5 = 0.68, -0.4 * 0.45 - 0.1 = -0.28
    assert!((out[2] - 0.68).abs() < 1e-5);
    assert!((out[3] - (-0.28)).abs() < 1e-5);
    // Frame 2: voice finished -> unducked music (0.4, -0.4)
    assert!((out[4] - 0.4).abs() < 1e-5);
    assert!((out[5] - (-0.4)).abs() < 1e-5);

    // Voice-only playback without music mixes exactly the voice length and stops.
    bridge.clear_music();
    bridge.play_voice_pcm(vec![0.25, -0.25], 1.5);
    assert!(bridge.has_voice());
    let mut voice_only = vec![0.1, -0.1, 0.2, -0.2];
    assert_eq!(bridge.mix_music_into(&mut voice_only), 1);
    assert!(!bridge.has_voice());
    assert!((voice_only[0] - 0.475).abs() < 1e-5); // 0.1 + 0.25 * 1.5
    assert!((voice_only[1] - (-0.475)).abs() < 1e-5);
    assert!((voice_only[2] - 0.2).abs() < 1e-5); // untouched
    assert!((voice_only[3] - (-0.2)).abs() < 1e-5);

    // Explicit clear_voice stops playback immediately.
    bridge.play_voice_pcm(vec![0.5, 0.5, 0.5, 0.5], 1.0);
    assert!(bridge.has_voice());
    bridge.clear_voice();
    assert!(!bridge.has_voice());
    let mut silent = vec![0.0_f32; 4];
    assert_eq!(bridge.mix_music_into(&mut silent), 0);
}

#[test]
fn sfx_gunshot_car_door_and_siren_sync_and_release_cleanly() {
    let fixture = TempAudioFixture::new("sfx-clips");
    fixture.write("Sounds/colt_l.wav", &make_sine_wav(22_050, 320.0, 150));
    fixture.write("Sounds/t-door.wav", &make_sine_wav(22_050, 180.0, 150));
    fixture.write("Sounds/sirene1.wav", &make_sine_wav(22_050, 660.0, 200));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();

    assert_eq!(
        bridge.attach_default_sfx_from_installation(session.audio(), &installation),
        3
    );
    assert!(bridge.has_slot(GameplayAudioSlot::Gunshot));
    assert!(bridge.has_slot(GameplayAudioSlot::CarDoor));
    assert!(bridge.has_slot(GameplayAudioSlot::Siren));
    assert_eq!(bridge.owned_sound_count(), 3);

    // Trigger gunshot + car door one-shots and enable looping siren.
    bridge.trigger_gunshot();
    bridge.trigger_car_door();
    bridge.set_siren(true);
    assert!(bridge.siren_active());

    let report = sync_gameplay_audio(
        &mut session,
        &mut bridge,
        &AudioCueInput {
            dt_s: 0.05,
            player_pos: [0.0, 0.0, 0.0],
            camera_pos: [0.0, 1.8, -4.0],
            camera_target: [0.0, 1.0, 0.0],
            ..AudioCueInput::default()
        },
    )
    .unwrap();
    assert!(report.cues.gunshot_triggered);
    assert!(report.cues.car_door_triggered);
    assert!(report.cues.siren_active);
    assert!(report.gunshot_synced);
    assert!(report.car_door_synced);
    assert!(report.siren_synced);

    // Next sync consumes one-shots while siren stays active until disabled.
    let next = sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(!next.cues.gunshot_triggered);
    assert!(!next.cues.car_door_triggered);
    assert!(next.cues.siren_active);

    let mut pcm = vec![0.0_f32; 512];
    session.audio().mix_stereo(22_050, &mut pcm).unwrap();
    let energy: f32 = pcm.iter().map(|s| s * s).sum();
    assert!(energy > 1e-4, "expected audible SFX PCM, got {energy}");

    bridge.set_siren(false);
    let stopped =
        sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(!stopped.cues.siren_active);

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(bridge.owned_sound_count(), 0);
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
    session.discard_terminal().unwrap();
}

#[test]
fn spatial_distance_gain_monotonicity_clamping_and_nan_inf_safety() {
    // Non-finite, negative, and invalid reference/max bounds safely return 0.0.
    assert_eq!(spatial_distance_gain(f32::NAN, 6.0, 48.0), 0.0);
    assert_eq!(spatial_distance_gain(f32::INFINITY, 6.0, 48.0), 0.0);
    assert_eq!(spatial_distance_gain(f32::NEG_INFINITY, 6.0, 48.0), 0.0);
    assert_eq!(spatial_distance_gain(-0.01, 6.0, 48.0), 0.0);
    assert_eq!(spatial_distance_gain(10.0, f32::NAN, 48.0), 0.0);
    assert_eq!(spatial_distance_gain(10.0, 6.0, f32::INFINITY), 0.0);
    assert_eq!(spatial_distance_gain(10.0, 0.0, 48.0), 0.0);
    assert_eq!(spatial_distance_gain(10.0, 6.0, 0.0), 0.0);

    // Inside ref_distance clamps to 1.0; at or beyond max_distance returns 0.0.
    assert_eq!(spatial_distance_gain(0.0, 6.0, 48.0), 1.0);
    assert_eq!(spatial_distance_gain(3.0, 6.0, 48.0), 1.0);
    assert_eq!(spatial_distance_gain(6.0, 6.0, 48.0), 1.0);
    assert_eq!(spatial_distance_gain(48.0, 6.0, 48.0), 0.0);
    assert_eq!(spatial_distance_gain(120.0, 6.0, 48.0), 0.0);

    // Strictly monotonic inverse-distance decay between ref_distance and max_distance.
    let distances = [6.0_f32, 9.0, 14.0, 22.0, 34.0, 47.5, 48.0];
    let gains: Vec<f32> = distances
        .iter()
        .map(|&d| spatial_distance_gain(d, 6.0, 48.0))
        .collect();
    for &g in &gains {
        assert!(g.is_finite() && (0.0..=1.0).contains(&g));
    }
    for pair in gains.windows(2) {
        assert!(
            pair[0] > pair[1],
            "expected strict monotonic decay, got {} -> {}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn master_volume_levels_silence_at_zero_and_produce_audio_at_unity() {
    let mut bridge = GameplayAudioBridge::default();
    assert!((bridge.music_volume - 0.75).abs() < 1e-6);
    assert!((bridge.sfx_volume - 0.85).abs() < 1e-6);

    // Verify clamping and non-finite guarding.
    bridge.set_volume_levels(2.5, -1.0);
    assert_eq!(bridge.music_volume, 1.0);
    assert_eq!(bridge.sfx_volume, 0.0);
    bridge.set_volume_levels(f32::NAN, f32::INFINITY);
    assert_eq!(bridge.music_volume, 0.0);
    assert_eq!(bridge.sfx_volume, 0.0);

    // Load music, voiceover, and nearby spatial sources.
    bridge.set_music_pcm(vec![0.5, -0.5, 0.4, -0.4], 0.8);
    bridge.play_voice_pcm([0.3, -0.3].repeat(128), 0.9);
    bridge.set_spatial_distances(Some(8.0), Some(10.0), Some(7.0));
    bridge.trigger_gunshot();
    bridge.set_siren(true);

    // Muting both channels silences mixed output and SFX cue gains cleanly.
    bridge.set_volume_levels(0.0, 0.0);
    let muted_cues = bridge.evaluate_cues(&AudioCueInput {
        dt_s: 0.05,
        in_car: true,
        engine_running: true,
        car_rpm_norm: 0.7,
        engine_load: 0.8,
        horn_pressed: true,
        ..AudioCueInput::default()
    });
    assert_eq!(muted_cues.engine_gain, 0.0);
    assert_eq!(muted_cues.horn_gain, 0.0);
    assert_eq!(muted_cues.gunshot_gain, 0.0);
    assert_eq!(muted_cues.siren_gain, 0.0);

    let mut silent_buf = vec![0.0_f32; 512];
    assert_eq!(bridge.mix_music_into(&mut silent_buf), 0);
    let silent_energy: f32 = silent_buf.iter().map(|s| s * s).sum();
    assert_eq!(silent_energy, 0.0);

    // Restoring unity volume levels produces non-zero mixed audio and SFX gains.
    bridge.set_volume_levels(1.0, 1.0);
    bridge.trigger_gunshot();
    let loud_cues = bridge.evaluate_cues(&AudioCueInput {
        dt_s: 0.05,
        in_car: true,
        engine_running: true,
        car_rpm_norm: 0.7,
        engine_load: 0.8,
        horn_pressed: true,
        ..AudioCueInput::default()
    });
    assert!(loud_cues.engine_gain > 0.1);
    assert!(loud_cues.horn_gain > 0.5);
    assert!(loud_cues.gunshot_gain > 0.5);
    assert!(loud_cues.siren_gain > 0.5);

    let mut loud_buf = vec![0.0_f32; 512];
    assert!(bridge.mix_music_into(&mut loud_buf) > 0);
    let loud_energy: f32 = loud_buf.iter().map(|s| s * s).sum();
    assert!(
        loud_energy > 1.0,
        "expected substantial audio energy at unity volume, got {loud_energy}"
    );
}

#[test]
fn spatial_ambient_energy_is_higher_when_traffic_and_tram_are_nearby() {
    let rms_energy = |traffic: Option<f32>, tram: Option<f32>, pursuer: Option<f32>| -> f32 {
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(0.0, 1.0);
        bridge.set_spatial_distances(traffic, tram, pursuer);
        let mut pcm = vec![0.0_f32; 4096];
        bridge.mix_music_into(&mut pcm);
        pcm.iter().map(|s| s * s).sum::<f32>()
    };

    // Traffic: near (6m) > far (36m) > absent (None) == 0.
    let traffic_near = rms_energy(Some(6.0), None, None);
    let traffic_far = rms_energy(Some(36.0), None, None);
    let traffic_absent = rms_energy(None, None, None);
    assert_eq!(traffic_absent, 0.0);
    assert!(
        traffic_far > 0.0,
        "expected audible far traffic rumble, got {traffic_far}"
    );
    assert!(
        traffic_near > traffic_far * 4.0,
        "near traffic energy ({traffic_near}) should exceed far ({traffic_far})"
    );

    // Tram: near (8m) > far (45m) > out-of-range (80m) == 0.
    let tram_near = rms_energy(None, Some(8.0), None);
    let tram_far = rms_energy(None, Some(45.0), None);
    let tram_out = rms_energy(None, Some(80.0), None);
    assert_eq!(tram_out, 0.0);
    assert!(
        tram_far > 0.0,
        "expected audible far tram rumble, got {tram_far}"
    );
    assert!(
        tram_near > tram_far * 4.0,
        "near tram energy ({tram_near}) should exceed far ({tram_far})"
    );

    // Pursuer: near (5m) > far (32m) > absent == 0.
    let pursuer_near = rms_energy(None, None, Some(5.0));
    let pursuer_far = rms_energy(None, None, Some(32.0));
    assert!(
        pursuer_far > 0.0 && pursuer_near > pursuer_far * 4.0,
        "near pursuer energy ({pursuer_near}) should exceed far ({pursuer_far})"
    );
}

#[test]
fn select_authentic_gameplay_sound_paths_rejects_cutscene_foley_and_prefers_loops() {
    // Cutscene foley (`01b_motoron.wav`, `014a_kroky1a.wav`, `8_horn1.wav`, etc.)
    // sorts alphabetically BEFORE authentic loops (`fordt_0.wav`, `horn1.wav`, etc.) —
    // authentic selection MUST reject cutscene foley in favor of real seamless loops.
    let fixture = TempAudioFixture::new("authentic-paths");
    let wav = make_sine_wav(22_050, 120.0, 100);
    for name in [
        "01b_motoron.wav",
        "014a_kroky1a.wav",
        "03c_opendoor.wav",
        "16c_pistenipneu.wav",
        "18_sirena.wav",
        "8_horn1.wav",
        "fordt_0.wav",
        "forda_0.wav",
        "pneu.wav",
        "pneu1.wav",
        "horn1.wav",
        "gear1.wav",
        "t-door.wav",
        "door01op.wav",
        "sirene1.wav",
        "colt_l.wav",
        "revolver_l.wav",
        "step_concrete.wav",
    ] {
        fixture.write(&format!("Sounds/{name}"), &wav);
    }

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let selected = select_authentic_gameplay_sound_paths(&installation);
    assert_eq!(selected.engine.as_deref(), Some("sounds/fordt_0.wav"));
    assert_eq!(selected.skid.as_deref(), Some("sounds/pneu.wav"));
    assert_eq!(selected.horn.as_deref(), Some("sounds/horn1.wav"));
    assert_eq!(selected.gear_shift.as_deref(), Some("sounds/gear1.wav"));
    assert_eq!(selected.car_door.as_deref(), Some("sounds/t-door.wav"));
    assert_eq!(selected.siren.as_deref(), Some("sounds/sirene1.wav"));
    assert_eq!(selected.gunshot.as_deref(), Some("sounds/colt_l.wav"));
    assert_eq!(
        selected.footstep.as_deref(),
        Some("sounds/step_concrete.wav")
    );

    // When no `step*`/`walk*`/`krok*` exists, authentic `c_conc1_1.wav` beats `014a_kroky1a.wav`.
    let retail_like = select_authentic_gameplay_sound_paths_from_catalog(&[
        "sounds/01b_motoron.wav".into(),
        "sounds/014a_kroky1a.wav".into(),
        "sounds/introkrokykob.wav".into(),
        "sounds/c_conc1_1.wav".into(),
        "sounds/forda_0.wav".into(),
        "sounds/slip1.wav".into(),
        "sounds/horn2.wav".into(),
        "sounds/gear2.wav".into(),
        "sounds/door01op.wav".into(),
        "sounds/sirene2.wav".into(),
        "sounds/revolver_l.wav".into(),
    ]);
    assert_eq!(retail_like.engine.as_deref(), Some("sounds/forda_0.wav"));
    assert_eq!(retail_like.skid.as_deref(), Some("sounds/slip1.wav"));
    assert_eq!(retail_like.horn.as_deref(), Some("sounds/horn2.wav"));
    assert_eq!(retail_like.gear_shift.as_deref(), Some("sounds/gear2.wav"));
    assert_eq!(retail_like.car_door.as_deref(), Some("sounds/door01op.wav"));
    assert_eq!(retail_like.siren.as_deref(), Some("sounds/sirene2.wav"));
    assert_eq!(
        retail_like.gunshot.as_deref(),
        Some("sounds/revolver_l.wav")
    );
    assert_eq!(
        retail_like.footstep.as_deref(),
        Some("sounds/c_conc1_1.wav")
    );

    // Safe fallback when only cutscene footstep exists; empty catalog yields None.
    let fallback =
        select_authentic_gameplay_sound_paths_from_catalog(&["sounds/014a_kroky1a.wav".into()]);
    assert_eq!(
        fallback.footstep.as_deref(),
        Some("sounds/014a_kroky1a.wav")
    );
    assert_eq!(
        select_authentic_gameplay_sound_paths_from_catalog(&[]),
        GameplaySoundPaths::default()
    );
}

#[test]
fn engine_rpm_and_four_gear_pitch_modulation_shifts_at_authentic_thresholds() {
    // Pure helper: check 1..=4 gear thresholds (22, 48, 78 km/h) and finite pitch bounds.
    for &(speed_kmh, expected_gear) in &[
        (0.0_f32, 1u8),
        (21.9, 1),
        (22.0, 2),
        (47.9, 2),
        (48.0, 3),
        (77.9, 3),
        (78.0, 4),
        (140.0, 4),
        (f32::NAN, 1),
        (f32::INFINITY, 1),
        (-15.0, 1),
    ] {
        let (gear, pitch) = compute_engine_gear_and_pitch(speed_kmh, 0.8);
        assert_eq!(gear, expected_gear, "wrong gear at {speed_kmh} km/h");
        assert!(
            pitch.is_finite() && (ENGINE_RPM_PITCH_MIN..=ENGINE_RPM_PITCH_MAX).contains(&pitch),
            "pitch {pitch} out of bounds at {speed_kmh} km/h"
        );
    }

    // Verify authentic RPM pitch rev-drop right across each upshift threshold.
    let (_, pre_1_2) = compute_engine_gear_and_pitch(21.5, 1.0);
    let (_, post_1_2) = compute_engine_gear_and_pitch(22.5, 1.0);
    assert!(
        pre_1_2 > post_1_2 + 0.3,
        "expected rev drop across 1->2 upshift: {pre_1_2} -> {post_1_2}"
    );
    let (_, pre_2_3) = compute_engine_gear_and_pitch(47.5, 1.0);
    let (_, post_2_3) = compute_engine_gear_and_pitch(48.5, 1.0);
    assert!(
        pre_2_3 > post_2_3 + 0.3,
        "expected rev drop across 2->3 upshift: {pre_2_3} -> {post_2_3}"
    );
    let (_, pre_3_4) = compute_engine_gear_and_pitch(77.5, 1.0);
    let (_, post_3_4) = compute_engine_gear_and_pitch(78.5, 1.0);
    assert!(
        pre_3_4 > post_3_4 + 0.3,
        "expected rev drop across 3->4 upshift: {pre_3_4} -> {post_3_4}"
    );

    // Live RuntimeAudio + GameplayAudioBridge sweep from 0 to 95 km/h:
    // verifies automatic 1->2->3->4 shifts, GearShift WAV trigger, smooth frequency update,
    // and zero-leak cleanup.
    let fixture = TempAudioFixture::new("rpm-four-gear");
    fixture.write("Sounds/fordt_0.wav", &make_sine_wav(22_050, 95.0, 200));
    fixture.write("Sounds/gear1.wav", &make_sine_wav(22_050, 260.0, 120));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();
    assert_eq!(
        bridge.attach_authentic_sounds_from_installation(session.audio(), &installation),
        2
    );

    let mut seen_gears = Vec::new();
    let mut shift_triggers = 0usize;
    let engine_handle = bridge.engine_slot.as_ref().unwrap().handle;
    for step in 0..=190 {
        let speed_kmh = (step as f32) * 0.5; // 0.0 -> 95.0 km/h over ~6.3 s
        let report = sync_gameplay_audio(
            &mut session,
            &mut bridge,
            &AudioCueInput {
                dt_s: 1.0 / 30.0,
                in_car: true,
                engine_running: true,
                car_speed_mps: speed_kmh / 3.6,
                car_gear: 1,
                car_rpm_norm: 0.4,
                engine_load: 0.85,
                ..AudioCueInput::default()
            },
        )
        .unwrap();
        let g = bridge.current_gear();
        if seen_gears.last().copied() != Some(g) {
            seen_gears.push(g);
        }
        if report.cues.gear_shift_triggered {
            assert!(report.gear_shift_synced);
            shift_triggers += 1;
        }
        let pitch = bridge.engine_rpm_pitch();
        assert!(
            pitch.is_finite() && (ENGINE_RPM_PITCH_MIN..=ENGINE_RPM_PITCH_MAX).contains(&pitch),
            "engine_rpm_pitch {pitch} out of bounds"
        );
        let live_freq = session.audio().sound(engine_handle).unwrap().frequency;
        assert!(
            (live_freq - pitch).abs() < 1e-4,
            "RuntimeAudio frequency ({live_freq}) should match engine_rpm_pitch ({pitch})"
        );
    }

    assert_eq!(seen_gears, vec![1, 2, 3, 4]);
    assert!(
        shift_triggers >= 3,
        "expected at least 3 upshift GearShift triggers (22/48/78 km/h), got {shift_triggers}"
    );

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
    session.discard_terminal().unwrap();
}

#[test]
fn play_voice_track_decodes_pure_rust_wav_and_ducks_music() {
    let fixture = TempAudioFixture::new("voice-track");
    // Retail Mafia 1 Czech voice WAVs are 22,050 Hz mono 16-bit PCM.
    fixture.write("Sounds/02010010.wav", &make_sine_wav(22_050, 340.0, 120));
    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();

    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(1.0, 1.0);
    // Missing track returns false cleanly without touching state.
    assert!(!bridge.play_voice_track(&installation, "sounds/99999999.wav"));
    assert!(!bridge.has_voice());

    // Real PCM WAV decodes in pure Rust (no external ffmpeg) and queues into voice_pcm.
    bridge.set_music_pcm(vec![0.4, -0.4], 1.0);
    assert!(bridge.play_voice_track(&installation, "sounds/02010010.wav"));
    assert!(bridge.has_voice());

    // Mix 512 stereo frames: verify non-zero voice energy and automatic 0.45x music ducking.
    let mut mixed = vec![0.0_f32; 1024];
    let frames = bridge.mix_music_into(&mut mixed);
    assert_eq!(frames, 512);
    // Left channel mean should be centered near ducked music (+0.4 * 0.45 = +0.18),
    // not unducked (+0.40), confirming automatic 0.45x music ducking!
    let mean_l: f32 = mixed.iter().step_by(2).sum::<f32>() / 512.0;
    assert!(
        (mean_l - 0.18).abs() < 0.08,
        "expected music ducked near 0.18 (0.4 * 0.45), got mean_l={mean_l}"
    );
    let energy: f32 = mixed.iter().map(|s| s * s).sum();
    assert!(
        energy > 10.0,
        "expected substantial decoded voice + ducked music energy, got {energy}"
    );
}

#[test]
fn vehicle_drive_and_audio_sanitize_nan_and_inverted_bounds() {
    let mut params = VehicleDriveParams {
        idle_rpm: 6000.0,
        redline_rpm: 1000.0,          // inverted!
        max_reverse_speed_mps: -5.0,  // inverted!
        max_forward_speed_mps: -10.0, // inverted!
        ..VehicleDriveParams::default()
    };
    let torque = params.compute_engine_torque_nm(f32::NAN, 1.0);
    assert!(torque.is_finite());

    let mut state = VehicleDriveState::default();
    let out = step_vehicle_drive(&mut state, &params, 1.0, 0.0, false, 0.0, 0.016);
    assert!(out.speed_mps.is_finite());
    assert!(out.rpm.is_finite());

    params.idle_rpm = f32::NAN;
    params.redline_rpm = f32::NAN;
    params.max_reverse_speed_mps = f32::NAN;
    params.max_forward_speed_mps = f32::NAN;
    assert!(params.compute_engine_torque_nm(2000.0, 0.5).is_finite());
    let mut nan_state = VehicleDriveState::new(&params);
    assert_eq!(nan_state.rpm, DEFAULT_IDLE_RPM);
    nan_state.rpm = f32::NAN;
    let out_zero_dt = step_vehicle_drive(&mut nan_state, &params, 1.0, 0.0, false, 0.0, 0.0);
    assert!(out_zero_dt.rpm.is_finite());
    assert!(out_zero_dt.rpm_norm.is_finite());
    nan_state.rpm = f32::NAN;
    let out_nan = step_vehicle_drive(&mut nan_state, &params, 1.0, 0.0, false, 0.0, 0.016);
    assert!(out_nan.speed_mps.is_finite());
    assert!(out_nan.rpm.is_finite());
    assert!(out_nan.rpm_norm.is_finite());

    // Non-finite PCM samples and audio cue speed never poison mix_music_into or evaluate_cues.
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(1.0, 1.0);
    bridge.set_music_pcm(vec![f32::NAN, f32::INFINITY, 0.25, f32::NEG_INFINITY], 1.0);
    bridge.play_voice_pcm(vec![f32::NAN, 0.5, f32::INFINITY, -0.5], 1.0);
    let mut out_pcm = vec![f32::NAN, f32::INFINITY, 0.0, 0.0];
    let mixed = bridge.mix_music_into(&mut out_pcm);
    assert_eq!(mixed, 2);
    assert!(out_pcm.iter().all(|s| s.is_finite()));

    let cue_input = AudioCueInput {
        in_car: true,
        engine_running: true,
        handbrake: true,
        car_speed_mps: f32::NAN,
        ..AudioCueInput::default()
    };
    let cues = bridge.evaluate_cues(&cue_input);
    assert!(cues.skid_pitch.is_finite());
    assert!(cues.skid_gain.is_finite());
    assert!(cues.engine_pitch.is_finite());
}

#[test]
fn glass_shatter_sound_selection_and_oneshot_trigger_work_with_zero_leaks() {
    // Reject cutscene foley (`02a_glass.wav`) in favor of clean A0.dta glass/sklo/window/okno WAVs.
    let selected = select_authentic_gameplay_sound_paths_from_catalog(&[
        "sounds/02a_glass.wav".into(),
        "sounds/glass_1.wav".into(),
        "sounds/okno_break.wav".into(),
    ]);
    assert_eq!(
        selected.glass_shatter.as_deref(),
        Some("sounds/glass_1.wav")
    );
    assert_eq!(
        selected.path_for(GameplayAudioSlot::GlassShatter),
        Some("sounds/glass_1.wav")
    );
    assert_eq!(selected.iter_slots().len(), 12);
    assert_eq!(selected.path_for(GameplayAudioSlot::VehicleExplosion), None);

    let czech_selected = select_authentic_gameplay_sound_paths_from_catalog(&[
        "sounds/01_sklo_cut.wav".into(),
        "sounds/rozbite_sklo.wav".into(),
    ]);
    assert_eq!(
        czech_selected.glass_shatter.as_deref(),
        Some("sounds/rozbite_sklo.wav")
    );

    let window_selected =
        select_authentic_gameplay_sound_paths_from_catalog(&["sounds/car_window_hit.wav".into()]);
    assert_eq!(
        window_selected.glass_shatter.as_deref(),
        Some("sounds/car_window_hit.wav")
    );

    // Safe fallback when only cutscene glass WAV exists.
    let fallback =
        select_authentic_gameplay_sound_paths_from_catalog(&["sounds/02a_glass.wav".into()]);
    assert_eq!(
        fallback.glass_shatter.as_deref(),
        Some("sounds/02a_glass.wav")
    );

    // Attach GlassShatter WAV, trigger one-shot playback via sync_gameplay_audio, and release cleanly.
    let fixture = TempAudioFixture::new("glass-shatter-trigger");
    let wav = make_sine_wav(22_050, 1400.0, 100);
    fixture.write("Sounds/glass_1.wav", &wav);

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::new(false),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();
    let attached = bridge.attach_authentic_sounds_from_installation(session.audio(), &installation);
    assert_eq!(attached, 1);
    assert!(bridge.has_slot(GameplayAudioSlot::GlassShatter));

    // Idle frame: no glass shatter triggered.
    let report_idle =
        sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(!report_idle.cues.glass_shatter_triggered);
    assert!(!report_idle.glass_shatter_synced);

    // Triggered frame: plays one-shot GlassShatter and clears pending flag on next frame.
    bridge.trigger_glass_shatter();
    let report_hit =
        sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(report_hit.cues.glass_shatter_triggered);
    assert!(report_hit.cues.glass_shatter_gain > 0.5);
    assert!(report_hit.glass_shatter_synced);

    let report_after =
        sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(!report_after.cues.glass_shatter_triggered);
    assert!(!report_after.glass_shatter_synced);

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(bridge.owned_sound_count(), 0);
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn stereo_pan_gains_left_center_right_max_distance_and_nan_safety() {
    let cam_pos = [0.0, 0.0, 0.0];
    let cam_right = [1.0, 0.0, 0.0];

    // Centered straight ahead (pan == 0.0) -> (atten, atten)
    let (cl, cr) = stereo_pan_gains([0.0, 0.0, 5.0], cam_pos, cam_right, 6.0, 48.0);
    assert!((cl - 1.0).abs() < 1e-5, "expected centered L=1.0, got {cl}");
    assert!((cr - 1.0).abs() < 1e-5, "expected centered R=1.0, got {cr}");

    // Centered at same position as listener -> (1.0, 1.0)
    let (sl, sr) = stereo_pan_gains(cam_pos, cam_pos, cam_right, 6.0, 48.0);
    assert!((sl - 1.0).abs() < 1e-5);
    assert!((sr - 1.0).abs() < 1e-5);

    // Hard left (-X) -> (atten * SQRT_2, 0.0)
    let (ll, lr) = stereo_pan_gains([-5.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0);
    assert!(
        (ll - SQRT_2).abs() < 1e-5,
        "expected hard-left L=SQRT_2, got {ll}"
    );
    assert_eq!(lr, 0.0, "expected hard-left R=0.0, got {lr}");

    // Hard right (+X) -> (0.0, atten * SQRT_2)
    let (rl, rr) = stereo_pan_gains([5.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0);
    assert_eq!(rl, 0.0, "expected hard-right L=0.0, got {rl}");
    assert!(
        (rr - SQRT_2).abs() < 1e-5,
        "expected hard-right R=SQRT_2, got {rr}"
    );

    // Unnormalized cam_right scales cleanly.
    let (rl2, rr2) = stereo_pan_gains([5.0, 0.0, 0.0], cam_pos, [5.0, 0.0, 0.0], 6.0, 48.0);
    assert_eq!(rl2, 0.0);
    assert!((rr2 - SQRT_2).abs() < 1e-5);

    // Beyond max distance -> (0.0, 0.0)
    assert_eq!(
        stereo_pan_gains([60.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0),
        (0.0, 0.0)
    );

    // NaN / Inf / degenerate safety -> (0.0, 0.0)
    assert_eq!(
        stereo_pan_gains([f32::NAN, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0),
        (0.0, 0.0)
    );
    assert_eq!(
        stereo_pan_gains(
            [5.0, 0.0, 0.0],
            [f32::INFINITY, 0.0, 0.0],
            cam_right,
            6.0,
            48.0
        ),
        (0.0, 0.0)
    );
    assert_eq!(
        stereo_pan_gains([5.0, 0.0, 0.0], cam_pos, [0.0, f32::NAN, 0.0], 6.0, 48.0),
        (0.0, 0.0)
    );
    // Zero right vector falls back to centered pan (atten, atten)
    let (zl, zr) = stereo_pan_gains([5.0, 0.0, 0.0], cam_pos, [0.0, 0.0, 0.0], 6.0, 48.0);
    assert!((zl - 1.0).abs() < 1e-5);
    assert!((zr - 1.0).abs() < 1e-5);
}

#[test]
fn spatial_sources_pan_traffic_explosion_and_voice_and_keep_none_voice_centered() {
    let rms_lr = |buf: &[f32]| -> (f32, f32) {
        let mut sum_l = 0.0_f64;
        let mut sum_r = 0.0_f64;
        let frames = buf.len() / 2;
        for chunk in buf.as_chunks::<2>().0 {
            sum_l += f64::from(chunk[0]) * f64::from(chunk[0]);
            sum_r += f64::from(chunk[1]) * f64::from(chunk[1]);
        }
        (
            (sum_l / frames as f64).sqrt() as f32,
            (sum_r / frames as f64).sqrt() as f32,
        )
    };

    // 1. Traffic hard-left vs hard-right
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_spatial_sources(SpatialAudioSources {
        listener_pos: [0.0, 0.0, 0.0],
        listener_right: [1.0, 0.0, 0.0],
        nearest_traffic_pos: Some([-5.0, 0.0, 0.0]),
        ..SpatialAudioSources::default()
    });
    let mut left_buf = vec![0.0_f32; 2048];
    assert_eq!(bridge.mix_music_into(&mut left_buf), 1024);
    let (ll, lr) = rms_lr(&left_buf);
    assert!(
        ll > 0.01 && lr < 1e-5,
        "expected hard-left traffic, got L={ll}, R={lr}"
    );

    // 2. Explosion boom hard-right
    let mut bridge_boom = GameplayAudioBridge::default();
    bridge_boom.set_spatial_sources(SpatialAudioSources {
        listener_pos: [0.0, 0.0, 0.0],
        listener_right: [1.0, 0.0, 0.0],
        ..SpatialAudioSources::default()
    });
    bridge_boom.trigger_explosion_boom(Some([10.0, 0.0, 0.0]));
    let mut boom_buf = vec![0.0_f32; 2048];
    assert_eq!(bridge_boom.mix_music_into(&mut boom_buf), 1024);
    let (bl, br) = rms_lr(&boom_buf);
    assert!(
        br > 0.05 && bl < 1e-5,
        "expected hard-right boom, got L={bl}, R={br}"
    );

    // 3. Voice with voice_pos == None stays centered; voice_pos on right pans right
    let mut bridge_voice = GameplayAudioBridge::default();
    bridge_voice.play_voice_pcm(vec![0.4, 0.4, 0.4, 0.4], 1.0);
    let mut centered_voice = vec![0.0_f32; 4];
    assert_eq!(bridge_voice.mix_music_into(&mut centered_voice), 2);
    assert!((centered_voice[0] - centered_voice[1]).abs() < 1e-6);
    assert!(centered_voice[0] > 0.3);

    bridge_voice.set_spatial_sources(SpatialAudioSources {
        listener_pos: [0.0, 0.0, 0.0],
        listener_right: [1.0, 0.0, 0.0],
        voice_pos: Some([3.0, 0.0, 0.0]),
        ..SpatialAudioSources::default()
    });
    bridge_voice.play_voice_pcm(vec![0.4, 0.4, 0.4, 0.4], 1.0);
    let mut right_voice = vec![0.0_f32; 4];
    assert_eq!(bridge_voice.mix_music_into(&mut right_voice), 2);
    assert_eq!(right_voice[0], 0.0);
    assert!(right_voice[1] > 0.4);
}

#[test]
fn load_and_play_track_path_returns_false_for_missing_track_and_sync_uses_siren_gunshot_pos() {
    let fixture = TempAudioFixture::new("spatial-slots");
    fixture.write("Sounds/sirene1.wav", &make_sine_wav(22_050, 660.0, 200));
    fixture.write("Sounds/colt_l.wav", &make_sine_wav(22_050, 330.0, 120));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();

    assert!(!bridge
        .load_and_play_track_path(&installation, "sounds/music/city_music_01.ogg", 0.7, 5.0,)
        .unwrap());

    assert!(bridge
        .attach_owned_sound_from_installation(
            GameplayAudioSlot::Siren,
            session.audio(),
            &installation,
            SFX_SIREN_PATH,
        )
        .unwrap());
    assert!(bridge
        .attach_owned_sound_from_installation(
            GameplayAudioSlot::Gunshot,
            session.audio(),
            &installation,
            SFX_GUNSHOT_PATH,
        )
        .unwrap());

    bridge.set_spatial_sources(SpatialAudioSources {
        listener_pos: [0.0, 0.0, 0.0],
        listener_right: [1.0, 0.0, 0.0],
        siren_pos: Some([-12.0, 0.0, 0.0]),
        gunshot_pos: Some([15.0, 0.0, 0.0]),
        ..SpatialAudioSources::default()
    });
    bridge.set_siren(true);
    bridge.trigger_gunshot();

    let report = sync_gameplay_audio(
        &mut session,
        &mut bridge,
        &AudioCueInput {
            dt_s: 0.05,
            player_pos: [0.0, 0.0, 0.0],
            camera_pos: [0.0, 2.0, -5.0],
            camera_target: [0.0, 2.0, 0.0],
            ..AudioCueInput::default()
        },
    )
    .unwrap();
    assert!(report.siren_synced);
    assert!(report.gunshot_synced);

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn trigger_gunshot_for_item_differentiates_pitch_and_dedicated_weapon_samples() {
    // 1. Fallback pitch differentiation when only `colt_l.wav` is present.
    let fallback_fixture = TempAudioFixture::new("per-weapon-fallback");
    fallback_fixture.write("Sounds/colt_l.wav", &make_sine_wav(22_050, 320.0, 120));

    let installation = lhr_assets::Installation::open(&fallback_fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fallback_fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();
    assert_eq!(
        bridge.attach_authentic_sounds_from_installation(session.audio(), &installation),
        1
    );
    assert!(bridge.has_slot(GameplayAudioSlot::Gunshot));
    assert!(!bridge.has_weapon_gunshot_slot(GAMEITEM_THOMPSON_1928));

    let expected_pitches = [
        (GAMEITEM_COLT_1911, 1.00_f32),
        (GAMEITEM_COLT_DETECTIVE, 1.06_f32),
        (GAMEITEM_THOMPSON_1928, 1.12_f32),
        (GAMEITEM_PUMP_SHOTGUN, 0.68_f32),
        (GAMEITEM_SAWED_OFF, 0.68_f32),
        (GAMEITEM_MOSIN_NAGANT, 0.78_f32),
        (GAMEITEM_SPRINGFIELD, 0.78_f32),
        (GAMEITEM_SW_MODEL_27, 0.85_f32),
        (GAMEITEM_BASEBALL_BAT, 1.25_f32),
        (999, 1.00_f32), // unknown item_id falls back cleanly without panicking
    ];
    for (item_id, expected_pitch) in expected_pitches {
        bridge.trigger_gunshot_for_item(item_id);
        let report =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(report.cues.gunshot_triggered);
        assert!(report.gunshot_synced);
        assert!(
            (report.cues.gunshot_pitch - expected_pitch).abs() < 1e-5,
            "item_id {item_id}: expected pitch {expected_pitch}, got {}",
            report.cues.gunshot_pitch
        );
        let gunshot_handle = bridge.gunshot_slot.as_ref().unwrap().handle;
        let live_freq = session.audio().sound(gunshot_handle).unwrap().frequency;
        assert!(
            (live_freq - expected_pitch).abs() < 1e-5,
            "item_id {item_id}: expected RuntimeAudio frequency {expected_pitch}, got {live_freq}"
        );
    }

    // Backwards-compatible `trigger_gunshot()` delegates to Colt 1911 (1.0x pitch).
    bridge.trigger_gunshot();
    let colt_report =
        sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(colt_report.cues.gunshot_triggered);
    assert!((colt_report.cues.gunshot_pitch - 1.0).abs() < 1e-5);

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(bridge.owned_sound_count(), 0);
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );

    // 2. Dedicated retail WAV pool when per-weapon WAVs exist in the archive.
    let pool_fixture = TempAudioFixture::new("per-weapon-pool");
    pool_fixture.write("Sounds/colt_l.wav", &make_sine_wav(22_050, 320.0, 100));
    pool_fixture.write("Sounds/tommy_1.wav", &make_sine_wav(22_050, 440.0, 100));
    pool_fixture.write("Sounds/shotgun1.wav", &make_sine_wav(22_050, 160.0, 100));
    pool_fixture.write("Sounds/mosin.wav", &make_sine_wav(22_050, 220.0, 100));
    pool_fixture.write("Sounds/magnum.wav", &make_sine_wav(22_050, 260.0, 100));
    pool_fixture.write("Sounds/melee.wav", &make_sine_wav(22_050, 520.0, 100));

    let pool_inst = lhr_assets::Installation::open(&pool_fixture.0).unwrap();
    let mut pool_session = MissionLoadSession::new(
        lhr_assets::Installation::open(&pool_fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut pool_bridge = GameplayAudioBridge::default();
    assert_eq!(
        pool_bridge.attach_authentic_sounds_from_installation(pool_session.audio(), &pool_inst),
        6
    );
    assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_THOMPSON_1928));
    assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_PUMP_SHOTGUN));
    assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_MOSIN_NAGANT));
    assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_SW_MODEL_27));
    assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_BASEBALL_BAT));

    for item_id in [
        GAMEITEM_COLT_1911,
        GAMEITEM_THOMPSON_1928,
        GAMEITEM_PUMP_SHOTGUN,
        GAMEITEM_MOSIN_NAGANT,
        GAMEITEM_SW_MODEL_27,
        GAMEITEM_BASEBALL_BAT,
    ] {
        pool_bridge.trigger_gunshot_for_item(item_id);
        let report = sync_gameplay_audio(
            &mut pool_session,
            &mut pool_bridge,
            &AudioCueInput::default(),
        )
        .unwrap();
        assert!(report.cues.gunshot_triggered);
        assert!(report.gunshot_synced);
        assert!(
            (report.cues.gunshot_pitch - 1.0).abs() < 1e-5,
            "dedicated WAV for item_id {item_id} should play at native 1.0 pitch"
        );
    }

    release_gameplay_audio_bridge(&mut pool_session, &mut pool_bridge).unwrap();
    assert_eq!(pool_bridge.owned_sound_count(), 0);
    assert_eq!(
        pool_session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn trigger_reload_and_car_crash_clamp_gain_and_release_cleanly() {
    let selected = select_authentic_gameplay_sound_paths_from_catalog(&[
        "sounds/c_reload.wav".into(),
        "sounds/c1_1.wav".into(),
        "sounds/c2_1.wav".into(),
    ]);
    assert_eq!(
        selected.path_for(GameplayAudioSlot::Reload),
        Some("sounds/c_reload.wav")
    );
    assert_eq!(
        selected.path_for(GameplayAudioSlot::CarCrash),
        Some("sounds/c1_1.wav")
    );

    let fallback_selected = select_authentic_gameplay_sound_paths_from_catalog(&[
        "sounds/colt_r.wav".into(),
        "sounds/crash1.wav".into(),
    ]);
    assert_eq!(
        fallback_selected.path_for(GameplayAudioSlot::Reload),
        Some("sounds/colt_r.wav")
    );
    assert_eq!(
        fallback_selected.path_for(GameplayAudioSlot::CarCrash),
        Some("sounds/crash1.wav")
    );

    let fixture = TempAudioFixture::new("reload-and-crash");
    fixture.write("Sounds/c_reload.wav", &make_sine_wav(22_050, 480.0, 120));
    fixture.write("Sounds/c1_1.wav", &make_sine_wav(22_050, 140.0, 180));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(0.75, 1.0);
    assert_eq!(
        bridge.attach_authentic_sounds_from_installation(session.audio(), &installation),
        2
    );
    assert!(bridge.has_slot(GameplayAudioSlot::Reload));
    assert!(bridge.has_slot(GameplayAudioSlot::CarCrash));

    // Idle frame: neither triggers.
    let idle = sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(!idle.cues.reload_triggered);
    assert!(!idle.reload_synced);
    assert!(!idle.cues.car_crash_triggered);
    assert!(!idle.car_crash_synced);

    // Reload trigger fires once and clears.
    bridge.trigger_reload();
    let reload_rep =
        sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(reload_rep.cues.reload_triggered);
    assert!(reload_rep.cues.reload_gain.is_finite() && reload_rep.cues.reload_gain > 0.5);
    assert!(reload_rep.reload_synced);

    let after_reload =
        sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
    assert!(!after_reload.cues.reload_triggered);
    assert!(!after_reload.reload_synced);

    // Car crash intensity clamping: low/NaN -> 0.2, mid -> 0.6, high/Inf -> 1.0.
    let cases = [
        (-5.0_f32, 0.2_f32),
        (0.05_f32, 0.2_f32),
        (f32::NAN, 0.2_f32),
        (0.6_f32, 0.6_f32),
        (3.5_f32, 1.0_f32),
        (f32::INFINITY, 0.2_f32),
    ];
    for (raw_intensity, expected_gain) in cases {
        bridge.trigger_car_crash(raw_intensity);
        let crash_rep =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(crash_rep.cues.car_crash_triggered);
        assert!(crash_rep.car_crash_synced);
        assert!(crash_rep.cues.car_crash_gain.is_finite());
        assert!(
            (crash_rep.cues.car_crash_gain - expected_gain).abs() < 1e-5,
            "raw intensity {raw_intensity}: expected gain {expected_gain}, got {}",
            crash_rep.cues.car_crash_gain
        );
    }

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(bridge.owned_sound_count(), 0);
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn manual_transmission_holds_selected_gear_and_shifts_on_delta() {
    let mut params = VehicleDriveParams::bolt_taxi_defaults();
    params.max_gear = 4;
    let mut state = VehicleDriveState::new(&params);
    let dt = 1.0 / 60.0;

    let default_input = VehicleDriveInput::default();
    assert!(!default_input.manual_transmission);
    assert_eq!(default_input.manual_shift_delta, 0);

    // 1. In Neutral (gear 0) with manual_transmission=true, pressing brake or throttle
    //    must NOT auto-shift into 1st or Reverse.
    for _ in 0..30 {
        let out = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                manual_transmission: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(out.gear, 0);
        assert!(!out.just_shifted);
        assert!(out.speed_mps.abs() < 1e-4);
    }
    assert!(state.rpm > params.idle_rpm + 500.0);

    for _ in 0..30 {
        let out = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                brake: 1.0,
                manual_transmission: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(out.gear, 0);
        assert!(!out.just_shifted);
        assert!(
            out.speed_mps >= -1e-4,
            "manual neutral must not drive backward on brake"
        );
    }

    // 2. Shift up into 1st gear -> emits just_shifted=true.
    let shift_1 = step_vehicle_drive_with_input(
        &mut state,
        &params,
        VehicleDriveInput {
            throttle: 1.0,
            manual_transmission: true,
            manual_shift_delta: 1,
            ..VehicleDriveInput::default()
        },
        dt,
    );
    assert_eq!(shift_1.gear, 1);
    assert!(shift_1.just_shifted);

    // 3. Hold full throttle in 1st gear for 8 seconds -> must hold 1st (no auto-upshift),
    //    cap speed at 1st gear's speed band, and rev RPM up to redline.
    let gear1_cap_mps =
        (params.redline_rpm / 60.0) * params.wheel_circumference_m() / params.gear_ratio(1);
    let mut last = shift_1;
    for _ in 0..(8 * 60) {
        last = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                manual_transmission: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(last.gear, 1, "manual transmission must not auto-upshift");
        assert!(!last.just_shifted);
    }
    assert!(
        last.speed_mps > gear1_cap_mps * 0.90 && last.speed_mps <= gear1_cap_mps + 0.05,
        "1st gear speed should saturate near {gear1_cap_mps:.2} m/s, got {:.2}",
        last.speed_mps
    );
    assert!(
        last.rpm > params.redline_rpm * 0.92,
        "1st gear should rev near redline {}, got {}",
        params.redline_rpm,
        last.rpm
    );

    // 4. Manual upshift 1 -> 2 -> 3 -> 4 (and clamp at 4th).
    for expected_gear in 2..=4 {
        let shifted = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                manual_transmission: true,
                manual_shift_delta: 1,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(shifted.gear, expected_gear);
        assert!(shifted.just_shifted);
    }
    let clamped_top = step_vehicle_drive_with_input(
        &mut state,
        &params,
        VehicleDriveInput {
            throttle: 1.0,
            manual_transmission: true,
            manual_shift_delta: 1,
            ..VehicleDriveInput::default()
        },
        dt,
    );
    assert_eq!(clamped_top.gear, 4);
    assert!(!clamped_top.just_shifted);

    // Speed climbs well past 1st gear's speed band in higher gear.
    let mut high_speed = clamped_top;
    for _ in 0..(4 * 60) {
        high_speed = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                manual_transmission: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(high_speed.gear, 4);
    }
    assert!(high_speed.speed_mps > gear1_cap_mps + 2.0);

    // 5. Brake to standstill in 4th -> must still hold 4th (no auto-downshift or auto-reverse).
    let mut stopped = high_speed;
    for _ in 0..(4 * 60) {
        stopped = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                brake: 1.0,
                manual_transmission: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(stopped.gear, 4);
    }
    assert!(stopped.speed_mps.abs() < 0.05);

    // 6. Manual downshift 4 -> 3 -> 2 -> 1 -> 0 -> -1 (Reverse) and clamp at -1.
    for expected_gear in [3, 2, 1, 0, -1] {
        let shifted = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                manual_transmission: true,
                manual_shift_delta: -1,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(shifted.gear, expected_gear);
        assert!(shifted.just_shifted);
    }
    let clamped_rev = step_vehicle_drive_with_input(
        &mut state,
        &params,
        VehicleDriveInput {
            manual_transmission: true,
            manual_shift_delta: -1,
            ..VehicleDriveInput::default()
        },
        dt,
    );
    assert_eq!(clamped_rev.gear, -1);
    assert!(!clamped_rev.just_shifted);

    // 7. In Reverse (-1), throttle drives backward.
    let mut rev = clamped_rev;
    for _ in 0..90 {
        rev = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                manual_transmission: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(rev.gear, -1);
    }
    assert!(
        rev.speed_mps < -2.0,
        "Reverse gear with throttle must drive backward, got {}",
        rev.speed_mps
    );
}

#[test]
fn fuel_empty_stalls_engine_blocks_acceleration_and_preserves_coasting_and_braking() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut state = VehicleDriveState::new(&params);
    let dt = 1.0 / 60.0;

    // Default input keeps fuel_empty = false.
    assert!(!VehicleDriveInput::default().fuel_empty);

    // 1. Stationary car with empty fuel must NOT accelerate under full forward throttle or reverse.
    for _ in 0..90 {
        let out = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                fuel_empty: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(out.speed_mps, 0.0, "empty fuel must not accelerate forward");
        assert_eq!(out.rpm, 0.0, "empty fuel must stall engine RPM to 0.0");
        assert_eq!(out.rpm_norm, 0.0);
        assert_eq!(out.engine_load, 0.0);
        assert_eq!(out.applied_throttle, 0.0);
    }
    for _ in 0..45 {
        let out = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                brake: 1.0,
                fuel_empty: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(out.speed_mps, 0.0, "empty fuel must not drive in reverse");
        assert_eq!(out.rpm, 0.0);
    }

    // 2. Moving car that runs out of fuel coasts cleanly without accelerating, and brakes faster when braking.
    let mut coast_state = VehicleDriveState::new(&params);
    coast_state.speed_mps = 12.0;
    coast_state.gear = 2;
    let mut brake_state = coast_state.clone();

    for _ in 0..30 {
        let coast = step_vehicle_drive_with_input(
            &mut coast_state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                fuel_empty: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(coast.rpm, 0.0);
        assert_eq!(coast.applied_throttle, 0.0);

        let braked = step_vehicle_drive_with_input(
            &mut brake_state,
            &params,
            VehicleDriveInput {
                brake: 1.0,
                fuel_empty: true,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(braked.rpm, 0.0);
    }
    assert!(
        coast_state.speed_mps < 12.0 && coast_state.speed_mps > 9.0,
        "coasting car should slow gently via drag, got {}",
        coast_state.speed_mps
    );
    assert!(
        brake_state.speed_mps < coast_state.speed_mps - 3.0,
        "service braking must remain effective with empty fuel (brake={}, coast={})",
        brake_state.speed_mps,
        coast_state.speed_mps
    );

    // 3. Once refueled (fuel_empty: false), engine restarts cleanly and accelerates under throttle.
    let mut refueled_out = VehicleDriveStepOutput::default();
    for _ in 0..90 {
        refueled_out = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                fuel_empty: false,
                ..VehicleDriveInput::default()
            },
            dt,
        );
    }
    assert!(
        refueled_out.speed_mps > 3.0,
        "refueled car must accelerate normally, got {}",
        refueled_out.speed_mps
    );
    assert!(refueled_out.rpm >= params.idle_rpm);
}

#[test]
fn vehicle_sound_bank_resolution_dynamic_switch_and_driving_layers_are_leak_free() {
    assert_eq!(
        VehicleSoundClass::from_model_name("fordt_for.4ds"),
        VehicleSoundClass::BoltModelT
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("bolt_ace"),
        VehicleSoundClass::BoltModelT
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("taxi"),
        VehicleSoundClass::SchubertSix
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("schubert_six"),
        VehicleSoundClass::SchubertSix
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("lassiter_v16"),
        VehicleSoundClass::LassiterV16
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("thor_810"),
        VehicleSoundClass::Thor810
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("silver_fletcher"),
        VehicleSoundClass::SilverFletcher
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("celeste_marque"),
        VehicleSoundClass::CelesteMarque
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("brubaker"),
        VehicleSoundClass::RaceCar
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("trautenberg"),
        VehicleSoundClass::RaceCar
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("car00"),
        VehicleSoundClass::RaceCar
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("boltc"),
        VehicleSoundClass::Truck
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("truck"),
        VehicleSoundClass::Truck
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("bus"),
        VehicleSoundClass::Bus
    );
    assert_eq!(
        VehicleSoundClass::from_model_name("police"),
        VehicleSoundClass::Police
    );

    let catalog: Vec<String> = [
        "sounds/fordt_0.wav",
        "sounds/fordt_x.wav",
        "sounds/fordt_on.wav",
        "sounds/cad_0.wav",
        "sounds/cad_2.wav",
        "sounds/cad_x.wav",
        "sounds/cad_on.wav",
        "sounds/truck_0.wav",
        "sounds/truck_r.wav",
        "sounds/revers1.wav",
        "sounds/air1.1.wav",
        "sounds/pneu.wav",
        "sounds/pneu_race.wav",
        "sounds/pneu_punc.wav",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    let lassiter = resolve_vehicle_sound_bank_from_catalog("lassiter_v16", &catalog);
    assert_eq!(lassiter.class, VehicleSoundClass::LassiterV16);
    assert_eq!(lassiter.idle.as_deref(), Some("sounds/cad_0.wav"));
    assert_eq!(lassiter.accel.as_deref(), Some("sounds/cad_2.wav"));
    assert_eq!(lassiter.decel.as_deref(), Some("sounds/cad_x.wav"));
    assert_eq!(lassiter.reverse.as_deref(), Some("sounds/revers1.wav"));
    assert_eq!(lassiter.wind_road.as_deref(), Some("sounds/air1.1.wav"));
    assert_eq!(
        lassiter.tire_puncture.as_deref(),
        Some("sounds/pneu_punc.wav")
    );
    assert_eq!(lassiter.ignition.as_deref(), Some("sounds/cad_on.wav"));

    let truck = resolve_vehicle_sound_bank_from_catalog("boltc", &catalog);
    assert_eq!(truck.idle.as_deref(), Some("sounds/truck_0.wav"));
    assert_eq!(truck.reverse.as_deref(), Some("sounds/truck_r.wav"));

    // Missing model-specific WAV falls back safely to `fordt_0.wav`.
    let fallback = resolve_vehicle_sound_bank_from_catalog("celeste_marque", &catalog);
    assert_eq!(fallback.class, VehicleSoundClass::CelesteMarque);
    assert_eq!(fallback.idle.as_deref(), Some("sounds/fordt_0.wav"));

    // Dynamic `set_player_vehicle_model` swaps active `RuntimeAudio` engine WAV cleanly with 0 leaks.
    let fixture = TempAudioFixture::new("per-vehicle-bank");
    fixture.write("Sounds/fordt_0.wav", &make_sine_wav(22_050, 90.0, 120));
    fixture.write("Sounds/cad_0.wav", &make_sine_wav(22_050, 130.0, 120));
    fixture.write("Sounds/cad_x.wav", &make_sine_wav(22_050, 75.0, 120));
    fixture.write("Sounds/revers1.wav", &make_sine_wav(22_050, 520.0, 120));
    fixture.write("Sounds/air1.1.wav", &make_sine_wav(22_050, 310.0, 120));
    fixture.write("Sounds/pneu_punc.wav", &make_sine_wav(22_050, 60.0, 120));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(0.0, 1.0);
    assert!(bridge.attach_authentic_sounds_from_installation(session.audio(), &installation) >= 2);
    let initial_owned = bridge.owned_sound_count();
    let initial_handle = bridge.engine_slot.as_ref().unwrap().handle;
    assert_eq!(
        session
            .audio()
            .sound(initial_handle)
            .unwrap()
            .source
            .unwrap()
            .name,
        "sounds/fordt_0.wav"
    );

    bridge.set_player_vehicle_model("lassiter_v16");
    assert_eq!(
        bridge.player_vehicle_sound_class(),
        VehicleSoundClass::LassiterV16
    );
    let _ = sync_gameplay_audio(
        &mut session,
        &mut bridge,
        &AudioCueInput {
            dt_s: 0.1,
            in_car: true,
            engine_running: true,
            car_speed_mps: 20.0,
            car_gear: -1,
            engine_load: 0.05,
            ..AudioCueInput::default()
        },
    )
    .unwrap();
    // Swapped to Lassiter V16 (`cad_0.wav`) without leaking any owned sound handle!
    assert_eq!(bridge.owned_sound_count(), initial_owned);
    let swapped_handle = bridge.engine_slot.as_ref().unwrap().handle;
    assert_eq!(
        session
            .audio()
            .sound(swapped_handle)
            .unwrap()
            .source
            .unwrap()
            .name,
        "sounds/cad_0.wav"
    );
    // Wind/road, off-throttle decel, and reverse whine driving layers all mix cleanly.
    assert!(bridge.driving_wind_gain() > 0.0);
    assert!(bridge.driving_decel_gain() > 0.0);
    assert!(bridge.driving_reverse_gain() > 0.0);
    let mut driving_pcm = vec![0.0_f32; 512];
    assert_eq!(bridge.mix_music_into(&mut driving_pcm), 256);
    assert!(driving_pcm.iter().map(|s| s * s).sum::<f32>() > 1e-4);

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
    session.discard_terminal().unwrap();
}

#[test]
fn footstep_surface_material_mapping_and_surface_wav_pools_work_with_fallback() {
    assert_eq!(FootstepSurface::default(), FootstepSurface::AsphaltConcrete);
    assert_eq!(
        FootstepSurface::from_material_name("asphalt_road"),
        FootstepSurface::AsphaltConcrete
    );
    assert_eq!(
        FootstepSurface::from_material_name("beton_chodnik"),
        FootstepSurface::AsphaltConcrete
    );
    assert_eq!(
        FootstepSurface::from_material_name("grass_park"),
        FootstepSurface::GrassDirt
    );
    assert_eq!(
        FootstepSurface::from_material_name("hlina_cesta"),
        FootstepSurface::GrassDirt
    );
    assert_eq!(
        FootstepSurface::from_material_name("trava01"),
        FootstepSurface::GrassDirt
    );
    assert_eq!(
        FootstepSurface::from_material_name("wood_plank"),
        FootstepSurface::Wood
    );
    assert_eq!(
        FootstepSurface::from_material_name("drevo_molo"),
        FootstepSurface::Wood
    );
    assert_eq!(
        FootstepSurface::from_material_name("metal_grate"),
        FootstepSurface::Metal
    );
    assert_eq!(
        FootstepSurface::from_material_name("plech_strecha"),
        FootstepSurface::Metal
    );
    assert_eq!(
        FootstepSurface::from_material_name("iron_bridge"),
        FootstepSurface::Metal
    );
    assert_eq!(
        FootstepSurface::from_material_name("water_puddle"),
        FootstepSurface::Water
    );
    assert_eq!(
        FootstepSurface::from_material_name("voda_reka"),
        FootstepSurface::Water
    );
    assert_eq!(
        FootstepSurface::from_material_name("unknown_xyz"),
        FootstepSurface::AsphaltConcrete
    );

    let fixture = TempAudioFixture::new("surface-footsteps");
    fixture.write("Sounds/c_conc1_1.wav", &make_sine_wav(22_050, 200.0, 80));
    fixture.write("Sounds/c_grass1.wav", &make_sine_wav(22_050, 260.0, 80));
    fixture.write("Sounds/c_wood1_1.wav", &make_sine_wav(22_050, 320.0, 80));
    fixture.write("Sounds/c_metal1_1.wav", &make_sine_wav(22_050, 540.0, 80));
    fixture.write("Sounds/c_voda1.wav", &make_sine_wav(22_050, 410.0, 80));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&fixture.0).unwrap(),
        Pc24PrecisionState::default(),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();
    assert_eq!(
        bridge.attach_authentic_sounds_from_installation(session.audio(), &installation),
        5
    );
    for surface in FootstepSurface::ALL {
        assert!(
            bridge.has_footstep_surface_slot(surface),
            "missing {surface:?}"
        );
        bridge.set_footstep_surface(surface);
        assert_eq!(bridge.footstep_surface(), surface);
        let mut triggered = false;
        for _ in 0..20 {
            let rep = sync_gameplay_audio(
                &mut session,
                &mut bridge,
                &AudioCueInput {
                    dt_s: 0.05,
                    in_car: false,
                    on_foot_speed_mps: 3.0,
                    ..AudioCueInput::default()
                },
            )
            .unwrap();
            if rep.footstep_synced {
                triggered = true;
                break;
            }
        }
        assert!(triggered, "footstep failed to sync for {surface:?}");
    }

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
    session.discard_terminal().unwrap();
}

#[test]
fn ambient_wav_bank_replaces_procedural_synth_when_archive_wavs_exist() {
    let fixture = TempAudioFixture::new("ambient-wavs");
    // Distinct DC-biased / high-amplitude waveforms so we can verify real WAV playback.
    fixture.write(
        "Sounds/forda_npc.wav",
        &make_pcm16_wav(44_100, &[20_000; 256]),
    );
    fixture.write("Sounds/tram1.wav", &make_pcm16_wav(44_100, &[-20_000; 256]));
    fixture.write("Sounds/m_bell1.wav", &make_sine_wav(44_100, 880.0, 60));
    fixture.write(
        "Sounds/fordv8_npc.wav",
        &make_pcm16_wav(44_100, &[18_000; 256]),
    );
    fixture.write("Sounds/sirene1.wav", &make_sine_wav(44_100, 740.0, 60));
    fixture.write("Sounds/expl1.wav", &make_pcm16_wav(44_100, &[24_000; 128]));

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(0.0, 1.0);
    assert_eq!(
        bridge.load_ambient_wav_bank_from_installation(&installation),
        6
    );
    assert!(bridge.has_ambient_wav_traffic());
    assert!(bridge.has_ambient_wav_tram());
    assert!(bridge.has_ambient_wav_pursuer());
    assert!(bridge.has_ambient_wav_explosion());

    // Real traffic WAV is positive DC; verify hard-left panning uses it.
    bridge.set_spatial_sources(SpatialAudioSources {
        listener_pos: [0.0; 3],
        listener_right: [1.0, 0.0, 0.0],
        nearest_traffic_pos: Some([-4.0, 0.0, 0.0]),
        ..SpatialAudioSources::default()
    });
    let mut out = vec![0.0_f32; 64];
    assert_eq!(bridge.mix_music_into(&mut out), 32);
    assert!(
        out[0] > 0.15 && out[1] == 0.0,
        "expected real positive traffic WAV on L, got {:?}",
        &out[..4]
    );

    // Real explosion WAV plays one-shot and expires cleanly after its exact length.
    let mut expl_bridge = GameplayAudioBridge::default();
    expl_bridge.set_volume_levels(0.0, 1.0);
    expl_bridge.load_ambient_wav_bank_from_installation(&installation);
    expl_bridge.trigger_explosion_boom(None);
    let mut expl_out = vec![0.0_f32; 300];
    let mixed = expl_bridge.mix_music_into(&mut expl_out);
    assert_eq!(mixed, 128);
    assert!(
        expl_out[0] > 0.4,
        "expected real explosion WAV blast, got {}",
        expl_out[0]
    );
}

#[test]
fn four_channel_spatial_voice_pool_pans_concurrencies_ducks_music_and_caps_at_four() {
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(1.0, 1.0);
    bridge.set_listener_pose([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    bridge.set_music_pcm(vec![0.4, 0.4], 1.0);

    // Queue 2 concurrent spatial voices: hard-left (-3, 0, 0) + hard-right (+3, 0, 0)
    // plus a centered narration voice (`None`) and a distant front voice (0, 0, 12).
    bridge.play_spatial_voice(vec![0.3, 0.3, 0.3, 0.3], Some([-3.0, 0.0, 0.0]));
    bridge.play_spatial_voice(vec![0.2, 0.2, 0.2, 0.2], Some([3.0, 0.0, 0.0]));
    bridge.play_spatial_voice(vec![0.1, 0.1], None);
    bridge.play_spatial_voice(vec![0.2, 0.2, 0.2, 0.2], Some([0.0, 0.0, 12.0]));
    assert_eq!(bridge.active_voice_count(), MAX_SPATIAL_VOICE_CHANNELS);
    assert!(bridge.has_voice());

    // Adding a 5th voice evicts the oldest so pool stays capped at 4.
    let mut cap_bridge = bridge.clone();
    cap_bridge.play_spatial_voice(vec![0.05, 0.05], None);
    assert_eq!(cap_bridge.active_voice_count(), MAX_SPATIAL_VOICE_CHANNELS);

    // Mix 3 stereo frames on `bridge`:
    // Frame 0: all 4 voices active + music ducked to 0.45 (0.18).
    //   Left voice (0.3 * SQRT_2) goes only to L; Right voice (0.2 * SQRT_2) goes only to R -> L > R!
    // Frame 1: centered narration finished, left/right/front still active -> still ducked!
    // Frame 2: all voices finished -> music returns unducked (0.4, 0.4)!
    let mut out = vec![0.0_f32; 6];
    assert_eq!(bridge.mix_music_into(&mut out), 3);
    assert!(!bridge.has_voice());
    assert_eq!(bridge.active_voice_count(), 0);
    assert!(
        out[0] > out[1] + 0.10,
        "stronger left voice should exceed right voice on frame 0: L={}, R={}",
        out[0],
        out[1]
    );
    assert!(
        out[2] > out[3] + 0.10,
        "left voice should still exceed right voice on frame 1: L={}, R={}",
        out[2],
        out[3]
    );
    // Unducked music on frame 2 once all 4 spatial voices complete.
    assert!((out[4] - 0.4).abs() < 1e-5, "got {}", out[4]);
    assert!((out[5] - 0.4).abs() < 1e-5, "got {}", out[5]);
}

#[test]
fn six_dof_uphill_slowdown_and_downhill_neutral_roll() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let dt = 1.0 / 60.0;

    // 1. Uphill (`slope_sin = +0.22`) noticeably slows acceleration compared to flat road.
    let mut flat_state = VehicleDriveState::new(&params);
    let mut uphill_state = VehicleDriveState::new(&params);
    let full_throttle = VehicleDriveInput {
        throttle: 1.0,
        ..VehicleDriveInput::default()
    };
    let uphill_env = VehicleDrive6DofInput {
        slope_sin: 0.22,
        ..VehicleDrive6DofInput::default()
    };
    for _ in 0..(4 * 60) {
        step_vehicle_drive_6dof(
            &mut flat_state,
            &params,
            full_throttle,
            VehicleDrive6DofInput::default(),
            dt,
        );
        step_vehicle_drive_6dof(&mut uphill_state, &params, full_throttle, uphill_env, dt);
    }
    assert!(
        uphill_state.speed_mps < flat_state.speed_mps - 3.0,
        "steep uphill must slow car significantly: uphill={}, flat={}",
        uphill_state.speed_mps,
        flat_state.speed_mps
    );

    // 2. Neutral unbraked car on a downhill (`slope_sin = -0.20`) rolls forward smoothly.
    let mut neutral_downhill = VehicleDriveState::new(&params);
    assert_eq!(neutral_downhill.gear, 0);
    let coast_input = VehicleDriveInput::default();
    let downhill_env = VehicleDrive6DofInput {
        slope_sin: -0.20,
        ..VehicleDrive6DofInput::default()
    };
    for _ in 0..(2 * 60) {
        step_vehicle_drive_6dof(
            &mut neutral_downhill,
            &params,
            coast_input,
            downhill_env,
            dt,
        );
    }
    assert!(
        neutral_downhill.speed_mps > 2.5,
        "neutral unbraked car should roll forward downhill, got {}",
        neutral_downhill.speed_mps
    );

    // 3. Neutral unbraked car on an uphill (`slope_sin = +0.20`) rolls backward downhill.
    let mut neutral_uphill = VehicleDriveState::new(&params);
    for _ in 0..(2 * 60) {
        step_vehicle_drive_6dof(&mut neutral_uphill, &params, coast_input, uphill_env, dt);
    }
    assert!(
        neutral_uphill.speed_mps < -2.5,
        "neutral unbraked car on uphill should roll backward, got {}",
        neutral_uphill.speed_mps
    );

    // 4. Holding handbrake keeps a car parked stationary on a steep slope.
    let mut parked = VehicleDriveState::new(&params);
    let handbrake_input = VehicleDriveInput {
        handbrake: true,
        ..VehicleDriveInput::default()
    };
    for _ in 0..60 {
        step_vehicle_drive_6dof(&mut parked, &params, handbrake_input, downhill_env, dt);
    }
    assert!(
        parked.speed_mps.abs() < 0.05,
        "handbrake must hold car stationary on slope, got {}",
        parked.speed_mps
    );
}

#[test]
fn six_dof_airborne_freefall_and_touchdown_landing_impact() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut state = VehicleDriveState::new(&params);
    state.gear = 2;
    state.speed_mps = 16.0;
    state.current_y = 4.0; // 4.0 m crest/bridge drop above ground_y = 0.0

    let dt = 1.0 / 60.0;
    let input = VehicleDriveInput {
        throttle: 0.5,
        ..VehicleDriveInput::default()
    };
    let env = VehicleDrive6DofInput {
        ground_y: Some(0.0),
        ..VehicleDrive6DofInput::default()
    };

    let mut was_airborne = false;
    let mut airborne_frames = 0u32;
    let mut touchdown_impact = 0.0_f32;
    for _ in 0..120 {
        let out = step_vehicle_drive_6dof(&mut state, &params, input, env, dt);
        if out.airborne {
            was_airborne = true;
            airborne_frames += 1;
            assert_eq!(out.landing_impact_mps, 0.0);
            assert_eq!(
                out.applied_throttle, 0.0,
                "airborne car must not apply tire drive force"
            );
        } else if was_airborne && touchdown_impact == 0.0 {
            touchdown_impact = out.landing_impact_mps;
            assert!((out.current_y - 0.0).abs() < 1e-4);
            break;
        }
    }
    assert!(was_airborne, "car 4 m above ground_y must launch airborne");
    assert!(
        (45..=65).contains(&airborne_frames),
        "4 m drop under 9.81 m/s^2 takes ~0.90s (~54 frames), got {airborne_frames}"
    );
    // Expected impact velocity: sqrt(2 * 9.81 * 4.0) ≈ 8.86 m/s.
    assert!(
        touchdown_impact > 7.5 && touchdown_impact < 10.0,
        "expected ~8.86 m/s touchdown impact, got {touchdown_impact}"
    );

    // Next frame on the ground clears transient landing_impact_mps back to 0.0.
    let post = step_vehicle_drive_6dof(&mut state, &params, input, env, dt);
    assert!(!post.airborne);
    assert_eq!(post.landing_impact_mps, 0.0);
}

#[test]
fn six_dof_lateral_drift_on_low_grip_and_handbrake_oversteer() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let dt = 1.0 / 60.0;

    let mut dry_asphalt = VehicleDriveState::new(&params);
    dry_asphalt.gear = 2;
    dry_asphalt.speed_mps = 16.0;
    let mut wet_dirt = dry_asphalt.clone();
    let mut handbrake_drift = dry_asphalt.clone();

    let turn_input = VehicleDriveInput {
        throttle: 0.4,
        steer: 1.0,
        ..VehicleDriveInput::default()
    };
    let hb_input = VehicleDriveInput {
        throttle: 0.0,
        handbrake: true,
        steer: 1.0,
        ..VehicleDriveInput::default()
    };
    let dry_env = VehicleDrive6DofInput {
        surface_grip: SURFACE_GRIP_ASPHALT,
        ..VehicleDrive6DofInput::default()
    };
    let low_grip_env = VehicleDrive6DofInput {
        surface_grip: SURFACE_GRIP_DIRT * SURFACE_GRIP_WET_MULTIPLIER,
        ..VehicleDrive6DofInput::default()
    };

    let mut max_dry_slip = 0.0_f32;
    let mut max_low_grip_slip = 0.0_f32;
    let mut max_hb_slip = 0.0_f32;
    for _ in 0..30 {
        dry_asphalt.speed_mps = 16.0;
        wet_dirt.speed_mps = 16.0;
        handbrake_drift.speed_mps = 16.0;
        let o_dry = step_vehicle_drive_6dof(&mut dry_asphalt, &params, turn_input, dry_env, dt);
        let o_low = step_vehicle_drive_6dof(&mut wet_dirt, &params, turn_input, low_grip_env, dt);
        let o_hb = step_vehicle_drive_6dof(&mut handbrake_drift, &params, hb_input, dry_env, dt);
        max_dry_slip = max_dry_slip.max(o_dry.lateral_slip_mps.abs());
        max_low_grip_slip = max_low_grip_slip.max(o_low.lateral_slip_mps.abs());
        max_hb_slip = max_hb_slip.max(o_hb.lateral_slip_mps.abs());
    }

    assert!(
        max_low_grip_slip > max_dry_slip + 0.5,
        "wet dirt must drift noticeably more than dry asphalt: low={max_low_grip_slip}, dry={max_dry_slip}"
    );
    assert!(
        max_hb_slip > 1.5 && max_hb_slip > max_dry_slip + 0.8,
        "handbrake turn must produce strong lateral drift: hb={max_hb_slip}, dry={max_dry_slip}"
    );
    // World velocity at yaw = 0 combines forward (+Z) and lateral slip (+X) components.
    let world_vel = handbrake_drift.world_velocity_xz(0.0);
    assert!(world_vel[1] > 10.0 && world_vel[0].abs() > 1.0);
}

#[test]
fn six_dof_extreme_lateral_impact_rollover_recovery_and_pit_yaw_spin() {
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let dt = 1.0 / 60.0;

    // 1. PIT / T-bone yaw spin impulse spins the car and damps cleanly back toward zero.
    let mut pit_state = VehicleDriveState::new(&params);
    pit_state.gear = 2;
    pit_state.speed_mps = 14.0;
    let out_pit = step_vehicle_drive_6dof(
        &mut pit_state,
        &params,
        VehicleDriveInput::default(),
        VehicleDrive6DofInput {
            external_yaw_impulse: 4.5,
            ..VehicleDrive6DofInput::default()
        },
        dt,
    );
    assert!(
        out_pit.yaw_rate_rad_s > 3.5 && pit_state.yaw_vel_rps > 3.5,
        "PIT yaw impulse should impart spin rate, got {}",
        out_pit.yaw_rate_rad_s
    );
    assert!(
        !pit_state.flipped,
        "pure yaw spin impulse without extreme lateral shock should not flip car"
    );
    for _ in 0..120 {
        step_vehicle_drive_6dof(
            &mut pit_state,
            &params,
            VehicleDriveInput::default(),
            VehicleDrive6DofInput::default(),
            dt,
        );
    }
    assert!(
        pit_state.yaw_vel_rps.abs() < 0.05,
        "yaw spin velocity should damp out cleanly, got {}",
        pit_state.yaw_vel_rps
    );

    // 2. Extreme lateral T-bone impact triggers rollover beyond ±1.35 rad (`flipped = true`).
    let mut roll_state = VehicleDriveState::new(&params);
    roll_state.gear = 2;
    roll_state.speed_mps = 12.0;
    step_vehicle_drive_6dof(
        &mut roll_state,
        &params,
        VehicleDriveInput::default(),
        VehicleDrive6DofInput {
            external_vel_impulse_xz: [18.0, 0.0], // broadside hit along +right at yaw = 0
            heading_yaw_rad: 0.0,
            ..VehicleDrive6DofInput::default()
        },
        dt,
    );
    for _ in 0..60 {
        step_vehicle_drive_6dof(
            &mut roll_state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                ..VehicleDriveInput::default()
            },
            VehicleDrive6DofInput::default(),
            dt,
        );
    }
    assert!(
        roll_state.flipped && roll_state.rollover_angle_rad.abs() >= ROLLOVER_FLIP_THRESHOLD_RAD,
        "extreme broadside shock must roll car beyond ±1.35 rad: flipped={}, angle={}",
        roll_state.flipped,
        roll_state.rollover_angle_rad
    );
    // While flipped, throttle cannot drive the vehicle forward.
    let flipped_out = step_vehicle_drive_6dof(
        &mut roll_state,
        &params,
        VehicleDriveInput {
            throttle: 1.0,
            ..VehicleDriveInput::default()
        },
        VehicleDrive6DofInput::default(),
        dt,
    );
    assert_eq!(flipped_out.applied_throttle, 0.0);

    // 3. `right_flipped_vehicle` restores upright state cleanly and resumes driving.
    roll_state.right_flipped_vehicle();
    assert!(!roll_state.flipped);
    assert_eq!(roll_state.rollover_angle_rad, 0.0);
    assert_eq!(roll_state.lateral_slip_mps, 0.0);
    assert_eq!(roll_state.yaw_vel_rps, 0.0);
    for _ in 0..60 {
        step_vehicle_drive_6dof(
            &mut roll_state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                ..VehicleDriveInput::default()
            },
            VehicleDrive6DofInput::default(),
            dt,
        );
    }
    assert!(
        roll_state.speed_mps > 2.0,
        "righted vehicle must accelerate normally again, got {}",
        roll_state.speed_mps
    );
}

#[test]
fn detach_slot_if_owned_silences_borrowed_playing_slot() {
    let audio = RuntimeAudio::default();
    audio.set_listener([0.0; 3], [0.0, 0.0, 1.0], None).unwrap();
    let borrowed_handle = 0x2000_u32;
    audio.create_sound_at(borrowed_handle).unwrap();
    let wav = make_pcm16_wav(22_050, &[12_000, -12_000, 12_000, -12_000]);
    assert!(audio
        .open_wav_bytes(borrowed_handle, "borrowed_engine.wav", &wav)
        .unwrap());
    let borrowed_id = audio.sound_id_from_handle(borrowed_handle).unwrap();
    audio
        .set_sound_kind(&borrowed_id, SoundKind::Ambient)
        .unwrap();
    audio.set_sound_looping(&borrowed_id, true).unwrap();
    audio.set_sound_playback(&borrowed_id, true, true).unwrap();
    assert!(audio
        .sound_is_playing(&borrowed_id, crate::runtime_audio::PlaybackQuery::Voice)
        .unwrap());

    let mut bridge = GameplayAudioBridge {
        engine_slot: Some(BoundSoundSlot {
            id: borrowed_id.clone(),
            handle: borrowed_handle,
            owned: false,
        }),
        ..GameplayAudioBridge::default()
    };

    bridge
        .detach_slot_if_owned(GameplayAudioSlot::Engine, &audio)
        .unwrap();
    assert!(bridge.engine_slot.is_none());
    assert!(audio.owns(borrowed_handle));
    assert!(!audio
        .sound_is_playing(&borrowed_id, crate::runtime_audio::PlaybackQuery::Voice)
        .unwrap());
}

#[test]
fn ambient_horn_uses_its_own_position_and_stops_when_lane_clears() {
    let fixture = TempAudioFixture::new("ambient-horn");
    fixture.write(
        "Sounds/klakson01.wav",
        &make_pcm16_wav(44_100, &[16000; 64]),
    );
    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut bridge = GameplayAudioBridge::default();
    bridge.set_volume_levels(0.0, 1.0);
    bridge.load_ambient_wav_bank_from_installation(&installation);
    bridge.set_spatial_sources(SpatialAudioSources {
        traffic_horn_pos: Some([4., 0., 0.]),
        ..Default::default()
    });
    let mut samples = [0.; 256];
    assert_eq!(bridge.mix_music_into(&mut samples), 128);
    assert!(samples
        .as_chunks::<2>()
        .0
        .iter()
        .all(|s| s[1] > 0.01 && s[1] > s[0]));
    bridge.set_spatial_sources(SpatialAudioSources::default());
    let mut silence = [0.; 64];
    assert_eq!(bridge.mix_music_into(&mut silence), 0);
    assert_eq!(silence, [0.; 64]);
}
