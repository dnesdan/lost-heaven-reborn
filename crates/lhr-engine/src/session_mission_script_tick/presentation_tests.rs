// Exercise real mission owners through synthetic actor and global programs.
use super::*;
use crate::frame_camera::CameraKey;
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_camera_begin::CAMERA_C_LOCK;
use crate::human_actor::{HumanResourceSlot, MoveAnimSlot};
use crate::model_loading::ModelKey;
use crate::original_program::RuntimeFields;
use crate::runtime_audio::PlaybackQuery;

mod sound_volume {
    include!("sound_volume_tests.rs");
}

mod collision {
    include!("presentation_collision_tests.rs");
}

fn open(
    fixture: &ScriptTestFixture,
    global: Option<&[u8]>,
    actor_source: &[u8],
) -> (MissionLoadSession, SceneKey, MissionScriptTickState) {
    let mut body = Vec::new();
    if let Some(source) = global {
        body.extend(chunk(0xae50, &program_record(b"GameInitStart", source)));
    }
    body.extend(entity_actor_chunks(b"presenter", b"script", actor_source));
    fixture.write_mission("mise01", &four_ds(&[]), &scene2(&body));
    let (session, scene) = open_test_mission(fixture, "mise01");
    (session, scene, MissionScriptTickState::new())
}

fn presenter(session: &MissionLoadSession) -> ActorReferenceId {
    let world = &session.loader().unwrap().content.actors.world;
    world
        .owned_actor_references()
        .find(|&actor| world.entity(actor).is_ok())
        .unwrap()
}

fn fields(session: &MissionLoadSession) -> &RuntimeFields {
    &session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .entity(presenter(session))
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields
}

fn step(session: &mut MissionLoadSession, state: &mut MissionScriptTickState, dt: u32) {
    let report = tick_mission_scripts_in_gameplay(session, state, dt).unwrap();
    assert_eq!(state.global_init_frontier, None);
    assert_eq!(report.total_isolated_actors, 0, "{:?}", state.frontiers);
}

fn close(session: &mut MissionLoadSession, state: &mut MissionScriptTickState) {
    release_mission_script_tick_state(session, state);
    let result = session.discard_terminal();
    assert_eq!(result, Ok(()), "{:?}", session.discard_failure());
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn add_frame(session: &mut MissionLoadSession, scene: SceneKey, frame: FrameKey, name: &[u8]) {
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    session.arena.set_frame_name(frame, Some(name)).unwrap();
    session.arena.link_frame(frame, Some(primary), 0).unwrap();
    session.arena.scene_add_frame(scene, frame).unwrap();
    session.arena.release(frame).unwrap();
}

pub(super) fn bind_camera(session: &mut MissionLoadSession, scene: SceneKey) -> CameraKey {
    let cam = session.arena.scene_active_camera(scene).unwrap().unwrap();
    Pc24PrecisionState::run_owner(
        session,
        |s| &mut s.precision,
        |s| {
            s.camera_runtime.set_scene(Some(scene));
            s.camera_runtime
                .set_camera(&mut s.arena, Some(cam))
                .unwrap();
            s.arena.camera_set_fov(cam, 0.75).unwrap();
            s.arena.camera_set_range(cam, 0.25, 30.0).unwrap();
        },
    );
    cam
}

fn point_light(session: &mut MissionLoadSession, scene: SceneKey) -> FrameKey {
    let light = session
        .driver
        .create_light_frame(&mut session.arena, &session.resources, scene)
        .unwrap();
    add_frame(session, scene, light, b"lamp");
    Pc24PrecisionState::run_owner(
        session,
        |s| &mut s.precision,
        |s| {
            s.arena.graph.set_light_type(light, 1).unwrap();
            s.arena.graph.set_light_range(light, 1.0, 2.0).unwrap();
            s.arena.set_light_on(light, true).unwrap();
        },
    );
    light
}

#[test]
fn global_lock_then_actor_relock_moves_camera_reculls_lights_and_restores_once() {
    let fixture = ScriptTestFixture::new("camera-relock");
    let (mut session, scene, mut state) = open(&fixture, Some(
        b"commandblock 1\nuse_lightcache\ndim_frm 1\nfindframe 0,\"lens\"\n\
          camera_lock 0\ncamera_setfov 90\ncommandblock 0",
    ), b"commandblock 1\ndim_frm 1\ndim_flt 1\nfindframe 0,\"lens\"\nlet flt[0] = 60\ncommandblock 0\n\
          commandblock 1\ncamera_lock 0\ncamera_setfov flt[0]\ncamera_setfov flt[1]\ncommandblock 0\n\
          commandblock 1\ncamera_unlock\ncamera_unlock\ncommandblock 0");
    let cam = bind_camera(&mut session, scene);
    let initial_mode = session.camera_runtime.mode();
    let lens = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, lens, b"lens");
    let light = point_light(&mut session, scene);
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            s.arena.set_frame_position(lens, [201.0, 2.0, 0.0]).unwrap();
        },
    );
    step(&mut session, &mut state, 16);
    assert_eq!(session.camera_runtime.mode(), CAMERA_C_LOCK);
    assert_eq!(
        session.arena.frame_local_position(cam.frame()).unwrap(),
        [201.0, 2.0, 0.0]
    );
    assert_eq!(
        session.arena.camera_fov(cam).unwrap(),
        Some(std::f32::consts::FRAC_PI_2)
    );
    assert_eq!(
        session.arena.camera_aspect_ratio(cam).unwrap(),
        Some(800.0 / 600.0)
    );
    assert_eq!(session.game_state().light_cache().unwrap().lights.len(), 1);
    assert_eq!(
        session.game_state().light_cache().unwrap().lights[0],
        crate::mission_effects::LightFrameId(light.0)
    );
    assert!(!session.arena.graph.frame_is_on(light).unwrap());
    assert_eq!(session.game_state().light_cache_time(), -1);
    assert!(session.game_state().camera_rot_repair());
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            s.arena.set_frame_position(lens, [1.0, 2.0, 3.0]).unwrap();
            s.arena.camera_set_range(cam, 0.125, 100.0).unwrap();
        },
    );
    step(&mut session, &mut state, 16);
    assert_eq!(session.camera_runtime.mode(), CAMERA_C_LOCK);
    assert_eq!(
        session.arena.frame_local_position(cam.frame()).unwrap(),
        [1.0, 2.0, 3.0]
    );
    assert_eq!(
        session.arena.camera_fov(cam).unwrap(),
        Some(60.0 * (std::f32::consts::PI / 180.0))
    );
    assert!(session.arena.graph.frame_is_on(light).unwrap());
    step(&mut session, &mut state, 16);
    assert_eq!(session.camera_runtime.mode(), initial_mode);
    assert_eq!(session.arena.camera_fov(cam).unwrap(), Some(0.75));
    assert_eq!(
        session.arena.camera_clip_range(cam).unwrap(),
        Some([0.25, 30.0])
    );
    assert_eq!(session.game_state().light_cache_time(), -1);
    close(&mut session, &mut state);
}

#[test]
fn actor_light_cache_follows_links_made_earlier_in_the_same_block() {
    let fixture = ScriptTestFixture::new("light-cache-relink");
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_frm 2\nfindframe 0,\"carrier\"\nfindframe 1,\"dock\"\n\
          frm_linkto 0,-1\nuse_lightcache\ncommandblock 0\n\
          commandblock 1\nfrm_linkto 0,1\nuse_lightcache\ncommandblock 0",
    );
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let backdrop = session.arena.scene_backdrop_sector(scene).unwrap().frame();
    let dock = session.arena.create_dummy_frame().unwrap();
    let carrier = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, dock, b"dock");
    add_frame(&mut session, scene, carrier, b"carrier");
    let light = point_light(&mut session, scene);
    session.arena.link_frame(dock, Some(backdrop), 0).unwrap();
    session.arena.link_frame(carrier, Some(dock), 0).unwrap();
    session.arena.link_frame(light, Some(carrier), 0).unwrap();
    assert!(session.game_state().light_cache().is_none());
    step(&mut session, &mut state, 16);
    assert_eq!(session.arena.links(carrier).unwrap().parent, Some(primary));
    assert_eq!(
        session.game_state().light_cache().unwrap().lights,
        [crate::mission_effects::LightFrameId(light.0)]
    );
    session.game_inline.set_light_cache_time(77);
    step(&mut session, &mut state, 16);
    assert_eq!(session.arena.links(carrier).unwrap().parent, Some(dock));
    assert!(session.game_state().light_cache().unwrap().lights.is_empty());
    assert_eq!(session.game_state().light_cache_time(), -1);
    close(&mut session, &mut state);
}

#[test]
fn light_culling_uses_the_current_scene_camera_when_the_script_camera_differs() {
    let fixture = ScriptTestFixture::new("camera-selection");
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"lens\"\nuse_lightcache\ncamera_lock 0\n\
          commandblock 0\ncommandblock 1\ncamera_lock 0\ncommandblock 0",
    );
    let bound = bind_camera(&mut session, scene);
    let lens = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, lens, b"lens");
    let light = point_light(&mut session, scene);
    let active = Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            s.arena.set_frame_position(lens, [200.0, 0.0, 0.0]).unwrap();
            let mut screen = InspectionScreen {
                size: [800, 600],
                viewport: [0, 0, 800, 600],
            };
            let active = s
                .driver
                .create_camera_frame(&mut s.arena, &s.resources, scene, &mut screen)
                .unwrap();
            s.arena.camera_set_range(active, 0.25, 30.0).unwrap();
            s.arena.camera_set_position(active, [0.0; 3]).unwrap();
            // G_Camera borrows its camera. Keep it alive while the scene
            // owns the second camera, then hand the reference back below.
            s.arena.retain(bound.frame()).unwrap();
            s.arena.scene_set_active_camera(scene, Some(active)).unwrap();
            s.arena.release(active.frame()).unwrap();
            active
        },
    );
    step(&mut session, &mut state, 16);
    assert_eq!(
        session.arena.scene_active_camera(scene).unwrap(),
        Some(active)
    );
    assert_eq!(session.camera_runtime.camera_key(), Some(bound));
    assert_eq!(
        session.arena.frame_local_position(bound.frame()).unwrap(),
        [200.0, 0.0, 0.0]
    );
    assert!(session.arena.graph.frame_is_on(light).unwrap());
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            s.arena.scene_set_active_camera(scene, Some(bound)).unwrap();
            s.arena.release(bound.frame()).unwrap();
        },
    );
    step(&mut session, &mut state, 16);
    assert!(!session.arena.graph.frame_is_on(light).unwrap());
    close(&mut session, &mut state);
}

#[test]
fn invalid_lock_repairs_rotation_on_frame_six_without_pushing_a_mode() {
    let fixture = ScriptTestFixture::new("camera-repair");
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_frm 1\ncamera_lock 0\ncamera_lock -1\ncommandblock 0\nwait 2000",
    );
    let cam = bind_camera(&mut session, scene);
    let initial_mode = session.camera_runtime.mode();
    let rotation = session.arena.graph.frame_rotation(cam.frame()).unwrap();
    session.game_inline.set_light_cache_time(99);
    step(&mut session, &mut state, 16);
    assert_eq!(session.game_state().light_cache_time(), -1);
    assert_eq!(session.camera_runtime.mode(), initial_mode);
    assert!(session.game_state().camera_rot_repair());
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            s.arena
                .camera_set_direction(cam, [1.0, 0.0, 0.0], 0.0)
                .unwrap();
            s.arena.camera_update(cam).unwrap();
        },
    );
    for _ in 2..=5 {
        step(&mut session, &mut state, 16);
    }
    assert!(session.game_state().camera_rot_repair());
    assert_ne!(
        session
            .arena
            .graph
            .frame_rotation(cam.frame())
            .unwrap()
            .wxyz,
        rotation.wxyz
    );
    step(&mut session, &mut state, 16);
    assert!(!session.game_state().camera_rot_repair());
    assert_eq!(
        session
            .arena
            .graph
            .frame_rotation(cam.frame())
            .unwrap()
            .wxyz,
        rotation.wxyz
    );
    close(&mut session, &mut state);
}

#[test]
fn releasing_gameplay_pops_a_still_locked_camera_and_clears_the_repair() {
    let fixture = ScriptTestFixture::new("camera-release");
    let (mut session, scene, mut state) = open(&fixture, None,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"lens\"\ncamera_lock 0\ncamera_setfov 55\ncommandblock 0");
    let cam = bind_camera(&mut session, scene);
    let lens = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, lens, b"lens");
    let initial_mode = session.camera_runtime.mode();
    step(&mut session, &mut state, 16);
    assert_eq!(session.camera_runtime.mode(), CAMERA_C_LOCK);
    session.release_gameplay_tick_host().unwrap();
    assert!(!session.game_state().camera_rot_repair());
    assert_eq!(session.camera_runtime.mode(), initial_mode);
    assert_eq!(session.arena.camera_fov(cam).unwrap(), Some(0.75));
    close(&mut session, &mut state);
}

#[test]
fn script_state_release_restores_camera_and_retires_voice_before_gameplay_teardown() {
    let fixture = ScriptTestFixture::new("presentation-release");
    write_sample(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"lens\"\ncamera_lock 0\ncamera_setfov 40\n\
          playsound \"a.wav\",0,10,.5\ncommandblock 0\nwait 2000",
    );
    let cam = bind_camera(&mut session, scene);
    let lens = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, lens, b"lens");
    let initial_mode = session.camera_runtime.mode();
    step(&mut session, &mut state, 16);
    assert_eq!(session.camera_runtime.mode(), CAMERA_C_LOCK);
    let sound = parent_sound(&session, lens);
    let id = session.arena.sound(sound).unwrap().audio_id().clone();
    release_mission_script_tick_state(&mut session, &mut state);
    assert!(session.audio.validate_sound_id(&id).is_err());
    assert_eq!(session.camera_runtime.mode(), initial_mode);
    assert_eq!(session.arena.camera_fov(cam).unwrap(), Some(0.75));
    assert!(!session.game_state().camera_rot_repair());
    close(&mut session, &mut state);
}

#[test]
fn setfov_reads_the_current_hud_layout_and_active_scene_camera_on_each_call() {
    let fixture = ScriptTestFixture::new("camera-layout");
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ncamera_setfov 120\ncommandblock 0\n\
          commandblock 1\ncamera_setfov 90\ncommandblock 0",
    );
    let camera = session.arena.scene_active_camera(scene).unwrap().unwrap();
    let indicators = session.indicators.as_mut().unwrap();
    indicators.resolution_changed(2400, 600);
    indicators.set_parhelia_center(false);
    step(&mut session, &mut state, 16);
    assert_eq!(
        session.arena.camera_fov(camera).unwrap(),
        Some(f32::from_bits(0x4045_0a6b))
    );
    assert_eq!(
        session.arena.camera_aspect_ratio(camera).unwrap(),
        Some(4.0)
    );
    let indicators = session.indicators.as_mut().unwrap();
    indicators.resolution_changed(1600, 600);
    indicators.set_parhelia_center(true);
    step(&mut session, &mut state, 16);
    assert_eq!(
        session.arena.camera_fov(camera).unwrap(),
        Some(std::f32::consts::FRAC_PI_2)
    );
    assert_eq!(
        session.arena.camera_aspect_ratio(camera).unwrap(),
        Some(800.0 / 600.0)
    );
    close(&mut session, &mut state);
}

fn write_sample(fixture: &ScriptTestFixture) {
    write_sample_as(fixture, "Sounds/a.wav");
}

// A 256 ms mono test signal. No installed game files or playback device.
pub(super) fn write_sample_as(fixture: &ScriptTestFixture, path: &str) {
    let mut wav = b"RIFF".to_vec();
    wav.extend(548u32.to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1000u32.to_le_bytes());
    wav.extend(2000u32.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(512u32.to_le_bytes());
    wav.extend([1000i16; 256].into_iter().flat_map(i16::to_le_bytes));
    fixture.write(path, &wav);
}

fn sound_frames(session: &MissionLoadSession) -> Vec<SoundKey> {
    session
        .arena
        .host_sound_backend()
        .unwrap()
        .sounds()
        .unwrap()
}

fn parent_sound(session: &MissionLoadSession, parent: FrameKey) -> SoundKey {
    sound_frames(session)
        .into_iter()
        .find(|key| session.arena.links(key.frame()).unwrap().parent == Some(parent))
        .unwrap()
}

fn owner_frame(session: &MissionLoadSession) -> FrameKey {
    let world = &session.loader().unwrap().content.actors.world;
    FrameKey(
        world
            .state(presenter(session))
            .unwrap()
            .frame_id()
            .unwrap()
            .identity(),
    )
}

#[test]
fn relock_and_point_sound_follow_a_moved_grandparent_after_its_own_matrix_was_read() {
    let fixture = ScriptTestFixture::new("presentation-hierarchy");
    write_sample(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_frm 1\ndim_flt 1\nfindframe 0,\"lens\"\nuse_lightcache\n\
          camera_lock 0\nplaysound \"a.wav\",0,200,.5\ncommandblock 0\n\
          commandblock 1\ncamera_lock 0\ncommandblock 0\nwait 2000",
    );
    let cam = bind_camera(&mut session, scene);
    let light = point_light(&mut session, scene);
    let rig = session.arena.create_dummy_frame().unwrap();
    let arm = session.arena.create_dummy_frame().unwrap();
    let lens = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, rig, b"rig");
    add_frame(&mut session, scene, arm, b"arm");
    add_frame(&mut session, scene, lens, b"lens");
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            s.arena.link_frame(arm, Some(rig), 0).unwrap();
            s.arena.link_frame(lens, Some(arm), 0).unwrap();
            s.arena.set_frame_position(arm, [2.0, 0.0, 0.0]).unwrap();
            s.arena.set_frame_position(lens, [1.0, 0.0, 0.0]).unwrap();
            s.arena.update_frame(rig).unwrap();
        },
    );
    step(&mut session, &mut state, 16);
    let sound = parent_sound(&session, lens);
    assert_eq!(
        session.audio.sound(sound.frame().0).unwrap().position,
        [3.0, 0.0, 0.0]
    );
    assert!(session.arena.graph.frame_is_on(light).unwrap());
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            let moved = [100.0, 1.0, -1.0];
            s.arena.set_frame_position(rig, moved).unwrap();
            s.arena.graph.assign_scale(rig, [2.0; 3]).unwrap();
            assert_eq!(s.arena.frame_world_position(rig).unwrap(), moved);
        },
    );
    step(&mut session, &mut state, 16);
    let expected = [106.0, 1.0, -1.0];
    assert_eq!(
        session.arena.frame_world_position(cam.frame()).unwrap(),
        expected
    );
    {
        // A mixer snapshot retains its PCM source until it goes out of scope.
        let voice = session.audio.sound(sound.frame().0).unwrap();
        assert_eq!(voice.position, expected);
        assert_eq!(voice.world_scale, 2.0);
    }
    assert!(!session.arena.graph.frame_is_on(light).unwrap());
    close(&mut session, &mut state);
}

#[test]
fn point_sounds_write_game_numbers_follow_parents_mix_and_retire_on_the_strict_timer() {
    let fixture = ScriptTestFixture::new("point-sounds");
    write_sample(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_frm 2\ndim_flt 3\nfindframe 0,\"speaker\"\n\
          let flt[0] = 42\nplaysound \"a.wav\",0,12.5,.75\nplaysound \"a.wav\",1,20,.5,1\n\
          playsound \"missing.wav\",9,3,1,2\nplaysoundstop 2\nplaysoundstop 3\ncommandblock 0\n\
          commandblock 1\nplaysoundstop 1\ncommandblock 0\nwait 2000",
    );
    let speaker = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, speaker, b"speaker");
    let audio = session.audio.clone();
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    let before = sound_frames(&session).len();
    step(&mut session, &mut state, 16);
    assert_eq!(
        fields(&session).floats.as_deref().unwrap(),
        [0.0, 1.0, -1.0]
    );
    assert_eq!(session.game_state().sound_counters().1, 2);
    // Two live destinations, one cached source. A miss owns neither.
    assert_eq!(sound_frames(&session).len(), before + 3);
    let first = parent_sound(&session, speaker);
    let second = parent_sound(&session, owner_frame(&session));
    let first_id = session.arena.sound(first).unwrap().audio_id().clone();
    let second_id = session.arena.sound(second).unwrap().audio_id().clone();
    assert_eq!(
        audio.sound_range(&first_id).unwrap(),
        [6.25, 12.5, 0.4, 0.3]
    );
    assert_eq!(audio.sound_volume(&first_id).unwrap(), 0.75);
    assert!(!audio.sound_looping(&first_id).unwrap());
    assert!(audio
        .sound_is_playing(&second_id, PlaybackQuery::Logical)
        .unwrap());
    session
        .arena
        .set_frame_position(speaker, [2.0, 0.0, 0.0])
        .unwrap();
    step(&mut session, &mut state, 16);
    assert_eq!(
        audio.sound(first.frame().0).unwrap().position,
        [2.0, 0.0, 0.0]
    );
    assert!(!audio
        .sound_is_playing(&second_id, PlaybackQuery::Logical)
        .unwrap());
    assert!(audio
        .sound_is_playing(&first_id, PlaybackQuery::Logical)
        .unwrap());
    let mut pcm = [0.0; 514];
    audio.mix_stereo(1000, &mut pcm).unwrap();
    assert!(pcm.iter().any(|sample| *sample != 0.0));
    assert!(!audio
        .sound_is_playing(&first_id, PlaybackQuery::Logical)
        .unwrap());

    let timer = session.game_state().sound_counters().3;
    let mut until = timer.period_ms() - timer.time_ms();
    while until > 0 {
        let dt = until.min(SCRIPT_TICK_MAX_MS);
        step(&mut session, &mut state, dt);
        until -= dt;
    }
    assert_eq!(sound_frames(&session).len(), before + 3);
    step(&mut session, &mut state, 1);
    assert_eq!(sound_frames(&session).len(), before + 1);
    assert!(audio.validate_sound_id(&first_id).is_err());
    assert!(audio.validate_sound_id(&second_id).is_err());
    close(&mut session, &mut state);
}

#[test]
fn repeated_stop_fades_count_each_request_and_retire_only_after_playback_stops() {
    let fixture = ScriptTestFixture::new("sound-fade");
    write_sample(&fixture);
    let (mut session, _, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_flt 1\nplaysound \"a.wav\",-1,12,.5,0,64\ncommandblock 0\n\
          commandblock 1\ncommandblock 0\n\
          commandblock 1\nplaysoundstop 0,64\nplaysoundstop 0,64\ncommandblock 0\nwait 2000",
    );
    let audio = session.audio.clone();
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    step(&mut session, &mut state, 16);
    let key = parent_sound(&session, owner_frame(&session));
    let id = session.arena.sound(key).unwrap().audio_id().clone();
    assert_eq!(audio.sound_volume(&id).unwrap(), 0.25);
    assert_eq!(session.game_state().sound_counters().2, 1);
    step(&mut session, &mut state, 16);
    assert_eq!(audio.sound_volume(&id).unwrap(), 0.5);
    assert_eq!(session.game_state().sound_counters().2, 0);
    step(&mut session, &mut state, 16);
    assert_eq!(audio.sound_volume(&id).unwrap(), 0.25);
    assert_eq!(session.game_state().sound_counters().2, 2);
    step(&mut session, &mut state, 16);
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    assert_eq!(session.game_state().sound_counters().2, 1);
    step(&mut session, &mut state, 16);
    assert!(audio.validate_sound_id(&id).is_err());
    close(&mut session, &mut state);
}

#[test]
fn unknown_game_sound_number_does_not_stop_a_live_voice_or_arm_a_fade() {
    let fixture = ScriptTestFixture::new("sound-handle");
    write_sample(&fixture);
    let (mut session, _, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_flt 2\nplaysound \"a.wav\",-1,12,.5\nlet flt[1] = 77\n\
          playsoundstop 1,64\ncommandblock 0\ncommandblock 1\n\
          let flt[1] = 0.9\nplaysoundstop 1\ncommandblock 0",
    );
    let audio = session.audio.clone();
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    step(&mut session, &mut state, 16);
    let sound = parent_sound(&session, owner_frame(&session));
    let id = session.arena.sound(sound).unwrap().audio_id().clone();
    assert!(audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    assert_eq!(session.game_state().sound_counters().2, 0);
    step(&mut session, &mut state, 16);
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    close(&mut session, &mut state);
}

#[test]
fn global_sound_keeps_its_creator_on_failed_release_and_retries_the_same_identity() {
    let fixture = ScriptTestFixture::new("sound-retained");
    write_sample(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        Some(
            b"commandblock 1\ndim_frm 1\ndim_flt 1\nfindframe 0,\"speaker\"\n\
          let flt[0] = 71\nplaysound \"a.wav\",0,14,.5,4\ncommandblock 0",
        ),
        b"wait 2000",
    );
    let speaker = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, speaker, b"speaker");
    step(&mut session, &mut state, 16);
    let runtime = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(runtime.fields.floats.as_deref().unwrap(), [71.0]);
    let key = parent_sound(&session, speaker);
    let id = session.arena.sound(key).unwrap().audio_id().clone();
    let audio = session.audio.clone();
    let failure =
        audio.with_sound_temporarily_missing(&id, || session.release_script_presentation());
    assert!(failure.unwrap_err().contains("stale sound identity"));
    assert_eq!(session.arena.sound(key).unwrap().audio_id(), &id);
    assert_eq!(
        session.arena.links(key.frame()).unwrap().parent,
        Some(speaker)
    );
    session.release_script_presentation().unwrap();
    assert!(audio.validate_sound_id(&id).is_err());
    session.release_script_presentation().unwrap();
    close(&mut session, &mut state);
}

pub(super) fn sample_table(id: u32, kind: u32) -> Vec<u8> {
    let mut table = [2u32, 11, 22, 0, 1, 3]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect::<Vec<_>>();
    table.extend(b"row");
    table.extend(id.to_le_bytes());
    table.extend(0u32.to_le_bytes());
    table.extend([1u8, 1]);
    table.extend(5u32.to_le_bytes());
    table.extend(b"a.wav");
    table.extend(100u32.to_le_bytes());
    table.extend(kind.to_le_bytes());
    table.extend(
        [3.0f32, 20.0, 0.6, 0.3, 0.5, 1.0, 0.75, 0.2]
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    table
}

#[test]
fn script_explosion_uses_sound_18_at_the_actor_position_and_releases_a_miss() {
    let fixture = ScriptTestFixture::new("blast-sound");
    write_sample(&fixture);
    let (mut session, _, mut state) =
        open(&fixture, None, b"explosion 4,25\nexplosion 4,25\nexplosion 4,25\nwait 5000");
    let frame = owner_frame(&session);
    let pos = [0.25, 0.5, 1.0];
    session.arena.set_frame_position(frame, pos).unwrap();
    session.mission_options.set_game_effects(crate::mission_options::OPTION_LOW);
    session.mission_options.set_game_sounds(crate::mission_options::OPTION_MEDIUM);
    let before = sound_frames(&session);
    step(&mut session, &mut state, 16);
    assert_eq!(sound_frames(&session), before);
    assert_eq!(session.game_state().sound_counters().1, 0);
    assert!(session.sound_table.load_bytes(&sample_table(18, 1)).unwrap());
    step(&mut session, &mut state, 16);
    assert_eq!(session.game_state().sound_counters().1, 1);
    let mut audible = sound_frames(&session).into_iter().filter(|key| {
        let frame = session.arena.sound(*key).unwrap();
        session.audio.sound_is_playing(frame.audio_id(), PlaybackQuery::Logical).unwrap()
    });
    let sound = audible.next().unwrap();
    assert!(audible.next().is_none());
    let id = session.arena.sound(sound).unwrap().audio_id();
    assert_eq!(session.audio.sound_volume(id).unwrap(), 0.75);
    assert_eq!(session.audio.sound(sound.frame().0).unwrap().position, pos);
    session.mission_options.set_game_sounds(crate::mission_options::OPTION_LOW);
    step(&mut session, &mut state, 16);
    assert_eq!(session.game_state().sound_counters().1, 1);
    assert_eq!(session.gameplay_tick.grenade_explosions.explosions.len(), 3);
    close(&mut session, &mut state);
}

#[test]
fn script_explosion_sound_error_retains_the_creator_until_terminal_cleanup() {
    let fixture = ScriptTestFixture::new("blast-sound-failure");
    write_sample(&fixture);
    let (mut session, _, mut state) = open(&fixture, None, b"explosion 4,25\nwait 5000");
    session.mission_options.set_game_sounds(crate::mission_options::OPTION_MEDIUM);
    assert!(session.sound_table.load_bytes(&sample_table(18, 3)).unwrap());
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
    assert_eq!(report.newly_isolated_actors, 1);
    assert_eq!(fields(&session).program_counter(), 0);
    assert!(state.frontiers[0].reason.contains("UnsupportedSoundType"));
    let fx = &session.gameplay_tick.grenade_explosions.explosions;
    assert_eq!(fx.len(), 1);
    assert_eq!(fx[0].flash_remaining_ms, 0);
    assert_eq!(session.game_state().sound_counters().1, 0);
    close(&mut session, &mut state);
}

#[test]
fn sound_ex_reuses_a_scene_sound_and_never_owns_the_frame_or_a_game_number() {
    let fixture = ScriptTestFixture::new("sound-ex");
    write_sample(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_frm 2\nfindframe 0,\"bell\"\nfindframe 1,\"object\"\n\
          playsoundex 1,30\nplaysoundex 0,99\ncommandblock 0\n\
          commandblock 1\nplaysoundex 0,30\nplaysoundex 0,30\ncommandblock 0",
    );
    assert!(session.sound_table.load_bytes(&sample_table(30, 1)).unwrap());
    let key = session.create_sound_frame_for_test();
    add_frame(&mut session, scene, key.frame(), b"bell");
    let object = session.arena.create_dummy_frame().unwrap();
    add_frame(&mut session, scene, object, b"object");
    let audio = session.audio.clone();
    audio.set_listener([0.0; 3], [1.0, 0.0, 0.0], None).unwrap();
    let id = session.arena.sound(key).unwrap().audio_id().clone();
    let before = sound_frames(&session).len();
    step(&mut session, &mut state, 16);
    assert_eq!(sound_frames(&session).len(), before);
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    step(&mut session, &mut state, 16);
    assert_eq!(sound_frames(&session).len(), before + 1);
    assert_eq!(session.game_state().sound_counters().1, 0);
    assert_eq!(audio.sound_volume(&id).unwrap(), 0.75);
    assert!(audio.sound_looping(&id).unwrap());
    assert!(audio.sound_is_playing(&id, PlaybackQuery::Voice).unwrap());
    session.release_script_presentation().unwrap();
    assert_eq!(session.arena.sound(key).unwrap().audio_id(), &id);
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    close(&mut session, &mut state);
}

#[test]
fn enemy_change_anim_replaces_and_removes_the_humans_existing_override() {
    let fixture = ScriptTestFixture::new("enemy-anim");
    let (mut session, _, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\nenemy_changeanim \"WaLK1.I3D\",\"alt.i3d\"\n\
          enemy_changeanim \"unknown\",\"ignore.i3d\"\ncommandblock 0\n\
          commandblock 1\nenemy_changeanim \"walk1.i3d\",\"Next.i3d\"\ncommandblock 0\n\
          commandblock 1\nenemy_changeanim \"walk1.i3d\"\ncommandblock 0",
    );
    let actor = presenter(&session);
    for expected in ["alt.i3d", "Next.i3d"] {
        step(&mut session, &mut state, 16);
        let human = session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .human(actor)
            .unwrap();
        assert_eq!(
            human.runtime.move_anims,
            [MoveAnimSlot {
                id: 6,
                name: expected.into()
            }]
        );
        assert!(!human.collection_is_empty(HumanResourceSlot::CustomAnimations));
        assert_eq!(human.anim_id(), 0);
    }
    step(&mut session, &mut state, 16);
    let human = session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .human(actor)
        .unwrap();
    assert!(human.collection_is_empty(HumanResourceSlot::CustomAnimations));
    close(&mut session, &mut state);
}

#[test]
fn person_playanim_interrupts_an_uninitialized_machine_after_the_human_reset_prefix() {
    let fixture = ScriptTestFixture::new("unbound-human");
    let (mut session, _, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"presenter\"\n\
          let flt[0] = 71\nperson_playanim 0,\"clip.i3d\",0\nlet flt[0] = 99\ncommandblock 0",
    );
    let actor = presenter(&session);
    let human = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .human_mut(actor)
        .unwrap();
    human.runtime.throw_swung = true;
    human.runtime.idle_time = 3;
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 1);
    let failed = &state.frontiers[0];
    assert_eq!((failed.opcode, failed.program_counter), (Some(96), 5));
    assert_eq!(failed.stage, RuntimeStage::ProcessInterrupted);
    assert!(failed
        .reason
        .contains("animation machine is not initialized"));
    let human = session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .human(actor)
        .unwrap();
    assert_eq!(human.runtime.idle_time, -1);
    assert!(!human.runtime.throw_swung);
    assert_eq!(fields(&session).floats.as_deref().unwrap(), [71.0]);
    close(&mut session, &mut state);
}

fn prepare_animation_scene(session: &mut MissionLoadSession) {
    session
        .select_host_message_pump(crate::host_message_pump::HostMessagePumpMode::NoWindow)
        .unwrap();
    session
        .collision
        .install_dynamic_grid_for_test(crate::game_collision::DynamicCollisionGrid {
            min_x: -100.0,
            min_z: -100.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 20,
            height: 20,
        });
}

pub(super) fn attach_entity(session: &mut MissionLoadSession, scene: SceneKey) -> (ActorReferenceId, ModelKey) {
    prepare_animation_scene(session);
    let actor = presenter(session);
    let old = session.loader().unwrap().content.actors.world.state(actor).unwrap().frame_id().unwrap();
    let frame = FrameKey(old.identity());
    let name = session.arena.frame_orig_name(frame).unwrap().to_vec();
    let model = crate::mission_load_session::human_player_game_init::tests::attach_human_rig(session, scene, actor);
    session.arena.set_frame_name(frame, None).unwrap();
    session.arena.set_frame_name(model.root(), Some(&name)).unwrap();
    session.human_game_init_in_session(scene, actor, false).unwrap();
    (actor, model)
}

pub(super) fn attach_player(
    session: &mut MissionLoadSession,
    scene: SceneKey,
) -> (ActorReferenceId, ModelKey) {
    prepare_animation_scene(session);
    let player = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(2);
    let model = crate::mission_load_session::human_player_game_init::tests::attach_human_rig(
        session, scene, player,
    );
    session
        .arena
        .set_frame_name(model.root(), Some(b"subject"))
        .unwrap();
    session.player_game_init_in_session(scene, player).unwrap();
    session.game_inline.set_player(Some(player));
    (player, model)
}

fn write_clip(fixture: &ScriptTestFixture) {
    fixture.write(
        "Anims/clip.5ds",
        &crate::mission_load_session::game_tick::tests::synthetic_5ds(b"base"),
    );
}

#[test]
fn person_playanim_binds_the_player_machine_blends_and_releases_both_live_slots() {
    let fixture = ScriptTestFixture::new("person-blend");
    write_clip(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_act 2\ndim_flt 3\nfindactor 0,\"subject\"\nlet flt[2] = 71\n\
          person_playanim 1,\"clip.i3d\",2\nperson_playanim 2,\"clip.i3d\",2\n\
          person_playanim 0,\"clip.i3d\",0,SIMPLE,0\ncommandblock 0\n\
          commandblock 1\nperson_playanim 0,\"clip.i3d\",1,SIMPLE,0\ncommandblock 0\nwait 2000",
    );
    let (player, model) = attach_player(&mut session, scene);
    session
        .indicators
        .as_mut()
        .unwrap()
        .add_flags(crate::indicators::INDF_THIEF);
    step(&mut session, &mut state, 16);
    assert_eq!(
        fields(&session).floats.as_deref().unwrap(),
        [400.0, 0.0, 71.0]
    );
    assert!(!session
        .indicators
        .as_ref()
        .unwrap()
        .is_shown(crate::indicators::INDF_THIEF));
    assert!(session.script_controls_animation(model.root()));
    let set = session
        .arena
        .original_model_driver_animation_set(model, 0)
        .unwrap()
        .unwrap();
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(model, 1)
            .unwrap(),
        None
    );
    assert_eq!(
        session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        16
    );
    step(&mut session, &mut state, 16);
    assert_eq!(
        fields(&session).floats.as_deref().unwrap(),
        [400.0, 400.0, 71.0]
    );
    let human = session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .human(player)
        .unwrap();
    let machine = human.animation_machine().playback().unwrap();
    assert_eq!(machine.anim_index, 1);
    assert!(machine.stage_blending);
    assert_eq!(machine.track, -1);
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(model, 1)
            .unwrap(),
        Some(set)
    );
    assert_eq!(
        session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        32
    );
    assert_eq!(
        session
            .arena
            .original_model_animation_time(model, 1)
            .unwrap(),
        16
    );
    session.release_script_presentation().unwrap();
    assert!(!session.script_controls_animation(model.root()));
    for slot in 0..2 {
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(model, slot)
                .unwrap(),
            None
        );
    }
    session.release_script_presentation().unwrap();
    close(&mut session, &mut state);
}

#[test]
fn person_stopanim_retires_only_the_living_actors_scripted_playback() {
    for alive in [true, false] {
        let fixture = ScriptTestFixture::new("person-stop");
        write_clip(&fixture);
        let (mut session, scene, mut state) = open(
            &fixture,
            None,
            b"commandblock 1\ndim_act 2\ndim_flt 1\nfindactor 0,\"subject\"\n\
              person_playanim 0,\"clip.i3d\",0,SIMPLE,0\nperson_stopanim 1\nperson_stopanim -1\ncommandblock 0\n\
              commandblock 1\nperson_stopanim 0\nlet flt[0] = 18\ncommandblock 0\nwait 2000",
        );
        let (actor, model) = attach_player(&mut session, scene);
        step(&mut session, &mut state, 16);
        assert!(session.script_controls_animation(model.root()));
        session.loader.as_mut().unwrap().content.actors.world.human_mut(actor).unwrap().set_alive(alive);
        step(&mut session, &mut state, 16);
        assert_eq!(session.script_controls_animation(model.root()), !alive);
        if alive {
            let human = session.loader().unwrap().content.actors.world.human(actor).unwrap();
            assert_eq!(human.next_anim_id(), crate::human_actor::ANIM_BREATH01A);
            assert!(human.person_anim_request().is_some());
            assert_eq!(session.arena.original_model_driver_animation_set(model, 0).unwrap(), None);
        }
        close(&mut session, &mut state);
    }
}

#[test]
fn simple_person_animation_releases_the_slot_when_the_model_finishes() {
    let fixture = ScriptTestFixture::new("person-once");
    write_clip(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"subject\"\n\
          person_playanim 0,\"clip.i3d\",0,SIMPLE,0\ncommandblock 0\nwait 2000",
    );
    let (_, model) = attach_player(&mut session, scene);
    for _ in 0..5 {
        step(&mut session, &mut state, 75);
    }
    assert!(session.script_controls_animation(model.root()));
    assert_eq!(
        session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        375
    );
    step(&mut session, &mut state, 26);
    assert!(!session.script_controls_animation(model.root()));
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(model, 0)
            .unwrap(),
        None
    );
    close(&mut session, &mut state);
}

fn write_moving_clip(fixture: &ScriptTestFixture) {
    write_clip(fixture);
    // Five position keys, no direction keys. The clip lasts 400 ms and
    // C_animations::Tick first signals ANIMTICK_END past 400 - 250 ms.
    let mut track = 4u32.to_le_bytes().to_vec();
    track.extend(
        [0.0f32, 0.0, 0.0, 4.0, 0.0, 0.0]
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    track.extend([400u32, 100, 5].into_iter().flat_map(u32::to_le_bytes));
    for x in 0..=4 {
        track.extend([x as f32, 0.0, 0.0].into_iter().flat_map(f32::to_le_bytes));
    }
    track.extend(0u32.to_le_bytes());
    fixture.write("Anims/clip.tck", &track);
}

#[test]
fn person_playanim_track_updates_actor_and_model_and_signals_end_after_the_strict_boundary() {
    let fixture = ScriptTestFixture::new("person-track");
    write_moving_clip(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"subject\"\n\
          person_playanim 0,\"clip.i3d\",0\ncommandblock 0\nwait 2000",
    );
    let (player, model) = attach_player(&mut session, scene);
    step(&mut session, &mut state, 75);
    step(&mut session, &mut state, 75);
    let world = &session.loader().unwrap().content.actors.world;
    let human = world.human(player).unwrap();
    assert_eq!(fields(&session).floats.as_deref().unwrap(), [400.0]);
    assert_eq!(human.action_state(), crate::human_actor::HUMAN_ACTION_TRACK);
    assert_eq!(
        human.animation_machine().playback().unwrap().track_time,
        150
    );
    assert_eq!(world.state(player).unwrap().pos(), [3.5, 0.0, 3.0]);
    assert_eq!(human.runtime.pos, world.state(player).unwrap().pos());
    assert_eq!(
        session.arena.frame_local_position(model.root()).unwrap(),
        human.runtime.pos
    );
    step(&mut session, &mut state, 1);
    let human = session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .human(player)
        .unwrap();
    assert_eq!(human.action_state(), crate::human_actor::HUMAN_ACTION_STAND);
    assert!(human.test_ground());
    assert!(session.script_controls_animation(model.root()));
    for _ in 0..3 {
        step(&mut session, &mut state, 83);
    }
    let world = &session.loader().unwrap().content.actors.world;
    let end = [6.0, 0.0, 3.0];
    assert_eq!(world.state(player).unwrap().pos(), end);
    assert_eq!(world.human(player).unwrap().runtime.pos, end);
    assert_eq!(
        session.arena.frame_local_position(model.root()).unwrap(),
        end
    );
    assert_eq!(session.game_state().player_pos(), end);
    assert!(!session.script_controls_animation(model.root()));
    close(&mut session, &mut state);
}

#[test]
fn person_playanim_cache_miss_reads_the_active_set_and_release_preserves_a_rebound_slot() {
    let fixture = ScriptTestFixture::new("person-rebound");
    write_clip(&fixture);
    fixture.write(
        "Anims/other.5ds",
        &crate::mission_load_session::game_tick::tests::synthetic_5ds(b"neck"),
    );
    let (mut session, scene, mut state) = open(&fixture, None,
        b"commandblock 1\ndim_act 1\ndim_flt 2\nfindactor 0,\"subject\"\nlet flt[0] = 71\n\
          person_playanim 0,\"missing.i3d\",0,SIMPLE,0\nperson_playanim 0,\"clip.i3d\",-1,SIMPLE,0\n\
          person_playanim 0,\"missing.i3d\",1,SIMPLE,0\nperson_playanim 0,\"other.i3d\",-1,SIMPLE,0\n\
          commandblock 0\nwait 2000");
    let (_, model) = attach_player(&mut session, scene);
    step(&mut session, &mut state, 16);
    assert_eq!(fields(&session).floats.as_deref().unwrap(), [0.0, 400.0]);
    let other = session
        .arena
        .original_model_driver_animation_set(model, 1)
        .unwrap()
        .unwrap();
    assert_ne!(
        session
            .arena
            .original_model_driver_animation_set(model, 0)
            .unwrap(),
        Some(other)
    );
    assert_eq!(
        session
            .arena
            .set_model_animation_set_host(model, Some(other), 0, 1.0, 0)
            .unwrap(),
        0
    );
    session.release_script_presentation().unwrap();
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(model, 0)
            .unwrap(),
        Some(other)
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(model, 1)
            .unwrap(),
        None
    );
    session
        .arena
        .set_model_animation_set_host(model, None, 0, 0.0, 0)
        .unwrap();
    close(&mut session, &mut state);
}
