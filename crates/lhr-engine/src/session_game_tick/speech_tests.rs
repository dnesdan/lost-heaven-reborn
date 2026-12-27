use super::tests::{
    find_test_child, four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session,
    spawn_dummy_actor, spawn_model_actor, TestFixture,
};
use super::{ActorReferenceId, FrameKey, GameplayAudioBridge, MissionLoadSession, SceneKey};
use crate::cutscene_recorder::{CutsceneDabingItem, CutsceneHost, CUTSCENE_PLAY};
use crate::dabing::{
    DabingFaceId, DabingSpeakerId, DABING_SCENE_SOUND_KIND, DABING_STATE_FADING, DABING_STATE_FREE,
    DABING_STATE_SCENE_SOUND, DABING_STATE_SPEAKING, DABING_STATE_SUBTITLE, NUM_DABING_CHANELS,
};
use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
use crate::mission_load_session::MissionOwnedCounts;
use crate::session_cutscene_host::{release_session_cutscene_host, LiveCutsceneHostAdapter};
use crate::session_vehicle_audio_bridge::tests::make_pcm16_wav;

fn assets(tag: &str) -> TestFixture {
    let fixture = TestFixture::new(tag);
    for (name, morph, path) in [
        (b"base".as_slice(), Some((3, 5)), "Models/Face.4ds"),
        (b"jaw".as_slice(), None, "Models/Jaw.4ds"),
    ] {
        let frame = mesh_frame_bytes(
            0,
            [0.0; 3],
            name,
            &[[0.0, 1.6, 0.0], [0.1, 1.6, 0.0], [0.0, 1.7, 0.0]],
            &[[0, 1, 2]],
            morph,
        );
        fixture.write(path, &four_ds_with_material(&[frame]));
    }
    for (speech, sample) in [(1, 123), (1111, 8192), (2222, -8192)] {
        let stem = format!("{speech:08}");
        fixture.write(
            &format!("sounds/{stem}.wav"),
            &make_pcm16_wav(44_100, &vec![sample; 8_820]),
        );
        // Native eight-byte header and a short table. The WAV outlives this
        // frame, so switching to the soundless clock would close the mouth.
        let mut data = 2u32.to_le_bytes().to_vec();
        data.extend([0; 4]);
        data.extend([255, 255, 16, 20, 200, 150, 0, 0]);
        fixture.write(&format!("tables/dat/{stem}.dat"), &data);
    }
    fixture
}

fn actor(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    kind: u32,
    name: &[u8],
    jaw: bool,
) -> (ActorReferenceId, FrameKey, FrameKey) {
    let (path, child) = if jaw {
        ("Models/Jaw.4ds", b"jaw".as_slice())
    } else {
        ("Models/Face.4ds", b"base".as_slice())
    };
    let (actor, model, _) =
        spawn_model_actor(session, scene, kind, path, [0.0; 3], [0.0, 0.0, 1.0]);
    let target = find_test_child(&session.arena, model, child);
    session.arena.set_frame_name(model, Some(name)).unwrap();
    if kind == ACTOR_PLAYER {
        session.game_inline.set_player(Some(actor));
    }
    (actor, model, target)
}

fn recording(session: &mut MissionLoadSession, run: impl FnOnce(&mut LiveCutsceneHostAdapter<'_>)) {
    let owners = session.cutscene_host_parts_mut();
    owners.host.recorder.state = CUTSCENE_PLAY;
    owners.host.recorder.closed = false;
    let mut adapter = LiveCutsceneHostAdapter::new(owners);
    run(&mut adapter);
}

fn item(channel: i32, speech: u32, name: &[u8]) -> CutsceneDabingItem {
    let mut item = CutsceneDabingItem {
        chanel: channel,
        speech,
        ..Default::default()
    };
    item.frame_name[..name.len()].copy_from_slice(name);
    item
}

fn finish(session: &mut MissionLoadSession) {
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn recording_skip_cancels_active_and_waiting_lines_but_keeps_script_speaker() {
    let fixture = assets("recorded-speech");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, _, player_face) = actor(&mut session, scene, ACTOR_PLAYER, b"player", false);
    let (npc, _, npc_face) = actor(&mut session, scene, ACTOR_ENTITY, b"manager", false);
    session
        .gameplay_tick
        .dabing_owner
        .begin_subtitle_only(1, 100)
        .unwrap();
    recording(&mut session, |host| {
        host.dabing_cutscene(&item(4, 1, b"MANAGER"));
        host.dabing_cutscene(&item(4, u32::MAX, b"player"));
        host.dabing_cutscene(&item(4, 1111, b""));
        host.dabing_cutscene(&item(6, 2222, b""));
        // A later binding must not redirect the already queued line.
        host.dabing_cutscene(&item(4, 1, b"player"));
    });
    assert_eq!(
        session
            .gameplay_tick
            .cutscene_host
            .pending_voice_paths
            .len(),
        2
    );
    session
        .gameplay_tick
        .mission_scripts
        .staged_speech_ids
        .push((Some(player), 2222));
    let mut bridge = GameplayAudioBridge::default();
    assert!(session.play_pending_speech(&mut bridge));
    let mut pcm = vec![0.0; 4_410 * 2];
    assert_eq!(bridge.mix_music_into(&mut pcm), 4_410);
    assert!(pcm.iter().any(|&s| s > 0.0));
    session.tick_lip_sync(16);
    let slot = session.gameplay_tick.dabing_owner.channel(4).unwrap();
    assert_eq!(slot.speaker, Some(DabingSpeakerId(npc.identity())));
    assert_eq!(slot.face, Some(DabingFaceId(npc_face.0)));
    assert_eq!(slot.time_ms, 100);
    assert_eq!(slot.state, DABING_STATE_SPEAKING);
    assert!(session.arena.morph_weight(npc_face, 0, 1).unwrap() > 0.0);
    assert_eq!(session.arena.morph_weight(player_face, 0, 1).unwrap(), 0.0);

    session.skip_active_cutscene();
    assert!(!bridge.has_voice());
    assert!(session.pop_cutscene_voice_path().is_none());
    assert!(session.gameplay_tick.active_speech.is_none());
    assert!(session.gameplay_tick.lip_sync_face_frame.is_none());
    assert_eq!(session.arena.morph_weight(npc_face, 0, 0).unwrap(), 1.0);
    assert_eq!(session.arena.morph_weight(npc_face, 0, 1).unwrap(), 0.0);
    assert_eq!(
        session.gameplay_tick.dabing_owner.channel(1).unwrap().state,
        DABING_STATE_SUBTITLE
    );
    assert_eq!(
        session.gameplay_tick.dabing_owner.channel(4).unwrap().state,
        DABING_STATE_FREE
    );
    assert!(session.play_pending_speech(&mut bridge));
    assert_eq!(session.gameplay_tick.lip_sync_face_frame, Some(player_face));
    pcm.fill(0.0);
    bridge.mix_music_into(&mut pcm);
    assert!(pcm.iter().any(|&s| s < 0.0));
    session.tick_lip_sync(16);
    let weight = session.arena.morph_weight(player_face, 0, 1).unwrap();
    assert!(weight > 0.0);
    release_session_cutscene_host(&mut session);
    assert!(bridge.has_voice());
    assert_eq!(
        session.arena.morph_weight(player_face, 0, 1).unwrap(),
        weight
    );
    finish(&mut session);
    assert!(!bridge.has_voice());
}

#[test]
fn human_talk_drives_only_the_npc_jaw_and_muting_reaches_the_end() {
    let fixture = assets("script-speech-jaw");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (_, _, player_face) = actor(&mut session, scene, ACTOR_PLAYER, b"player", false);
    let (npc, _, jaw) = actor(&mut session, scene, ACTOR_ENTITY, b"speaker", true);
    let original = session.arena.frame_local_position(jaw).unwrap();
    session
        .gameplay_tick
        .mission_scripts
        .staged_speech_ids
        .extend([
            (None, 1111),
            (Some(ActorReferenceId::from_existing(npc.identity())), 1111),
            (Some(npc), 0),
            (Some(npc), 9999),
            (Some(npc), 2222),
        ]);
    let mut bridge = GameplayAudioBridge::default();
    assert!(session.play_pending_speech(&mut bridge));
    assert!(session
        .gameplay_tick
        .mission_scripts
        .staged_speech_ids
        .is_empty());
    assert_eq!(session.gameplay_tick.lip_sync_fallback_jaw.unwrap().0, jaw);
    let mut pcm = vec![0.0; 4_410 * 2];
    bridge.mix_music_into(&mut pcm);
    assert!(pcm.iter().any(|&s| s < 0.0));
    session.tick_lip_sync(16);
    assert_ne!(session.arena.frame_local_position(jaw).unwrap(), original);
    assert_eq!(session.arena.morph_weight(player_face, 0, 1).unwrap(), 0.0);
    let channel = session
        .gameplay_tick
        .active_speech
        .as_ref()
        .unwrap()
        .channel;
    session
        .gameplay_tick
        .cutscene_host
        .push_voice_path("sounds/00001111.wav".into());
    session.skip_active_cutscene();
    assert!(bridge.has_voice());
    assert_ne!(session.arena.frame_local_position(jaw).unwrap(), original);
    bridge.set_volume_levels(0.0, 0.0);
    pcm.fill(0.125);
    assert_eq!(bridge.mix_music_into(&mut pcm), 0);
    assert!(pcm.iter().all(|&s| s == 0.125));
    assert!(!bridge.has_voice());
    session.tick_lip_sync(50);
    assert_eq!(session.arena.frame_local_position(jaw).unwrap(), original);
    assert_eq!(
        session
            .gameplay_tick
            .dabing_owner
            .channel(channel)
            .unwrap()
            .state,
        DABING_STATE_FADING
    );
    session.tick_lip_sync(75);
    session.tick_lip_sync(75);
    assert!(session.gameplay_tick.active_speech.is_none());
    assert!(!session.play_pending_speech(&mut bridge));
    finish(&mut session);
}

#[test]
fn recorder_model_stop_is_channel_scoped_and_rebinding_gets_a_new_lifetime() {
    let fixture = assets("recording-channel-stop");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (_, model, jaw) = actor(&mut session, scene, ACTOR_ENTITY, b"model", true);
    let original = session.arena.frame_local_position(jaw).unwrap();
    session
        .gameplay_tick
        .dabing_owner
        .speak_marker(2, 9, false, DABING_SCENE_SOUND_KIND)
        .unwrap();
    recording(&mut session, |host| {
        host.dabing_set_model(2, Some(model.0));
        host.dabing_set_model(2, None);
        host.dabing_speak(2, 1111, true, 3);
        host.dabing_speak(5, 2222, true, 3);
        host.dabing_speak(-1, 1111, true, 3);
        host.dabing_speak(16, 1111, true, 3);
    });
    let mut bridge = GameplayAudioBridge::default();
    assert!(session.play_pending_speech(&mut bridge));
    bridge.mix_music_into(&mut [0.0; 882]);
    session.tick_lip_sync(10);
    assert_ne!(session.arena.frame_local_position(jaw).unwrap(), original);
    recording(&mut session, |host| {
        host.dabing_stop(5);
        host.dabing_stop(-1);
        host.dabing_stop(16);
    });
    assert!(bridge.has_voice());
    assert!(session.pop_cutscene_voice_path().is_none());
    recording(&mut session, |host| host.dabing_stop(2));
    assert!(!bridge.has_voice());
    session.tick_lip_sync(1);
    assert_eq!(
        session.gameplay_tick.dabing_owner.channel(2).unwrap().state,
        DABING_STATE_SCENE_SOUND
    );
    assert_eq!(session.arena.frame_local_position(jaw).unwrap(), original);
    recording(&mut session, |host| {
        host.dabing_speak(2, 1111, true, 3);
        host.dabing_speak(2, 2222, true, 3);
    });
    assert!(session.play_pending_speech(&mut bridge));
    let mut pcm = [0.0; 882];
    bridge.mix_music_into(&mut pcm);
    assert!(pcm.iter().any(|&s| s < 0.0));
    assert!(session.pop_cutscene_voice_path().is_none());
    release_session_cutscene_host(&mut session);
    assert!(!bridge.has_voice());
    assert!(session.gameplay_tick.lip_sync_fallback_jaw.is_none());
    finish(&mut session);
}

#[test]
fn recording_waits_for_a_free_slot_and_skip_reaches_pcm_after_mixer_eof() {
    let fixture = assets("recorded-speech-mixed");
    let (mut session, _, _) = open_gameplay_test_session(&fixture);
    for channel in 0..NUM_DABING_CHANELS {
        session
            .gameplay_tick
            .dabing_owner
            .begin_subtitle_only(channel, 0)
            .unwrap();
    }
    session
        .gameplay_tick
        .cutscene_host
        .push_voice_path("sounds/00001111.wav".into());
    let mut bridge = GameplayAudioBridge::default();
    assert!(!session.play_pending_speech(&mut bridge));
    session.tick_lip_sync(1_000);
    assert!(session.play_pending_speech(&mut bridge));
    let submitted = session
        .gameplay_tick
        .active_speech
        .as_ref()
        .unwrap()
        .playback
        .stop
        .clone();
    assert_eq!(bridge.mix_music_into(&mut vec![0.0; 8_820 * 2]), 8_820);
    assert!(!bridge.has_voice());
    session.tick_lip_sync(200);
    assert!(session.gameplay_tick.active_speech.is_none());
    assert!(!submitted.stopped());
    session.skip_active_cutscene();
    assert!(submitted.stopped());
    finish(&mut session);
}

#[test]
fn stale_recording_speaker_is_skipped_before_the_first_pcm_block() {
    let fixture = assets("recorded-speech-stale");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (npc, _, face) = actor(&mut session, scene, ACTOR_ENTITY, b"speaker", false);
    recording(&mut session, |host| {
        host.dabing_cutscene(&item(3, 1, b"speaker"));
        host.dabing_cutscene(&item(3, 1111, b""));
        host.dabing_cutscene(&item(5, 2222, b""));
    });
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_actor_dead(npc, true)
        .unwrap();
    let mut bridge = GameplayAudioBridge::default();
    assert!(session.play_pending_speech(&mut bridge));
    let mut pcm = [0.0; 882];
    bridge.mix_music_into(&mut pcm);
    assert!(pcm.iter().any(|&s| s < 0.0));
    session.tick_lip_sync(10);
    assert!(session.gameplay_tick.lip_sync_face_frame.is_none());
    assert_eq!(session.arena.morph_weight(face, 0, 1).unwrap(), 0.0);
    session.skip_active_cutscene();
    assert!(!bridge.has_voice());
    finish(&mut session);
}

#[test]
fn missing_face_and_dead_script_speaker_never_fall_back_to_the_player() {
    let fixture = assets("script-speech-invalidated");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (_, _, player_face) = actor(&mut session, scene, ACTOR_PLAYER, b"player", false);
    let (actor, _) =
        spawn_dummy_actor(&mut session, scene, ACTOR_ENTITY, [0.0; 3], [0.0, 0.0, 1.0]);
    session
        .gameplay_tick
        .mission_scripts
        .staged_speech_ids
        .extend([(Some(actor), 1111), (Some(actor), 2222)]);
    let mut bridge = GameplayAudioBridge::default();
    assert!(session.play_pending_speech(&mut bridge));
    bridge.mix_music_into(&mut [0.0; 882]);
    session.tick_lip_sync(10);
    assert!(session.gameplay_tick.lip_sync_face_frame.is_none());
    assert!(session.gameplay_tick.lip_sync_fallback_jaw.is_none());
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_actor_dead(actor, true)
        .unwrap();
    assert!(!session.play_pending_speech(&mut bridge));
    assert!(!bridge.has_voice());
    assert!(session.gameplay_tick.active_speech.is_none());
    assert_eq!(session.arena.morph_weight(player_face, 0, 1).unwrap(), 0.0);
    finish(&mut session);
}
