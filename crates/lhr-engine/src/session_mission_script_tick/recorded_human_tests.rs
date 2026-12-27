use super::*;
use crate::animation_blending::{I3DANIMOP_LOOP, I3DANIMOP_ONCE};
use crate::animation_set_store::AnimationSetKey;
use crate::cutscene_recorder::{
    ACTOR_ENTITY, ACTOR_PLAYER, CAMERA_KEY_SIZE, CUTKEYF_UNKNOWN_1, CUTSCENE_END_FOV,
    CUTSCENE_FILE_MAGIC, FILE_ACTOR_SIZE, FILE_HEADER_SIZE, RECORDS_BLOCK_HEADER, TARGET_KEY_SIZE,
};
use crate::frame_camera::CameraKey;
use crate::human_actor::{
    ANIM_WALK1, HUMAN_REC_ANIM_BASE, HUMAN_REC_ANIM_LOOP, HUMAN_REC_ANIM_NO_BLEND,
    HUMAN_REC_ANIM_RESET, HUMAN_REC_ANIM_TCK,
};
use crate::mission_load_session::game_tick::tests::synthetic_5ds;
use crate::model_loading::ModelKey;
use crate::session_cutscene_host::release_session_cutscene_host;

const REP: &str = "records/human.rep";
const FIRST: u32 = 0x402;
const SECOND: u32 = 0x403;
const RESET: u32 = HUMAN_REC_ANIM_RESET;
const LOOP: u32 = HUMAN_REC_ANIM_LOOP;

// No game assets. A wire-size actor block with two real skeletal clips, a
// hole in the name table and a separate camera end marker. The times in
// this fixture let a single Tick cross several different PlayRecord keys.
type Key = (u32, u32, u32, u32, f32);

fn word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn recording(keys: &[Key], actor_type: i32) -> Vec<u8> {
    let names = ["absent.i3d", "unused.i3d", "first.i3d", "second.i3d"];
    let sizes = [8, 0x28, 0x2c, 0x38];
    let mut block = vec![0; RECORDS_BLOCK_HEADER];
    for &(ms, kind, anim, phase, x) in keys {
        let start = block.len();
        block.resize(start + sizes[kind as usize], 0);
        let rec = &mut block[start..];
        word(rec, 0, ms);
        word(rec, 4, kind);
        word(rec, 8, x.to_bits());
        word(rec, 0x14, 1.0f32.to_bits());
        word(rec, 0x24, anim);
        if kind >= 2 {
            word(rec, 0x28, phase);
        }
    }
    let mut rep = vec![0; FILE_HEADER_SIZE];
    word(&mut rep, 0, CUTSCENE_FILE_MAGIC as u32);
    word(&mut rep, 4, 8 + names.len() as u32 * 0x34);
    word(&mut rep, 8, block.len() as u32);
    word(&mut rep, 12, 1);
    word(&mut rep, 0x14, 3);
    word(&mut rep, 0x18, 1);
    rep.extend_from_slice(&(names.len() as u32).to_le_bytes());
    rep.extend_from_slice(&0x102u32.to_le_bytes());
    for (index, name) in names.iter().enumerate() {
        rep.extend_from_slice(&(index as u32).to_le_bytes());
        let mut bytes = [0; 48];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        rep.extend_from_slice(&bytes);
    }
    let mut actor = [0; FILE_ACTOR_SIZE];
    actor[..5].copy_from_slice(b"AgEnT");
    actor[0x24..0x28].copy_from_slice(b"hum0");
    for (kind, size) in sizes.into_iter().enumerate() {
        word(&mut actor, 0x48 + kind * 4, size as u32);
    }
    word(&mut actor, 0x5c, keys.last().unwrap().0);
    word(&mut actor, 0x60, actor_type as u32);
    word(&mut actor, 0x64, block.len() as u32);
    rep.extend_from_slice(&actor);
    rep.extend_from_slice(&block);
    for (ms, fov) in [(0, 60.0), (500, 60.0), (1000, CUTSCENE_END_FOV)] {
        let mut camera = [0; CAMERA_KEY_SIZE];
        word(&mut camera, 0, ms);
        word(&mut camera, 4, ms);
        word(&mut camera, 8, CUTKEYF_UNKNOWN_1);
        word(&mut camera, 12, 2.0f32.to_bits());
        word(&mut camera, 16, 3.0f32.to_bits());
        word(&mut camera, 0x34, fov.to_bits());
        rep.extend_from_slice(&camera);
    }
    let mut target = [0; TARGET_KEY_SIZE];
    word(&mut target, 8, CUTKEYF_UNKNOWN_1);
    word(&mut target, 12, 2.0f32.to_bits());
    word(&mut target, 16, 3.0f32.to_bits());
    word(&mut target, 20, 10.0f32.to_bits());
    rep.extend_from_slice(&target);
    rep
}

fn scene(tag: &str, commands: &str, keys: &[Key]) -> (Actors, ModelKey, CameraKey) {
    scene_with_type(tag, commands, keys, ACTOR_ENTITY)
}

fn scene_with_type(
    tag: &str,
    commands: &str,
    keys: &[Key],
    actor_type: i32,
) -> (Actors, ModelKey, CameraKey) {
    scene_with_first(
        tag,
        commands,
        keys,
        actor_type,
        &synthetic_5ds(b"base"),
        |_| {},
    )
}

fn scene_with_first(
    tag: &str,
    commands: &str,
    keys: &[Key],
    actor_type: i32,
    first: &[u8],
    setup: impl FnOnce(&ScriptTestFixture),
) -> (Actors, ModelKey, CameraKey) {
    let mut a = Actors::open_with_setup(tag, commands, |fixture| {
        fixture.write(REP, &recording(keys, actor_type));
        fixture.write("Anims/first.5ds", first);
        // The pose already owns neck and spine interpolators. Use a new
        // destination so the second clip actually appends one after base.
        fixture.write("Anims/second.5ds", &synthetic_5ds(b"r_hand"));
        fixture.write("Anims/script.5ds", &synthetic_5ds(b"back2"));
        let mut tck = vec![0; 68];
        word(&mut tck, 0, 4);
        word(&mut tck, 28, 100);
        word(&mut tck, 32, 100);
        word(&mut tck, 36, 2);
        word(&mut tck, 52, 4.0f32.to_bits());
        fixture.write("Anims/first.tck", &tck);
        setup(fixture);
    });
    let (agent, model) = presentation_tests::attach_entity(&mut a.session, a.scene);
    assert_eq!(agent, a.agent);
    make_live(a.world_mut(), agent);
    a.session.arena.set_frame_on(model.root(), 1).unwrap();
    let camera = presentation_tests::bind_camera(&mut a.session, a.scene);
    assert!(a.session.try_start_rep_cutscene(REP));
    assert_eq!(
        a.session
            .gameplay_tick
            .cutscene_host
            .opened_anim_sets()
            .len(),
        2
    );
    (a, model, camera)
}

mod notes {
    include!("recorded_note_tests.rs");
}

fn clip(a: &Actors, model: ModelKey, slot: u32, bone: &[u8]) -> AnimationSetKey {
    let arena = &a.session.arena;
    let key = arena
        .original_model_driver_animation_set(model, slot)
        .unwrap()
        .unwrap();
    let link = arena
        .animation_sets()
        .get(key)
        .unwrap()
        .anim_link(0)
        .unwrap();
    assert_eq!(link.strip_suffix(b"\0").unwrap_or(link), bone);
    key
}

fn stopped(a: &Actors, model: ModelKey) {
    assert!(!a
        .session
        .gameplay_tick
        .cutscene_host
        .advances_model_clock(&a.session.arena, model.root()));
    for slot in 0..=1 {
        assert_eq!(
            a.session
                .arena
                .original_model_driver_animation_set(model, slot)
                .unwrap(),
            None
        );
    }
}

#[test]
fn recorded_human_switches_live_slots_seeks_phase_and_ticks_only_once() {
    let (mut a, model, _) = scene(
        "rep-human-phase",
        "commandblock 0",
        &[
            (0, 1, FIRST | RESET | LOOP, 0, 0.),
            (100, 1, FIRST | RESET | LOOP, 0, 10.),
            (200, 2, SECOND | HUMAN_REC_ANIM_BASE, 0xf000_0003, 20.),
            (500, 3, SECOND | RESET | LOOP, 2, 50.),
        ],
    );
    a.session.drain_and_tick_cutscene_host(50).unwrap();
    let first = clip(&a, model, 1, b"base");
    assert_eq!(a.human().anim_id(), FIRST as i32);
    assert_eq!(
        a.session
            .arena
            .original_model_animation_options(model, 1)
            .unwrap(),
        I3DANIMOP_LOOP as i32
    );
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 1)
            .unwrap(),
        50
    );
    assert_eq!(
        a.session.arena.frame_local_position(model.root()).unwrap(),
        [5., 0., 0.]
    );
    a.session.tick_cutscene_animations(50).unwrap();
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 1)
            .unwrap(),
        50
    );

    a.session.drain_and_tick_cutscene_host(100).unwrap();
    assert_eq!(clip(&a, model, 1, b"base"), first);
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 1)
            .unwrap(),
        150
    );
    a.session.drain_and_tick_cutscene_host(80).unwrap();
    let second = clip(&a, model, 0, b"r_hand");
    assert_ne!(first, second);
    let controller = a
        .session
        .arena
        .original_model_controller(model)
        .unwrap()
        .unwrap();
    let base = controller
        .active_evaluators()
        .iter()
        .filter_map(|&id| controller.evaluator(id))
        .find(|e| a.session.arena.frame_orig_name(e.destination).unwrap() == b"base")
        .unwrap();
    assert_ne!(controller.active_evaluators().last(), Some(&base.id));
    assert_eq!(base.bindings[1].flags, 0);
    assert_eq!(
        a.session
            .arena
            .original_model_animation_options(model, 0)
            .unwrap(),
        I3DANIMOP_ONCE as i32
    );
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        3 * 40 + 30
    );
    assert!(
        (a.session
            .arena
            .original_model_animation_blend(model, 0)
            .unwrap()
            - 0.12)
            .abs()
            < 1e-5
    );
    assert!(
        (a.session
            .arena
            .original_model_animation_blend(model, 1)
            .unwrap()
            - 0.88)
            .abs()
            < 1e-5
    );
    a.session.drain_and_tick_cutscene_host(225).unwrap();
    assert!(!a
        .session
        .arena
        .original_model_animation_is_on(model, 1)
        .unwrap());
    assert_eq!(
        a.session
            .arena
            .original_model_animation_blend(model, 0)
            .unwrap(),
        1.
    );
    a.session.drain_and_tick_cutscene_host(65).unwrap();
    assert_eq!(clip(&a, model, 1, b"r_hand"), second);
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 1)
            .unwrap(),
        2 * 40 + 20
    );
    assert!(!a
        .session
        .arena
        .original_model_animation_is_on(model, 0)
        .unwrap());
    a.session.drain_and_tick_cutscene_host(480).unwrap();
    stopped(&a, model);
    assert_eq!(
        a.session.arena.frame_local_position(model.root()).unwrap(),
        [50., 0., 0.]
    );
    release_session_cutscene_host(&mut a.session);
    assert!(a.session.arena.animation_sets().get(first).is_err());
    assert!(a.session.arena.animation_sets().get(second).is_err());
    a.finish();
}

#[test]
fn recorded_base_flag_excludes_the_final_interpolator() {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:230-243. A timed replay
    // of the same clip reuses the last interpolator on both slots.
    let (mut a, model, _) = scene(
        "rep-human-last-base",
        "commandblock 0",
        &[
            (0, 1, FIRST | RESET, 0, 0.),
            (100, 2, FIRST | HUMAN_REC_ANIM_BASE, 1, 1.),
        ],
    );
    a.session.drain_and_tick_cutscene_host(50).unwrap();
    let first = clip(&a, model, 1, b"base");
    a.session.drain_and_tick_cutscene_host(80).unwrap();
    assert_eq!(clip(&a, model, 0, b"base"), first);
    let arena = &a.session.arena;
    let controller = arena.original_model_controller(model).unwrap().unwrap();
    let last = controller
        .evaluator(*controller.active_evaluators().last().unwrap())
        .unwrap();
    assert_eq!(arena.frame_orig_name(last.destination).unwrap(), b"base");
    assert_eq!(last.bindings[1].flags, 4);
    release_session_cutscene_host(&mut a.session);
    stopped(&a, model);
    a.finish();
}

#[test]
fn recorded_human_applies_track_after_no_blend_and_skip_retains_human_placement() {
    let (mut a, model, camera) = scene(
        "rep-human-track",
        "commandblock 0",
        &[
            (
                0,
                1,
                FIRST | RESET | HUMAN_REC_ANIM_TCK | HUMAN_REC_ANIM_NO_BLEND,
                0,
                5.,
            ),
            (200, 1, SECOND, 0, 25.),
        ],
    );
    let original = a
        .session
        .arena
        .frame_local_position(camera.frame())
        .unwrap();
    a.session.drain_and_tick_cutscene_host(50).unwrap();
    assert_eq!(
        a.session.arena.frame_local_position(model.root()).unwrap(),
        [7., 0., 0.]
    );
    assert_ne!(
        a.session
            .arena
            .frame_local_position(camera.frame())
            .unwrap(),
        original
    );
    a.session.skip_active_cutscene();
    a.session.skip_active_cutscene();
    stopped(&a, model);
    assert_eq!(
        a.session
            .arena
            .frame_local_position(camera.frame())
            .unwrap(),
        original
    );
    assert_eq!(a.session.arena.camera_fov(camera).unwrap(), Some(0.75));
    assert_eq!(
        a.session.arena.frame_local_position(model.root()).unwrap(),
        [7., 0., 0.]
    );
    release_session_cutscene_host(&mut a.session);
    a.finish();
}

#[test]
fn recorded_human_missing_clip_reports_the_reached_key_and_keeps_a_releasable_prefix() {
    let (mut a, model, _) = scene(
        "rep-human-missing",
        "commandblock 0",
        &[(0, 1, FIRST | RESET, 0, 1.), (100, 1, 0x400, 0, 2.)],
    );
    a.session.drain_and_tick_cutscene_host(50).unwrap();
    let first = clip(&a, model, 1, b"base");
    let error = a.session.drain_and_tick_cutscene_host(60).unwrap_err();
    for word in ["human.rep", "agent", "absent.i3d", "clip 0", "100 ms"] {
        assert!(error.to_ascii_lowercase().contains(word), "{error}");
    }
    assert_eq!(
        a.session.drain_and_tick_cutscene_host(1).unwrap_err(),
        error
    );
    assert_eq!(clip(&a, model, 1, b"base"), first);
    release_session_cutscene_host(&mut a.session);
    stopped(&a, model);
    a.finish();
}

#[test]
fn delayed_player_key_places_the_actor_before_the_clip_is_due() {
    let (mut a, model, _) = scene_with_type(
        "rep-human-late-key",
        "commandblock 0",
        &[(100, 1, 0x400 | RESET, 0, 7.)],
        ACTOR_PLAYER,
    );
    a.session.drain_and_tick_cutscene_host(40).unwrap();
    assert_eq!(
        a.session.arena.frame_local_position(model.root()).unwrap(),
        [7., 0., 0.]
    );
    assert!(a
        .session
        .gameplay_tick
        .cutscene_host
        .advances_model_clock(&a.session.arena, model.root()));
    assert_eq!(
        a.session
            .arena
            .original_model_driver_animation_set(model, 1)
            .unwrap(),
        None
    );
    let error = a.session.drain_and_tick_cutscene_host(60).unwrap_err();
    assert!(
        error.contains("absent.i3d") && error.contains("100 ms"),
        "{error}"
    );
    release_session_cutscene_host(&mut a.session);
    stopped(&a, model);
    a.finish();
}

#[test]
fn recorded_catalog_motion_uses_the_actor_override_and_reports_a_missing_file() {
    let (mut a, model, _) = scene(
        "rep-human-catalog",
        "commandblock 0",
        &[
            (0, 1, ANIM_WALK1 as u32 | RESET, 0, 2.),
            (100, 1, FIRST | RESET, 0, 3.),
            (200, 1, ANIM_WALK1 as u32 | RESET, 0, 4.),
        ],
    );
    let agent = a.agent;
    a.world_mut()
        .human_mut(agent)
        .unwrap()
        .change_anim(b"walk1.i3d", b"script.i3d")
        .unwrap();
    a.session.drain_and_tick_cutscene_host(10).unwrap();
    clip(&a, model, 0, b"back2");
    assert_eq!(a.human().anim_id(), ANIM_WALK1);
    a.session.drain_and_tick_cutscene_host(110).unwrap();
    clip(&a, model, 1, b"base");
    a.world_mut()
        .human_mut(agent)
        .unwrap()
        .change_anim(b"walk1.i3d", b"lost.i3d")
        .unwrap();
    let error = a.session.drain_and_tick_cutscene_host(100).unwrap_err();
    assert!(error.contains("lost.i3d"), "{error}");
    release_session_cutscene_host(&mut a.session);
    stopped(&a, model);
    a.finish();
}

#[test]
fn recunload_before_camera_lock_fov_and_person_playanim_preserves_the_new_owners() {
    let (mut a, model, camera) = scene(
        "rep-human-handoff",
        "dim_flt 1\ndim_frm 1\nfindframe 0,\"destination\"\nrecunload\n\
         camera_lock 0\ncamera_setfov 90\nperson_playanim 1,\"script.i3d\",0,SIMPLE,0\n\
         commandblock 0\nwait 2000",
        &[(0, 1, FIRST | RESET, 0, 4.), (20, 1, SECOND | RESET, 0, 8.)],
    );
    a.session.drain_and_tick_cutscene_host(40).unwrap();
    clip(&a, model, 0, b"r_hand");
    a.advance(1);
    assert_eq!(a.fields().floats.as_deref().unwrap()[0], 400.);
    assert!(a.state.pending_cutscene_commands.is_empty());
    assert!(a
        .session
        .gameplay_tick
        .cutscene_host
        .opened_anim_sets()
        .is_empty());
    let script = clip(&a, model, 0, b"back2");
    assert!(a.session.script_controls_animation(model.root()));
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        50
    );
    a.session.drain_and_tick_cutscene_host(50).unwrap();
    a.advance(1);
    assert_eq!(
        a.session
            .arena
            .frame_local_position(camera.frame())
            .unwrap(),
        [13., 0., 9.]
    );
    assert_eq!(
        a.session.arena.camera_fov(camera).unwrap(),
        Some(std::f32::consts::FRAC_PI_2)
    );
    assert_eq!(clip(&a, model, 0, b"back2"), script);
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        100
    );
    assert!(a.session.script_controls_animation(model.root()));
    a.finish();
}

#[test]
fn recording_skip_keeps_an_independent_camera_and_a_restarted_instance_of_the_same_clip() {
    let (mut a, model, camera) = scene(
        "rep-human-rebind",
        "commandblock 0",
        &[(0, 1, FIRST | RESET, 0, 4.), (20, 1, SECOND | RESET, 0, 8.)],
    );
    a.session.drain_and_tick_cutscene_host(40).unwrap();
    let second = clip(&a, model, 0, b"r_hand");
    let arena = &mut a.session.arena;
    assert_eq!(
        arena
            .set_model_animation_set_host(model, Some(second), 0, 0.6, I3DANIMOP_LOOP as i32)
            .unwrap(),
        0
    );
    arena
        .set_original_model_animation_time(model, 0, 123)
        .unwrap();
    arena.camera_set_position(camera, [14., 3., -2.]).unwrap();
    arena.camera_set_fov(camera, 1.2).unwrap();
    arena.camera_set_range(camera, 0.2, 80.).unwrap();
    arena.camera_update(camera).unwrap();
    a.session.skip_active_cutscene();
    release_session_cutscene_host(&mut a.session);
    assert_eq!(clip(&a, model, 0, b"r_hand"), second);
    let arena = &mut a.session.arena;
    assert_eq!(arena.original_model_animation_time(model, 0).unwrap(), 123);
    assert_eq!(arena.original_model_animation_blend(model, 0).unwrap(), 0.6);
    assert_eq!(
        arena.original_model_driver_animation_set(model, 1).unwrap(),
        None
    );
    assert_eq!(
        arena.frame_local_position(camera.frame()).unwrap(),
        [14., 3., -2.]
    );
    assert_eq!(arena.camera_fov(camera).unwrap(), Some(1.2));
    assert_eq!(arena.camera_clip_range(camera).unwrap(), Some([0.2, 80.]));
    assert_eq!(
        arena
            .set_model_animation_set_host(model, None, 0, 0., 0)
            .unwrap(),
        0
    );
    assert!(arena.animation_sets().get(second).is_err());
    a.finish();
}

#[test]
fn recording_releases_camera_properties_only_if_it_made_the_latest_write() {
    let (mut a, _, camera) = scene(
        "rep-camera-owner",
        "commandblock 0",
        &[(0, 1, FIRST | RESET, 0, 4.)],
    );
    a.session.drain_and_tick_cutscene_host(30).unwrap();
    let arena = &mut a.session.arena;
    let pose = arena.frame_local_position(camera.frame()).unwrap();
    let fov = arena.camera_fov(camera).unwrap().unwrap();
    assert_ne!(fov, 0.75);
    assert_eq!(arena.camera_clip_range(camera).unwrap(), Some([0.1, 300.]));
    // A script can lock onto the same pose or choose the same range.
    // Borrow its FOV for one further camera tick before releasing it.
    arena.camera_set_position(camera, pose).unwrap();
    arena.camera_set_range(camera, 0.1, 300.).unwrap();
    arena.camera_set_fov(camera, 1.2).unwrap();
    a.session.drain_and_tick_cutscene_host(30).unwrap();
    assert!((a.session.arena.camera_fov(camera).unwrap().unwrap() - fov).abs() < 1e-5);
    a.session.skip_active_cutscene();
    let arena = &a.session.arena;
    assert_eq!(arena.frame_local_position(camera.frame()).unwrap(), pose);
    assert_eq!(arena.camera_clip_range(camera).unwrap(), Some([0.1, 300.]));
    assert_eq!(arena.camera_fov(camera).unwrap(), Some(1.2));
    a.finish();
}

#[test]
fn recording_borrows_a_running_script_animation_and_returns_its_clock_after_skip() {
    let (mut a, model, _) = scene(
        "rep-human-outgoing",
        "dim_flt 1\nperson_playanim 1,\"script.i3d\",0,SIMPLE,0\ncommandblock 0\nwait 2000",
        &[(0, 1, FIRST | RESET, 0, 4.)],
    );
    a.advance(1);
    let script = clip(&a, model, 0, b"back2");
    a.session.drain_and_tick_cutscene_host(30).unwrap();
    assert!(!a
        .session
        .arena
        .original_model_animation_is_on(model, 0)
        .unwrap());
    a.advance(1);
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 1)
            .unwrap(),
        30
    );
    a.session.skip_active_cutscene();
    assert_eq!(clip(&a, model, 0, b"back2"), script);
    assert!(a
        .session
        .arena
        .original_model_animation_is_on(model, 0)
        .unwrap());
    assert_eq!(
        a.session
            .arena
            .original_model_animation_blend(model, 0)
            .unwrap(),
        1.
    );
    let before = a
        .session
        .arena
        .original_model_animation_time(model, 0)
        .unwrap();
    a.advance(1);
    assert_eq!(
        a.session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        before + 50
    );
    a.finish();
}
