use super::*;
use crate::runtime_audio::{SoundId, SoundKind};

fn scene_sound(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    name: &[u8],
    on: bool,
) -> (SoundKey, SoundId) {
    let key = session.create_sound_frame_for_test();
    add_frame(session, scene, key.frame(), name);
    let id = session.arena.sound(key).unwrap().audio_id().clone();
    let audio = &session.audio;
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    assert_eq!(
        audio
            .open_sound_source(&id, "Sounds/a.wav", 0, &session.installation)
            .unwrap(),
        0
    );
    audio.set_sound_kind(&id, SoundKind::Ambient).unwrap();
    session
        .arena
        .set_frame_on(key.frame(), u32::from(on))
        .unwrap();
    audio.set_sound_playback(&id, on, true).unwrap();
    (key, id)
}

#[test]
fn entity_volume_checks_the_target_before_reading_the_operand_and_never_starts_playback() {
    let fixture = ScriptTestFixture::new("entity-sound-volume");
    write_sample(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_frm 3\ndim_flt 1\nfindframe 0,\"cue\"\nfindframe 1,\"dummy\"\n\
          sound_setvolume 1,flt[-1]\nsound_setvolume 2,flt[-1]\nsound_setvolume -1,flt[-1]\n\
          sound_setvolume 3,flt[-1]\nsound_setvolume 0,.375\ncommandblock 0\n\
          let flt[0] = .625\nsound_setvolume 0,Flt[0]\nsound_setvolume 0,2.25\n\
          sound_setvolume 0,-.25\nsound_setvolume 0,.5\nsound_setvolume 0,flt[1]\n\
          sound_setvolume 0,1\nsound_setvolume 0,flt[-2]\nwait 2000",
    );
    let (key, id) = scene_sound(&mut session, scene, b"cue", false);
    let dummy = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, dummy, b"dummy");
    let before = sound_frames(&session);
    for expected in [0.375, 0.375, 0.625, 1.0, 0.0, 0.5, 0.0, 1.0, 0.0] {
        step(&mut session, &mut state, 16);
        assert_eq!(session.audio.sound_volume(&id).unwrap(), expected);
        assert!(!session.arena.graph.frame_is_on(key.frame()).unwrap());
        assert!(!session
            .audio
            .sound_is_playing(&id, PlaybackQuery::Logical)
            .unwrap());
    }
    assert_eq!(sound_frames(&session), before);
    assert_eq!(session.game_state().sound_counters().1, 0);
    close(&mut session, &mut state);
}

#[test]
fn global_volume_and_fade_share_scene_ids_without_claiming_an_existing_voice() {
    let fixture = ScriptTestFixture::new("global-sound-volume");
    write_sample(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        Some(
            b"commandblock 1\ndim_frm 2\ndim_flt 1\nfindframe 0,\"quiet\"\n\
               findframe 1,\"running\"\nlet flt[0] = .125\nsound_setvolume 0,flt[0]\n\
               soundfade 1,3,-.25,1.5\ncommandblock 0",
        ),
        b"wait 2000",
    );
    let (_, quiet) = scene_sound(&mut session, scene, b"quiet", false);
    let (key, active) = scene_sound(&mut session, scene, b"running", true);
    let audio = session.audio.clone();
    audio.mix_stereo(1000, &mut [0.0; 16]).unwrap();
    assert_eq!(audio.sound_position_ms(&active).unwrap(), 8);
    step(&mut session, &mut state, 16);
    assert_eq!(audio.sound_volume(&quiet).unwrap(), 0.125);
    assert!(!audio
        .sound_is_playing(&quiet, PlaybackQuery::Logical)
        .unwrap());
    assert_eq!(audio.sound_volume(&active).unwrap(), 1.5);
    session.release_script_presentation().unwrap();
    assert_eq!(session.arena.sound(key).unwrap().audio_id(), &active);
    assert!(session.arena.graph.frame_is_on(key.frame()).unwrap());
    audio.mix_stereo(1000, &mut [0.0; 16]).unwrap();
    assert_eq!(audio.sound_position_ms(&active).unwrap(), 16);
    close(&mut session, &mut state);
}

#[test]
fn detector_fade_switches_on_once_updates_the_real_frame_and_blocks_its_successor() {
    let fixture = ScriptTestFixture::new("detector-sound-volume");
    write_sample(&fixture);
    let body = detector_actor_chunk(
        b"switch",
        b"volume",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"cue\"\nsound_setvolume 0,1\n\
          commandblock 0\nsoundfade 0,40,1,0\nsound_setvolume 0,.875\nwait 2000",
    );
    fixture.write_mission(
        "volume",
        &four_ds(&[dummy_frame(b"switch")]),
        &scene2(&body),
    );
    let (mut session, scene) = open_test_mission(&fixture, "volume");
    let mut state = MissionScriptTickState::new();
    let (key, id) = scene_sound(&mut session, scene, b"cue", false);
    let audio = session.audio.clone();
    audio.set_sound_volume(&id, 0.125).unwrap();
    let before = sound_frames(&session);
    let clock = |session: &MissionLoadSession| {
        let world = &session.loader().unwrap().content.actors.world;
        let detector = world
            .owned_actor_references()
            .find_map(|actor| world.detector(actor).ok())
            .unwrap();
        let fields = &detector.program().unwrap().runtime().unwrap().fields;
        (
            fields.program_counter(),
            fields.last_pc,
            fields.command_time,
        )
    };
    step(&mut session, &mut state, 10);
    assert_eq!(clock(&session), (5, 4, 0));
    assert_eq!(audio.sound_volume(&id).unwrap(), 1.0);
    assert!(!session.arena.graph.frame_is_on(key.frame()).unwrap());
    step(&mut session, &mut state, 10);
    assert_eq!(clock(&session), (5, 4, 10));
    assert_eq!(audio.sound_volume(&id).unwrap(), 0.75);
    assert!(session.arena.graph.frame_is_on(key.frame()).unwrap());
    assert!(audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Voice).unwrap());
    let mut first = [0.0; 16];
    audio.mix_stereo(1000, &mut first).unwrap();
    assert!(first[0] > 0.0);
    session
        .arena
        .set_frame_position(key.frame(), [2.0, 0.0, 0.0])
        .unwrap();
    step(&mut session, &mut state, 10);
    assert_eq!(clock(&session), (5, 4, 20));
    assert_eq!(audio.sound_volume(&id).unwrap(), 0.5);
    assert_eq!(
        audio.sound(key.frame().0).unwrap().position,
        [2.0, 0.0, 0.0]
    );
    let mut second = [0.0; 16];
    audio.mix_stereo(1000, &mut second).unwrap();
    assert!((first[0] * 2.0 - second[0] * 3.0).abs() < 1e-6);
    assert_eq!(audio.sound_position_ms(&id).unwrap(), 16);
    assert!(state.sound_fades.is_empty());
    step(&mut session, &mut state, 23);
    assert_eq!(clock(&session), (6, 5, 0));
    assert_eq!(audio.sound_volume(&id).unwrap(), 0.0);
    assert!(audio.sound_is_playing(&id, PlaybackQuery::Voice).unwrap());
    assert_eq!(state.sound_fades.len(), 1);
    assert_eq!(
        state.sound_fades[0].frame,
        Some(session.arena.lookup_reference(key.frame()))
    );
    step(&mut session, &mut state, 10);
    assert_eq!(audio.sound_volume(&id).unwrap(), 0.875);
    assert_eq!(session.game_state().sound_counters().1, 0);
    assert_eq!(sound_frames(&session), before);
    session.release_script_presentation().unwrap();
    assert_eq!(session.arena.sound(key).unwrap().audio_id(), &id);
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    close(&mut session, &mut state);
}

#[test]
fn stale_sound_identity_interrupts_before_advancement_and_does_not_replay() {
    for (name, command, opcode) in [
        ("volume-stale", "sound_setvolume 0,.25", 326),
        ("fade-stale", "soundfade 0,1,0,.25", 36),
    ] {
        let fixture = ScriptTestFixture::new(name);
        write_sample(&fixture);
        let source = format!(
            "commandblock 1\ndim_frm 1\nfindframe 0,\"cue\"\n{command}\nsound_setvolume 0,.5\ncommandblock 0"
        );
        let (mut session, scene, mut state) = open(&fixture, None, source.as_bytes());
        let (key, id) = scene_sound(&mut session, scene, b"cue", false);
        let audio = session.audio.clone();
        let report = audio
            .with_sound_temporarily_missing(&id, || {
                tick_mission_scripts_in_gameplay(&mut session, &mut state, 16)
            })
            .unwrap();
        assert_eq!(report.total_isolated_actors, 1);
        let frontier = &state.frontiers[0];
        assert_eq!(
            (frontier.program_counter, frontier.opcode),
            (3, Some(opcode))
        );
        assert!(
            frontier.reason.contains("stale sound identity"),
            "{frontier:?}"
        );
        assert_eq!(fields(&session).command_time, 16);
        assert!(state.sound_fades.is_empty());
        tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
        assert_eq!(fields(&session).program_counter(), 3);
        assert_eq!(audio.sound_volume(&id).unwrap(), 1.0);
        assert!(!session.arena.graph.frame_is_on(key.frame()).unwrap());
        close(&mut session, &mut state);
    }
}
