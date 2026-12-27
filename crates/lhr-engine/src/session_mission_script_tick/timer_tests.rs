use super::*;
use crate::game_housekeeping::GameScriptEvent;
use crate::indicators::INDF_TIMER;

fn open(
    fixture: &ScriptTestFixture,
    extra: &str,
) -> (MissionLoadSession, MissionScriptTickState, ActorReferenceId) {
    let source = format!(
        concat!(
            "commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"alarm\"\n",
            "timeron 9,59,59,1\nsettimeoutevent 0,60001\n{}\ncommandblock 0\n",
            "label still\nwait 30000\ngoto still\n",
            "event 60001\nlet flt[0] = flt[0] + 1\nreturn"
        ),
        extra
    );
    open_alarm(fixture, &source)
}

fn open_alarm(
    fixture: &ScriptTestFixture,
    source: &str,
) -> (MissionLoadSession, MissionScriptTickState, ActorReferenceId) {
    let mut body = entity_actor_chunks(
        b"peer",
        b"pulse",
        b"commandblock 1\ndim_flt 1\nlabel pulse\ngetgametime 0\ncommandblock 0\ncommandblock 1\ngoto pulse",
    );
    body.extend(detector_actor_chunk(b"alarm", b"clock", source.as_bytes()));
    fixture.write_mission("mise01", &four_ds(&[dummy_frame(b"alarm")]), &scene2(&body));
    let (session, _) = open_test_mission(fixture, "mise01");
    let world = &session.loader().unwrap().content.actors.world;
    let actor = world
        .owned_actor_references()
        .find(|&id| world.detector(id).is_ok())
        .unwrap();
    (session, MissionScriptTickState::new(), actor)
}

fn calls(session: &MissionLoadSession, actor: ActorReferenceId) -> f32 {
    let world = &session.loader().unwrap().content.actors.world;
    world
        .detector(actor)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields
        .floats
        .as_ref()
        .unwrap()[0]
}

fn step(session: &mut MissionLoadSession, state: &mut MissionScriptTickState, ms: u32) {
    let report = tick_mission_scripts_in_gameplay(session, state, ms).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", state.frontiers);
}

fn close(mut session: MissionLoadSession, mut state: MissionScriptTickState) {
    release_mission_script_tick_state(&mut session, &mut state);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn live_timeout_crosses_once_and_a_rearmed_clock_keeps_its_recipient() {
    let fixture = ScriptTestFixture::new("live_timeout");
    let (mut session, mut state, actor) = open(&fixture, "let flt[0] = 0");
    for _ in 0..12 {
        step(&mut session, &mut state, 83);
    }
    assert_eq!(
        session
            .game_state()
            .script_recipient(GameScriptEvent::Timeout),
        Some((actor, 60001))
    );
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 4);
    assert_eq!(calls(&session, actor), 0.);
    step(&mut session, &mut state, 4);
    let clock = session.indicators().unwrap();
    assert_eq!(clock.timer_interval_ms(), 0);
    assert_eq!(clock.timer_hms(), (10, 0, 0));
    // The timer changes the waiting program's PC after this frame's VM pass.
    assert_eq!(calls(&session, actor), 0.);
    for _ in 0..30 {
        step(&mut session, &mut state, 50);
    }
    assert_eq!(calls(&session, actor), 1.);
    session.indicators.as_mut().unwrap().timer_set_interval(1);
    for _ in 0..25 {
        step(&mut session, &mut state, 50);
    }
    assert_eq!(calls(&session, actor), 2.);
    close(session, state);
}

#[test]
fn timeout_after_change_act_state_wakes_a_sleeping_recipient_on_the_next_list_update() {
    let fixture = ScriptTestFixture::new("sleeping_alarm");
    let (mut session, mut state, actor) = open(&fixture, "act_setstate 100,inactive");
    for _ in 0..12 {
        step(&mut session, &mut state, 83);
    }
    assert_eq!(session.actor_lists().inactive_actors(), &[actor]);
    step(&mut session, &mut state, 4);
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 0);
    assert!(session.game_state().act_state_changed());
    assert_eq!(session.actor_lists().inactive_actors(), &[actor]);
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(world.state(actor).unwrap().act_state(), ACTSTATE_ACTIVE);
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
    assert_eq!(report.detector_programs_ticked, 0);
    assert!(session.actor_lists().active_actors().contains(&actor));
    assert!(session.actor_lists().inactive_actors().is_empty());
    step(&mut session, &mut state, 16);
    assert_eq!(calls(&session, actor), 0.);
    step(&mut session, &mut state, 16);
    assert_eq!(calls(&session, actor), 1.);
    close(session, state);
}

#[test]
fn interrupted_recipient_cannot_abort_timeout_fire_or_horn_or_stop_its_peer() {
    let fixture = ScriptTestFixture::new("isolated_alarm");
    let (mut session, mut state, actor) = open(
        &fixture,
        "setplayerfireevent 0,60001\nsetplayerhornevent 0,60001\nfrm_seton1 2,0",
    );
    let player = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(2);
    for frame in 0..12 {
        let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 83).unwrap();
        assert_eq!(report.newly_isolated_actors, usize::from(frame == 0));
        assert_eq!(report.entity_programs_ticked, 1);
    }
    let frontier = state.frontiers[0].clone();
    assert_eq!(
        (frontier.actor, frontier.stage),
        (actor, RuntimeStage::ProcessInterrupted)
    );
    assert_eq!((frontier.program_counter, frontier.opcode), (8, Some(15)));
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 4);
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 4).unwrap();
    assert_eq!(report.newly_isolated_actors, 0);
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 0);
    session
        .player_action_events(Some(player), false, true)
        .unwrap();
    session
        .player_action_events(Some(player), true, false)
        .unwrap();
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
    assert_eq!(
        (
            report.entity_programs_ticked,
            report.detector_programs_ticked
        ),
        (1, 0)
    );
    assert_eq!(state.frontiers, [frontier]);
    for kind in [
        GameScriptEvent::Timeout,
        GameScriptEvent::PlayerFire,
        GameScriptEvent::PlayerHorn,
    ] {
        assert_eq!(
            session.game_state().script_recipient(kind),
            Some((actor, 60001))
        );
    }
    let world = &session.loader().unwrap().content.actors.world;
    let runtime = world
        .detector(actor)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 8);
    assert!(runtime.fields.gosub_stack.is_empty());
    let peer = world
        .owned_actor_references()
        .find_map(|id| world.entity(id).ok())
        .unwrap();
    assert_eq!(
        peer.program()
            .unwrap()
            .runtime()
            .unwrap()
            .fields
            .get_float_reg(0),
        1016.
    );
    // The exception only applies to notifications without a script caller.
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    assert!(matches!(
        world.program_set_event(
            actor,
            60001,
            Some(session.game_inline.act_state_changed_mut())
        ),
        Err(crate::actor_world::ActorWorldError::Program(_))
    ));
    close(session, state);
}

#[test]
fn player_event_still_rejects_a_stale_recipient() {
    let fixture = ScriptTestFixture::new("stale_alarm");
    let (mut session, mut state, actor) = open(&fixture, "setplayerfireevent 0,60001");
    step(&mut session, &mut state, 16);
    let stale = ActorReferenceId::from_existing(actor.identity());
    session
        .game_inline
        .register_script_event(GameScriptEvent::PlayerFire, Some(stale), 60001);
    let error = session.player_action_events(None, true, false).unwrap_err();
    assert!(error.contains("StaleActor"), "{error}");
    assert_eq!(calls(&session, actor), 0.);
    close(session, state);
}

#[test]
fn end_removes_the_actor_even_when_a_later_timeout_finds_its_handler() {
    let fixture = ScriptTestFixture::new("alarm_after_end");
    let (mut session, mut state, actor) = open(
        &fixture,
        "settimeoutevent 0,60002\nend\nevent 60002\nmission_objectives 1960001\nreturn",
    );
    for _ in 0..12 {
        step(&mut session, &mut state, 83);
    }
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(world.state(actor).unwrap().act_state(), ACTSTATE_NONE);
    assert!(!session.actor_lists().active_actors().contains(&actor));
    assert!(!session.actor_lists().inactive_actors().contains(&actor));
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 4);
    step(&mut session, &mut state, 4);
    for _ in 0..5 {
        step(&mut session, &mut state, 16);
    }
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(world.state(actor).unwrap().act_state(), ACTSTATE_NONE);
    let fields = &world
        .detector(actor)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(fields.program_counter(), 8);
    assert_eq!(fields.gosub_stack, [0xc007]);
    assert!(session.game_state().objectives().is_empty());
    close(session, state);
}

#[test]
fn detector_fallthrough_parks_on_the_next_ai_entry_before_a_late_timeout() {
    let fixture = ScriptTestFixture::new("alarm-after-fallthrough");
    let (mut session, mut state, actor) = open_alarm(
        &fixture,
        "commandblock 1\ndim_act 1\nfindactor 0,\"alarm\"\ntimeron 9,59,59,1\n\
         settimeoutevent 0,60001\ngoto done\nevent 60001\nmission_objectives 1960001\n\
         return\nlabel done\ncommandblock 0",
    );
    step(&mut session, &mut state, 83);
    let world = &session.loader().unwrap().content.actors.world;
    let runtime = actor_embedded_program(world, actor, ActorProgramKind::Detector)
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(runtime.fields.program_counter() as usize, runtime.instructions.active().len());
    assert_eq!(world.state(actor).unwrap().act_state(), ACTSTATE_ACTIVE);
    assert!(session.actor_lists().active_actors().contains(&actor));

    step(&mut session, &mut state, 83);
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(world.state(actor).unwrap().act_state(), ACTSTATE_NONE);
    assert!(!session.actor_lists().active_actors().contains(&actor));
    assert!(!session.actor_lists().inactive_actors().contains(&actor));
    for _ in 0..10 {
        step(&mut session, &mut state, 83);
    }
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 4);
    step(&mut session, &mut state, 4);
    for _ in 0..3 {
        step(&mut session, &mut state, 16);
    }
    let world = &session.loader().unwrap().content.actors.world;
    let runtime = actor_embedded_program(world, actor, ActorProgramKind::Detector)
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(runtime.fields.program_counter(), 6);
    assert_eq!(world.state(actor).unwrap().act_state(), ACTSTATE_NONE);
    assert!(session.game_state().objectives().is_empty());
    close(session, state);
}

#[test]
fn timeroff_stops_the_clock_and_bad_register_disarms_the_event() {
    for (tag, command, running) in [
        ("hidden_clock", "timeroff", false),
        ("unbound_clock", "settimeoutevent -1,60002", true),
    ] {
        let fixture = ScriptTestFixture::new(tag);
        let (mut session, mut state, actor) = open(&fixture, command);
        for _ in 0..32 {
            step(&mut session, &mut state, 50);
        }
        let clock = session.indicators().unwrap();
        assert_eq!(clock.is_shown(INDF_TIMER), running);
        assert_eq!(clock.timer_interval_ms(), if running { 0 } else { 1000 });
        assert_eq!(
            session
                .game_state()
                .script_recipient(GameScriptEvent::Timeout)
                .is_none(),
            running
        );
        assert_eq!(calls(&session, actor), 0.);
        close(session, state);
    }
}

#[test]
fn player_events_use_the_live_program_and_horn_latch_without_an_audio_device() {
    let fixture = ScriptTestFixture::new("player-actions");
    let (mut session, mut state, actor) = open(
        &fixture,
        "timeroff\nsetplayerfireevent 0,60001\nsetplayerhornevent 0,60001",
    );
    let player = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(2);
    step(&mut session, &mut state, 16);
    for (fired, horn, expected) in [
        (false, true, 1.),
        (false, true, 1.),
        (false, false, 1.),
        (false, true, 2.),
        (true, false, 3.),
    ] {
        session
            .player_action_events(Some(player), fired, horn)
            .unwrap();
        for _ in 0..5 {
            step(&mut session, &mut state, 16);
        }
        assert_eq!(calls(&session, actor), expected);
    }
    session.game_inline.retire_script_recipient(actor);
    for kind in [
        GameScriptEvent::Timeout,
        GameScriptEvent::PlayerFire,
        GameScriptEvent::PlayerHorn,
    ] {
        assert!(session.game_state().script_recipient(kind).is_none());
    }
    session
        .player_action_events(Some(player), true, true)
        .unwrap();
    for _ in 0..5 {
        step(&mut session, &mut state, 16);
    }
    assert_eq!(calls(&session, actor), 3.);
    close(session, state);
}

#[test]
fn missing_horn_register_clears_the_fire_binding_only() {
    let fixture = ScriptTestFixture::new("horn-unregister");
    let (mut session, mut state, actor) = open(
        &fixture,
        "setplayerfireevent 0,60001\nsetplayerhornevent 0,9\nsetplayerhornevent -1,77",
    );
    step(&mut session, &mut state, 16);
    let game = session.game_state();
    assert_eq!(game.script_recipient(GameScriptEvent::PlayerFire), None);
    assert_eq!(
        game.script_recipient(GameScriptEvent::PlayerHorn),
        Some((actor, 9))
    );
    assert_eq!(
        game.script_recipient(GameScriptEvent::Timeout),
        Some((actor, 60001))
    );
    close(session, state);
}

#[test]
fn forcefall_accumulates_on_the_live_human_but_skips_a_detector() {
    let fixture = ScriptTestFixture::new("forcefall");
    let mut body = entity_actor_chunks(
        b"runner",
        b"fall",
        concat!(
        "commandblock 1\ndim_act 2\nfindactor 0,\"runner\"\nfindactor 1,\"anchor\"\n",
        "human_forcefall 0\nhuman_forcefall 1\nhuman_forcefall 0\nhuman_forcefall 9\ncommandblock 0"
    )
        .as_bytes(),
    );
    body.extend(detector_actor_chunk(b"anchor", b"anchor", b"wait 10000"));
    fixture.write_mission(
        "mise01",
        &four_ds(&[dummy_frame(b"anchor")]),
        &scene2(&body),
    );
    let (mut session, _) = open_test_mission(&fixture, "mise01");
    let mut state = MissionScriptTickState::new();
    step(&mut session, &mut state, 16);
    let world = &session.loader().unwrap().content.actors.world;
    let id = world
        .owned_actor_references()
        .find(|&id| world.entity(id).is_ok())
        .unwrap();
    assert_eq!(world.human(id).unwrap().runtime.fall, 0.2_f32);
    close(session, state);
}
