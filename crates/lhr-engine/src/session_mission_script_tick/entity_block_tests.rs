use super::*;
use crate::ai_entity_core::{
    ENTITY_STATE_BLOCKED, ENTITY_STATE_FIGHT, ESCRIPTF_HIDDEN, TALKF_SAID,
};
use crate::session_cutscene_host::{release_session_cutscene_host, tests::build_synthetic_rep};

const REP: &str = "records/scene.rep";

fn episode(tag: &str, mission: &str, with_script: bool) -> Actors {
    let fixture = ScriptTestFixture::new(tag);
    let mut body = entity_actor_chunks(
        b"agent",
        b"orders",
        b"commandblock 1\ndim_flt 1\ngetgametime 0\ncommandblock 0",
    );
    body.extend(entity_actor_chunks(
        b"leader",
        b"other",
        b"commandblock 1\ncommandblock 0",
    ));
    if with_script {
        body.extend(chunk(
            0xae50,
            &program_record(
                b"GameInitStart",
                b"commandblock 1\nenemy_block\ngame_nightmission 1\ncommandblock 0",
            ),
        ));
        body.extend(detector_actor_chunk(
            b"switch",
            b"switch_prog",
            b"commandblock 1\nenemy_block\nsubtitle_add 7200\ncommandblock 0\n\
              commandblock 1\nenemy_unblock\ncommandblock 0\n\
              commandblock 1\nenemy_unblock\nmission_objectives 1960001\ncommandblock 0",
        ));
    }
    fixture.write_mission(mission, &four_ds(&[dummy_frame(b"switch")]), &scene2(&body));
    fixture.write(
        "sounds/00001234.wav",
        &crate::session_vehicle_audio_bridge::tests::make_pcm16_wav(8000, &[0; 800]),
    );
    fixture.write(
        REP,
        &build_synthetic_rep(
            "leader",
            None,
            [1., 0., 0.],
            [0., 2., 0.],
            [0., 2., 10.],
            0,
            1234,
            7200,
        ),
    );
    let (mut session, scene) = open_test_mission(&fixture, mission);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    let ids: Vec<_> = world
        .owned_actor_references()
        .filter(|&id| world.entity(id).is_ok())
        .collect();
    let [agent, leader] = <[_; 2]>::try_from(ids).unwrap();
    // Open does not run GameInit. Populate its two live lists explicitly.
    for actor in [agent, leader] {
        make_live(world, actor);
        let frame = FrameKey(world.state(actor).unwrap().frame_id().unwrap().identity());
        session.arena.set_frame_on(frame, 1).unwrap();
    }
    world
        .set_actor_act_state(
            leader,
            crate::actor_world::ACTSTATE_INACTIVE,
            Some(session.game_inline.act_state_changed_mut()),
        )
        .unwrap();
    session.actor_lists.active_actors = world
        .owned_actor_references()
        .filter(|&id| id != leader)
        .collect();
    session.actor_lists.inactive_actors = vec![leader];
    Actors {
        session,
        scene,
        state: MissionScriptTickState::new(),
        agent,
        leader,
        _fixture: fixture,
    }
}

fn script(a: &mut Actors, block: bool) {
    let owners = a.session.cutscene_host_parts_mut();
    owners
        .entities
        .unwrap()
        .script(owners.arena, block)
        .unwrap();
}

fn install_shadow_template(a: &mut Actors) {
    use crate::game_housekeeping::ShadowTemplateEntry;
    let s = &mut a.session;
    let model = s
        .driver
        .create_shadow_frame(&mut s.arena, &s.resources, a.scene)
        .unwrap();
    s.game_lists
        .shadow_temp
        .push(ShadowTemplateEntry { model, name: None });
    s.game_initialized = true;
}

fn visible(a: &Actors, actor: ActorReferenceId) -> bool {
    a.session.arena.graph.frame_is_on(a.frame(actor)).unwrap()
}

fn assert_levels(a: &Actors, levels: u32) {
    for actor in [a.agent, a.leader] {
        let entity = a.world().entity(actor).unwrap();
        assert_eq!(
            entity.game_init_state().ai_state,
            levels * ENTITY_STATE_BLOCKED
        );
        assert_eq!(entity.is_ai_blocked(), levels != 0);
    }
}

#[test]
fn global_and_actor_commands_gate_both_dispatch_passes_and_advance_the_caller() {
    let mut a = episode("entity-block-vm", "mise07", true);
    let report = a.tick();
    assert!(report.global_init_ran, "{:?}", a.state.global_init_frontier);
    assert_eq!(report.total_isolated_actors, 0, "{:?}", a.state.frontiers);
    assert!(a.session.game_state().night_mission());
    assert_eq!(report.staged_subtitles, 1);
    assert_eq!(report.entity_programs_ticked, 0);
    assert_eq!(report.detector_programs_ticked, 1);
    assert_levels(&a, 2);
    assert!(visible(&a, a.agent) && visible(&a, a.leader));

    let mut budget = DispatchBudget::new(32).unwrap();
    let mut diagnostic = LiveMissionScriptDiagnostic::default();
    let count = a
        .session
        .tick_owned_entity_programs(16, &mut budget, &mut diagnostic, GAME_INIT_PROGRAM_LOCALES)
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(budget.remaining(), 32);
    assert_eq!(a.tick().entity_programs_ticked, 0);
    assert_levels(&a, 1);
    let report = a.tick();
    assert_eq!(report.entity_programs_ticked, 0);
    assert_eq!(report.staged_objectives, 1);
    assert_levels(&a, 0);
    assert_eq!(a.tick().entity_programs_ticked, 1);
    assert_eq!(a.fields().floats.as_deref().unwrap(), &[200.0]);
    a.finish();
}

#[test]
fn entity_can_block_its_own_owner_during_dispatch_without_losing_the_program() {
    let mut a = Actors::open(
        "entity-block-self",
        "enemy_block\nsubtitle_add 7201\ncommandblock 0\n\
         commandblock 1\nmission_objectives 1960001\ncommandblock 0",
    );
    a.session.actor_lists.active_actors = vec![a.agent, a.leader];
    let report = a.tick();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", a.state.frontiers);
    assert_eq!(report.entity_programs_ticked, 1);
    assert_eq!(report.staged_subtitles, 1);
    assert_levels(&a, 1);
    let pc = a.fields().program_counter();
    let report = a.tick();
    assert_eq!(report.entity_programs_ticked, 0);
    assert_eq!(report.staged_objectives, 0);
    assert_eq!(a.fields().program_counter(), pc);
    script(&mut a, false);
    assert_eq!(a.tick().staged_objectives, 1);
    a.finish();
}

#[test]
fn raw_unsigned_block_word_preserves_the_native_wrap_and_wake_threshold() {
    let mut a = Actors::open("entity-block-threshold", "commandblock 0");
    let agent = a.agent;
    a.session.actor_lists.active_actors = vec![agent];
    a.world_mut()
        .entity_mut(agent)
        .unwrap()
        .game_init_state_mut()
        .ai_state = u32::MAX;
    assert!(a.entity().is_ai_blocked());
    script(&mut a, true);
    assert_eq!(
        a.entity().game_init_state().ai_state,
        ENTITY_STATE_BLOCKED - 1
    );
    assert!(!a.entity().is_ai_blocked());
    script(&mut a, false);
    assert_eq!(
        a.entity().game_init_state().ai_state,
        ENTITY_STATE_BLOCKED - 1
    );
    a.finish();
}

#[test]
fn blocked_follow_keeps_the_same_job_and_resumes_after_the_last_wake() {
    let mut a = Actors::open("entity-block-follow", "enemy_action_follow 0,1,nonext");
    a.session.actor_lists.active_actors = vec![a.agent, a.leader];
    a.advance(1);
    let pc = a.fields().program_counter();
    assert_eq!(a.position(), [0.25, 0., 0.]);
    script(&mut a, true);
    assert_eq!(a.human().velocity(), [0.; 3]);
    script(&mut a, true);
    a.advance(2);
    script(&mut a, false);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), pc);
    assert_eq!(a.position(), [0.25, 0., 0.]);
    assert_eq!(a.entity().game_init_state().script_walking, 0);
    assert_eq!(a.session.ai_manager.follow.groups()[0].followers, [a.agent]);
    script(&mut a, false);
    a.advance(1);
    assert_eq!(a.position(), [0.5, 0., 0.]);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.finish();
}

#[test]
fn full_recording_hides_only_bystanders_and_skip_releases_one_level() {
    let mut a = episode("entity-block-skip", "mise07", false);
    let agent = a.agent;
    let flags = a.entity().script_flags();
    let (human, entity) = a.world_mut().human_and_entity_mut(agent).unwrap();
    human.set_crouching(true);
    human.runtime.blob_log.last = 3;
    entity.game_init_state_mut().ai_state = ENTITY_STATE_FIGHT;
    for slot in &mut entity.game_init_state_mut().talkman.slots {
        slot.flags = TALKF_SAID | 0x100;
    }
    script(&mut a, true);
    assert!(a.session.try_start_rep_cutscene(REP));
    assert_eq!(
        a.entity().game_init_state().ai_state,
        ENTITY_STATE_FIGHT + 2 * ENTITY_STATE_BLOCKED
    );
    assert_eq!(a.entity().script_flags(), flags | ESCRIPTF_HIDDEN);
    assert!(!visible(&a, agent));
    assert!(visible(&a, a.leader));
    assert!(a.world().entity(a.leader).unwrap().is_ai_blocked());
    a.session.skip_active_cutscene();
    a.session.skip_active_cutscene();
    release_session_cutscene_host(&mut a.session);
    assert!(!a.session.gameplay_tick.cutscene_host.holds_entities());
    assert!(visible(&a, agent));
    assert_eq!(a.entity().script_flags(), flags);
    assert_eq!(
        a.entity().game_init_state().ai_state,
        ENTITY_STATE_FIGHT + ENTITY_STATE_BLOCKED
    );
    assert!(a.human().crouching());
    assert_eq!(a.human().runtime.blob_log.last, 3);
    assert!(a
        .entity()
        .game_init_state()
        .talkman
        .slots
        .iter()
        .all(|slot| slot.flags == 0x100));
    script(&mut a, false);
    assert!(!a.human().crouching());
    assert_eq!(a.human().runtime.blob_log.last, -1);
    script(&mut a, false);
    assert_eq!(a.entity().game_init_state().ai_state, ENTITY_STATE_FIGHT);
    a.finish();
}

#[test]
fn nested_recorder_wakes_one_acquisition_even_when_lists_change() {
    use crate::cutscene_recorder::CutsceneHost;
    use crate::session_cutscene_host::LiveCutsceneHostAdapter;

    let mut a = episode("entity-block-nested", "mise07", false);
    let issue = |a: &mut Actors, block| {
        LiveCutsceneHostAdapter::new(a.session.cutscene_host_parts_mut())
            .entity_block(block, true)
            .unwrap();
    };

    issue(&mut a, true);
    assert!(!visible(&a, a.agent) && !visible(&a, a.leader));
    a.session.actor_lists.inactive_actors.clear();
    issue(&mut a, true);
    assert_eq!(
        a.entity().game_init_state().ai_state,
        2 * ENTITY_STATE_BLOCKED
    );
    a.session.actor_lists.active_actors.clear();
    issue(&mut a, false);
    assert_levels(&a, 1);
    assert!(visible(&a, a.agent));
    assert!(!visible(&a, a.leader));
    issue(&mut a, false);
    assert_levels(&a, 0);
    assert!(visible(&a, a.leader));
    issue(&mut a, false);
    assert_levels(&a, 0);

    // Re-register in a different order between load and close. Restored
    // shadow items expose the wake order on the actual game lists.
    install_shadow_template(&mut a);
    a.session.actor_lists.active_actors = vec![a.agent];
    a.session.actor_lists.inactive_actors = vec![a.leader];
    issue(&mut a, true);
    a.session.actor_lists.inactive_actors.clear();
    a.session.actor_lists.active_actors.push(a.leader);
    issue(&mut a, false);
    let frames: Vec<_> = a
        .session
        .game_lists
        .live_shadow_items
        .iter()
        .map(|item| item.frame)
        .collect();
    assert_eq!(frames, [a.frame(a.leader), a.frame(a.agent)]);
    a.session.game_initialized = false;
    issue(&mut a, true);
    issue(&mut a, false);
    assert!(a.session.game_lists.live_shadow_items.is_empty());
    a.finish();
}

#[test]
fn interrupted_hide_unwinds_only_the_reached_prefix() {
    let mut a = episode("entity-block-interrupted", "mise07", false);
    script(&mut a, true);
    // Reverse active traversal reaches the agent first. The inactive leader
    // must keep its script block even when the recorder fails mid-acquisition.
    a.session
        .actor_lists
        .active_actors
        .insert(0, ActorReferenceId::from_existing(u32::MAX));
    assert!(!a.session.try_start_rep_cutscene(REP));
    assert!(a
        .session
        .gameplay_tick
        .cutscene_host
        .check_entity_block()
        .is_err());
    assert!(!a.session.gameplay_tick.cutscene_host.holds_entities());
    assert!(visible(&a, a.agent));
    assert_levels(&a, 1);
    a.session.actor_lists.active_actors.remove(0);
    assert!(a.session.try_start_rep_cutscene(REP));
    assert_levels(&a, 2);
    // The host can still release a reached prefix if unwinding lost the
    // recorder temporarily moved out for a callback.
    a.session.gameplay_tick.cutscene_host.recorder = Default::default();
    a.session.skip_active_cutscene();
    assert_levels(&a, 1);
    assert!(visible(&a, a.agent));
    script(&mut a, false);
    assert_levels(&a, 0);
    a.finish();
}

#[test]
fn already_off_and_not_alive_frames_stay_out_of_the_hide_set() {
    let mut a = episode("entity-block-off", "mise07", false);
    let agent = a.agent;
    let frame = a.frame(agent);
    a.session.arena.set_frame_on(frame, 0).unwrap();
    assert!(a.session.try_start_rep_cutscene(REP));
    assert_levels(&a, 1);
    assert_eq!(a.entity().script_flags() & ESCRIPTF_HIDDEN, 0);
    a.session.skip_active_cutscene();
    assert!(!visible(&a, agent));
    a.session.arena.set_frame_on(frame, 1).unwrap();
    a.world_mut()
        .state_mut_inner(agent)
        .unwrap()
        .set_alive(false);
    assert!(a.session.try_start_rep_cutscene(REP));
    assert_levels(&a, 1);
    assert!(visible(&a, agent));
    assert_eq!(a.entity().script_flags() & ESCRIPTF_HIDDEN, 0);
    release_session_cutscene_host(&mut a.session);
    assert_levels(&a, 0);
    a.finish();
}

#[test]
fn hide_stops_the_live_voice_and_replaces_the_shadow_only_outside_a_car() {
    use crate::runtime_audio::{PlaybackQuery, SoundKind};
    let mut a = episode("entity-block-voice", "mise07", false);
    let agent = a.agent;
    let leader = a.leader;
    let frame = a.frame(agent);
    install_shadow_template(&mut a);
    let s = &mut a.session;
    let voice = s
        .driver
        .create_sound_frame(&mut s.arena, &s.resources, a.scene)
        .unwrap();
    let audio = s.arena.host_sound_backend().unwrap().audio.clone();
    let id = s.arena.sound(voice).unwrap().audio_id().clone();
    assert_eq!(
        audio
            .open_sound_source(&id, "sounds/00001234.wav", 0, &s.installation)
            .unwrap(),
        0
    );
    audio.set_sound_kind(&id, SoundKind::Ambient).unwrap();
    s.arena.set_frame_on(voice.frame(), 1).unwrap();
    audio.set_sound_playback(&id, true, true).unwrap();
    assert!(audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    a.world_mut().human_mut(agent).unwrap().runtime.voice = Some(voice);
    assert!(a.session.try_start_rep_cutscene(REP));
    assert!(!a.session.arena.graph.frame_is_on(voice.frame()).unwrap());
    assert!(!audio.sound_is_playing(&id, PlaybackQuery::Logical).unwrap());
    a.session.skip_active_cutscene();
    let shadow = a.human().runtime.shadow_frame.unwrap();
    let items = &a.session.game_lists.live_shadow_items;
    assert_eq!(items.len(), 1);
    assert_eq!((items[0].frame, items[0].model), (frame, shadow));

    assert!(a.session.try_start_rep_cutscene(REP));
    assert!(a.human().runtime.shadow_frame.is_none());
    assert!(a.session.game_lists.live_shadow_items.is_empty());
    assert!(a.session.arena.frame(shadow).is_err());
    // The wake tests the live car binding after the hide, not its old value.
    a.world_mut()
        .human_mut(agent)
        .unwrap()
        .set_car(Some(leader));
    a.session.skip_active_cutscene();
    assert!(visible(&a, agent));
    assert!(a.human().runtime.shadow_frame.is_none());
    assert!(a.session.game_lists.live_shadow_items.is_empty());
    let human = a.world_mut().human_mut(agent).unwrap();
    human.set_car(None);
    human.runtime.voice = None;
    a.session.arena.release(voice.frame()).unwrap();
    a.session.game_initialized = false;
    a.finish();
}

#[test]
fn final_wake_tests_ceiling_and_live_dynamic_owners_then_clears_exclusions() {
    use crate::game_collision::{
        DynamicCollisionGrid, DynamicCollisionKey, DynamicCollisionObject, DYNCOLLF_UPPER,
        DYNCOLL_SPHERE,
    };
    use crate::mission_load_session::collision_response::ceiling_at;
    let mut a = episode("entity-block-ceiling", "mise07", false);
    let agent = a.agent;
    let other = a.leader;
    a.place(agent, [1., 0., 0.]);
    a.session.collision = ceiling_at(1.7);
    a.world_mut().human_mut(agent).unwrap().set_crouching(true);
    script(&mut a, true);
    script(&mut a, false);
    assert!(a.human().crouching());
    assert!(a.session.collision.next_coll_owners().is_empty());
    a.session.collision.delete_colls_level().unwrap();
    a.session.collision = ceiling_at(2.5);
    a.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -5.,
            min_z: -5.,
            cell_size_x: 1.,
            cell_size_z: 1.,
            width: 10,
            height: 10,
        });
    for actor in [agent, other] {
        let mut obj = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 0 });
        obj.kind = DYNCOLL_SPHERE;
        obj.sphere_pos = [1., 1.8, 0.];
        obj.sphere_radius = 0.15;
        a.session.collision.dyn_insert(&mut obj).unwrap();
        a.world_mut().human_mut(actor).unwrap().runtime.coll_objects[0] = Some(obj);
    }
    script(&mut a, true);
    script(&mut a, false);
    assert!(a.human().crouching());
    a.world_mut().human_mut(other).unwrap().runtime.coll_objects[0]
        .as_mut()
        .unwrap()
        .flags = DYNCOLLF_UPPER;
    script(&mut a, true);
    script(&mut a, false);
    assert!(!a.human().crouching());
    assert!(a.session.collision.next_coll_owners().is_empty());
    for actor in [agent, other] {
        let mut obj = a.world_mut().human_mut(actor).unwrap().runtime.coll_objects[0]
            .take()
            .unwrap();
        a.session.collision.dyn_erase(&mut obj).unwrap();
    }
    a.session.collision.delete_colls_level().unwrap();
    a.finish();
}

#[test]
fn replacement_natural_end_and_episode_handover_do_not_transfer_blocks() {
    let mut a = episode("entity-block-first", "mise07", false);
    script(&mut a, true);
    assert!(a.session.try_start_rep_cutscene(REP));
    assert!(a.session.try_start_rep_cutscene(REP));
    assert_levels(&a, 2);
    a.session.drain_and_tick_cutscene_host(1100).unwrap();
    assert!(!a.session.gameplay_tick.cutscene_host.is_playing());
    assert!(visible(&a, a.agent));
    assert_levels(&a, 1);
    assert!(a.session.try_start_rep_cutscene(REP));
    assert_levels(&a, 2);
    let old = a.agent;
    a.finish();

    let mut next = episode("entity-block-second", "mise08", false);
    assert_ne!(next.agent, old);
    assert!(next.world().entity(old).is_err());
    assert_levels(&next, 0);
    assert!(visible(&next, next.agent));
    assert_eq!(next.tick().entity_programs_ticked, 1);
    next.finish();
}
