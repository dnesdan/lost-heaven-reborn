use super::*;
use crate::ai_entity_core::{
    ESCRIPTF_JOB_DONE, ESCRIPTF_JOB_DONE2, ESCRIPTF_JOB_RUNNING, ESCRIPTF_JOB_STATE,
};

fn assert_event_order(a: &Actors, pc: u32, uid: u32, completed: bool) {
    let init = a.entity().game_init_state();
    assert_eq!(a.fields().program_counter(), pc);
    assert!(!a.fields().continuation());
    assert_eq!(init.command_state, 1);
    assert_eq!(init.action_manager.uid, uid);
    let held = init.action_manager.event_job.unwrap();
    assert_eq!((held.program_counter, held.uid), (pc, uid));
    let job = init.action_manager.script_job;
    if completed {
        assert!(job.is_none());
    } else {
        let job = job.unwrap();
        assert_eq!((job.program_counter, job.uid), (pc, uid));
    }
    let ack = if completed { ESCRIPTF_JOB_DONE2 } else { 0 };
    assert_eq!(
        a.entity().script_flags() & ESCRIPTF_JOB_STATE,
        ESCRIPTF_JOB_DONE | ESCRIPTF_JOB_RUNNING | ack
    );
}

fn resume_after_job(a: &mut Actors, pc: u32, return_pc: u32) {
    a.advance(1);
    assert_eq!(a.fields().program_counter(), pc + 1);
    assert_eq!(a.fields().command_time, 50);
    assert_eq!(a.entity().game_init_state().command_state, 0);
    assert_eq!(
        a.entity().script_flags() & ESCRIPTF_JOB_STATE,
        ESCRIPTF_JOB_DONE
    );
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.advance(2); // STOP and RETURN
    assert_eq!(a.fields().program_counter(), return_pc);
    assert!(a.fields().gosub_stack.is_empty());
    assert_eq!(a.entity().script_flags() & ESCRIPTF_JOB_STATE, 0);
}

#[test]
fn setevent_holds_the_move_until_the_issued_job_reaches_the_web_point() {
    let mut a = Actors::open_with_setup(
        "event-web-move",
        "setevent 1,201,-1\nend\nevent 201\ncommandblock 1\nenemy_move 4,run\nentity_stop\nreturn",
        |fixture| {
            fixture.write(
                "missions/mise07/check.bin",
                &script_web(&[(4, [0., 0., 2.])], &[]),
            )
        },
    );
    for step in 1..=8 {
        a.advance(1);
        assert_eq!(a.fields().gosub_stack, [0xc004]);
        assert_eq!(a.position(), [0., 0., step as f32 * 0.25]);
        assert_eq!(a.fields().command_time, step * 50);
        assert_event_order(&a, 8, 1, step == 8);
    }
    resume_after_job(&mut a, 8, 4);
    a.finish();
}

#[test]
fn setevent_holds_fire_across_cover_and_cooldown_without_reissuing() {
    let mut a = Actors::open(
        "event-fire",
        "human_addweapon 1,8,2,0\nsetevent 1,201,-1\nend\nevent 201\ncommandblock 1\n\
         entity_action_fire 0,10\nentity_stop\nreturn",
    );
    a.session.definition_tables = synthetic_firearm(40.);
    a.session.collision = wall_at_five();
    a.place(a.leader, [0., 0., 8.]);
    a.advance(4);
    assert_event_order(&a, 9, 1, false);
    assert_eq!(a.ammo(), (2, 0));
    assert_eq!(a.energy(a.leader), 100.);
    a.place(a.leader, [0., 0., 3.]);
    a.advance(1);
    assert_eq!(a.ammo(), (1, 0));
    assert_eq!(a.energy(a.leader), 60.);
    a.advance(1);
    assert_event_order(&a, 9, 1, false);
    assert_eq!(a.ammo(), (1, 0));
    a.advance(1);
    assert_event_order(&a, 9, 1, true);
    assert_eq!(a.ammo(), (0, 0));
    assert_eq!(a.energy(a.leader), 20.);
    resume_after_job(&mut a, 9, 5);
    a.session.collision = Default::default();
    a.finish();
}

#[test]
fn event_follow_consumes_its_ai_return_even_with_nonext() {
    let mut a = Actors::open(
        "event-follow-return",
        "setevent 1,201,-1\nend\nevent 201\ncommandblock 1\n\
         entity_action_follow 0,2,return,nonext\nentity_stop\nreturn",
    );
    a.advance(2);
    assert_event_order(&a, 8, 1, false);
    assert!(!a.session.ai_manager.follow.groups().is_empty());
    let [x, y, z] = a.position();
    a.place(a.leader, [x + 1., y, z]);
    a.advance(1);
    assert_event_order(&a, 8, 1, true);
    assert!(a.session.ai_manager.follow.groups().is_empty());
    resume_after_job(&mut a, 8, 4);
    a.finish();
}

#[test]
fn event_follow_leaves_a_forced_seat_and_returns_after_walking_to_the_leader() {
    let mut a = Actors::open(
        "event-follow-forced-seat",
        "findactor 2,\"sedan\"\nhuman_force_settocar 1,2,1\nsetevent 1,201,-1\nend\n\
         event 201\ncommandblock 1\nentity_action_follow 0,2,return,nonext\nentity_stop\nreturn",
    );
    let (car, root) = scene_actors::add_car(&mut a.session, a.scene, [0.; 3]);
    let (agent, leader) = (a.agent, a.leader);
    let rider = a.frame(agent);
    let parent = a.session.arena.links(root).unwrap().parent;
    a.place(leader, [10., 0., 0.]);
    a.world_mut().set_car_speed(car, -0.5).unwrap();
    a.advance(2);
    assert_event_order(&a, 10, 1, false);
    assert_eq!(a.session.script_human_seat(agent), Some(1));
    assert!(a.entity().game_init_state().script_passenger.is_none());
    assert_eq!(a.session.arena.links(rider).unwrap().parent, Some(root));

    // Neither speed nor a conflicting live claim may be bypassed by FOLLOW.
    a.world_mut().set_car_speed(car, 0.).unwrap();
    let vehicle = a.world_mut().car_mut(car).unwrap();
    vehicle.release_seat(agent);
    vehicle.claim_seat(1, leader).unwrap();
    a.advance(1);
    assert_event_order(&a, 10, 1, false);
    assert_eq!(a.human().car(), Some(car));
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(leader));
    assert_eq!(a.session.arena.links(rider).unwrap().parent, Some(root));
    let vehicle = a.world_mut().car_mut(car).unwrap();
    vehicle.release_seat(leader);
    vehicle.claim_seat(1, agent).unwrap();

    a.advance(1);
    assert_event_order(&a, 10, 1, false);
    assert_eq!(a.human().car(), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    assert_eq!(a.session.arena.links(rider).unwrap().parent, parent);
    assert!(!a.human().inventory().system().in_car());
    assert!((a.position()[0] - 1.65).abs() < 0.001);
    assert_eq!(a.session.ai_manager.follow.groups()[0].followers, [agent]);
    for _ in 0..80 {
        a.advance(1);
        if a.entity().script_flags() & ESCRIPTF_JOB_DONE2 != 0 {
            break;
        }
        assert_event_order(&a, 10, 1, false);
    }
    assert_event_order(&a, 10, 1, true);
    assert!((a.position()[0] - 8.).abs() < 0.002);
    assert!(a.session.ai_manager.follow.groups().is_empty());
    resume_after_job(&mut a, 10, 6);
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn global_setevent_waits_for_runaway_and_returns_to_the_interrupted_wait() {
    let mut a = control_actions::with_global(
        "event-runaway",
        "commandblock 0\nwait 30000\nend\nevent 201\ncommandblock 1\n\
         enemy_action_runaway 0,2,return\nentity_stop\nreturn",
        "setevent 0,201,-1",
    );
    a.place(a.leader, [1., 0., 0.]);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 5);
    control_actions::run_global(&mut a);
    assert_eq!(a.fields().gosub_stack, [0xc005]);
    assert_eq!(a.fields().program_counter(), 7);
    a.advance(3); // event marker, then two movement steps
    assert_event_order(&a, 9, 1, false);
    assert_eq!(a.entity().game_init_state().flee_from, Some(a.leader));
    a.advance(2);
    assert_event_order(&a, 9, 1, true);
    assert_eq!(a.position(), [-1., 0., 0.]);
    assert_eq!(a.entity().game_init_state().flee_from, None);
    resume_after_job(&mut a, 9, 5);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 5);
    a.finish();
}

#[test]
fn event_move_to_car_finishes_the_approach_before_usecar_claims_a_seat() {
    let mut a = Actors::open(
        "event-move-to-car",
        "findactor 2,\"sedan\"\nsetevent 1,201,-1\nend\nevent 201\ncommandblock 1\n\
         enemy_move_to_car 2,1,run\nentity_usecar 2,1\ncompareownerwith 2,7,9\n\
         label 9\nend\nlabel 7\nentity_stop\nreturn",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0., 0., 6.]);
    a.advance(1);
    assert_event_order(&a, 9, 1, false);
    for _ in 0..40 {
        a.advance(1);
        if a.entity().script_flags() & ESCRIPTF_JOB_DONE2 != 0 {
            break;
        }
        assert_event_order(&a, 9, 1, false);
    }
    assert_event_order(&a, 9, 1, true);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 10);
    assert_eq!(a.human().car(), None);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 10);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
    a.advance(2);
    assert_eq!(a.fields().program_counter(), 14);
    a.advance(3);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.entity().script_flags() & ESCRIPTF_JOB_STATE, 0);
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn a_prior_move_finishing_in_an_event_cannot_acknowledge_the_next_move() {
    let mut a = Actors::open_with_setup(
        "event-web-prior",
        "enemy_move 4,run\nsetevent 1,201,-1\nend\nevent 201\ncommandblock 1\n\
         enemy_move 5,run\nentity_stop\nreturn",
        |fixture| {
            fixture.write(
                "missions/mise07/check.bin",
                &script_web(&[(4, [0., 0., 1.]), (5, [1., 0., 1.])], &[]),
            )
        },
    );
    a.advance(4);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert_eq!(a.fields().program_counter(), 9);
    assert_eq!(
        a.entity().script_flags() & ESCRIPTF_JOB_STATE,
        ESCRIPTF_JOB_DONE
    );
    assert_eq!(a.entity().game_init_state().command_state, 0);
    a.advance(1);
    assert_event_order(&a, 9, 2, false);
    assert_eq!(a.position(), [0.25, 0., 1.]);
    a.advance(3);
    assert_event_order(&a, 9, 2, true);
    assert_eq!(a.position(), [1., 0., 1.]);
    resume_after_job(&mut a, 9, 5);
    a.finish();
}

#[test]
fn releasing_an_event_drops_both_running_and_unconsumed_job_state() {
    for ticks in [1, 4] {
        let mut a = Actors::open_with_setup(
            "event-release",
            "setevent 1,201,-1\nend\nevent 201\ncommandblock 1\nenemy_move 4,run\nreturn",
            |fixture| {
                fixture.write(
                    "missions/mise07/check.bin",
                    &script_web(&[(4, [0., 0., 1.])], &[]),
                )
            },
        );
        a.advance(ticks);
        assert_event_order(&a, 8, 1, ticks == 4);
        a.release();
        assert_eq!(a.entity().game_init_state().command_state, 0);
        assert_eq!(
            a.entity().script_flags() & (ESCRIPTF_JOB_RUNNING | ESCRIPTF_JOB_DONE2),
            0
        );
        a.finish();
    }
}

#[test]
fn event_move_without_a_web_node_never_waits_for_an_unissued_job() {
    let mut a = Actors::open_with_setup(
        "event-no-web-node",
        "setevent 1,201,-1\nend\nevent 201\ncommandblock 1\nenemy_move 99,run\n\
         setnoanimhit 1,1\ncommandblock 0\nreturn",
        |fixture| {
            fixture.write(
                "missions/mise07/check.bin",
                &script_web(&[(4, [0., 0., 2.])], &[]),
            )
        },
    );
    a.advance(1);
    assert!(a.human().no_anim_hit());
    assert_eq!(a.entity().game_init_state().action_manager.uid, 0);
    assert_eq!(
        a.entity().script_flags() & ESCRIPTF_JOB_STATE,
        ESCRIPTF_JOB_DONE
    );
    a.advance(1);
    assert!(a.fields().gosub_stack.is_empty());
    a.finish();
}

#[test]
fn entity_commands_start_the_following_wait_with_one_delta_and_base_commands_reset_it() {
    for command in [
        "entity_stop",
        "entity_actionsclear",
        "enemy_stopanim",
        "entity_talk 1234",
        "enemy_wait",
        "enemy_look 2",
    ] {
        let mut a = Actors::open(
            "entity-timed-tail",
            &format!("commandblock 0\n{command}\nwait 100\nsetnoanimhit 1,1"),
        );
        a.advance(2);
        assert_eq!(a.fields().program_counter(), 6, "{command}");
        assert_eq!(a.fields().command_time, 50, "{command}");
        a.advance(1);
        assert_eq!(a.fields().program_counter(), 7, "{command}");
        assert_eq!(a.fields().command_time, 0, "{command}");
        assert!(!a.human().no_anim_hit());
        a.advance(1);
        assert!(a.human().no_anim_hit());
        a.finish();
    }
}

#[test]
fn usecar_without_an_approach_reaches_the_failure_label_for_distant_or_taken_seats() {
    for (tag, pos, occupied) in [
        ("usecar-far", [0., 0., 6.], false),
        ("usecar-edge", [0., 0., 3.], false),
        ("usecar-height", [0., 2.5, 2.], false),
        ("usecar-occupied", [0., 0., 2.], true),
    ] {
        let (seat, cleanup) = if occupied {
            (
                "dim_frm 1\nfindframe 0,\"destination\"\nhuman_force_settocar 0,2,1\n",
                "\ncommandblock 1\nactor_setplacement 0,0\ncommandblock 0",
            )
        } else {
            ("", "")
        };
        let mut a = Actors::open(
            tag,
            &format!(
                "findactor 2,\"sedan\"\ndim_flt 1\n{seat}entity_usecar 2,1\ncompareownerwith 2,7,9\n\
                 label 7\nlet flt[0] = 7\ncommandblock 0\nwait 30000\n\
                 label 9\nlet flt[0] = 9\ncommandblock 0{cleanup}"
            ),
        );
        let (car, _) = scene_actors::add_car(&mut a.session, a.scene, pos);
        if occupied {
            // The owner check wins even when the car has not stopped.
            a.world_mut().set_car_speed(car, 0.3).unwrap();
        }
        a.advance(1);
        assert_eq!(a.fields().floats.as_deref().unwrap(), &[9.], "{tag}");
        assert_eq!(a.human().car(), None);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 0);
        assert_eq!(a.position(), [0.; 3]);
        assert_eq!(
            a.world().car(car).unwrap().seat_owner(1),
            occupied.then_some(a.leader)
        );
        if occupied {
            assert_eq!(a.world().human(a.leader).unwrap().car(), Some(car));
            a.advance(1);
            assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
        }
        scene_actors::remove_car(&mut a.session, car);
        a.finish();
    }
}

#[test]
fn usecar_polls_speed_before_distance_and_uses_the_live_frames_when_stopped() {
    let mut a = Actors::open(
        "usecar-speed",
        "findactor 2,\"sedan\"\nentity_usecar 2,1\ncompareownerwith 2,7,9\n\
         label 9\nend\nlabel 7\nsetnoanimhit 1,1\ncommandblock 0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0., 0., 6.]);
    a.world_mut().set_car_speed(car, -0.2).unwrap();
    a.advance(3);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.fields().command_time, 150);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 0);
    assert_eq!(a.position(), [0.; 3]);
    a.place(car, [0., 0., 2.99]);
    a.world_mut().set_car_speed(car, 0.1).unwrap();
    a.advance(1);
    assert_eq!(a.human().car(), Some(car));
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
    a.advance(2);
    assert_eq!(a.fields().program_counter(), 9);
    assert_eq!(a.fields().command_time, 50);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.advance(2);
    assert!(a.human().no_anim_hit());
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn a_seat_claim_during_the_approach_retires_only_the_pending_entry() {
    let mut a = control_actions::with_global(
        "usecar-late-claim",
        "findactor 2,\"sedan\"\nenemy_move_to_car 2,1,run\nentity_usecar 2,1\n\
         compareownerwith 2,7,9\nlabel 7\nend\nlabel 9\nsetnoanimhit 1,1\ncommandblock 0",
        "findactor 1,\"leader\"\nfindactor 2,\"sedan\"\nhuman_force_settocar 1,2,1\n\
         commandblock 0\ncommandblock 1\ndim_frm 1\nfindframe 0,\"yard\"\nactor_setplacement 1,0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0., 0., 6.]);
    let leader = a.leader;
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
    let pos = a.position();
    assert!(pos[2] > 0.);
    control_actions::run_global(&mut a);
    assert_eq!(a.world().human(leader).unwrap().car(), Some(car));
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(leader));
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 7);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.position(), pos);
    assert_eq!(a.human().velocity(), [0.; 3]);
    a.advance(3);
    assert!(a.human().no_anim_hit());
    assert_eq!(a.human().car(), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(leader));
    control_actions::run_global(&mut a);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn a_blocked_usecar_rechecks_the_radius_without_replacing_its_order() {
    let mut a = Actors::open(
        "usecar-moved-frame",
        "findactor 2,\"sedan\"\nentity_usecar 2,1\ncompareownerwith 2,7,9\n\
         label 7\nend\nlabel 9\nsetnoanimhit 1,1\ncommandblock 0",
    );
    a.session.collision = wall_at_five();
    a.place(a.agent, [0., 0., 4.]);
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0., 0., 6.]);
    a.advance(4);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    assert_eq!(a.human().car(), None);
    a.place(car, [0., 0., 7.]);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 6);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.advance(3);
    assert!(a.human().no_anim_hit());
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    scene_actors::remove_car(&mut a.session, car);
    a.session.collision = Default::default();
    a.finish();
}

#[test]
fn usecar_distinguishes_an_empty_or_non_car_slot_from_an_exit_request() {
    for slot in [0, 2] {
        let mut a = Actors::open(
            "usecar-slot",
            &format!("enemy_usecar {slot},1\nsetnoanimhit 1,1\ncommandblock 0"),
        );
        a.advance(3);
        assert_eq!(a.fields().program_counter(), 4);
        assert!(!a.fields().continuation());
        assert_eq!(a.fields().command_time, 150);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 0);
        assert!(!a.human().no_anim_hit());
        a.finish();
    }
    let mut a = Actors::open(
        "usecar-exit",
        "entity_usecar 3,1\nenemy_usecar\nsetnoanimhit 1,1\ncommandblock 0",
    );
    a.advance(1);
    assert!(a.human().no_anim_hit());
    assert_eq!(a.entity().game_init_state().action_manager.uid, 0);
    a.finish();
}
