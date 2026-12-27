use super::*;
use crate::actor_world::{ActorWorldError, ACTSTATE_INACTIVE, ACTSTATE_NONE};
use crate::human_actor::ACTOR_PLAYER;
use crate::mission_load_session::game_tick::tests::spawn_dummy_actor;

#[test]
fn detector_reads_a_finished_peer_at_pc_nine_then_its_own_leased_bank() {
    let mut actors = Actors::open_with_setup("remote-detectors", "", |fixture| {
        let mut body = entity_actor_chunks(b"agent", b"first", b"commandblock 0");
        body.extend(entity_actor_chunks(b"leader", b"second", b"commandblock 0"));
        // The last actor added to the mission runs first after ActorLists.
        let sender = detector_actor_chunk(
            b"sender",
            b"signal",
            b"commandblock 1\ndim_flt 2\nlet flt[1] = 1\nact_setstate 100,off\ncommandblock 0",
        );
        body.extend(detector_actor_chunk(
            b"reader", b"check",
            b"commandblock 1\ndim_act 2\ndim_flt 4\nfindactor 0,\"sender\"\nfindactor 1,\"reader\"\n\
              let flt[0] = 13\nlet flt[1] = 17\nlet flt[2] = 21\nlet flt[3] = 23\n\
              get_remote_float 0,0,1\nget_remote_float 1,1,0\nget_remote_float 2,0,-1\n\
              get_remote_float 3,0,2\ncommandblock 0",
        ));
        body.extend(sender);
        let frames = four_ds(&[dummy_frame(b"sender"), dummy_frame(b"reader")]);
        fixture.write_mission("mise07", &frames, &scene2(&body));
    });
    actors.advance(1);
    let world = actors.world();
    let (reader, sender) = {
        let mut detectors = world
            .owned_actor_references()
            .filter(|&id| world.detector(id).is_ok());
        (detectors.next().unwrap(), detectors.next().unwrap())
    };
    let runtime = |id| {
        world
            .detector(id)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap()
    };
    assert_eq!(world.state(sender).unwrap().act_state(), ACTSTATE_NONE);
    assert_eq!(runtime(sender).fields.program_counter(), 5);
    assert_eq!(runtime(sender).fields.floats.as_deref().unwrap(), [0., 1.]);
    let script = runtime(reader);
    assert_eq!(script.stage, RuntimeStage::Ready);
    assert_eq!(script.instructions.active().len(), 14);
    assert_eq!(script.instructions.active()[9].opcode, 227);
    assert_eq!(script.fields.get_actor_reg(0), Some(sender));
    assert_eq!(script.fields.get_actor_reg(1), Some(reader));
    assert_eq!(script.fields.floats.as_deref().unwrap(), [1., 1., 0., 0.]);
    assert_eq!(
        (script.fields.program_counter(), script.fields.last_pc),
        (14, 13)
    );
    assert_eq!(script.fields.command_time, 0);
    actors.finish();
}

#[test]
fn entity_reads_the_peers_bank_at_each_dispatch_in_actor_order() {
    let mut actors = Actors::open_with_setup("remote-entities", "", |fixture| {
        let mut body = entity_actor_chunks(
            b"agent",
            b"reader",
            b"commandblock 1\ndim_act 1\ndim_flt 3\nfindactor 0,\"leader\"\nlet flt[0] = 19\n\
              get_remote_float 0,0,1\ncommandblock 0\n\
              commandblock 1\nget_remote_float 1,0,1\ncommandblock 0\n\
              commandblock 1\nget_remote_float 2,0,1\ncommandblock 0",
        );
        body.extend(entity_actor_chunks(
            b"leader",
            b"writer",
            b"commandblock 1\ndim_flt 2\nlet flt[1] = 7\ncommandblock 0\n\
              commandblock 1\nlet flt[1] = -2.5\nact_setstate -1,inactive\ncommandblock 0",
        ));
        fixture.write_mission("mise07", &four_ds(&[dummy_frame(b"yard")]), &scene2(&body));
    });
    // The primary list is in scene order. Init copies it back to front,
    // so the writer runs before the reader, including on its last pass.
    assert_eq!(
        actors
            .world()
            .source(crate::actor_world::ActorSource::Primary),
        &[Some(actors.agent), Some(actors.leader)]
    );
    actors.session.rebuild_actor_lists_from_mission().unwrap();
    assert_eq!(
        actors.session.actor_lists().active_actors(),
        &[actors.leader, actors.agent]
    );
    actors.advance(1);
    assert_eq!(actors.fields().get_actor_reg(0), Some(actors.leader));
    assert_eq!(actors.fields().get_float_reg(0), 7.);
    actors.advance(1);
    assert_eq!(
        actors.world().state(actors.leader).unwrap().act_state(),
        ACTSTATE_INACTIVE
    );
    assert_eq!(
        actors.session.actor_lists().active_actors(),
        &[actors.agent]
    );
    actors.advance(1);
    assert_eq!(actors.fields().floats.as_deref().unwrap(), [7., -2.5, -2.5]);
    actors.finish();
}

#[test]
fn mixed_scripts_observe_the_active_list_and_swap_removal_on_the_next_pass() {
    let mut actors = Actors::open_with_setup("remote-mixed", "", |fixture| {
        let mut body = entity_actor_chunks(
            b"agent",
            b"reader",
            b"commandblock 1\ndim_act 1\ndim_flt 2\nfindactor 0,\"relay\"\n\
              get_remote_float 0,0,0\ncommandblock 0\n\
              commandblock 1\nget_remote_float 1,0,0\nact_setstate 0,inactive\ncommandblock 0",
        );
        body.extend(detector_actor_chunk(
            b"relay",
            b"copy",
            b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"leader\"\n\
              get_remote_float 0,0,0\ncommandblock 0\n\
              commandblock 1\nlet flt[0] = 27\ncommandblock 0",
        ));
        body.extend(entity_actor_chunks(
            b"leader",
            b"writer",
            b"commandblock 1\ndim_flt 1\nlet flt[0] = 19\nend",
        ));
        fixture.write_mission("mise07", &four_ds(&[dummy_frame(b"relay")]), &scene2(&body));
    });
    let relay = actors
        .world()
        .owned_actor_references()
        .find(|&actor| actors.world().detector(actor).is_ok())
        .unwrap();
    // Open without Init takes the same path. The first pass is writer,
    // relay, reader. Removing the writer moves the reader to the front.
    actors.advance(1);
    assert_eq!(actors.fields().get_float_reg(0), 19.);
    assert_eq!(
        actors.session.actor_lists().active_actors(),
        &[actors.agent, relay]
    );
    actors.advance(1);
    assert_eq!(actors.fields().floats.as_deref().unwrap(), [19., 19.]);
    // The reader has marked the relay inactive, but the relay still has
    // its turn on this pass before ChangeActState moves it out.
    assert_eq!(actors.session.actor_lists().inactive_actors(), &[relay]);
    let relay = actors.world().detector(relay).unwrap().program().unwrap();
    assert_eq!(relay.runtime().unwrap().fields.get_float_reg(0), 27.);
    actors.finish();
}

#[test]
fn setevent_changes_the_inactive_detectors_pc_but_defers_its_tick() {
    let mut actors = Actors::open_with_setup("remote-wake", "", |fixture| {
        let mut body = entity_actor_chunks(
            b"agent",
            b"peer",
            b"commandblock 1\ndim_flt 1\ncommandblock 0\nwait 30000\n\
              event 201\nlet flt[0] = 37\nreturn",
        );
        body.extend(detector_actor_chunk(
            b"relay",
            b"sleeper",
            b"commandblock 1\ndim_flt 1\nact_setstate 100,inactive\ncommandblock 0\n\
              wait 30000\nevent 201\nlet flt[0] = 51\nreturn",
        ));
        body.extend(entity_actor_chunks(
            b"leader",
            b"sender",
            b"commandblock 1\ndim_act 2\nfindactor 0,\"relay\"\nfindactor 1,\"agent\"\ncommandblock 0\n\
              commandblock 1\nsetevent 0,201,-1\nsetevent 1,201,-1\ncommandblock 0\nwait 30000",
        ));
        fixture.write_mission("mise07", &four_ds(&[dummy_frame(b"relay")]), &scene2(&body));
    });
    actors.advance(1);
    let relay = actors.session.actor_lists().inactive_actors()[0];
    let report = actors.tick();
    assert_eq!(
        report.total_isolated_actors, 0,
        "{:?}",
        actors.state.frontiers
    );
    assert_eq!(report.detector_programs_ticked, 0);
    // The active peer already ran EVENT in this pass. The sleeping detector
    // only received its new PC and is appended after the active loop.
    assert_eq!(actors.fields().program_counter(), 5);
    assert_eq!(actors.fields().gosub_stack, [0xc003]);
    assert_eq!(
        actors.world().actor_act_state_word(relay),
        Ok(ACTSTATE_ACTIVE)
    );
    assert_eq!(
        actors.session.actor_lists().active_actors(),
        &[actors.leader, actors.agent, relay]
    );
    let fields = |a: &Actors| {
        let program = a.world().detector(relay).unwrap().program().unwrap();
        let f = &program.runtime().unwrap().fields;
        (f.program_counter(), f.get_float_reg(0))
    };
    assert_eq!(fields(&actors), (5, 0.));
    actors.advance(1);
    assert_eq!(actors.fields().get_float_reg(0), 37.);
    assert_eq!(fields(&actors), (6, 0.));
    actors.advance(1);
    assert_eq!(fields(&actors), (7, 51.));
    actors.finish();
}

#[test]
fn an_initialized_empty_active_list_never_falls_back_to_owned_programs() {
    let mut actors = Actors::open("remote-empty", "mission_objectives 1960001\ncommandblock 0");
    actors.session.rebuild_actor_lists_from_mission().unwrap();
    actors.session.actor_lists.remove_actor(actors.agent);
    actors.session.actor_lists.remove_actor(actors.leader);
    let report = actors.tick();
    assert_eq!(report.total_isolated_actors, 0);
    assert_eq!(report.entity_programs_ticked, 0);
    assert!(actors.session.game_state().objectives().is_empty());
    assert_eq!(actors.fields().program_counter(), 0);
    actors.finish();
}

#[test]
fn invalid_or_empty_actor_register_and_player_preserve_the_destination() {
    let mut actors = Actors::open(
        "remote-type",
        "dim_flt 2\nlet flt[0] = 17\nlet flt[1] = -8\nget_remote_float 0,-1,0\n\
         get_remote_float 0,3,0\nget_remote_float 0,2,0\ngetactiveplayer 2\n\
         get_remote_float 0,2,0\nget_remote_float 1,1,1\ncommandblock 0",
    );
    let (player, _) = spawn_dummy_actor(
        &mut actors.session,
        actors.scene,
        ACTOR_PLAYER,
        [0.; 3],
        [0., 0., 1.],
    );
    actors.session.game_inline.set_player(Some(player));
    actors.advance(1);
    assert_eq!(actors.fields().get_actor_reg(2), Some(player));
    assert_eq!(actors.fields().floats.as_deref().unwrap(), [17., -8.]);
    actors.finish();
}

#[test]
fn invalid_destinations_skip_a_detached_peer_but_an_admitted_read_stops_before_writing() {
    let mut actors = Actors::open(
        "remote-detached",
        "dim_flt 1\nlet flt[0] = 37\ncommandblock 0\ncommandblock 1\n\
         get_remote_float -1,0,1\nget_remote_float 1,0,1\nget_remote_float 0,0,1\n\
         let flt[0] = 99\ncommandblock 0",
    );
    actors.advance(1);
    let leader = actors.leader;
    let taken = actors
        .world_mut()
        .take_entity_program(leader)
        .unwrap()
        .unwrap();
    let report = actors.tick();
    actors
        .world_mut()
        .return_entity_program(leader, Some(taken))
        .unwrap();
    assert_eq!(report.newly_isolated_actors, 1);
    let failure = &actors.state.frontiers[0];
    assert_eq!(failure.actor, actors.agent);
    assert_eq!(failure.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!((failure.program_counter, failure.opcode), (10, Some(227)));
    assert!(failure.reason.contains("Busy"), "{failure:?}");
    assert_eq!(actors.fields().get_float_reg(0), 37.);
    assert_eq!(actors.fields().last_pc, 9);
    actors.finish();
}

#[test]
fn stale_identity_and_retired_runtime_do_not_read_as_an_empty_bank() {
    let mut actors = Actors::open(
        "remote-retired",
        "dim_flt 1\nlet flt[0] = 37\ncommandblock 0\nget_remote_float 0,0,1",
    );
    actors.advance(1);
    let leader = actors.leader;
    let stale = ActorReferenceId::from_existing(leader.identity());
    assert!(matches!(
        actors.world().program_register_source(stale),
        Err(ActorWorldError::StaleActor(id)) if id == stale
    ));
    actors
        .world_mut()
        .with_program_dispatch_lease(leader, ActorProgramKind::Entity, |_, program| {
            program.discard_runtime_host().unwrap();
        })
        .unwrap();
    assert_eq!(actors.tick().newly_isolated_actors, 1);
    let failure = &actors.state.frontiers[0];
    assert_eq!((failure.actor, failure.opcode), (actors.agent, Some(227)));
    assert!(
        failure.reason.contains("source runtime unavailable"),
        "{failure:?}"
    );
    assert_eq!(actors.fields().get_float_reg(0), 37.);
    actors.finish();
}
