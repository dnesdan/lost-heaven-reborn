use super::*;
use crate::game_housekeeping::FRAME_TYPE_SOUND;
use crate::mission_resources::{MissionCacheKind, SoundCachePhase};
use crate::runtime_audio::{PlaybackQuery, ISOUND_GENERIC};

fn sound_record(frame: &[u8], file: &[u8], on: bool) -> Vec<u8> {
    let mut record = frame_record(FRAME_TYPE_SOUND, frame, b"holder");
    record.extend(name(file));
    record.extend(1u32.to_le_bytes());
    record.push(u8::from(on));
    for value in [2.0f32, 9., 0.75, 0.5, 1., 2., 0.625, 0.125] {
        record.extend(value.to_le_bytes());
    }
    record.push(1);
    record.extend(0.875f32.to_le_bytes());
    record
}

#[test]
fn blank_sound_records_apply_their_fields_and_the_next_wav_still_opens() {
    let fixture = ScriptTestFixture::new("difference-blank-sound");
    presentation_tests::write_sample_as(&fixture, "Sounds/next.wav");
    let mut records = Vec::new();
    for (frame, file, on) in [
        (b"empty".as_slice(), b"".as_slice(), true),
        (b"spaces", b"   ", false),
        (b"nul", b"\0padding", true),
        (b"sample", b"next.wav", false),
    ] {
        records.extend(chunk(CT_DIFF_FRAME, &sound_record(frame, file, on)));
    }
    fixture.write("diff/sounds.chg", &chunk(CT_DIFF, &records));
    let (mut session, scene, mut scripts) = open(
        &fixture,
        b"commandblock 1\nloaddifferences \"sounds.chg\"\nsetmissionnumber 7\ncommandblock 0\ncleardifferences",
    );
    let initial = session.caches.len(MissionCacheKind::Sound);
    step(&mut session, &mut scripts);
    assert_eq!(scripts.requested_diff_paths, ["sounds.chg"]);
    assert_eq!(session.mission_counters.next_mission_number(), 7);
    assert_eq!(session.game_lists.diff_frames.len(), 4);
    assert!(!session.caches.is_interrupted(MissionCacheKind::Sound));
    assert_eq!(session.caches.len(MissionCacheKind::Sound), initial + 1);
    let holder = find(&session, scene, b"holder").unwrap();
    for (name, on) in [
        (b"empty".as_slice(), true),
        (b"spaces", false),
        (b"nul", true),
    ] {
        let frame = find(&session, scene, name).unwrap();
        assert_eq!(session.arena.links(frame).unwrap().parent, Some(holder));
        assert_eq!(session.arena.graph.frame_is_on(frame).unwrap(), on);
        let key = session.arena.sound_key(frame).unwrap();
        let id = session.arena.sound(key).unwrap().audio_id();
        let audio = session.audio();
        let sound = audio.sound(frame.0).unwrap();
        assert!(sound.source.is_none());
        assert_eq!((sound.sound_type, sound.on), (1, on));
        assert_eq!(sound.range, [2., 9., 0.75, 0.5]);
        assert_eq!(sound.cone, [1., 2.]);
        assert_eq!((sound.volume, sound.out_volume), (0.625, 0.125));
        assert!(sound.looping);
        assert_eq!(sound.frequency, 0.875);
        assert_eq!(audio.sound_duration_ms(id).unwrap(), 0);
        assert!(!audio.sound_is_playing(id, PlaybackQuery::Logical).unwrap());
        assert!(!audio.sound_is_playing(id, PlaybackQuery::Voice).unwrap());
    }
    let frame = find(&session, scene, b"sample").unwrap();
    let key = session.arena.sound_key(frame).unwrap();
    let id = session.arena.sound(key).unwrap().audio_id().clone();
    assert_eq!(session.audio().sound_duration_ms(&id).unwrap(), 256);
    assert!(session
        .caches
        .sound_cache_contains_name(b"next.wav")
        .unwrap());
    step(&mut session, &mut scripts);
    assert!(session.game_lists.diff_frames.is_empty());
    assert!(session.arena.sound(key).is_err());
    finish(session, scripts);
}

#[test]
fn empty_file_is_a_completed_cache_miss_but_a_short_sound_record_still_interrupts() {
    let fixture = ScriptTestFixture::new("difference-short-sound");
    let mut records = dummy(b"prior", b"holder");
    let mut sound = sound_record(b"short", b"", true);
    sound.pop();
    records.extend(chunk(CT_DIFF_FRAME, &sound));
    fixture.write("diff/short.chg", &chunk(CT_DIFF, &records));
    let (mut session, _, mut scripts) = open(&fixture, b"loaddifferences \"short.chg\"\nend");
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert_eq!(scripts.frontiers.len(), 1);
    let failure = &scripts.frontiers[0];
    assert_eq!(failure.opcode, Some(68));
    assert_eq!(failure.stage, RuntimeStage::ProcessInterrupted);
    assert!(failure.reason.contains("Truncated"), "{}", failure.reason);
    assert!(scripts.requested_diff_paths.is_empty());
    assert_eq!(session.game_lists.diff_frames.len(), 1);
    assert!(!session.caches.is_interrupted(MissionCacheKind::Sound));
    let progress = session.caches.sound_open_progress().unwrap();
    assert_eq!(progress.phase, SoundCachePhase::Complete);
    assert_eq!(progress.sound_open_result, Some(ISOUND_GENERIC));
    assert!(progress.name.is_empty());
    assert!(progress.cached_source.is_none());
    finish(session, scripts);
}
