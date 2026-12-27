use super::*;
use crate::actor_world::ACTSTATE_INACTIVE;
use crate::entity_actor::game_init::{
    AiActionRecord, AiCharacterLog, AiSubstateLock, ENTITY_STATE_NONE, ENTITY_STATE_SCRIPT,
};
use crate::using_object::UsingObjectId;

fn detector_fields(a: &Actors, actor: ActorReferenceId) -> &RuntimeFields {
    &actor_embedded_program(a.world(), actor, ActorProgramKind::Detector)
        .unwrap()
        .runtime()
        .unwrap()
        .fields
}

fn receiver_fields(a: &Actors) -> &RuntimeFields {
    &actor_embedded_program(a.world(), a.leader, ActorProgramKind::Entity)
        .unwrap()
        .runtime()
        .unwrap()
        .fields
}

#[test]
fn use_detector_wakes_the_live_program_before_the_next_pass_and_delivers_one_event() {
    let mut a = Actors::open_with_setup("entity-use-detector", "", |fixture| {
        // Put the relay last in the initial active list so the agent's
        // first use precedes the detector's first WAIT.
        let mut body = detector_actor_chunk(
            b"device",
            b"relay",
            b"commandblock 1\ndim_act 1\nfindactor 0,\"leader\"\nlabel repeat\n\
              detector_waitforuse 33,1\nsetevent 0,202,repeat\ngoto repeat",
        );
        body.extend(entity_actor_chunks(
            b"agent",
            b"orders",
            b"commandblock 1\ndim_act 3\nfindactor 2,\"device\"\nentity_use_detector 2\n\
              commandblock 0\nwait 30000\nevent 201\nenemy_use_detector 2\n\
              debug_text \"resumed\"\nreturn",
        ));
        body.extend(entity_actor_chunks(
            b"leader",
            b"receiver",
            b"commandblock 1\ndim_flt 1\ncommandblock 0\nwait 30000\n\
              event 202\nlet flt[0] = 9\nreturn",
        ));
        fixture.write_mission(
            "mise07",
            &four_ds(&[dummy_frame(b"device")]),
            &scene2(&body),
        );
    });

    // The first use precedes the detector's first WAIT and cannot be banked.
    a.advance(1);
    let det = a.state.waiting_for_use[0].actor;
    let registered = |a: &Actors| {
        a.session
            .using_object
            .objects()
            .iter()
            .filter(|entry| entry.object == UsingObjectId::Detector(det))
            .count()
    };
    assert_eq!(a.world().actor_act_state_word(det), Ok(ACTSTATE_INACTIVE));
    assert_eq!(registered(&a), 1);
    assert_eq!(detector_fields(&a, det).program_counter(), 4);
    let agent = a.agent;
    assert!(a
        .world_mut()
        .program_set_event(agent, 201, Some(&mut false))
        .unwrap());
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 7);
    assert_eq!(a.fields().gosub_stack, [0xc005]);
    assert!(a.state.is_waiting_for_use(det));

    a.advance(1);
    assert_eq!(
        (a.fields().program_counter(), a.fields().command_time),
        (8, 50)
    );
    assert_eq!(a.world().actor_act_state_word(det), Ok(ACTSTATE_ACTIVE));
    assert!(!a.world().detector(det).unwrap().wait_for_use);
    assert!(!a.state.is_waiting_for_use(det));
    assert!(a.state.pending_detector_uses.is_empty());
    assert_eq!(registered(&a), 0);
    let fields = detector_fields(&a, det);
    assert_eq!(
        (
            fields.last_pc,
            fields.program_counter(),
            fields.command_time
        ),
        (4, 5, 0)
    );
    assert!(a.state.debug_messages.is_empty());

    a.advance(1);
    assert_eq!(a.state.debug_messages, ["resumed"]);
    assert_eq!(detector_fields(&a, det).program_counter(), 6);
    assert_eq!(receiver_fields(&a).gosub_stack, [0xc003]);
    assert_eq!(receiver_fields(&a).program_counter(), 4);

    a.advance(3);
    assert_eq!(a.fields().program_counter(), 5);
    assert!(a.fields().gosub_stack.is_empty());
    assert!(receiver_fields(&a).gosub_stack.is_empty());
    assert_eq!(receiver_fields(&a).floats.as_deref().unwrap(), [9.0]);
    assert_eq!(registered(&a), 1);
    assert_eq!(detector_fields(&a, det).program_counter(), 4);
    assert!(a.state.is_waiting_for_use(det));
    a.finish();
}

#[test]
fn use_detector_after_off_unregisters_and_advances_the_wait_without_rebirth() {
    // mafia-re 2a0d9f5 game/actors/C_actor.cpp:1366-1385. OFF prevents
    // SetActState(ACTIVE), but does not stop the rest of UseDetector.
    let mut a = Actors::open_with_setup("entity-use-after-off", "", |fixture| {
        let mut body = entity_actor_chunks(
            b"agent",
            b"orders",
            b"commandblock 1\ndim_act 3\nfindactor 2,\"device\"\ncommandblock 0\n\
              wait 30000\nevent 201\nenemy_use_detector 2\ndebug_text \"removed\"\nreturn",
        );
        body.extend(entity_actor_chunks(
            b"leader",
            b"controller",
            b"commandblock 1\ndim_act 2\nfindactor 0,\"device\"\nfindactor 1,\"agent\"\n\
              commandblock 0\ncommandblock 1\nact_setstate 0,off\nsetevent 1,201,-1\ncommandblock 0",
        ));
        body.extend(detector_actor_chunk(
            b"device",
            b"relay",
            b"commandblock 1\ndim_flt 1\ndetector_waitforuse 77\nlet flt[0] = 9",
        ));
        body.extend(detector_actor_chunk(
            b"other",
            b"unrelated",
            b"detector_waitforuse 55",
        ));
        fixture.write_mission(
            "mise07",
            &four_ds(&[dummy_frame(b"device"), dummy_frame(b"other")]),
            &scene2(&body),
        );
    });
    a.advance(1);
    let det = a
        .state
        .waiting_for_use
        .iter()
        .find(|e| e.action == 77)
        .unwrap()
        .actor;
    assert_eq!(a.state.waiting_for_use.len(), 2);
    a.advance(2);
    assert_eq!(a.world().actor_act_state_word(det), Ok(ACTSTATE_NONE));
    assert!(a.state.is_waiting_for_use(det));
    assert_eq!(a.fields().program_counter(), 6);
    a.advance(4);
    assert_eq!(a.fields().program_counter(), 4);
    assert!(a.fields().gosub_stack.is_empty());
    assert_eq!(a.state.debug_messages, ["removed"]);
    assert_eq!(a.world().actor_act_state_word(det), Ok(ACTSTATE_NONE));
    assert!(!a.world().detector(det).unwrap().wait_for_use);
    assert_eq!(detector_fields(&a, det).program_counter(), 3);
    assert_eq!(detector_fields(&a, det).floats.as_deref().unwrap(), [0.0]);
    assert_eq!(a.state.waiting_for_use.len(), 1);
    let other = a.state.waiting_for_use[0];
    assert_eq!(other.action, 55);
    assert_eq!(a.session.using_object.objects().len(), 1);
    assert_eq!(
        a.session.using_object.objects()[0].object,
        UsingObjectId::Detector(other.actor)
    );
    a.finish();
}

#[test]
fn use_detector_refuses_a_non_detector_without_advancing_or_replaying_the_caller() {
    let mut a = Actors::open(
        "entity-use-wrong-owner",
        "enemy_use_detector 0\ndebug_text \"unreached\"\ncommandblock 0",
    );
    assert_eq!(a.tick().newly_isolated_actors, 1);
    let frontier = &a.state.frontiers[0];
    assert_eq!(frontier.actor, a.agent);
    assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(
        (frontier.program_counter, frontier.opcode),
        (4, Some(0x1024))
    );
    assert!(frontier.reason.contains("missing detector owner"));
    assert_eq!(a.tick().newly_isolated_actors, 0);
    assert_eq!(a.fields().program_counter(), 4);
    assert!(a.state.debug_messages.is_empty());
    a.finish();
}

#[test]
fn brainwash_clears_contacts_and_locks_but_only_later_controls_clear_the_job() {
    let mut a = Actors::open(
        "entity-brainwash",
        "findactor 0,\"agent\"\ncommandblock 0\nenemy_brainwash\n\
         enemy_forcescript 0\nenemy_actionsclear\nend",
    );
    let (agent, other) = (a.agent, a.leader);
    let ai = a
        .world_mut()
        .entity_mut(agent)
        .unwrap()
        .game_init_state_mut();
    ai.ai_state = 3;
    ai.ai_substate = 7;
    ai.command_state = 42;
    ai.action_manager.uid = 12;
    ai.action_manager.jobs.push(AiActionRecord::default());
    ai.locked_state = 4;
    ai.locked_substate = 1;
    ai.substate_locks.push(AiSubstateLock::default());
    ai.logs.init(Some(agent));
    ai.logs.unknown_0[0] = 5;
    ai.logs.logs.push(AiCharacterLog::default());
    ai.vis_logs.entries[0].actor = Some(other);
    ai.sensors.visual[0].actor = Some(other);
    ai.sensors.visual[0].level = 0.75;
    ai.sensors.sound[1].id = 3;
    ai.sensors.smell[2].blob = Some(Box::default());
    ai.sensors.smell_max_i = 2;
    ai.sensors.smell_max = 1.0;

    a.advance(2);
    assert_eq!(
        (a.fields().program_counter(), a.fields().command_time),
        (7, 50)
    );
    let ai = a.entity().game_init_state();
    assert_eq!(
        (ai.locked_state, ai.locked_substate),
        (ENTITY_STATE_NONE, 0)
    );
    assert!(ai.substate_locks.is_empty());
    assert!(ai.logs.logs.is_empty());
    assert_eq!((ai.logs.owner, ai.logs.unknown_0[0]), (Some(agent), 5));
    assert_eq!(ai.vis_logs.entries[0].actor, Some(other));
    assert_eq!(ai.sensors.owner, Some(agent));
    assert_eq!(ai.sensors.visual[0].actor, None);
    assert_eq!(ai.sensors.visual[0].level, 0.75);
    assert_eq!(ai.sensors.sound[1].id, 0);
    assert!(!ai.sensors.has_live_blobs());
    assert_eq!((ai.sensors.smell_max_i, ai.sensors.smell_max), (0, 0.0));
    assert_eq!((ai.ai_state, ai.ai_substate, ai.command_state), (3, 7, 42));
    assert_eq!(ai.action_manager.jobs.len(), 1);

    a.advance(1);
    // FORCESCRIPT is a base program command and resets the new clock to zero.
    assert_eq!(
        (a.fields().program_counter(), a.fields().command_time),
        (8, 0)
    );
    let ai = a.entity().game_init_state();
    assert_eq!((ai.ai_state, ai.command_state), (ENTITY_STATE_SCRIPT, 0));
    assert!(ai.action_manager.is_empty());
    let entity = a.world_mut().entity_mut(agent).unwrap();
    let mut process = entity.process_state();
    process.process_flags = 0;
    entity.store_process_state(&process);
    entity
        .game_init_state_mut()
        .action_manager
        .idles
        .push(AiActionRecord::default());
    a.advance(1);
    assert_eq!(
        (a.fields().program_counter(), a.fields().command_time),
        (9, 50)
    );
    assert_eq!(a.entity().script_flags(), 0);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.entity().game_init_state().action_manager.uid, 12);
    a.finish();
}

#[test]
fn brainwash_retires_only_the_issuing_actors_earlier_lock_writes() {
    let mut a = Actors::open_with_setup("entity-brainwash-lock-order", "", |fixture| {
        let mut body = entity_actor_chunks(
            b"agent",
            b"first",
            b"commandblock 1\nenemy_lockstate hostile_hostile\ncommandblock 0",
        );
        body.extend(entity_actor_chunks(
            b"leader",
            b"second",
            b"commandblock 1\nenemy_lockstate panic_freeze\nentity_brainwash\ncommandblock 0\n\
              commandblock 1\nenemy_brainwash\nenemy_lockstate fight_guard\ncommandblock 0",
        ));
        fixture.write_mission("mise07", &four_ds(&[dummy_frame(b"yard")]), &scene2(&body));
    });
    a.advance(1);
    let other = a.entity().game_init_state();
    assert_eq!((other.locked_state, other.locked_substate), (2, 2));
    let ai = a.world().entity(a.leader).unwrap().game_init_state();
    assert_eq!(
        (ai.locked_state, ai.locked_substate),
        (ENTITY_STATE_NONE, 0)
    );
    a.advance(1);
    let ai = a.world().entity(a.leader).unwrap().game_init_state();
    assert_eq!((ai.locked_state, ai.locked_substate), (3, 6));
    a.finish();
}
