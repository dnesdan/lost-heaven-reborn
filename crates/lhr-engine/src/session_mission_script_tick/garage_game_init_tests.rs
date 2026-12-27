use super::*;
use crate::actor_world::ActorSource;

#[test]
fn game_init_end_updates_actor_lists_before_the_first_tick() {
    check_init_actor_order("init-end-actors", false);
}

#[test]
fn game_init_end_updates_actor_lists_only_after_the_last_menu_returns() {
    check_init_actor_order("init-end-menu-actors", true);
}

#[test]
fn game_init_end_preserves_pending_changes_until_a_lazy_actor_list_is_built() {
    let mut body = chunk(
        0xae50,
        &program_record(
            b"GameInitEnd",
            b"dim_act 1\nfindactor 0,\"guard\"\nact_setstate 0,inactive",
        ),
    );
    body.extend(entity_actor_chunks(
        b"guard",
        b"guard_program",
        b"commandblock 1\nmission_objectives 1960001\ncommandblock 0",
    ));
    let (_fixture, mut session, _) = open_garage_scene("init-end-lazy-actors", &body);
    start(&mut session);
    session.request_game_init_end().unwrap();
    assert!(session.actor_lists.needs_mission_init());
    assert!(session.game_inline.act_state_changed());
    let mut scripts = MissionScriptTickState::new();
    let tick = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(tick.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(tick.entity_programs_ticked, 0);
    assert_eq!(session.actor_lists.inactive_actors.len(), 1);
    assert!(session.game_state().objectives().is_empty());
    assert!(!session.game_inline.act_state_changed());
    finish(session, scripts);
}

fn check_init_actor_order(tag: &str, with_menus: bool) {
    let pause = if with_menus {
        "\ngarage_carmanager"
    } else {
        ""
    };
    let begin = format!("dim_act 1\nfindactor 0,\"reserve\"\nact_setstate 0,inactive{pause}");
    let end = format!(
        "dim_act 2\nfindactor 0,\"guard\"\nfindactor 1,\"reserve\"\n\
         act_setstate 0,inactive{pause}\nact_setstate 1,active"
    );
    let mut body = chunk(
        0xae50,
        &[
            program_record(b"GameInitStart", begin.as_bytes()),
            program_record(b"GameInitEnd", end.as_bytes()),
        ]
        .concat(),
    );
    for (name, id) in [("guard", 1960001), ("peer", 1960002), ("reserve", 1960003)] {
        let script = format!("commandblock 1\nmission_objectives {id}\ncommandblock 0");
        body.extend(entity_actor_chunks(
            name.as_bytes(),
            name.as_bytes(),
            script.as_bytes(),
        ));
    }
    let (_fixture, mut session, _) = open_garage_scene(tag, &body);
    start(&mut session);
    session.rebuild_actor_lists_from_mission().unwrap();
    let world = &session.loader().unwrap().content.actors.world;
    let primary = world.source(ActorSource::Primary);
    let [guard, peer, reserve] = [0, 1, 2].map(|i| primary[i].unwrap());
    // Removing reserve from the head swaps guard into its place.
    assert_eq!(session.actor_lists.active_actors, [guard, peer]);
    assert_eq!(session.actor_lists.inactive_actors, [reserve]);
    assert!(!session.game_inline.act_state_changed());

    session
        .buffers_and_programs_for_init_presented(&mut |_| Ok(()))
        .unwrap();
    if with_menus {
        assert!(session.game_init_programs().game_init_start.is_none());
        assert!(session.game_init_programs().game_init_end.is_none());
        assert_eq!(session.skip_frames_for_tick(), 0);
        session.close_garage_manager().unwrap();
        // GameInitEnd changed guard's state before opening its own menu.
        assert!(session.game_init_programs().game_init_start.is_some());
        assert!(session.game_init_programs().game_init_end.is_none());
        assert!(session.game_inline.act_state_changed());
        assert_eq!(session.actor_lists.active_actors, [guard, peer]);
        assert_eq!(session.actor_lists.inactive_actors, [reserve]);
        assert_eq!(session.skip_frames_for_tick(), 0);
        session.close_garage_manager().unwrap();
    }
    assert!(matches!(
        session.game_init_programs().game_init_end,
        Some(Ok(_))
    ));
    assert!(!session.game_inline.act_state_changed());
    // Waking reserve appends it. Rebuilding the lists would put it first.
    assert_eq!(session.actor_lists.active_actors, [peer, reserve]);
    assert_eq!(session.actor_lists.inactive_actors, [guard]);
    assert_eq!(session.skip_frames_for_tick(), 10);

    let mut scripts = MissionScriptTickState::new();
    let tick = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(tick.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(tick.entity_programs_ticked, 2);
    assert_eq!(session.game_state().objectives(), &[1_960_002, 1_960_003]);
    let world = &session.loader().unwrap().content.actors.world;
    let program = actor_embedded_program(world, guard, ActorProgramKind::Entity).unwrap();
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 0);
    finish(session, scripts);
}
