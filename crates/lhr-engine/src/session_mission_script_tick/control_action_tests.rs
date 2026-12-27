use super::*;
use crate::actor_world::{ACTSTATE_ACTIVE, ACTSTATE_INACTIVE};
use crate::ai_entity_core::{
    ENTITY_STATE_PANIC, ESCRIPTF_HIDDEN, ESCRIPTF_JOB_DONE, ESCRIPTF_JOB_STATE, ESCRIPTF_NEXT,
    ESCRIPTF_NONEXT, ESCRIPTF_STOPPED, ESCRIPTF_TALKING,
};
use crate::ai_manager::{AiFollowGroup, AiFollowState};
use crate::entity_actor::game_init::{AiActionRecord, ENTITY_FACTION_DEFAULT};
use crate::mission_load_session::game_tick::{
    script_actions::borrow_actions, script_vehicle::borrow_vehicles,
};
use crate::original_program::ScriptControl;
use crate::sledovacka::SledovackaStatus;

// GameInitStart first yields to the actor's program. Its next visit can
// interrupt a real active order, with no synthetic replacement for the VM.
pub(super) fn with_global(tag: &str, commands: &str, later: &str) -> Actors {
    Actors::open_with_setup(tag, commands, |fixture| {
        let global = format!(
            "commandblock 0\ncommandblock 1\ndim_act 3\nfindactor 0,\"agent\"\n{later}\ncommandblock 0"
        );
        let owner = format!(
            "commandblock 1\ndim_act 3\nfindactor 0,\"leader\"\nfindactor 1,\"agent\"\n{commands}"
        );
        let mut body = chunk(0xae50, &program_record(b"GameInitStart", global.as_bytes()));
        body.extend(entity_actor_chunks(b"agent", b"orders", owner.as_bytes()));
        body.extend(entity_actor_chunks(b"leader", b"other", b"end"));
        fixture.write_mission("mise07", &four_ds(&[dummy_frame(b"yard")]), &scene2(&body));
    })
}

pub(super) fn run_global(a: &mut Actors) {
    assert!(
        a.state.global_init_frontier.is_none(),
        "{:?}",
        a.state.global_init_frontier
    );
    a.session
        .process_owned_program_in_world(
            0,
            16,
            &mut DispatchBudget::new(64).unwrap(),
            &mut LiveMissionScriptDiagnostic::default(),
            GAME_INIT_PROGRAM_LOCALES,
        )
        .unwrap();
}

fn direct(a: &mut Actors, command: ScriptControl<'_>) -> Result<(), String> {
    let session = &mut a.session;
    borrow_actions!(session).control(
        &mut session.loader.as_mut().unwrap().content.actors.world,
        &mut session.arena,
        &mut borrow_vehicles!(session),
        session.game_inline.act_state_changed_mut(),
        command,
    )
}

fn seat(a: &mut Actors, actor: ActorReferenceId, car: ActorReferenceId, driving: bool) {
    if driving {
        a.world_mut()
            .car_mut(car)
            .unwrap()
            .claim_seat(0, actor)
            .unwrap();
        assert!(a
            .world_mut()
            .human_mut(actor)
            .unwrap()
            .apply_intern_use_car(car, 0, 3));
    } else {
        a.world_mut().car_mut(car).unwrap().release_seat(actor);
        assert!(a
            .world_mut()
            .human_mut(actor)
            .unwrap()
            .apply_intern_from_car(true, true));
    }
}

#[test]
fn self_force_clears_the_live_queues_retains_uid_and_speech_and_publishes_ai_immediately() {
    let mut a = Actors::open(
        "force-self",
        "dim_flt 2\ngetenemyaistate 1,0\nentity_talk 1234\nentity_action_follow 0,1,crouch\n\
         enemy_forcescript 1\ngetenemyaistate 1,1\nsetnoanimhit 1,1\ncommandblock 0",
    );
    let agent = a.agent;
    let target = a.world().state(a.leader).unwrap().frame_id();
    let (human, entity) = a.world_mut().human_and_entity_mut(agent).unwrap();
    human.apply_do_aimed(true);
    human.set_guarding(true);
    human.set_look_frame(target);
    human.runtime.anim_set = 3;
    let mut process = entity.process_state();
    process.process_flags |= ESCRIPTF_HIDDEN;
    entity.store_process_state(&process);
    let ai = entity.game_init_state_mut();
    ai.ai_state = 3;
    ai.ai_substate = 7;
    ai.ai_state_flags = 91;
    ai.ai_state_priority = 0.75;
    ai.ai_state_param = -2.0;
    ai.command_state = 42;
    ai.action_manager.uid = 12;
    ai.action_manager.jobs.push(AiActionRecord::default());
    ai.action_manager.idles.push(AiActionRecord::default());
    ai.action_manager.modifiers.push(AiActionRecord::default());
    a.advance(1);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [3.0, 0.0]);
    assert!(a.fields().gosub_stack.is_empty());
    let ai = a.entity().game_init_state();
    assert_eq!(
        (
            ai.ai_state,
            ai.ai_substate,
            ai.ai_state_flags,
            ai.command_state
        ),
        (0, 0, 0, 0)
    );
    assert_eq!((ai.ai_state_priority, ai.ai_state_param), (0.0, -2.0));
    assert_eq!(ai.action_manager.uid, 13);
    assert!(ai.action_manager.is_empty());
    assert!(ai.script_speech.is_some());
    assert!(a.session.ai_manager.follow.groups().is_empty());
    assert_eq!(
        a.entity().script_flags(),
        ESCRIPTF_HIDDEN | ESCRIPTF_TALKING | ESCRIPTF_STOPPED
    );
    assert_eq!(a.entity().ai_flags(), 0x41);
    assert_eq!(a.human().runtime.anim_set, 0);
    assert_eq!(a.human().look_frame(), None);
    assert!(!a.human().aimed() && !a.human().guarding() && !a.human().crouching());
    assert_eq!(a.human().del_extended_anim_calls(), 1);
    assert!(a.human().no_anim_hit());
    a.finish();
}

#[test]
fn another_actor_can_cancel_a_reload_without_firing_or_moving_ammunition() {
    let mut a = Actors::open_with_setup("force-reload", "", |fixture| {
        let mut body = entity_actor_chunks(
            b"agent",
            b"orders",
            b"commandblock 1\ndim_act 2\nfindactor 0,\"leader\"\nfindactor 1,\"agent\"\n\
              human_addweapon 1,8,0,4\nentity_action_fire 0,10\ncommandblock 0\nwait 2000",
        );
        body.extend(entity_actor_chunks(
            b"leader",
            b"other",
            b"commandblock 0\ncommandblock 1\ndim_act 1\nfindactor 0,\"agent\"\n\
              enemy_forcescript 0\nsetnoanimhit 0,1\ncommandblock 0",
        ));
        fixture.write_mission("mise07", &four_ds(&[dummy_frame(b"yard")]), &scene2(&body));
    });
    a.session.definition_tables = synthetic_firearm(40.0);
    a.advance(1);
    assert!(a.human().reloading());
    assert_eq!(a.entity().game_init_state().fight_target, Some(a.leader));
    a.advance(1);
    let ai = a.entity().game_init_state();
    assert!(a.human().no_anim_hit());
    assert!(ai.action_manager.is_empty() && !ai.weapon_armed);
    assert_eq!(ai.fight_target, None);
    assert_eq!(a.human().fire_target(), None);
    assert!(!a.human().reloading() && !a.human().fire_held() && !a.human().aimed());
    a.advance(4);
    assert_eq!(a.ammo(), (0, 4));
    assert_eq!(a.energy(a.leader), 100.0);
    assert_eq!(a.fields().program_counter(), 7);
    a.finish();
}

#[test]
fn another_program_replacing_the_same_firearm_restarts_the_whole_npc_reload() {
    for (tag, replace) in [
        (
            "npc-replace",
            "human_delweapon 0,8\nhuman_addweapon 0,8,0,3",
        ),
        ("npc-pop", "inventory_pop 0"),
    ] {
        let mut a = with_global(
            tag,
            "human_addweapon 1,8,0,4\nentity_action_fire 0,10\nentity_wait\nentity_stop",
            &format!(
                "dim_flt 1\nhuman_anyweaponinhand 0,0\nhuman_set8slot 0,1\n\
                 findactor 1,\"leader\"\nhuman_addweapon 1,8,0,3\ninventory_push 1\n\
                 commandblock 0\ncommandblock 1\n{replace}"
            ),
        );
        a.session.definition_tables = synthetic_firearm(40.0);
        a.advance(3);
        let job = |a: &Actors| {
            a.entity()
                .game_init_state()
                .action_manager
                .script_job
                .unwrap()
        };
        let loading = job(&a);
        assert_eq!((loading.reload_weapon, loading.cooldown_ms), (Some(8), 50));
        assert!(a.human().reloading());
        // A query, capacity change and another actor's inventory must not
        // disturb this job. The next block replaces its gun between ticks.
        run_global(&mut a);
        assert_eq!(job(&a), loading);
        assert_eq!(a.ammo(), (0, 4));
        let agent = a.agent;
        let human = a.world_mut().human_mut(agent).unwrap();
        human.set_reload_forced(true);
        human.set_loading_shells(true);
        human.set_reload_effects(true);
        run_global(&mut a);
        assert_eq!(job(&a).uid, loading.uid);
        assert_eq!((job(&a).reload_weapon, job(&a).cooldown_ms), (None, 0));
        assert!(!a.human().reloading() && !a.human().reload_forced());
        assert!(!a.human().loading_shells() && !a.human().reload_effects());
        assert_eq!(a.human().inventory().right_hand().item_id(), 8);
        assert_eq!(a.ammo(), (0, 3));
        a.advance(1);
        assert_eq!((job(&a).reload_weapon, job(&a).cooldown_ms), (Some(8), 150));
        a.advance(2);
        assert!(a.human().reloading());
        assert_eq!(a.ammo(), (0, 3));
        a.advance(1);
        assert!(!a.human().reloading());
        assert_eq!(a.ammo(), (2, 1));
        assert_eq!(a.energy(a.leader), 100.0);
        a.advance(1);
        assert_eq!(a.ammo(), (1, 1));
        assert_eq!(a.energy(a.leader), 60.0);
        a.finish();
    }
}

#[test]
fn self_force_changes_the_current_pc_and_busy_reentry_never_pushes_a_second_return() {
    let mut a = Actors::open(
        "force-event",
        "enemy_forcescript 1\nend\nevent enemy_to_script\nend\nevent 60003\n\
         enemy_forcescript 1\nsetnoanimhit 1,1\ncommandblock 0\nreturn",
    );
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 12);
    assert_eq!(a.fields().gosub_stack, [0xc004]);
    assert_eq!(a.fields().event_command_time, 50);
    assert_ne!(a.entity().script_flags() & ESCRIPTF_JOB_DONE, 0);
    assert!(a.human().no_anim_hit());
    a.advance(1);
    assert!(a.fields().gosub_stack.is_empty());
    assert_eq!(a.fields().program_counter(), 4);
    assert_eq!(a.fields().command_time, 100);
    assert_eq!(a.entity().script_flags() & ESCRIPTF_JOB_STATE, 0);
    a.finish();
}

#[test]
fn global_force_interrupts_nonext_follow_reactivates_the_actor_and_defers_next_until_return() {
    let mut a = with_global(
        "force-global-event",
        "entity_action_follow 0,1,nonext\nsetnoanimhit 1,1\nend\nevent enemy_to_script\nreturn",
        "dim_flt 2\ngetenemyaistate 0,0\nenemy_forcescript 0\ngetenemyaistate 0,1",
    );
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 4);
    assert_ne!(a.entity().script_flags() & ESCRIPTF_NONEXT, 0);
    assert_eq!(a.session.ai_manager.follow.groups().len(), 1);
    let agent = a.agent;
    let ai = a
        .world_mut()
        .entity_mut(agent)
        .unwrap()
        .game_init_state_mut();
    ai.ai_state = 3;
    ai.command_state = 1;
    a.world_mut()
        .set_actor_act_state(agent, ACTSTATE_INACTIVE, Some(&mut false))
        .unwrap();
    a.session.game_inline.set_act_state_changed(false);
    run_global(&mut a);
    let global = &a.session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(global.floats.as_deref().unwrap(), [3.0, 0.0]);
    assert_eq!(a.world().actor_act_state_word(agent), Ok(ACTSTATE_ACTIVE));
    assert!(a.session.game_inline.act_state_changed());
    assert_eq!(a.fields().program_counter(), 7);
    assert_eq!(a.fields().gosub_stack, [0xc004]);
    assert_eq!(
        a.entity().script_flags() & (ESCRIPTF_NONEXT | ESCRIPTF_NEXT | ESCRIPTF_JOB_DONE),
        ESCRIPTF_NEXT | ESCRIPTF_JOB_DONE
    );
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.entity().game_init_state().command_state, 0);
    assert!(a.session.ai_manager.follow.groups().is_empty());
    assert_eq!(a.human().velocity(), [0.0; 3]);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 8);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 4);
    assert_eq!(
        a.entity().script_flags() & (ESCRIPTF_NEXT | ESCRIPTF_JOB_STATE),
        ESCRIPTF_NEXT
    );
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.entity().script_flags() & ESCRIPTF_NEXT, 0);
    assert!(a.human().no_anim_hit());
    a.finish();
}

#[test]
fn panic_guard_precedes_follower_drive_release_which_precedes_the_idle_loop_guard() {
    for state in [AiFollowState::Drive, AiFollowState::Stop] {
        let mut a = with_global(
            "force-panic",
            "commandblock 0\nlabel idle\nwait 2000\ngoto IDLE",
            "enemy_forcescript 0\ncommandblock 0\ncommandblock 1\nhuman_returnfrompanic 0,1\nenemy_forcescript 0",
        );
        let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0.0; 3]);
        a.advance(1);
        let (agent, leader) = (a.agent, a.leader);
        seat(&mut a, leader, car, true);
        let vehicle = a.world_mut().car_mut(car).unwrap();
        vehicle.set_test_analog_brake();
        vehicle.set_drive_handbrake_lock(true).unwrap();
        a.session
            .sledovacka
            .push_hunt(car, None, 0, 15000, [0.0; 3], 1.0);
        a.session.ai_manager.follow.stage(
            vec![AiFollowGroup {
                leader: Some(leader),
                followers: vec![agent],
                state,
                ..Default::default()
            }],
            121,
        );
        let ai = a
            .world_mut()
            .entity_mut(agent)
            .unwrap()
            .game_init_state_mut();
        ai.faction = ENTITY_FACTION_DEFAULT;
        ai.ai_state = ENTITY_STATE_PANIC;
        ai.command_state = 13;
        a.world_mut().human_mut(agent).unwrap().runtime.anim_set = 3;
        run_global(&mut a);
        assert!(a.session.sledovacka.has_car(car));
        assert_eq!(a.session.ai_manager.follow.groups()[0].state, state);
        assert!(a.world().car(car).unwrap().script_drive_state().1);
        run_global(&mut a);
        assert!(!a.session.sledovacka.has_car(car));
        assert!(!a.world().car(car).unwrap().script_drive_state().1);
        assert_eq!(
            a.session.ai_manager.follow.groups()[0].state,
            AiFollowState::Ride
        );
        assert_eq!(a.session.ai_manager.follow.check_time(), 121);
        assert_eq!(a.entity().game_init_state().ai_state, ENTITY_STATE_PANIC);
        assert_eq!(a.entity().game_init_state().command_state, 13);
        assert_eq!(a.human().runtime.anim_set, 3);
        assert_eq!(a.fields().program_counter(), 5);
        assert_eq!(a.fields().ai_priority(), 0.5);
        seat(&mut a, leader, car, false);
        scene_actors::remove_car(&mut a.session, car);
        a.finish();
    }
}

#[test]
fn global_remove_ends_a_live_hunt_but_only_its_next_poll_releases_the_wait() {
    let mut a = with_global(
        "remove-global-hunt",
        "findactor 2,\"sedan\"\nentity_car_hunt 2,0\nsetnoanimhit 1,1\nend",
        "findactor 2,\"sedan\"\ncar_invisible 2,1\ncar_remove_driver 2\nhuman_getowner 0,1",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0.0, 0.0, -30.0]);
    a.world_mut().car_mut(car).unwrap().set_test_analog_brake();
    let agent = a.agent;
    seat(&mut a, agent, car, true);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.session.sledovacka.elements()[0].script_owner, Some(agent));
    assert!(a.world().car(car).unwrap().script_drive_state().1);
    run_global(&mut a);
    assert!(a.session.sledovacka.elements().is_empty());
    assert_eq!(
        a.session.indicators.as_ref().unwrap().radar_cars()[0].car,
        car
    );
    let vehicle = a.world().car(car).unwrap();
    let (axis, locked, _, cut_time) = vehicle.script_drive_state();
    assert_eq!((axis, locked, cut_time), (0, false, 1.0));
    assert!(!vehicle.invisible() && vehicle.dynamic_colls_on());
    assert!(vehicle
        .session_handles()
        .dyn_coll_objects
        .iter()
        .all(|obj| obj.in_cell()));
    assert_eq!(vehicle.seat_owner(0), Some(agent));
    assert_eq!(a.human().car(), Some(car));
    let global = &a.session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(global.get_actor_reg(1), Some(car));
    assert_eq!(a.entity().game_init_state().command_state, 1);
    a.advance(1);
    assert_eq!(a.entity().game_init_state().command_state, 0);
    assert_eq!(a.fields().program_counter(), 6);
    assert!(!a.human().no_anim_hit());
    a.advance(1);
    assert!(a.human().no_anim_hit());
    seat(&mut a, agent, car, false);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn actor_controls_skip_wrong_types_and_absent_chases_and_remove_a_dead_driver() {
    let mut a = Actors::open(
        "remove-dead",
        "enemy_forcescript 2\ncar_remove_driver 2\nfindactor 2,\"sedan\"\nenemy_forcescript 2\n\
         car_remove_driver 1\ncar_invisible 2,1\ncar_remove_driver 2\ncommandblock 0\n\
         commandblock 1\ncar_remove_driver 2\nsetnoanimhit 1,1\ncommandblock 0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0.0; 3]);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .set_drive_handbrake_lock(true)
        .unwrap();
    a.advance(1);
    let vehicle = a.world().car(car).unwrap();
    assert!(vehicle.invisible() && vehicle.script_drive_state().1);
    // The test sedan lacks the ramp calibration required by SetBrake.
    // DRIVER_DEAD must not reach it, even for a non-script chase.
    a.session
        .sledovacka
        .push_hunt(car, None, 0, 15000, [0.0; 3], 1.0);
    assert!(a
        .session
        .sledovacka
        .set_action_status(car, SledovackaStatus::DriverDead));
    a.advance(1);
    assert!(a.session.sledovacka.elements().is_empty());
    let vehicle = a.world().car(car).unwrap();
    assert!(!vehicle.invisible() && !vehicle.script_drive_state().1);
    assert!(a.human().no_anim_hit());
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn stale_references_fail_and_a_failed_restore_retains_the_chase_and_reached_writes() {
    let mut a = Actors::open(
        "remove-stale",
        "findactor 2,\"sedan\"\ncar_invisible 2,1\ncommandblock 0\ncar_remove_driver 2",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0.0; 3]);
    a.advance(1);
    let actor = ActorReferenceId::from_existing(a.agent.identity());
    let stale = ActorReferenceId::from_existing(car.identity());
    assert!(direct(
        &mut a,
        ScriptControl::ForceScript {
            actor,
            active: None
        }
    )
    .is_err());
    assert!(direct(&mut a, ScriptControl::RemoveDriver { car: stale }).is_err());
    let vehicle = a.world_mut().car_mut(car).unwrap();
    vehicle.set_test_analog_brake();
    vehicle.set_drive_handbrake_lock(true).unwrap();
    vehicle.set_drive_axis(19).unwrap();
    a.session
        .sledovacka
        .push_hunt(car, None, 0, 15000, [0.0; 3], 1.0);
    a.session.sledovacka.elements_mut()[0].script_owner = Some(a.agent);
    let live = a.world().state(car).unwrap().frame_id().unwrap();
    *a.world_mut().actor_frame_mut(car).unwrap() =
        Some(FrameReferenceId::from_existing(live.identity()));
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].opcode, Some(172));
    assert!(a.state.frontiers[0]
        .reason
        .contains("stale script action frame"));
    let vehicle = a.world().car(car).unwrap();
    assert!(!vehicle.invisible() && !vehicle.script_drive_state().1);
    assert_eq!(vehicle.script_drive_state().0, 19);
    assert!(a.session.sledovacka.has_car(car));
    *a.world_mut().actor_frame_mut(car).unwrap() = Some(live);
    a.release();
    assert!(a.session.sledovacka.elements().is_empty());
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}
