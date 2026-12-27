use super::*;
use crate::frame_callback::{FrameCallbackToken, LS3D_CALLBACK_NOTE};
use crate::game_tail_helpers::SVector;
use crate::human_actor::{
    NOTE_FALL_LOWER, NOTE_FIRE_HOLD, NOTE_FIRE_RELEASE, NOTE_STEP_L, NOTE_STEP_R,
};
use crate::mission_options::OPTION_LOW;
use crate::runtime_audio::PlaybackQuery;

fn notify_clip(entries: &[(u16, u32)]) -> Vec<u8> {
    let mut clip = synthetic_5ds(b"notify");
    let keys = u32::from_le_bytes(clip[26..30].try_into().unwrap()) as usize;
    clip.truncate(18 + keys);
    for word in [0x10, 0, entries.len() as u16]
        .into_iter()
        .chain(entries.iter().map(|&(time, _)| time))
        .chain(
            entries
                .iter()
                .map(|&(_, note)| u16::try_from(note).unwrap()),
        )
    {
        clip.extend_from_slice(&word.to_le_bytes());
    }
    let len = (clip.len() - 18) as u32;
    word(&mut clip, 14, len);
    clip
}

fn with_notes(tag: &str, entries: &[(u16, u32)]) -> (Actors, ModelKey, CameraKey) {
    scene_with_first(
        tag,
        "commandblock 0",
        &[(0, 1, FIRST | RESET | LOOP, 0, 5.)],
        ACTOR_ENTITY,
        &notify_clip(entries),
        |_| {},
    )
}

#[test]
fn step_uses_notify_world_position_and_game_time_even_when_audio_is_off() {
    let (mut a, model, _) = with_notes(
        "rep-step",
        &[(2, NOTE_STEP_R), (3, NOTE_STEP_L), (4, NOTE_STEP_R)],
    );
    let notify = a.human().runtime.notify_frame.unwrap();
    a.session
        .arena
        .set_frame_position(notify, [0.25, 0.5, 1.0])
        .unwrap();
    a.session.mission_options.set_game_sounds(OPTION_LOW);
    a.session.game_inline.set_game_time(301);
    a.session.drain_and_tick_cutscene_host(79).unwrap();
    assert!(a.session.sound_arena().is_cleared());
    assert_eq!(a.human().runtime.step_time, 0);
    assert_eq!(
        clip(&a, model, 1, b"notify"),
        a.session
            .arena
            .original_model_driver_animation_set(model, 1)
            .unwrap()
            .unwrap()
    );
    a.session.drain_and_tick_cutscene_host(1).unwrap();
    assert_eq!(a.human().runtime.step_time, 301);
    let ring = a.session.sound_arena();
    let first = ring.sounds[ring.last];
    assert_eq!(first.actor, Some(a.agent.identity()));
    assert_eq!(
        (first.time, first.id, first.range, first.loudness),
        (301, 1, 5., 0.5)
    );
    assert_eq!(first.pos, SVector::new(5.25, 0.5, 1.));
    a.session.game_inline.set_game_time(601);
    a.session.drain_and_tick_cutscene_host(40).unwrap();
    assert_eq!(a.human().runtime.step_time, 301);
    assert_eq!(a.session.sound_arena().sounds[1], first);
    a.session.game_inline.set_game_time(602);
    a.session.drain_and_tick_cutscene_host(40).unwrap();
    assert_eq!(a.human().runtime.step_time, 602);
    assert_eq!(a.session.sound_arena().last, 1);
    assert_eq!(a.session.sound_arena().sounds[1].time, 602);
    release_session_cutscene_host(&mut a.session);
    stopped(&a, model);
    a.finish();
}

#[test]
fn recorded_step_opens_the_surface_sample_on_the_existing_human_voice() {
    let (mut a, model, _) = scene_with_first(
        "rep-step-audio",
        "commandblock 0",
        &[(0, 1, FIRST | RESET, 0, 2.)],
        ACTOR_ENTITY,
        &notify_clip(&[(1, NOTE_STEP_L)]),
        |fixture| {
            presentation_tests::write_sample_as(fixture, "Sounds/a.wav");
            let mut rows = vec![0u8; 2 * 0x170];
            word(&mut rows, 0x170 + 0x20, 72);
            fixture.write("tables/materials.def", &rows);
            fixture.write("tables/predmety.def", &[0; 0xbc]);
            fixture.write("tables/particles.def", &[0; 0xa4]);
            fixture.write("tables/voices.def", &[0; 0xa4]);
        },
    );
    let agent = a.agent;
    a.world_mut()
        .human_mut(agent)
        .unwrap()
        .runtime
        .ground_material = 1;
    let sound = a.human().runtime.step_sound.unwrap();
    let session = &mut a.session;
    assert!(session
        .definition_source
        .load(&session.installation, &mut session.definition_tables)
        .unwrap());
    assert!(session
        .sound_table
        .load_bytes(&presentation_tests::sample_table(72, 1))
        .unwrap());
    let id = session.arena.sound(sound).unwrap().audio_id().clone();
    session.game_inline.set_game_time(500);
    session.drain_and_tick_cutscene_host(39).unwrap();
    assert!(!session
        .audio
        .sound_is_playing(&id, PlaybackQuery::Logical)
        .unwrap());
    session.drain_and_tick_cutscene_host(1).unwrap();
    assert!(session
        .audio
        .sound_is_playing(&id, PlaybackQuery::Logical)
        .unwrap());
    assert_eq!(session.audio.sound_volume(&id).unwrap(), 0.5);
    assert_eq!(session.game_state().sound_counters().1, 0);
    assert_eq!(
        session.sound_arena().sounds[1].actor,
        Some(agent.identity())
    );
    release_session_cutscene_host(session);
    stopped(&a, model);
    a.finish();
}

#[test]
fn note_zero_runs_inside_catalog_set_anim_before_seeking_and_releases_in_the_same_step() {
    let (mut a, model, _) = scene_with_first(
        "rep-catalog-note",
        "commandblock 0",
        &[(0, 1, ANIM_WALK1 as u32 | RESET, 0, 0.)],
        ACTOR_ENTITY,
        &notify_clip(&[(0, NOTE_FIRE_HOLD), (2, NOTE_FIRE_RELEASE)]),
        |_| {},
    );
    let agent = a.agent;
    a.world_mut()
        .human_mut(agent)
        .unwrap()
        .change_anim(b"walk1.i3d", b"first.i3d")
        .unwrap();
    a.session.drain_and_tick_cutscene_host(20).unwrap();
    assert!(a.human().fire_held() && a.human().note_fire());
    a.session.drain_and_tick_cutscene_host(60).unwrap();
    assert!(!a.human().fire_held() && !a.human().note_fire());
    release_session_cutscene_host(&mut a.session);
    stopped(&a, model);
    a.finish();
}

#[test]
fn fall_note_uses_the_games_numbered_sound_list_and_is_released_with_the_scene() {
    let (mut a, model, _) = scene_with_first(
        "rep-fall-sound",
        "commandblock 0",
        &[(0, 1, FIRST | RESET, 0, 2.)],
        ACTOR_ENTITY,
        &notify_clip(&[(3, NOTE_FALL_LOWER)]),
        |fixture| {
            presentation_tests::write_sample_as(fixture, "Sounds/a.wav");
        },
    );
    let session = &mut a.session;
    assert!(session
        .sound_table
        .load_bytes(&presentation_tests::sample_table(
            crate::human_actor::SOUND_FALL_LOWER,
            1
        ))
        .unwrap());
    session.drain_and_tick_cutscene_host(119).unwrap();
    assert_eq!(session.game_state().sound_counters().1, 0);
    session.drain_and_tick_cutscene_host(1).unwrap();
    assert_eq!(session.game_state().sound_counters().1, 1);
    let voices = session
        .arena
        .host_sound_backend()
        .unwrap()
        .sounds()
        .unwrap();
    let sound = voices
        .into_iter()
        .find(|&sound| {
            let id = session.arena.sound(sound).unwrap().audio_id();
            session
                .audio
                .sound_is_playing(id, PlaybackQuery::Logical)
                .unwrap()
        })
        .unwrap();
    assert_eq!(
        session.arena.frame_local_position(sound.frame()).unwrap(),
        [2., 1., 0.]
    );
    release_session_cutscene_host(session);
    stopped(&a, model);
    a.finish();
}

#[test]
fn unowned_callback_fails_only_on_the_crossed_key_and_does_not_run_later_notes() {
    let (mut a, model, _) = with_notes("rep-note-owner", &[(2, NOTE_STEP_L), (3, NOTE_FIRE_HOLD)]);
    let notify = a.human().runtime.notify_frame.unwrap();
    a.session
        .arena
        .set_frame_callback(notify, Some(FrameCallbackToken(99)), LS3D_CALLBACK_NOTE)
        .unwrap();
    a.session.drain_and_tick_cutscene_host(79).unwrap();
    let error = a.session.drain_and_tick_cutscene_host(41).unwrap_err();
    for fragment in [
        "unowned animation callback",
        "99",
        "time_ms: 80",
        "value: 2",
        "slot: 1",
    ] {
        assert!(error.contains(fragment), "{error}");
    }
    assert_eq!(
        a.session.drain_and_tick_cutscene_host(10).unwrap_err(),
        error
    );
    assert!(!a.human().fire_held());
    assert!(a.session.sound_arena().is_cleared());
    release_session_cutscene_host(&mut a.session);
    stopped(&a, model);
    a.finish();
}
