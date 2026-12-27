use super::*;
use crate::ai_entity_core::{
    AIACTION_CARJUMP, AIACTION_POLICEACTION, AISTATEF_DISMISSED, CARJUMPF_ASKED,
    ENTITYF_NOSTATESWITCH, ENTITY_AI_WEBF, ENTITY_STATE_PANIC, ENTITY_STATE_POLICE,
    ENTITY_SUB_POLICE_ACTION, ENTITY_SUB_POLICE_IDLE, ENTITY_SUB_POLICE_IN_CAR,
    ESCRIPTF_AZ_PO_PANICE, ESCRIPTF_JOB_DONE,
};
use crate::ai_logs_fight_police::LOGREL_ENEMY;
use crate::entity_actor::game_init::{
    OfficerOrder, ENTITY_STATE_SCRIPT, FIGHTMODE_CORNER, FIGHTMODE_CROUCH,
};
use crate::indicators::INDF_SYMBOL;
use crate::police_bulletin::{
    SuspectVehicle, POLICEACT_ARREST_CAR, POLICEACT_ARREST_FOOT, POLICEACT_SUB_FOOT,
};
use crate::police_pursuit::{PolicePursuitInput, PoliceTier, ARREST_FILL_DURATION_MS};

fn player(a: &mut Actors, pos: [f32; 3]) -> ActorReferenceId {
    let player = scene_actors::add_player(&mut a.session, a.scene, pos);
    make_live(a.world_mut(), player);
    a.session.game_inline.set_player_pos(pos);
    a.session.game_inline.set_game_time(10_000);
    a.session.game_inline.seed_random(1);
    a.session.ai_manager.police.zacatek_smeny();
    a.session.ai_manager.groups.init();
    for actor in [a.agent, a.leader] {
        let frame = a.frame(actor);
        a.session.arena.set_frame_on(frame, 1).unwrap();
    }
    player
}

#[test]
fn officer_order_sets_the_live_ai_board_hud_and_shared_rng_without_a_manager_case() {
    let mut a = Actors::open(
        "officer-order",
        "dim_flt 2\ngetenemyaistate 1,0\nenemy_arrest_player\ngetenemyaistate 1,1\ncommandblock 0",
    );
    let target = [14.0, 0.0, 0.0];
    let suspect = player(&mut a, target);
    let blob = &mut a.world_mut().human_mut(suspect).unwrap().runtime.blob_log;
    blob.last = 0;
    blob.blobs[0].pos = [9.0, 1.0, 0.0];
    a.advance(1);
    // Actors::tick advances the game clock before either script pass.
    const NOW: u32 = 10_000 + 50;
    assert_eq!(a.session.game_inline.get_game_time() as u32, NOW);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [0.0, 6.0]);
    assert_eq!(a.entity().ai_flags(), 0x41 | ENTITYF_NOSTATESWITCH);
    let ai = a.entity().game_init_state();
    assert_eq!(
        (ai.ai_state, ai.ai_substate),
        (ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_ACTION)
    );
    assert_eq!((ai.ai_state_priority, ai.ai_state_param), (1.0, 0.0));
    assert_eq!(ai.fight_modes.enemy, Some(suspect));
    assert_eq!(ai.fight_modes.modes[FIGHTMODE_CORNER as usize].preffer, 5.0);
    assert_eq!(ai.fight_modes.modes[FIGHTMODE_CROUCH as usize].preffer, 1.5);
    assert_eq!(ai.sensors.smell[0].actor, Some(suspect));
    assert_eq!(
        ai.sensors.smell[0].blob.as_ref().unwrap().pos,
        [9.0, 1.0, 0.0]
    );
    let log = &ai.logs.logs[0];
    assert_eq!((log.character, log.relation), (Some(suspect), LOGREL_ENEMY));
    assert_eq!((log.event_time, log.seen_time), (NOW, NOW));
    let manager = &ai.action_manager;
    assert_eq!(
        (manager.jobs.len(), manager.modifiers.len(), manager.uid),
        (1, 1, 2)
    );
    let job = &manager.jobs[0];
    assert_eq!(job.action_type, AIACTION_POLICEACTION);
    assert_eq!(
        job.officer_order,
        OfficerOrder::PoliceAction {
            target: suspect,
            mode: 0,
            target_pos: target,
            path_range: 5.0,
            way_mode: ENTITY_AI_WEBF,
            start_time: NOW,
            look_delay: 18_467 % 4_000,
        }
    );
    let modifier = &manager.modifiers[0];
    assert_eq!(
        (modifier.action_type, modifier.parent_uid, modifier.flags),
        (AIACTION_CARJUMP, job.uid, 0)
    );
    assert_eq!(
        modifier.officer_order,
        OfficerOrder::CarJump {
            flags: CARJUMPF_ASKED
        }
    );
    let board = &a.session.ai_manager.police;
    let action = &board.actions()[0];
    assert_eq!((board.next_id(), ai.police_action_id, action.id), (1, 0, 0));
    assert_eq!(action.members, [a.agent]);
    assert_eq!(action.suspect, Some(suspect));
    assert_eq!(action.suspect_car, SuspectVehicle::Known(None));
    assert!(action.on_foot);
    assert_eq!(
        (action.start_time, action.block_way_time),
        (NOW, NOW + 60_000 + 41)
    );
    assert_eq!(
        a.session.game_inline.random_source().next_raw(),
        Some(6_334)
    );
    assert_eq!(
        (action.state, action.substate),
        (POLICEACT_ARREST_FOOT, POLICEACT_SUB_FOOT)
    );
    assert_eq!(a.session.police_init.record_count(), 0);
    assert_eq!(a.session.gameplay_tick.police.tier(), PoliceTier::Arrest);
    let hud = a.session.indicators.as_ref().unwrap();
    assert!(hud.is_shown(INDF_SYMBOL));
    assert_eq!(hud.symbol(), (2, -1));
    assert!(a.position()[0] > 0.0);
    a.finish();
}

#[test]
fn detector_events_dispatch_both_officers_into_one_group_and_do_not_nest_ai_events() {
    let mut a = Actors::open_with_setup("officer-detector", "", |fixture| {
        let source = b"commandblock 1\ndim_flt 1\ncommandblock 0\nwait 30000\nevent 201\n\
            commandblock 1\nenemy_arrest_player\nlet flt[0] = 17\ncommandblock 0\nreturn\n\
            event enemy_to_ai\nlet flt[0] = 99\nreturn";
        // Both officers must run DIM_FLT before the relay sends the events.
        let mut body = detector_actor_chunk(
            b"device",
            b"relay",
            b"commandblock 1\ndim_act 2\nfindactor 0,\"agent\"\nfindactor 1,\"leader\"\n\
              setevent 0,201,-1\nsetevent 1,201,-1\ncommandblock 0\nwait 30000",
        );
        body.extend(entity_actor_chunks(b"agent", b"orders", source));
        body.extend(entity_actor_chunks(b"leader", b"receiver", source));
        fixture.write_mission(
            "mise07",
            &four_ds(&[dummy_frame(b"device")]),
            &scene2(&body),
        );
    });
    let suspect = player(&mut a, [12.0, 0.0, 0.0]);
    a.advance(1);
    assert!(a.session.ai_manager.police.actions().is_empty());
    a.advance(3);
    let groups = a.session.ai_manager.groups.groups();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].members.len(), 2);
    let actions = a.session.ai_manager.police.actions();
    assert_eq!(actions.len(), 2);
    for (i, actor) in [a.leader, a.agent].into_iter().enumerate() {
        let entity = a.world().entity(actor).unwrap();
        let ai = entity.game_init_state();
        assert_eq!((ai.group_id, ai.police_action_id), (groups[0].id, i as u32));
        assert_eq!(
            (actions[i].members.as_slice(), actions[i].suspect),
            (&[actor][..], Some(suspect))
        );
        let fields = &entity.program().unwrap().runtime().unwrap().fields;
        assert_eq!(fields.floats.as_deref().unwrap(), [17.0]);
        assert_eq!(fields.gosub_stack, [0xc003]);
        assert_ne!(entity.script_flags() & ESCRIPTF_JOB_DONE, 0);
    }
    a.finish();
}

#[test]
fn inactive_chapter_manager_still_allows_the_ordered_officer_to_complete_an_arrest() {
    let mut a = Actors::open("officer-only", "enemy_arrest_player\ncommandblock 0");
    let pos = [4.0, 0.0, 0.0];
    player(&mut a, pos);
    a.session.enable_mise01_mission("mise06-mesto", pos, 0.0);
    assert!(!a.session.police_init.active());
    for frame in 0..=ARREST_FILL_DURATION_MS / 50 + 1 {
        let report = a
            .session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            report.mission_scripts.total_isolated_actors, 0,
            "frame {frame}"
        );
        assert_eq!(a.session.gameplay_tick.police.tier(), PoliceTier::Arrest);
        assert!(a.session.ai_manager.police.patrol_action.is_none());
        assert_eq!(a.session.gameplay_tick.police_pursuers().count(), 0);
        if a.session.gameplay_tick.police.is_busted() {
            break;
        }
    }
    assert!(a.session.gameplay_tick.police.is_busted());
    assert!(a.session.gameplay_tick.combat.game_over);
    assert_eq!(a.session.police_init.record_count(), 0);
    assert!(a.session.ai_manager.police.actions().is_empty());
    a.session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert!(a.session.gameplay_tick.police.is_busted());
    a.session.release_gameplay_tick_host().unwrap();
    a.finish();
}

#[test]
fn officer_priority_and_panic_can_refuse_the_transition_after_job_installation() {
    for panic in [false, true] {
        let mut a = Actors::open(
            "officer-priority",
            if panic {
                "setaipriority 100\nenemy_arrest_player\ncommandblock 0"
            } else {
                "setaipriority 25\nenemy_arrest_player\ncommandblock 0"
            },
        );
        player(&mut a, [1.0, 0.0, 0.0]);
        if panic {
            let actor = a.agent;
            let entity = a.world_mut().entity_mut(actor).unwrap();
            entity.game_init_state_mut().ai_state = ENTITY_STATE_PANIC;
            entity.program_and_process_mut().1.process_flags |= ESCRIPTF_AZ_PO_PANICE;
        }
        a.advance(1);
        let ai = a.entity().game_init_state();
        assert_eq!(
            ai.ai_state,
            if panic {
                ENTITY_STATE_PANIC
            } else {
                ENTITY_STATE_SCRIPT
            }
        );
        assert_eq!(ai.action_manager.jobs.len(), 1);
        assert_eq!(a.session.ai_manager.police.actions().len(), 1);
        assert_ne!(a.entity().ai_flags() & ENTITYF_NOSTATESWITCH, 0);
        assert_eq!(a.session.gameplay_tick.police.tier(), PoliceTier::Clear);
        assert_eq!(a.session.nearest_police_officer([1.0, 0.0, 0.0]), None);
        a.finish();
    }
}

#[test]
fn repeat_order_keeps_one_job_and_only_a_visible_live_foot_officer_can_arrest() {
    let mut a = Actors::open(
        "officer-repeat",
        "entity_arrest_player\nenemy_arrest_player\ncommandblock 0",
    );
    let target = [4.0, 0.0, 0.0];
    player(&mut a, target);
    a.advance(1);
    let ai = a.entity().game_init_state();
    assert_eq!((ai.action_manager.uid, ai.police_action_id), (2, 1));
    assert_eq!(a.session.ai_manager.police.next_id(), 2);
    assert_eq!(a.session.ai_manager.groups.groups()[0].members.len(), 1);
    let frame = a.frame(a.agent);
    a.session.arena.set_frame_on(frame, 0).unwrap();
    assert_eq!(a.session.nearest_police_officer(target), None);
    a.session.arena.set_frame_on(frame, 1).unwrap();
    let distance = a.session.nearest_police_officer(target);
    assert_eq!(distance, Some(4.0));
    let result = a.session.gameplay_tick.police.tick(PolicePursuitInput {
        enabled: true,
        dt_ms: ARREST_FILL_DURATION_MS,
        player_pos: target,
        nearest_officer_dist_m: distance,
        ..Default::default()
    });
    assert!(result.busted);
    a.advance(1);
    assert!(a.session.ai_manager.police.actions().is_empty());
    assert_eq!(
        a.entity().game_init_state().ai_substate,
        ENTITY_SUB_POLICE_IDLE
    );
    assert_ne!(
        a.entity().game_init_state().ai_state_flags & AISTATEF_DISMISSED,
        0
    );
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn seated_officer_hunts_the_actual_player_with_the_shift_speed_and_siren() {
    use crate::sledovacka::SLEDF_ROBERTEK;
    let mut a = Actors::open("officer-car", "enemy_arrest_player\ncommandblock 0");
    let target = [30.0, 0.0, 0.0];
    let suspect = player(&mut a, target);
    a.session.ai_manager.police.set_speed_factor(0.625);
    let (car, frame) = scene_actors::add_car(&mut a.session, a.scene, [0.0; 3]);
    a.session.arena.set_frame_on(frame, 1).unwrap();
    let actor = a.agent;
    let vehicle = a.world_mut().car_mut(car).unwrap();
    vehicle.set_test_analog_brake();
    vehicle.claim_seat(0, actor).unwrap();
    assert!(a
        .world_mut()
        .human_mut(actor)
        .unwrap()
        .apply_intern_use_car(car, 0, 3));
    a.advance(1);
    let ai = a.entity().game_init_state();
    assert_eq!(
        (ai.ai_state, ai.ai_substate),
        (ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_IN_CAR)
    );
    assert!(ai.action_manager.is_empty());
    let action = &a.session.ai_manager.police.actions()[0];
    assert_eq!(
        (action.state, action.car),
        (POLICEACT_ARREST_CAR, Some(car))
    );
    let hunt = &a.session.sledovacka.elements()[0];
    assert_eq!(
        (hunt.car, hunt.target, hunt.script_owner),
        (car, Some(suspect), Some(actor))
    );
    assert_ne!(hunt.flags & SLEDF_ROBERTEK, 0);
    assert_eq!((hunt.limit, hunt.driver.power_factor), (30_000.0, 0.625));
    assert!(a.world().car(car).unwrap().police_siren_on());
    assert_eq!(a.session.nearest_police_officer(target), None);
    assert!(a.session.nearest_patrol_car(target).is_some());
    a.session.gameplay_tick.police.reset();
    a.advance(1);
    assert!(!a.world().car(car).unwrap().police_siren_on());
    assert!(a.session.sledovacka.elements().is_empty());
    a.finish();
}

#[test]
fn officer_ai_event_redirects_the_active_program_then_police_owns_the_next_tick() {
    let mut a = Actors::open(
        "officer-ai-event",
        "enemy_arrest_player\nend\nevent enemy_to_ai\nsetnoanimhit 1,1\ncommandblock 0\nreturn",
    );
    player(&mut a, [12.0, 0.0, 0.0]);
    a.advance(1);
    assert!(a.human().no_anim_hit());
    assert_eq!(a.fields().gosub_stack, [0xc004]);
    assert_eq!(a.fields().program_counter(), 9);
    let start = a.position();
    a.advance(2);
    assert!(a.position()[0] > start[0]);
    assert_eq!(a.fields().program_counter(), 9);
    assert_eq!(a.fields().gosub_stack, [0xc004]);
    a.finish();
}

#[test]
fn officer_order_outlives_the_manager_request_but_not_its_witness() {
    let mut a = Actors::open("officer-and-patrol", "enemy_arrest_player\ncommandblock 0");
    let target = [0.0, 0.0, 6.0];
    let suspect = player(&mut a, target);
    a.session.game_inline.set_init_frames(10);
    a.session.police_init.apply_game_init();
    assert!(a.session.police_init.apply_set_active(true, 0, false));
    assert!(a.session.police_init.add_person(suspect.identity(), None));
    assert!(a
        .session
        .police_init
        .apply_force_arrest_for_human(suspect.identity(), true, true));
    a.session.tick_script_police(331);
    assert_eq!(
        a.session
            .ai_manager
            .police
            .patrol_action
            .as_ref()
            .unwrap()
            .origin,
        crate::police_state::forced_arrest::PatrolOrigin::ForceArrest
    );
    a.session.collision = wall_at_five();
    a.advance(1);
    assert_eq!(a.session.nearest_police_officer(target), None);
    assert_eq!(a.entity().game_init_state().logs.logs[0].seen_time, 0);
    a.session.police_init.apply_set_active(false, 0, false);
    a.session.collision = Default::default();
    a.advance(1);
    assert!(a.session.ai_manager.police.patrol_action.is_none());
    assert_eq!(a.session.gameplay_tick.police.tier(), PoliceTier::Arrest);
    assert_eq!(a.entity().game_init_state().logs.logs[0].seen_time, 10_100);
    assert!(a.session.nearest_police_officer(target).is_some());
    let actor = a.agent;
    a.world_mut().set_actor_dead(actor, true).unwrap();
    assert_eq!(a.session.nearest_police_officer(target), None);
    a.advance(1);
    assert!(a.session.ai_manager.police.actions().is_empty());
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn officer_shares_a_later_vehicle_identification_without_giving_the_patrol_a_sighting() {
    use crate::police_state::forced_arrest::PatrolOrigin;
    let mut a = Actors::open_with_orders(
        "officer-id",
        "enemy_arrest_player\ncommandblock 0",
        b"commandblock 1\ndim_flt 4\ncommandblock 0\n\
          commandblock 1\nvlvp 0\npoliceitchforplayer 1\ncommandblock 0\n\
          commandblock 1\ncommandblock 0\n\
          commandblock 1\nvlvp 2\npoliceitchforplayer 3\ncommandblock 0",
        |fixture| {
            fixture.write(
                "missions/mise07/road.bin",
                &MissionLoadSession::patrol_test_roads(),
            )
        },
    );
    let target = [0.0, 0.0, 8.0];
    let suspect = player(&mut a, target);
    let id = suspect.identity();
    a.session.game_inline.set_init_frames(10);
    a.session.police_init.apply_game_init();
    assert!(a.session.police_init.apply_set_active(true, 0, false));
    assert!(a.session.police_init.add_person(id, None));
    assert!(a
        .session
        .police_init
        .apply_force_arrest_for_human(id, true, true));
    a.session.tick_script_police(331);
    let frame = a.session.assign_requested_cruiser_at(a.scene, 80.0);
    a.place(a.agent, [0.0, 0.0, -55.0]);
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, target);
    a.advance(1);
    // Neither unit sees the change yet. A known pedestrian does not imply
    // recognition of every vehicle that the player enters.
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .claim_seat(0, suspect)
        .unwrap();
    assert!(a
        .world_mut()
        .human_mut(suspect)
        .unwrap()
        .apply_intern_use_car(car, 0, 3));
    a.session.gameplay_tick.in_car = Some(car);
    a.session.tick_script_police(331);
    assert!(a.session.police_init.nevi_for_human(id));
    a.advance(1);
    assert_eq!(a.entity().game_init_state().logs.logs[0].seen_time, 0);
    assert_eq!(
        a.session.ai_manager.police.actions()[0].suspect_car,
        SuspectVehicle::Known(None)
    );
    a.place(a.agent, [0.0; 3]);
    a.advance(1);
    assert!(a.session.police_init.nevi_for_human(id));
    a.session.tick_script_police(331);
    assert!(!a.session.police_init.nevi_for_human(id));
    a.advance(1);
    let officer = &a.session.ai_manager.police.actions()[0];
    assert_eq!(officer.suspect_car, SuspectVehicle::Known(Some(car)));
    assert!(officer.on_foot);
    assert_eq!(officer.members, [a.agent]);
    let patrol = a.session.ai_manager.police.patrol_action.as_ref().unwrap();
    assert_eq!(patrol.origin, PatrolOrigin::Shared);
    assert_eq!(
        a.session
            .gameplay_tick
            .police_pursuers()
            .next()
            .unwrap()
            .frame,
        frame
    );
    assert!(patrol.pursuing(suspect));
    assert!(!patrol.recently_seen(suspect, a.session.game_inline.get_game_time() as u32));
    let fields = &a
        .world()
        .entity(a.leader)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(fields.floats.as_deref().unwrap(), [0.0, 0.0, 1.0, 1.0]);
    a.finish();
}

#[test]
fn officer_missing_player_is_a_frontier_before_any_ai_or_hud_write() {
    let mut a = Actors::open(
        "officer-no-player",
        "enemy_arrest_player\nsetnoanimhit 1,1\ncommandblock 0",
    );
    a.session.game_inline.set_player(None);
    let flags = a.session.indicators.as_ref().unwrap().show_flags();
    assert_eq!(a.tick().total_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].opcode, Some(0x102d));
    assert!(a.session.ai_manager.police.actions().is_empty());
    assert!(a.session.ai_manager.groups.groups().is_empty());
    assert_eq!(a.entity().ai_flags(), 0x41);
    assert_eq!(a.session.indicators.as_ref().unwrap().show_flags(), flags);
    assert!(!a.human().no_anim_hit());
    a.finish();
}
