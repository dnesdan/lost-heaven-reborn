use super::*;

#[test]
fn duplicate_state_byte_keeps_unnamed_native_value() {
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1000).unwrap();
    audio.set_native_state_byte(0x1000, 0x8f).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x144).unwrap(), 0x8f);
    assert_eq!(
        audio.sound(0x1000).unwrap().state,
        PlaybackState::Native(0x8f)
    );
}

fn wav(samples: &[i16], channels: u16, rate: u32) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + samples.len() as u32 * 2).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * u32::from(channels) * 2).to_le_bytes());
    bytes.extend((channels * 2).to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((samples.len() as u32 * 2).to_le_bytes());
    for sample in samples {
        bytes.extend(sample.to_le_bytes());
    }
    bytes
}

#[test]
fn duplicate_replaces_existing_voice_and_copies_raw_flag_byte() {
    let path = std::env::temp_dir().join(format!(
        "lhr-sound-duplicate-{}-{}",
        std::process::id(),
        crate::frame_lookup::incarnation()
    ));
    std::fs::create_dir_all(path.join("Sounds")).unwrap();
    std::fs::write(path.join("Sounds/a.wav"), wav(&[1, 2, 3, 4], 1, 4)).unwrap();
    std::fs::write(path.join("Sounds/b.wav"), wav(&[4, 3, 2, 1], 1, 4)).unwrap();
    let installation = Installation::open(&path).unwrap();
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1000).unwrap();
    audio.create_sound_at(0x1001).unwrap();
    assert_eq!(
        audio
            .open_original_sound(0x1000, "Sounds/a.wav", 0x10, &installation)
            .unwrap(),
        0
    );
    assert_eq!(
        audio
            .open_original_sound(0x1001, "Sounds/b.wav", 0x10, &installation)
            .unwrap(),
        0
    );
    assert_eq!(audio.live_source_count().unwrap(), 2);
    audio
        .sound_virtual(0x1000, 0x68, &[0.75f32.to_bits()])
        .unwrap();
    assert_eq!(
        audio
            .duplicate_sound_derived(0x1001, 0x1000, &installation)
            .unwrap(),
        0
    );
    let copied = audio.sound(0x1001).unwrap();
    assert_eq!(copied.source.as_ref().unwrap().name, "Sounds/a.wav");
    assert_eq!(copied.volume, 0.75);
    assert_eq!(copied.state, PlaybackState::Native(0xff));
    assert_eq!(audio.live_source_count().unwrap(), 1);
    audio.sound_virtual(0x1001, 0, &[]).unwrap();
    audio.sound_virtual(0x1000, 0, &[]).unwrap();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn loaded_sound_setters_dirty_flags_and_update_drive_duplicate_state() {
    let path = std::env::temp_dir().join(format!(
        "lhr-sound-flags-{}-{}",
        std::process::id(),
        crate::frame_lookup::incarnation()
    ));
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("a.wav"), wav(&[4096; 16], 1, 4)).unwrap();
    let installation = Installation::open(&path).unwrap();
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1000).unwrap();
    audio.create_sound_at(0x1001).unwrap();
    assert_eq!(
        audio
            .open_original_sound(0x1000, "a.wav", 8, &installation)
            .unwrap(),
        0
    );
    assert_eq!(audio.read_sound_word(0x1000, 0x198).unwrap(), 0x218);
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0x21ff);
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    audio.sound_virtual(0x1000, 0x58, &[3]).unwrap();
    audio.sound_virtual(0x1000, 0x6c, &[1]).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x198).unwrap(), 0x318);
    // Loop is a per-sound play flag; its shared source retains its Open flags.
    assert_eq!(
        audio.sound(0x1000).unwrap().source.unwrap().open_flags,
        0x218
    );
    audio.sound_virtual(0x1000, 0x24, &[1]).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0x31ff);
    let mut output = [0.0; 2];
    audio.mix_stereo(4, &mut output).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0);
    assert!(output.iter().all(|sample| *sample > 0.0));
    audio
        .duplicate_sound_derived(0x1001, 0x1000, &installation)
        .unwrap();
    assert_eq!(audio.read_sound_word(0x1001, 0x144).unwrap(), 0);
    for (slot, arguments, bit) in [
        (0x58, vec![1], 0x100),
        (
            0x5c,
            vec![
                2f32.to_bits(),
                20f32.to_bits(),
                0.5f32.to_bits(),
                0.1f32.to_bits(),
            ],
            4,
        ),
        (0x60, vec![0.5f32.to_bits(), 1f32.to_bits()], 0x40),
        (0x64, vec![0.2f32.to_bits()], 0x10),
        (0x68, vec![0.75f32.to_bits()], 8),
        (0x74, vec![1.5f32.to_bits()], 0x20),
    ] {
        audio.sound_virtual(0x1000, slot, &arguments).unwrap();
        assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), bit);
        audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
        assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0);
        audio.sound_virtual(0x1000, slot, &arguments).unwrap();
        assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0);
    }
    audio.set_velocity(0x1000, [1.0, 0.0, 0.0]).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0x2000);
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0);
    audio.sound_virtual(0x1000, 0x6c, &[0]).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x198).unwrap(), 0x218);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn source_open_frequency_conversion_only_applies_to_first_shared_source() {
    let audio = RuntimeAudio::default();
    for handle in 1..=4 {
        audio.create_sound_at(handle).unwrap();
    }
    audio
        .load_sound_with_optional(1, "a.wav", 8, || Ok(Some(wav(&[1; 4], 1, 4))))
        .unwrap();
    audio
        .load_sound_with_optional(2, "A.WAV", 0, || {
            panic!("shared source must not read again")
        })
        .unwrap();
    assert_eq!(audio.read_sound_word(1, 0x198).unwrap(), 0x218);
    assert_eq!(audio.read_sound_word(2, 0x198).unwrap(), 0x218);
    audio
        .load_sound_with_optional(3, "b.wav", 0, || Ok(Some(wav(&[1; 4], 1, 4))))
        .unwrap();
    audio
        .load_sound_with_optional(4, "B.WAV", 8, || {
            panic!("later request cannot upgrade source")
        })
        .unwrap();
    assert_eq!(audio.read_sound_word(3, 0x198).unwrap(), 0x200);
    assert_eq!(audio.read_sound_word(4, 0x198).unwrap(), 0x200);
}

fn loaded() -> RuntimeAudio {
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1000).unwrap();
    let source = Arc::new(
        PcmSource::from_wav("synthetic.wav", &wav(&[0, 8192, 16384, -8192], 1, 4)).unwrap(),
    );
    let mut m = audio.lock().unwrap();
    m.sources
        .insert("synthetic.wav".into(), Arc::downgrade(&source));
    m.sounds.get_mut(&0x1000).unwrap().source = Some(source);
    drop(m);
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    audio.sound_virtual(0x1000, 0x58, &[3]).unwrap();
    audio
}

#[test]
fn pcm_validation_rejects_truncation_bad_align_and_empty() {
    let bytes = wav(&[1, 2], 1, 22050);
    assert_eq!(PcmSource::from_wav("a", &bytes).unwrap().frames(), 2);
    for n in 0..bytes.len() {
        assert!(PcmSource::from_wav("a", &bytes[..n]).is_err());
    }
    let mut bad = bytes.clone();
    bad[32] = 8;
    assert!(PcmSource::from_wav("a", &bad).is_err());
    assert!(PcmSource::from_wav("a", &wav(&[], 1, 22050)).is_err());
}

#[test]
fn actual_slots_play_volume_frequency_loop_seek_release() {
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x24, &[1]).unwrap();
    audio
        .sound_virtual(0x1000, 0x68, &[0.5f32.to_bits()])
        .unwrap();
    let mut out = [0.0; 4];
    audio.mix_stereo(4, &mut out).unwrap();
    assert_eq!(out, [0.0, 0.0, 0.125, 0.125]);
    audio
        .sound_virtual(0x1000, 0x74, &[2.0f32.to_bits()])
        .unwrap();
    audio.mix_stereo(4, &mut out).unwrap();
    assert_eq!(out, [0.25, 0.25, 0.0, 0.0]);
    assert_eq!(audio.sound_virtual(0x1000, 0x54, &[0]).unwrap(), 0);
    audio.sound_virtual(0x1000, 0x6c, &[1]).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    audio.sound_virtual(0x1000, 0x70, &[250]).unwrap();
    audio
        .sound_virtual(0x1000, 0x74, &[1.0f32.to_bits()])
        .unwrap();
    audio.mix_stereo(4, &mut out).unwrap();
    assert_eq!(out, [0.125, 0.125, 0.25, 0.25]);
    audio.sound_virtual(0x1000, 0, &[]).unwrap();
    assert_eq!(audio.live_sound_count().unwrap(), 0);
    assert_eq!(audio.live_source_count().unwrap(), 0);
    assert!(!audio.owns(0x1000));
    audio.create_sound_at(0x1000).unwrap();
    assert!(!audio.sound(0x1000).unwrap().is_playing());
}

#[test]
fn host_master_gain_mutes_pcm_without_stopping_the_live_voice() {
    let audio = loaded();
    let device = audio.clone();
    audio.sound_virtual(0x1000, 0x6c, &[1]).unwrap(); // loop the four-frame fixture
    audio.sound_virtual(0x1000, 0x24, &[1]).unwrap();
    assert_eq!(device.master_gain().unwrap(), 1.0);
    audio.set_master_gain(0.0).unwrap();
    let mut out = [1.0; 8];
    device.mix_stereo(4, &mut out).unwrap();
    assert_eq!(out, [0.0; 8]);
    assert!(audio.sound(0x1000).unwrap().voice_playing);
    assert_eq!(audio.mixed_frames().unwrap(), 4);
    audio.set_master_gain(0.5).unwrap();
    device.mix_stereo(4, &mut out).unwrap();
    assert_eq!(out, [0., 0., 0.125, 0.125, 0.25, 0.25, -0.125, -0.125]);
    assert_eq!(audio.mixed_frames().unwrap(), 8);
    for invalid in [f32::NAN, f32::INFINITY, -0.5, 1.5] {
        assert!(audio.set_master_gain(invalid).is_err());
        assert_eq!(device.master_gain().unwrap(), 0.5);
    }
}

#[test]
fn positioned_sector_sound_resumes_at_elapsed_position() {
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x58, &[1]).unwrap();
    audio
        .sound_virtual(
            0x1000,
            0x5c,
            &[
                1.0f32.to_bits(),
                10.0f32.to_bits(),
                0.5f32.to_bits(),
                0.5f32.to_bits(),
            ],
        )
        .unwrap();
    audio
        .set_position(0x1000, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
        .unwrap();
    audio.add_sector_sound(1, 0x1000).unwrap();
    audio
        .set_listener([0.0; 3], [1.0, 0.0, 0.0], Some(2))
        .unwrap();
    audio.sound_virtual(0x1000, 0x24, &[1]).unwrap();
    let mut out = [0.0; 2];
    audio.mix_stereo(4, &mut out).unwrap();
    assert_eq!(out, [0.0, 0.0]);
    audio
        .set_listener([0.0; 3], [1.0, 0.0, 0.0], Some(1))
        .unwrap();
    audio.mix_stereo(4, &mut out).unwrap();
    assert_eq!(out, [0.0, 0.25]);
    audio.delete_sector_sound(1, 0x1000).unwrap();
    assert!(audio.sound(0x1000).unwrap().sectors.is_empty());
}

fn playing(audio: &RuntimeAudio, real: bool) -> u32 {
    audio
        .sound_virtual(0x1000, 0x54, &[u32::from(real)])
        .unwrap()
}

#[test]
fn replacement_failure_releases_old_voice_source_and_projection() {
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
    audio
        .bind_source_projection(
            "synthetic.wav",
            SourceProjection {
                source: 8,
                name: 16,
            },
        )
        .unwrap();
    assert!(audio
        .load_sound_with(0x1000, "missing.wav", || {
            assert!(audio.sound(0x1000).unwrap().source.is_none());
            assert_eq!(playing(&audio, true), 0);
            Err(AudioError("synthetic missing file".into()))
        })
        .is_err());
    assert_eq!(playing(&audio, false), 0);
    assert_eq!(audio.live_source_count().unwrap(), 0);
    assert_eq!(
        audio.take_unused_source_projections().unwrap(),
        vec![SourceProjection {
            source: 8,
            name: 16
        }]
    );
    assert!(audio.sound(0x1000).unwrap().on);
    audio
        .load_sound_with(0x1000, "replacement.wav", || Ok(wav(&[8192; 4], 1, 4)))
        .unwrap();
    // Open resets snd_flags after its internal SetOn, including pending Play.
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0x21ff);
    audio.mix_stereo(4, &mut [0.0; 2]).unwrap();
    assert_eq!(playing(&audio, true), 0);
    audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
    assert_eq!(playing(&audio, true), 1);
}

#[test]
fn exact_name_preserves_voice_but_case_cache_match_reopens() {
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
    audio.mix_stereo(4, &mut [0.0; 2]).unwrap();
    audio
        .load_sound_with(0x1000, "synthetic.wav", || {
            panic!("exact Open must not read")
        })
        .unwrap();
    assert_eq!(audio.sound(0x1000).unwrap().current_time_ms(), 250);
    // A second owner keeps the case-insensitive source cache alive across release.
    audio.create_sound_at(0x2000).unwrap();
    audio
        .load_sound_with(0x2000, "SYNTHETIC.WAV", || {
            panic!("shared source must not read")
        })
        .unwrap();
    let source = audio.sound(0x2000).unwrap().source.unwrap();
    audio
        .load_sound_with(0x1000, "SYNTHETIC.WAV", || {
            panic!("cache match must not read")
        })
        .unwrap();
    let reopened = audio.sound(0x1000).unwrap();
    assert!(Arc::ptr_eq(&source, reopened.source.as_ref().unwrap()));
    assert_eq!(reopened.current_time_ms(), 0);
    assert!(!reopened.voice_playing);
    assert!(reopened.is_playing());
}

#[test]
fn deferred_play_real_flag_stop_restart_and_loop_restart() {
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x24, &[1]).unwrap();
    assert_eq!(playing(&audio, false), 1);
    assert_eq!(playing(&audio, true), 0);
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(playing(&audio, true), 1);
    audio.mix_stereo(4, &mut [0.0; 4]).unwrap();
    audio.sound_virtual(0x1000, 0x6c, &[1]).unwrap();
    let mut output = [0.0; 4];
    audio.mix_stereo(4, &mut output).unwrap();
    assert_eq!(output, [0.0, 0.0, 0.25, 0.25]);
    audio.sound_virtual(0x1000, 0x24, &[0]).unwrap();
    assert_eq!((playing(&audio, false), playing(&audio, true)), (0, 0));
    assert_eq!(audio.read_sound_word(0x1000, 0x144).unwrap(), 1);
    audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
    assert_eq!(audio.sound(0x1000).unwrap().current_time_ms(), 0);
}

#[test]
fn no_camera_waits_and_sector_none_is_not_an_unrestricted_camera() {
    let audio = loaded();
    audio.clear_listener().unwrap();
    audio.sound_virtual(0x1000, 0x24, &[1]).unwrap();
    assert_eq!(audio.sound(0x1000).unwrap().state, PlaybackState::NoCamera);
    audio.mix_stereo(4, &mut [0.0; 4]).unwrap();
    assert_eq!(playing(&audio, true), 0);
    audio.add_sector_sound(7, 0x1000).unwrap();
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(audio.sound(0x1000).unwrap().state, PlaybackState::Pause);
    assert_eq!(playing(&audio, true), 0);
    audio
        .set_listener([0.0; 3], [1.0, 0.0, 0.0], Some(7))
        .unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(playing(&audio, true), 1);
}

#[test]
fn paused_seek_keeps_voice_cursor_and_expires_by_logical_clock() {
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
    audio.mix_stereo(4, &mut [0.0; 2]).unwrap();
    audio.add_sector_sound(7, 0x1000).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!((playing(&audio, false), playing(&audio, true)), (1, 0));
    audio.sound_virtual(0x1000, 0x70, &[500]).unwrap();
    assert_eq!(audio.sound_virtual(0x1000, 0x80, &[]).unwrap(), 250);
    audio.mix_stereo(4, &mut [0.0; 4]).unwrap();
    assert_eq!(playing(&audio, false), 0);
    audio
        .set_listener([0.0; 3], [1.0, 0.0, 0.0], Some(7))
        .unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(audio.sound(0x1000).unwrap().state, PlaybackState::Stop);
}

#[test]
fn range_pause_freezes_voice_then_loop_resume_uses_elapsed_time() {
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x58, &[1]).unwrap();
    audio.sound_virtual(0x1000, 0x6c, &[1]).unwrap();
    audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
    audio.mix_stereo(4, &mut [0.0; 2]).unwrap();
    audio
        .set_position(0x1000, [20.0, 0.0, 0.0], [0.0, 0.0, 1.0])
        .unwrap();
    audio.mix_stereo(4, &mut [0.0; 4]).unwrap();
    assert_eq!(audio.sound(0x1000).unwrap().current_time_ms(), 250);
    assert_eq!((playing(&audio, false), playing(&audio, true)), (1, 0));
    audio
        .set_position(0x1000, [0.0; 3], [0.0, 0.0, 1.0])
        .unwrap();
    let mut output = [0.0; 2];
    audio.mix_stereo(4, &mut output).unwrap();
    assert_eq!(output, [-0.25, -0.25]);
    assert_eq!(audio.sound(0x1000).unwrap().current_time_ms(), 0);
}

#[test]
fn world_scale_controls_range_and_derived_cone_fields_follow_setters() {
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x58, &[1]).unwrap();
    audio
        .set_position(0x1000, [15.0, 0.0, 0.0], [0.0, 0.0, 1.0])
        .unwrap();
    audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
    assert_eq!(playing(&audio, true), 0);
    audio.set_world_scale(0x1000, 2.0).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(playing(&audio, true), 1);
    assert_eq!(
        f32::from_bits(audio.read_sound_word(0x1000, 0x174).unwrap()),
        20.0
    );
    audio
        .sound_virtual(0x1000, 0x60, &[1.0f32.to_bits(), 7.0f32.to_bits()])
        .unwrap();
    assert_eq!(
        f32::from_bits(audio.read_sound_word(0x1000, 0x1a4).unwrap()),
        0.5f32.cos()
    );
    assert_eq!(
        f32::from_bits(audio.read_sound_word(0x1000, 0x1a8).unwrap()),
        std::f32::consts::PI
    );
    assert_eq!(
        f32::from_bits(audio.read_sound_word(0x1000, 0x1ac).unwrap()),
        std::f32::consts::FRAC_PI_2.cos()
    );
}

#[test]
fn range_volume_follows_the_three_native_branches_without_clamps() {
    // near=2, mid=6, far=10, mid_volume=0.25.
    assert_eq!(sound_range_volume(0.0, 2.0, 6.0, 10.0, 0.25), 1.0);
    assert_eq!(sound_range_volume(2.0, 2.0, 6.0, 10.0, 0.25), 1.0);
    // Middle branch endpoints are exact: at mid the product vanishes.
    assert_eq!(sound_range_volume(6.0, 2.0, 6.0, 10.0, 0.25), 0.25);
    // Halfway between near and mid: 0.25 + 0.75 * 0.5 = 0.625.
    assert_eq!(sound_range_volume(4.0, 2.0, 6.0, 10.0, 0.25), 0.625);
    // Far endpoint is exact, and past it the native line keeps falling
    // (no host-style clamp at zero): halfway past far is -0.125.
    assert_eq!(sound_range_volume(10.0, 2.0, 6.0, 10.0, 0.25), 0.0);
    assert_eq!(sound_range_volume(12.0, 2.0, 6.0, 10.0, 0.25), -0.125);
    // Degenerate spans follow IEEE division, never a host guard: past a
    // collapsed far the slope is signed infinity (a collapsed mid never
    // divides — `dist <= near` returns 1.0 first).
    assert!(sound_range_volume(11.0, 2.0, 10.0, 10.0, 0.25).is_infinite());
}

#[test]
fn scaled_ranges_are_cached_until_an_eligible_update() {
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1000).unwrap();
    let cached = || {
        [0x16c, 0x174, 0x178, 0x180]
            .map(|offset| f32::from_bits(audio.read_sound_word(0x1000, offset).unwrap()))
    };
    assert_eq!(cached(), [1.0, 10.0, 100.0, 0.0]);
    audio
        .sound_virtual(
            0x1000,
            0x5c,
            &[2f32.to_bits(), 20f32.to_bits(), 0.5f32.to_bits(), 0],
        )
        .unwrap();
    audio.set_world_scale(0x1000, 3.0).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(cached(), [1.0, 10.0, 100.0, 0.0]);
    audio
        .load_sound_with(0x1000, "synthetic.wav", || {
            Ok(wav(&[0, 8192, 16384, -8192], 1, 4))
        })
        .unwrap();
    audio.sound_virtual(0x1000, 0x58, &[3]).unwrap();
    audio.sound_virtual(0x1000, 0x24, &[1]).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(audio.sound(0x1000).unwrap().state, PlaybackState::NoCamera);
    assert_eq!(cached(), [1.0, 10.0, 100.0, 0.0]);
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(cached(), [6.0, 60.0, 3600.0, 33.0]);
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap() & 0x84, 0);
    audio
        .sound_virtual(
            0x1000,
            0x5c,
            &[3f32.to_bits(), 40f32.to_bits(), 0.25f32.to_bits(), 0],
        )
        .unwrap();
    audio.set_world_scale(0x1000, 2.0).unwrap();
    assert_eq!(cached(), [6.0, 60.0, 3600.0, 33.0]);
    audio.clear_listener().unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(cached(), [6.0, 60.0, 3600.0, 33.0]);
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    assert_eq!(cached(), [6.0, 80.0, 6400.0, 24.5]);
    audio.mix_stereo(4, &mut [0.0; 8]).unwrap();
    audio.set_world_scale(0x1000, 4.0).unwrap();
    audio.sound_virtual(0x1000, 0x90, &[]).unwrap();
    // The IsPlaying(false) guard precedes cache refresh too.
    assert_eq!(audio.sound(0x1000).unwrap().state, PlaybackState::Stop);
    assert_eq!(cached(), [6.0, 80.0, 6400.0, 24.5]);
}

#[test]
fn spot_cone_normalizes_zero_and_small_vectors_before_gating() {
    for (listener, direction, audible) in [
        ([0.0; 3], [0.0, 0.0, 1.0], false),
        ([0.0, 0.0, 1e-6], [0.0, 0.0, 1.0], true),
        ([0.0, 0.0, -1e-6], [0.0, 0.0, 1.0], false),
        ([1e-6, 0.0, 1e-6], [1.0, 0.0, 0.0], true),
        ([0.0; 3], [0.0; 3], true),
        ([0.0, 0.0, 1.0], [0.0; 3], false),
    ] {
        let audio = loaded();
        audio.set_position(0x1000, [0.0; 3], direction).unwrap();
        audio.set_listener(listener, [1.0, 0.0, 0.0], None).unwrap();
        audio.sound_virtual(0x1000, 0x58, &[2]).unwrap();
        audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
        assert_eq!(
            playing(&audio, true),
            u32::from(audible),
            "{listener:?} {direction:?}"
        );
    }
    let audio = loaded();
    audio.sound_virtual(0x1000, 0x58, &[2]).unwrap();
    audio
        .sound_virtual(0x1000, 0x64, &[0.25f32.to_bits()])
        .unwrap();
    audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
    let mut output = [0.0; 4];
    audio.mix_stereo(4, &mut output).unwrap();
    assert_eq!(output, [0.0, 0.0, 0.0625, 0.0625]);
    // Finite input that overflows normalization does not silently become a cone decision.
    audio.set_position(0x1000, [0.0; 3], [f32::MAX; 3]).unwrap();
    assert!(audio.sound_virtual(0x1000, 0x90, &[]).is_err());
}
#[test]
fn pin_ctor_default_words_match_native_immediates() {
    // RVA 0x57650 ctor defaults (mafia-re I3d_sound.cpp:34-70).
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1000).unwrap();
    let s = audio.sound(0x1000).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0x208f);
    assert_eq!(audio.read_sound_word(0x1000, 0x144).unwrap(), 1);
    assert_eq!(audio.read_sound_word(0x1000, 0x164).unwrap(), 0);
    assert_eq!(
        audio.read_sound_word(0x1000, 0x168).unwrap(),
        1f32.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x170).unwrap(),
        10f32.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x178).unwrap(),
        100f32.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x17c).unwrap(),
        1f32.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x184).unwrap(),
        0f32.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x188).unwrap(),
        0f32.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x18c).unwrap(),
        1f32.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x194).unwrap(),
        1f32.to_bits()
    );
    assert_eq!(audio.read_sound_word(0x1000, 0x19c).unwrap(), 0);
    assert_eq!(
        audio.read_sound_word(0x1000, 0x1a0).unwrap(),
        std::f32::consts::FRAC_PI_3.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x1a8).unwrap(),
        std::f32::consts::FRAC_PI_2.to_bits()
    );
    assert_eq!(
        audio.read_sound_word(0x1000, 0x1b4).unwrap(),
        (-1f32).to_bits()
    );
    assert!(!s.on && !s.looping && s.source.is_none() && !s.voice_playing);
    assert_eq!(s.state, PlaybackState::Stop);
}
#[test]
fn pin_dtor_stop_before_unlink_with_residue() {
    // RVA 0x577e0 order: stop effect precedes unlink/release; a stale
    // teardown cannot touch a replacement incarnation.
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1000).unwrap();
    let id = audio.sound_id_from_handle(0x1000).unwrap();
    audio.sound_virtual(0x1000, 0x58, &[3]).unwrap();
    audio.sound_virtual(0x1000, 0x24, &[1]).unwrap();
    audio.sound_virtual(0x1000, 0, &[]).unwrap();
    audio.create_sound_at(0x1000).unwrap();
    assert!(audio.set_sound_volume(&id, 0.25).is_err());
    assert_eq!(audio.live_sound_count().unwrap(), 1);
    let cur = audio.sound_id_from_handle(0x1000).unwrap();
    audio.release_sound(&cur).unwrap();
    assert_eq!(audio.live_sound_count().unwrap(), 0);
    assert_eq!(audio.live_voice_count().unwrap(), 0);
    assert_eq!(audio.live_source_count().unwrap(), 0);
}
#[test]
fn pin_open_tail_flags_and_loop_word() {
    // RVA 0x57940 Open tail + RVA 0x58010 loop-word mirror.
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1000).unwrap();
    audio
        .load_sound_with(0x1000, "s.wav", || Ok(wav(&[0, 8192, 16384, -8192], 1, 4)))
        .unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x140).unwrap(), 0x21ff);
    assert_eq!(audio.read_sound_word(0x1000, 0x198).unwrap() & 0x200, 0x200);
    audio.sound_virtual(0x1000, 0x6c, &[1]).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x164).unwrap(), 1);
    assert_eq!(audio.read_sound_word(0x1000, 0x198).unwrap() & 0x100, 0x100);
    audio.sound_virtual(0x1000, 0x6c, &[0]).unwrap();
    assert_eq!(audio.read_sound_word(0x1000, 0x198).unwrap() & 0x100, 0);
}

#[test]
fn doppler_pitch_shift_follows_relative_velocity_and_clamps_safely() {
    let listener_pos = [0.0, 0.0, 0.0];
    let source_pos = [20.0, 0.0, 0.0];

    // Stationary or co-moving => exact 1.0.
    assert_eq!(
        doppler_pitch_factor(source_pos, [0.0; 3], listener_pos, [0.0; 3]),
        1.0
    );
    assert_eq!(
        doppler_pitch_factor(source_pos, [25.0, 0.0, 0.0], listener_pos, [25.0, 0.0, 0.0]),
        1.0
    );

    // Source approaching listener along -X => pitch > 1.0 (343 / (343 - 34.3) = 1.1111).
    let approaching = doppler_pitch_factor(source_pos, [-34.3, 0.0, 0.0], listener_pos, [0.0; 3]);
    assert!(
        (approaching - (343.0 / 308.7)).abs() < 1e-4,
        "got {approaching}"
    );

    // Source receding along +X => pitch < 1.0 (343 / (343 + 34.3) = 0.9091).
    let receding = doppler_pitch_factor(source_pos, [34.3, 0.0, 0.0], listener_pos, [0.0; 3]);
    assert!((receding - (343.0 / 377.3)).abs() < 1e-4, "got {receding}");

    // Listener approaching stationary source => pitch > 1.0.
    let listener_approach =
        doppler_pitch_factor(source_pos, [0.0; 3], listener_pos, [34.3, 0.0, 0.0]);
    assert!(
        (listener_approach - 1.1).abs() < 1e-4,
        "got {listener_approach}"
    );

    // Extreme supersonic velocities never NaN/Inf and stay within 0.65..=1.5.
    assert_eq!(
        doppler_pitch_factor(source_pos, [-10_000.0, 0.0, 0.0], listener_pos, [0.0; 3]),
        DOPPLER_MAX_FACTOR
    );
    assert_eq!(
        doppler_pitch_factor(source_pos, [10_000.0, 0.0, 0.0], listener_pos, [0.0; 3]),
        DOPPLER_MIN_FACTOR
    );
    assert_eq!(
        doppler_pitch_factor(source_pos, [f32::NAN, 0.0, 0.0], listener_pos, [0.0; 3]),
        1.0
    );

    // Live `mix_stereo` advances a point sound faster when approaching vs receding.
    let make_ramp = |vel_x: f32| -> f64 {
        let audio = RuntimeAudio::default();
        audio.create_sound_at(0x1000).unwrap();
        let samples: Vec<i16> = (0..1024).map(|i| (i * 16) as i16).collect();
        audio
            .load_sound_with(0x1000, "doppler.wav", || Ok(wav(&samples, 1, 1000)))
            .unwrap();
        audio.set_listener([0.0; 3], [0.0, 0.0, 1.0], None).unwrap();
        audio.sound_virtual(0x1000, 0x58, &[1]).unwrap(); // Point
        audio
            .sound_virtual(
                0x1000,
                0x5c,
                &[
                    1.0f32.to_bits(),
                    200.0f32.to_bits(),
                    0.5f32.to_bits(),
                    0.5f32.to_bits(),
                ],
            )
            .unwrap();
        audio
            .set_position(0x1000, [30.0, 0.0, 0.0], [1.0, 0.0, 0.0])
            .unwrap();
        audio.set_velocity(0x1000, [vel_x, 0.0, 0.0]).unwrap();
        audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
        let mut out = vec![0.0_f32; 200]; // 100 frames
        audio.mix_stereo(1000, &mut out).unwrap();
        audio.sound(0x1000).unwrap().frame_position
    };
    let pos_still = make_ramp(0.0);
    let pos_approach = make_ramp(-60.0);
    let pos_recede = make_ramp(60.0);
    assert!((pos_still - 100.0).abs() < 1e-5);
    assert!(pos_approach > pos_still + 15.0, "approach={pos_approach}");
    assert!(pos_recede < pos_still - 12.0, "recede={pos_recede}");
}

#[test]
fn catmull_rom_is_exact_at_integers_and_smooth_at_fractional_offsets() {
    assert_eq!(catmull_rom_sample(-0.5, 0.25, 0.75, -0.25, 0.0), 0.25);
    assert!((catmull_rom_sample(0.5, 0.5, 0.5, 0.5, 0.37) - 0.5).abs() < 1e-6);
    assert!((catmull_rom_sample(0.0, 0.25, 0.5, 0.75, 0.5) - 0.375).abs() < 1e-6);
    // On a curved peak (0, 1, 1, 0), Catmull-Rom arches above the chord (> 1.0) at t=0.5.
    let mid = catmull_rom_sample(0.0, 1.0, 1.0, 0.0, 0.5);
    assert!(
        mid > 1.0 && mid < 1.2,
        "expected smooth cubic arch, got {mid}"
    );
}

#[test]
fn soft_limiter_is_bit_identical_up_to_092_and_smoothly_limits_peaks() {
    for &x in &[-0.92_f32, -0.5, -0.125, 0.0, 0.125, 0.5, 0.92] {
        assert_eq!(soft_limit_sample(x).to_bits(), x.to_bits());
    }
    let s1 = soft_limit_sample(1.0);
    let s2 = soft_limit_sample(1.5);
    let s3 = soft_limit_sample(5.0);
    let expected_s1 = 0.92 + 0.08 * ((1.0_f32 - 0.92) / 0.08).tanh();
    assert!((s1 - expected_s1).abs() < 1e-6);
    assert!(s1 > 0.92 && s1 < s2 && s2 < s3 && s3 <= 1.0);
    assert_eq!(soft_limit_sample(-1.5), -s2);
    assert_eq!(soft_limit_sample(f32::NAN), 0.0);
    assert_eq!(soft_limit_sample(f32::INFINITY), 0.0);

    // Live mix of two overlapping loud ambient voices (0.55 each -> sum 1.10 > 0.92)
    // soft-limits smoothly between 0.92 and 1.0 instead of hard-clipping.
    let audio = RuntimeAudio::default();
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    for handle in [0x1000, 0x1001] {
        audio.create_sound_at(handle).unwrap();
        audio
            .load_sound_with(handle, &format!("loud_{handle}.wav"), || {
                Ok(wav(&[18_022; 4], 1, 4)) // ~0.55 each -> sum ~1.10 > 0.92
            })
            .unwrap();
        audio.sound_virtual(handle, 0x58, &[3]).unwrap();
        audio.sound_virtual(handle, 0x88, &[1, 1]).unwrap();
    }
    let mut out = [0.0_f32; 4];
    audio.mix_stereo(4, &mut out).unwrap();
    let expected = soft_limit_sample(18_022.0 / 32_768.0 * 2.0);
    assert!(out[0] > 0.92 && out[0] < 1.0, "got {}", out[0]);
    assert!((out[0] - expected).abs() < 1e-5);
}

#[test]
fn occlusion_lpf_and_schroeder_reverb_bypass_when_zero_and_process_when_enabled() {
    // High-frequency Nyquist-alternating waveform.
    let hf: Vec<i16> = (0..64)
        .map(|i| if i % 2 == 0 { 16_384 } else { -16_384 })
        .collect();
    let run_mix = |occlusion: f32, reverb_gain: f32| -> Vec<f32> {
        let audio = RuntimeAudio::default();
        audio.create_sound_at(0x1000).unwrap();
        audio
            .load_sound_with(0x1000, "hf.wav", || Ok(wav(&hf, 1, 22_050)))
            .unwrap();
        audio
            .set_listener([0.0; 3], [1.0, 0.0, 0.0], Some(7))
            .unwrap();
        audio.sound_virtual(0x1000, 0x58, &[3]).unwrap();
        audio.set_sound_occlusion(0x1000, occlusion).unwrap();
        if reverb_gain > 0.0 {
            audio
                .set_sector_acoustics(
                    7,
                    SectorAcoustics {
                        reverb_gain,
                        reverb_decay: 0.72,
                        occlusion_lpf: 0.0,
                    },
                )
                .unwrap();
        }
        audio.sound_virtual(0x1000, 0x88, &[1, 1]).unwrap();
        let mut out = vec![0.0_f32; 4096];
        audio.mix_stereo(22_050, &mut out).unwrap();
        out
    };

    let dry = run_mix(0.0, 0.0);
    // Dry mix stays exact (0.5, -0.5) on active frames and exact 0.0 after clip ends.
    assert_eq!(dry[0], 0.5);
    assert_eq!(dry[2], -0.5);
    assert!(dry[128..].iter().all(|&s| s == 0.0));

    // Heavy occlusion LPF strongly attenuates high-frequency alternating signal.
    let occluded = run_mix(0.95, 0.0);
    let dry_hf_energy: f32 = dry[..128].iter().map(|s| s * s).sum();
    let occ_hf_energy: f32 = occluded[..128].iter().map(|s| s * s).sum();
    assert!(
        occ_hf_energy < dry_hf_energy * 0.15,
        "expected occlusion LPF to muffle HF energy: dry={dry_hf_energy}, occ={occ_hf_energy}"
    );

    // Sector Schroeder reverb produces a decaying non-zero tail well after the 64-frame impulse ends.
    let wet = run_mix(0.0, 0.65);
    let tail_energy: f32 = wet[200..].iter().map(|s| s * s).sum();
    assert!(
        tail_energy > 1e-4,
        "expected Schroeder reverb tail energy after dry clip ends, got {tail_energy}"
    );
}

#[test]
fn schroeder_allpass_is_unit_magnitude_and_reverb_clears_on_zero_gain() {
    // Exact unit-magnitude Schroeder all-pass preserves impulse energy: sum(h[n]^2) == 1.0.
    let mut ap = AllPassLine::default();
    ap.reset(17);
    let mut energy = 0.0_f64;
    for i in 0..4096 {
        let y = ap.process(if i == 0 { 1.0 } else { 0.0 });
        energy += f64::from(y) * f64::from(y);
    }
    assert!(
        (energy - 1.0).abs() < 1e-5,
        "expected unit-magnitude Schroeder all-pass impulse energy == 1.0, got {energy}"
    );

    // Transitioning reverb_gain -> 0.0 clears delay lines so re-enabling does not replay frozen audio.
    let audio = RuntimeAudio::default();
    audio.create_sound_at(0x1001).unwrap();
    let impulse: Vec<i16> = (0..64).map(|_| 16_384).collect();
    audio
        .load_sound_with(0x1001, "imp.wav", || Ok(wav(&impulse, 1, 22_050)))
        .unwrap();
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    audio.sound_virtual(0x1001, 0x58, &[3]).unwrap();
    audio.set_listener_reverb(0.75, 0.80).unwrap();
    audio.sound_virtual(0x1001, 0x88, &[1, 1]).unwrap();

    let mut wet_block = vec![0.0_f32; 4096];
    audio.mix_stereo(22_050, &mut wet_block).unwrap();
    let wet_energy: f32 = wet_block[200..].iter().map(|s| s * s).sum();
    assert!(wet_energy > 1e-4, "expected active reverb tail");

    // Disable reverb for one block -> delay lines must clear.
    audio.set_listener_reverb(0.0, 0.0).unwrap();
    let mut dry_block = vec![0.0_f32; 512];
    audio.mix_stereo(22_050, &mut dry_block).unwrap();
    assert!(dry_block.iter().all(|&s| s == 0.0));

    // Re-enable reverb with silent input -> zero frozen stale wet audio.
    audio.set_listener_reverb(0.75, 0.80).unwrap();
    let mut after_unmute = vec![0.0_f32; 4096];
    audio.mix_stereo(22_050, &mut after_unmute).unwrap();
    assert!(
        after_unmute.iter().all(|&s| s == 0.0),
        "expected cleared reverb delay lines after mute/unmute"
    );
}
