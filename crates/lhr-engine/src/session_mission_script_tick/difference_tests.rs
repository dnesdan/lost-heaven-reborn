use super::*;
use crate::actor_world::{get_frame_actor, live_frame_key, ActorSource};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::FrameKey;
use crate::game_housekeeping::{
    CT_DIFF, CT_DIFF_ACTOR, CT_DIFF_FRAME, CT_DIFF_FRAME_ACTOR, CT_DIFF_PROGRAMS, FRAME_TYPE_DUMMY,
};
use crate::mission_content_loading::NamedGlobalProgramOutcome;
use crate::mission_load_session::{GameInitProgramDiagnostic, SessionGameDiffPrograms};

mod actors {
    include!("difference_actor_tests.rs");
}

mod cache {
    include!("difference_cache_tests.rs");
}

mod sound {
    include!("difference_sound_tests.rs");
}

fn name(value: &[u8]) -> Vec<u8> {
    let mut field = (value.len() as u32).to_le_bytes().to_vec();
    field.extend(value);
    field
}

fn frame_record(kind: i32, frame: &[u8], parent: &[u8]) -> Vec<u8> {
    let mut bytes = kind.to_le_bytes().to_vec();
    for value in [4.0f32, 5., 6., 1., 1., 1., 1., 0., 0., 0.] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(name(frame));
    bytes.extend(name(parent));
    bytes
}

fn dummy(frame: &[u8], parent: &[u8]) -> Vec<u8> {
    chunk(
        CT_DIFF_FRAME,
        &frame_record(FRAME_TYPE_DUMMY, frame, parent),
    )
}

pub(super) fn dummy_difference(frame: &[u8], parent: &[u8]) -> Vec<u8> {
    chunk(CT_DIFF, &dummy(frame, parent))
}

fn open(
    fixture: &ScriptTestFixture,
    script: &[u8],
) -> (MissionLoadSession, SceneKey, MissionScriptTickState) {
    let body = detector_actor_chunk(b"trigger", b"load", script);
    fixture.write_mission(
        "diff_lab",
        &four_ds(&[dummy_frame(b"trigger"), dummy_frame(b"holder")]),
        &scene2(&body),
    );
    let (session, scene) = open_test_mission(fixture, "diff_lab");
    (session, scene, MissionScriptTickState::new())
}

fn find(session: &MissionLoadSession, scene: SceneKey, name: &[u8]) -> Option<FrameKey> {
    session
        .arena
        .scene_find_frame(scene, Some(name), 0xffff, MAX_LOOKUP_VISITS)
        .unwrap()
}

fn finish(mut session: MissionLoadSession, mut scripts: MissionScriptTickState) {
    release_mission_script_tick_state(&mut session, &mut scripts);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn load_differences_publishes_actor_bindings_and_callable_programs_before_next_command() {
    let fixture = ScriptTestFixture::new("difference-owners");
    let mut records = dummy(b"anchor", b"holder");
    records.extend(chunk(CT_DIFF_FRAME_ACTOR, &1u32.to_le_bytes()));
    records.extend(chunk(
        CT_DIFF_ACTOR,
        &[name(b"holder"), 33u32.to_le_bytes().to_vec()].concat(),
    ));
    records.extend(chunk(
        CT_DIFF_PROGRAMS,
        &[
            &program_record(b"toggle", b"setmissionnumber 1")[6..],
            &program_record(
                b"TOGGLE",
                b"commandblock 1\nsetmissionnumber 12\ncommandblock 0",
            )[6..],
        ]
        .concat(),
    ));
    let mut file = chunk(CT_DIFF, &records);
    file.extend([0x51; 13]); // data outside the root is not another record
    fixture.write("diff/owned.chg", &file);
    let (mut session, scene, mut scripts) = open(
        &fixture, b"commandblock 1\ndim_frm 1\ndim_flt 3\nloaddifferences \"owned.chg\"\n\
        findframe 0,\"anchor\"\nlet flt[0] = 9\nlet flt[1] = 8\nlet flt[2] = 7\nfrm_setpos 0,0\ncommandblock 0\ncleardifferences",
    );
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    let holder = find(&session, scene, b"holder").unwrap();
    let frame = find(&session, scene, b"anchor").unwrap();
    assert_eq!(session.arena.links(frame).unwrap().parent, Some(holder));
    assert_eq!(
        session.arena.frame_local_position(frame).unwrap(),
        [9., 8., 7.]
    );
    let slot = get_frame_actor(&session.arena, frame).unwrap().unwrap();
    let new_actor = session.arena.actor_data_record(slot).unwrap().unwrap();
    let existing = session.game_lists.diff_actors[0];
    let slot = get_frame_actor(&session.arena, holder).unwrap().unwrap();
    assert_eq!(
        session.arena.actor_data_record(slot).unwrap(),
        Some(existing)
    );
    for actor in [new_actor, existing] {
        assert!(session.actor_lists.active_actors().contains(&actor));
        let world = &session.loader().unwrap().content.actors.world;
        assert!(world.source(ActorSource::Active).contains(&Some(actor)));
        assert_eq!(world.state(actor).unwrap().bytes_64_65[1], 1);
    }
    assert_eq!(session.game_state().diff_programs().len(), 2);
    let dispatch = || DispatchBudget::new(32).unwrap();
    assert_eq!(
        session.run_owned_global_program_in_world(
            b"Toggle",
            &mut SessionGameDiffPrograms,
            &mut dispatch(),
            &mut GameInitProgramDiagnostic,
            GAME_INIT_PROGRAM_LOCALES,
        ),
        Ok(NamedGlobalProgramOutcome::GameHandled)
    );
    assert_eq!(session.mission_counters.next_mission_number(), 12);
    assert_eq!(session.mission_counters.get_mission_number(), 0);
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert!(find(&session, scene, b"anchor").is_none());
    assert_eq!(find(&session, scene, b"holder"), Some(holder));
    assert_eq!(get_frame_actor(&session.arena, holder).unwrap(), None);
    assert!(session.game_lists.diff_actors.is_empty());
    assert!(session.game_lists.diff_frames.is_empty());
    assert!(session.game_state().diff_programs().is_empty());
    assert!(!session.game_state().clear_diff_data());
    for actor in [new_actor, existing] {
        assert!(!session.actor_lists.active_actors().contains(&actor));
        let world = &session.loader().unwrap().content.actors.world;
        assert!(!world.source(ActorSource::Primary).contains(&Some(actor)));
        assert!(!world.owned_actor_references().any(|id| id == actor));
    }
    assert_eq!(
        session.run_owned_global_program_in_world(
            b"Toggle",
            &mut SessionGameDiffPrograms,
            &mut dispatch(),
            &mut GameInitProgramDiagnostic,
            GAME_INIT_PROGRAM_LOCALES,
        ),
        Ok(NamedGlobalProgramOutcome::NoMatch)
    );
    finish(session, scripts);
}

#[test]
fn load_differences_replaces_the_prior_set_in_order_and_retires_at_close() {
    let fixture = ScriptTestFixture::new("difference-replace");
    fixture.write("diff/first.chg", &dummy_difference(b"old", b"missing"));
    let mut records = dummy(b"new", b"old");
    records.extend(chunk(CT_DIFF_FRAME_ACTOR, &33u32.to_le_bytes()));
    records.extend(chunk(
        CT_DIFF_PROGRAMS,
        &program_record(b"after", b"end")[6..],
    ));
    fixture.write("diff/next.chg", &chunk(CT_DIFF, &records));
    let (mut session, scene, mut scripts) = open(
        &fixture, b"commandblock 1\nloaddifferences \"first.chg\"\nloaddifferences \"next.chg\"\nsetmissionnumber 15\ncommandblock 0",
    );
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert_eq!(scripts.requested_diff_paths, ["first.chg", "next.chg"]);
    assert_eq!(session.mission_counters.next_mission_number(), 15);
    assert_eq!(session.mission_counters.get_mission_number(), 0);
    assert!(find(&session, scene, b"old").is_none());
    let added = live_frame_key(&session.arena, session.game_lists.diff_frames[0]).unwrap();
    assert_eq!(find(&session, scene, b"new"), Some(added));
    assert_eq!(
        session.arena.links(added).unwrap().parent,
        Some(session.arena.scene_primary_sector(scene).unwrap().frame())
    );
    finish(session, scripts);
}

#[test]
fn load_differences_opens_the_model_and_sound_and_links_the_light_to_its_sector() {
    use crate::game_housekeeping::{FRAME_TYPE_LIGHT, FRAME_TYPE_MODEL, FRAME_TYPE_SOUND};
    use crate::model_loading::ModelKey;
    use crate::runtime_audio::PlaybackQuery;
    let fixture = ScriptTestFixture::new("difference-resources");
    presentation_tests::write_sample_as(&fixture, "Sounds/voice.wav");
    fixture.write("Models/sample.4ds", &four_ds(&[dummy_frame(b"part")]));
    let mut model = frame_record(FRAME_TYPE_MODEL, b"model", b"holder");
    model.extend(name(b"sample.i3d"));
    let mut sound = frame_record(FRAME_TYPE_SOUND, b"voice", b"model");
    sound.extend(name(b"voice.wav"));
    sound.extend(1u32.to_le_bytes());
    sound.push(0);
    for value in [1.0f32, 8., 0.5, 0.25, 1., 2., 0.75, 0.5] {
        sound.extend(value.to_le_bytes());
    }
    sound.push(1);
    sound.extend(1f32.to_le_bytes());
    let mut light = frame_record(FRAME_TYPE_LIGHT, b"lamp", b"holder");
    light.extend(1u32.to_le_bytes());
    for value in [0.25f32, 0.5, 0.75, 1.] {
        light.extend(value.to_le_bytes());
    }
    light.push(1);
    for value in [2.0f32, 7., 1., 2.] {
        light.extend(value.to_le_bytes());
    }
    light.extend(3u32.to_le_bytes());
    light.extend(1u32.to_le_bytes());
    light.extend(name(b"sector room"));
    light.push(0);
    fixture.write(
        "diff/resources.chg",
        &chunk(
            CT_DIFF,
            &[
                chunk(CT_DIFF_FRAME, &model),
                chunk(CT_DIFF_FRAME, &sound),
                chunk(CT_DIFF_FRAME, &light),
            ]
            .concat(),
        ),
    );
    let (mut session, scene, mut scripts) = open(
        &fixture,
        b"commandblock 1\ndim_frm 2\nloaddifferences \"resources.chg\"\n\
          findframe 1,\"model\"\nfrm_seton 1,0\nfrm_seton 1,1\n\
          findframe 0,\"voice\"\nfrm_seton 0,1\ncommandblock 0\n\
          frm_seton 0,0\ncleardifferences",
    );
    let audio = session.audio.clone();
    audio
        .set_listener([8., 10., 12.], [1., 0., 0.], None)
        .unwrap();
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let sector = session.arena.create_sector_frame().unwrap();
    session
        .arena
        .set_frame_name(sector.frame(), Some(b"sector room"))
        .unwrap();
    session
        .arena
        .link_frame(sector.frame(), Some(primary), 0)
        .unwrap();
    session
        .arena
        .scene_add_frame(scene, sector.frame())
        .unwrap();
    session.arena.release(sector.frame()).unwrap();
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert_eq!(session.game_lists.diff_frames.len(), 3);
    let model = find(&session, scene, b"model").unwrap();
    assert_eq!(session.game_lists.frame_placements.len(), 1);
    let saved = &session.game_lists.frame_placements[0];
    assert_eq!(saved.frame(), session.arena.lookup_reference(model));
    assert_eq!(saved.pos(), [4., 5., 6.]);
    assert_eq!(
        saved.parent(),
        find(&session, scene, b"holder").map(|key| session.arena.lookup_reference(key))
    );
    assert!(session
        .arena
        .model_filename(ModelKey(model))
        .unwrap()
        .is_some());
    let sound = find(&session, scene, b"voice").unwrap();
    assert_eq!(session.arena.links(sound).unwrap().parent, Some(model));
    let key = session.arena.sound_key(sound).unwrap();
    let id = session.arena.sound(key).unwrap().audio_id().clone();
    assert_eq!(session.audio().sound_duration_ms(&id).unwrap(), 256);
    assert_eq!(
        session.audio().sound_range(&id).unwrap(),
        [1., 8., 0.5, 0.25]
    );
    assert_eq!(session.audio().sound_cone(&id).unwrap(), [1., 2.]);
    assert_eq!(session.audio().sound_volume(&id).unwrap(), 0.75);
    assert!(session.audio().sound_looping(&id).unwrap());
    assert_eq!(session.arena.state(sound).unwrap().flags & 1, 1);
    assert!(audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    assert!(audio.sound_is_playing(&id, PlaybackQuery::Voice).unwrap());
    let light = find(&session, scene, b"lamp").unwrap();
    assert_eq!(session.arena.sector_lights_of(sector).unwrap(), &[light]);
    assert_eq!(
        session.arena.light_diffuse_of(light).unwrap(),
        [0.25, 0.5, 0.75]
    );
    assert_eq!(session.arena.light_range_of(light).unwrap(), [2., 7.]);
    assert_eq!(session.arena.light_mode_of(light).unwrap(), 3);
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert_eq!(session.arena.state(sound).unwrap().flags & 1, 0);
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Voice).unwrap());
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert!(session.arena.sector_lights_of(sector).unwrap().is_empty());
    assert!(session.game_lists.frame_placements.is_empty());
    assert!(session.arena.sound(key).is_err());
    assert!(session.arena.model(ModelKey(model)).is_err());
    finish(session, scripts);
}

fn animated_scene(
    fixture: &ScriptTestFixture,
) -> (MissionLoadSession, SceneKey, MissionScriptTickState) {
    use crate::game_housekeeping::FRAME_TYPE_MODEL;
    fixture.write("Models/sample.4ds", &four_ds(&[dummy_frame(b"part")]));
    fixture.write(
        "Anims/clip.5ds",
        &crate::mission_load_session::game_tick::tests::synthetic_5ds(b"part"),
    );
    let mut record = frame_record(FRAME_TYPE_MODEL, b"moving", b"holder");
    record.extend(name(b"sample.i3d"));
    fixture.write(
        "diff/moving.chg",
        &chunk(CT_DIFF, &chunk(CT_DIFF_FRAME, &record)),
    );
    let mut body = chunk(
        0xae50,
        &[
            program_record(
                b"GameDoneStart",
                b"dim_frm 2\nfindframe 0,\"moving\"\nfindframe 1,\"attachment\"\n\
                  frm_linkto 0,1\nmodel_stopanim 0",
            ),
            program_record(
                b"restart",
                b"commandblock 1\ndim_frm 1\nfindframe 0,\"moving\"\nmodel_playanim 0,\"clip.i3d\"\ncommandblock 0",
            ),
            program_record(b"GameDoneEnd", b"setmissionnumber 77"),
        ].concat(),
    );
    body.extend(detector_actor_chunk(
        b"trigger",
        b"load",
        b"commandblock 1\ndim_frm 1\ndim_flt 1\nloaddifferences \"moving.chg\"\n\
          findframe 0,\"moving\"\nmodel_playanim 0,\"clip.i3d\"\nmodel_playanim 0,\"clip.i3d\"\n\
          commandblock 0\nlet flt[0] = 1\nmodel_stopanim 0\ncleardifferences\nwait 2000",
    ));
    fixture.write_mission(
        "diff_lab",
        &four_ds(&[
            dummy_frame(b"trigger"),
            dummy_frame(b"holder"),
            dummy_frame_at(b"attachment", [3., 1., 2.]),
        ]),
        &scene2(&body),
    );
    let (mut session, scene) = open_test_mission(fixture, "diff_lab");
    session
        .select_host_message_pump(crate::host_message_pump::HostMessagePumpMode::NoWindow)
        .unwrap();
    session.global_program_start_for_init().unwrap();
    session.mark_game_initialized_for_init().unwrap();
    let mut scripts = MissionScriptTickState::new();
    step(&mut session, &mut scripts);
    (session, scene, scripts)
}

fn step(session: &mut MissionLoadSession, scripts: &mut MissionScriptTickState) {
    tick_mission_scripts_in_gameplay(session, scripts, 17).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
}

#[test]
fn load_differences_model_playanim_shares_the_live_slot_with_game_done_start() {
    use crate::animation_blending::I3DANIMOP_LOOP;
    use crate::mission_scene_loading::AnimatedSceneModel;
    use crate::model_loading::ModelKey;
    let fixture = ScriptTestFixture::new("difference-animated-model");
    let (mut session, scene, mut scripts) = animated_scene(&fixture);
    let frame = find(&session, scene, b"moving").unwrap();
    let model = ModelKey(frame);
    let entry = AnimatedSceneModel {
        model: frame,
        game_model: true,
    };
    assert_eq!(session.loader().unwrap().anim_models(), &[entry]);
    let set = session
        .arena
        .original_model_driver_animation_set(model, 0)
        .unwrap()
        .unwrap();
    assert_eq!(
        session
            .arena
            .animation_sets()
            .get(set)
            .unwrap()
            .options_of(),
        I3DANIMOP_LOOP
    );
    assert!(session
        .arena
        .original_model_animation_is_on(model, 0)
        .unwrap());
    assert_eq!(
        session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        0
    );
    step(&mut session, &mut scripts);
    assert_eq!(
        session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        17
    );
    let attachment = find(&session, scene, b"attachment").unwrap();
    let position = session.arena.frame_world_position(frame).unwrap();
    session.run_mission_done_start().unwrap();
    assert!(session.game_state().mission_end_flags().game_done);
    assert_eq!(session.arena.links(frame).unwrap().parent, Some(attachment));
    assert_eq!(session.arena.frame_world_position(frame).unwrap(), position);
    assert_eq!(
        session.arena.frame_local_position(frame).unwrap(),
        [1., 4., 4.]
    );
    assert_eq!(session.mission_counters.next_mission_number(), 0);
    assert!(!session
        .arena
        .original_model_animation_is_on(model, 0)
        .unwrap());
    assert!(session.loader().unwrap().anim_models().is_empty());
    assert_eq!(session.game_lists.diff_frames.len(), 1);
    finish(session, scripts);
}

#[test]
fn load_differences_removes_playing_models_and_accepts_detector_stop_after_global_play() {
    use crate::mission_scene_loading::AnimatedSceneModel;
    use crate::model_loading::ModelKey;
    let fixture = ScriptTestFixture::new("difference-stop");
    let (mut session, scene, mut scripts) = animated_scene(&fixture);
    let frame = find(&session, scene, b"moving").unwrap();
    let model = ModelKey(frame);
    let entry = AnimatedSceneModel {
        model: frame,
        game_model: true,
    };
    let restart = |session: &mut MissionLoadSession| {
        assert_eq!(
            session.run_owned_global_program_in_world(
                b"restart",
                &mut SessionGameDiffPrograms,
                &mut DispatchBudget::new(32).unwrap(),
                &mut GameInitProgramDiagnostic,
                GAME_INIT_PROGRAM_LOCALES,
            ),
            Ok(NamedGlobalProgramOutcome::MissionHandled { index: 1 })
        );
    };
    step(&mut session, &mut scripts);
    restart(&mut session);
    assert_eq!(session.loader().unwrap().anim_models(), &[entry]);
    assert!(session
        .arena
        .original_model_animation_is_on(model, 0)
        .unwrap());
    step(&mut session, &mut scripts);
    assert!(!session
        .arena
        .original_model_animation_is_on(model, 0)
        .unwrap());
    assert!(session.loader().unwrap().anim_models().is_empty());
    restart(&mut session);
    assert_eq!(session.loader().unwrap().anim_models(), &[entry]);
    step(&mut session, &mut scripts);
    assert!(session.loader().unwrap().anim_models().is_empty());
    assert!(find(&session, scene, b"moving").is_none());
    step(&mut session, &mut scripts);
    finish(session, scripts);
}

#[test]
fn load_differences_failure_stops_at_instruction_and_preserves_the_applied_prefix() {
    let fixture = ScriptTestFixture::new("difference-stopped");
    let mut records = dummy(b"kept", b"holder");
    records.extend(chunk(CT_DIFF_FRAME, &[6, 0, 0, 0]));
    fixture.write("diff/broken.chg", &chunk(CT_DIFF, &records));
    let (mut session, scene, mut scripts) = open(
        &fixture, b"commandblock 1\nloaddifferences \"broken.chg\"\nchange_mission \"next\", \"entry\", 0\ncommandblock 0",
    );
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert_eq!(scripts.frontiers.len(), 1);
    let failed = &scripts.frontiers[0];
    assert_eq!((failed.program_counter, failed.opcode), (1, Some(68)));
    assert_eq!(failed.stage, RuntimeStage::ProcessInterrupted);
    for detail in ["LOADDIFFERENCES", "broken.chg", "chunk 100", "Truncated"] {
        assert!(failed.reason.contains(detail), "{}", failed.reason);
    }
    assert!(scripts.requested_diff_paths.is_empty());
    assert!(session.pending_mission_change().is_none());
    assert!(find(&session, scene, b"kept").is_some());
    assert_eq!(session.game_lists.diff_frames.len(), 1);
    finish(session, scripts);
}
