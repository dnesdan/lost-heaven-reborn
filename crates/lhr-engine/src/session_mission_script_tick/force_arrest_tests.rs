use super::*;
use crate::ai_manager::POLICE_SHIFT_START_UNKNOWN_24;
use crate::police_state::forced_arrest::PatrolOrigin;

fn patrol_mission(tag: &str, queries: &[u8], now: i32) -> TestMission {
    let fixture = ScriptTestFixture::new(tag);
    fixture.write(
        "missions/detector_lab/road.bin",
        &MissionLoadSession::patrol_test_roads(),
    );
    let mut m = TestMission::open_in(fixture, queries, None);
    m.session.enable_mise01_mission("MISE01", [0.0; 3], 0.0);
    m.session.game_inline.set_game_time(now);
    m.session.game_inline.set_init_frames(10);
    m.session.police_init.apply_game_init();
    m.session.ai_manager.police.zacatek_smeny();
    m.script_tick();
    assert!(m.session.police_init.active());
    assert!(m
        .session
        .police_init
        .has_record_for_human(m.player.identity()));
    m
}

fn ordinary_chase(tag: &str, queries: &[u8]) -> (TestMission, FrameKey) {
    let mut m = patrol_mission(tag, queries, 10_000);
    assert!(!m
        .session
        .police_init
        .has_force_arrest_flag_for_human(m.player.identity()));
    let car = m.session.dispatch_test_cruiser(m.scene);
    (m, car)
}

#[test]
fn ordinary_ram_publishes_the_occupied_cruiser_to_both_live_detector_queries() {
    let (mut m, frame) = ordinary_chase(
        "patrol-queries",
        b"commandblock 1\npolicemanager_on 123,0\ndim_flt 10\nvlvp 0\npoliceitchforplayer 1\ncommandblock 0\n\
          commandblock 1\nvlvp 2\npoliceitchforplayer 3\ncommandblock 0\n\
          commandblock 1\nvlvp 4\npoliceitchforplayer 5\ncommandblock 0\n\
          commandblock 1\nvlvp 6\npoliceitchforplayer 7\ncommandblock 0\n\
          commandblock 1\nvlvp 8\npoliceitchforplayer 9\ncommandblock 0",
    );
    assert_eq!(m.fields().floats.as_deref().unwrap(), [0.0; 10]);
    m.script_tick();
    assert_eq!(m.fields().floats.as_deref().unwrap()[2..4], [1.0, 1.0]);
    // A real occupant still pursues after losing sight. VLVP alone expires
    // exactly two seconds after the last unobstructed observation.
    let seen = m.session.game_inline.get_game_time();
    m.session.game_inline.set_player_pos([0.0, 0.0, 90.0]);
    m.session.game_inline.set_game_time(seen + 1_998);
    m.script_tick();
    m.script_tick();
    m.session.arena.set_frame_on(frame, 0).unwrap();
    m.script_tick();
    assert_eq!(
        m.fields().floats.as_deref().unwrap(),
        [0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0]
    );
    assert!(m.session.ai_manager.police.patrol_action.is_none());
    assert!(!m.session.police_init.has_any_alerted());
    m.finish();
}

#[test]
fn change_mission_during_a_visible_pursuit_reads_the_timer_before_the_board_tick() {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3795 and
    // game/ai/jp_ai_prislusnici.cpp:1313-1315. An active chase is not
    // itself the zero countdown tested by the transition command.
    let (mut m, _) = ordinary_chase(
        "patrol-transition",
        b"commandblock 1\npolicemanager_on 123,0\ndim_flt 2\ncommandblock 0\n\
          commandblock 1\nvlvp 0\npoliceitchforplayer 1\nchange_mission \"next\",\"\",0\ncommandblock 0",
    );
    let board = &mut m.session.ai_manager.police;
    assert_eq!(
        board.player_caught_time(),
        POLICE_SHIFT_START_UNKNOWN_24 - 1
    );
    board.tick_player_caught_time(POLICE_SHIFT_START_UNKNOWN_24 - 2);
    assert_eq!(board.player_caught_time(), 1);
    m.script_tick();
    assert_eq!(m.session.ai_manager.police.player_caught_time(), 0);
    assert_eq!(m.fields().floats.as_deref().unwrap(), [1.0, 1.0]);
    assert!(m.session.game_inline.mission_passed());
    assert_eq!(m.session.pending_mission_change().unwrap().target(), "next");
    m.finish();
}

#[test]
fn change_mission_waits_on_the_same_instruction_for_a_caught_player_only() {
    use crate::police_pursuit::{PolicePursuitInput, ARREST_FILL_DURATION_MS};
    for busted in [false, true] {
        let mut m = TestMission::open(
            "patrol-caught",
            b"commandblock 1\nchange_mission \"next\",\"\",0\ndetector_setsignal -1,1\ncommandblock 0",
        );
        m.session.ai_manager.police.zacatek_smeny();
        if busted {
            let police = &mut m.session.gameplay_tick.police;
            assert!(police.request_script_arrest([0.0; 3]));
            assert!(
                police
                    .tick(PolicePursuitInput {
                        enabled: true,
                        dt_ms: ARREST_FILL_DURATION_MS,
                        nearest_officer_dist_m: Some(2.0),
                        ..Default::default()
                    })
                    .busted
            );
        } else {
            m.session
                .ai_manager
                .police
                .tick_player_caught_time(POLICE_SHIFT_START_UNKNOWN_24 - 1);
            assert!(!m.session.police_init.active());
            m.session.tick_script_police(1);
            assert_eq!(m.session.ai_manager.police.player_caught_time(), 0);
        }
        for _ in 0..2 {
            m.script_tick();
            assert_eq!(
                m.session.ai_manager.police.player_caught_time() == 0,
                !busted
            );
            assert_eq!(m.fields().program_counter(), 1);
            assert!(!m.world().detector(m.detector).unwrap().signal);
            assert!(!m.session.game_inline.mission_passed());
            assert!(m.session.pending_mission_change().is_none());
        }
        // Without a player the same latch cannot hold the command.
        m.session.game_inline.set_player(None);
        m.script_tick();
        assert!(m.session.game_inline.mission_passed());
        assert_eq!(m.session.pending_mission_change().unwrap().target(), "next");
        m.finish();
    }
}

#[test]
fn force_arrest_global_and_actor_commands_share_the_registered_player_and_entity() {
    use crate::police_state::{SHVF_FORCE_ARREST, SHVF_SIGNAL_MARK};

    let fixture = ScriptTestFixture::new("force-arrest-global");
    let mut body = chunk(
        0xae50,
        &program_record(
            b"GameInitStart",
            b"commandblock 1\ndim_act 1\ngetactiveplayer 0\npolicemanager_on 980000,0\n\
              policemanager_forcearrest 0,-256,65536\ncommandblock 0",
        ),
    );
    body.extend(entity_actor_chunks(
        b"guard",
        b"guard_prog",
        b"commandblock 1\nact_setstate -1,inactive\ncommandblock 0",
    ));
    body.extend(detector_actor_chunk(
        b"device",
        b"actions",
        b"commandblock 1\ndim_act 2\ndim_flt 8\ngetactiveplayer 0\nfindactor 1,\"guard\"\n\
          let flt[0] = 7\nlet flt[1] = 7\nlet flt[2] = 7\nlet flt[3] = 7\nlet flt[4] = 7\n\
          get_pm_state 0,0,16384\nget_pm_state 0,1,14\nget_pm_humanstate 0,2\n\
          vlvp 3\npoliceitchforplayer 4\npolicemanager_forcearrest 1,1,1\ncommandblock 0\n\
          commandblock 1\npolicemanager_forcearrest 0,0,1\n\
          get_pm_state 0,5,16384\nget_pm_state 0,6,14\n\
          policemanager_add \"guard\"\npolicemanager_forcearrest 1,1\n\
          let flt[7] = 7\nget_pm_state 1,7,16384\ncommandblock 0",
    ));
    fixture.write_mission(
        "mise01",
        &four_ds(&[dummy_frame(b"device")]),
        &scene2(&body),
    );
    let (mut session, scene) = open_test_mission(&fixture, "mise01");
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, [0.0; 3], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));
    session.game_inline.set_init_frames(10);
    session.police_init.apply_game_init();
    let mut scripts = MissionScriptTickState::new();
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(scripts.global_init_frontier, None);
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    let police = session.police_init();
    assert_eq!(police.record_count(), 1);
    assert_eq!(
        police.human_status_for_human(player.identity()),
        SHVF_FORCE_ARREST
    );
    assert!(police.human_record_alerted(player.identity()));
    assert!(!police.has_pending_state_for_human(player.identity()));
    // GET_PM_STATE takes a bit index clamped to 0..=12 at decode time,
    // so only the live record can verify bit 14. Both large arguments
    // must read bit 12 instead, before and after clearing the force flag.
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:934-950,5714-5727.
    session
        .police_init
        .pursuit_record_mut_for_test(player.identity())
        .flags |= SHVF_SIGNAL_MARK;
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    let world = &session.loader().unwrap().content.actors.world;
    let detector = world
        .owned_actor_references()
        .find_map(|id| world.detector(id).ok())
        .unwrap();
    let fields = &detector.program().unwrap().runtime().unwrap().fields;
    assert_eq!(
        fields.floats.as_deref().unwrap(),
        &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
    );
    let guard = fields.actors.as_ref().unwrap()[1]
        .reference()
        .unwrap()
        .unwrap();
    let police = session.police_init();
    assert_eq!(police.record_count(), 2);
    assert!(police.human_record_alerted(player.identity()));
    assert_eq!(
        police.human_status_for_human(player.identity()),
        SHVF_SIGNAL_MARK
    );
    assert!(!police.has_pending_state_for_human(player.identity()));
    assert!(!police.human_record_alerted(guard.identity()));
    assert_eq!(
        police.human_status_for_human(guard.identity()),
        SHVF_FORCE_ARREST
    );
    release_mission_script_tick_state(&mut session, &mut scripts);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn force_arrest_guards_register_type_manager_state_and_repeated_activation() {
    let mut m = TestMission::open(
        "force-arrest-guards",
        b"commandblock 1\ndim_act 3\ndim_flt 2\ngetactiveplayer 0\nfindactor 1,\"device\"\n\
          policemanager_forcearrest 0,1,1\npolicemanager_on 123,0\n\
          policemanager_forcearrest -1,1,1\npolicemanager_forcearrest 1,1,1\n\
          policemanager_forcearrest 2,1,1\npolicemanager_forcearrest 3,1,1\n\
          get_pm_state 0,0,16384\ncommandblock 0\ncommandblock 1\n\
          policemanager_on 456,1\npolicemanager_forcearrest 0,1,1\n\
          get_pm_state 0,1,16384\ncommandblock 0",
    );
    m.script_tick();
    let id = m.player.identity();
    assert_eq!(m.session.police_init.record_count(), 1);
    assert!(!m.session.police_init.has_any_alerted());
    assert!(!m.session.police_init.has_force_arrest_flag_for_human(id));
    assert!(m.session.police_init.del_person(id).is_some());
    m.script_tick();
    assert_eq!(m.session.police_init.arrest_text(), 123);
    assert_eq!(m.session.police_init.record_count(), 0);
    assert_eq!(m.fields().floats.as_deref().unwrap(), &[0.0, 0.0]);
    m.finish();
}

#[test]
fn force_arrest_activation_finds_an_incoming_driver_before_player_selection() {
    let mut m = TestMission::open(
        "force-arrest-incoming",
        b"commandblock 1\npolicemanager_on 123,0\ncommandblock 0\n\
          commandblock 1\ndim_act 1\ngetactiveplayer 0\npolicemanager_forcearrest 0,1,1\n\
          commandblock 0",
    );
    let (car, _) = spawn_dummy_actor(
        &mut m.session,
        m.scene,
        crate::human_actor::ACTOR_CAR,
        [0.0; 3],
        [0.0, 0.0, 1.0],
    );
    let player = m.player;
    m.session.game_inline.set_player(None);
    m.world_mut().players = [Some(car), Some(player)];
    m.world_mut().human_mut(player).unwrap().set_car(Some(car));
    m.script_tick();
    assert_eq!(m.session.police_init.record_count(), 1);
    assert_eq!(
        m.session.police_init.car_for_human(player.identity()),
        Some(car.identity())
    );
    assert!(!m.session.police_init.has_record_for_human(car.identity()));
    m.session.game_inline.set_player(Some(player));
    m.script_tick();
    assert!(m
        .session
        .police_init
        .has_force_arrest_flag_for_human(player.identity()));
    m.world_mut().human_mut(player).unwrap().set_car(None);
    m.world_mut().players = [None, None];
    m.finish();
}

#[test]
fn force_arrest_from_gameplay_dispatches_after_startup_without_inventing_sight() {
    use crate::police_pursuit::PoliceTier;

    let mut m = TestMission::open(
        "force-arrest-gameplay",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\npolicemanager_on 123,0\n\
          policemanager_forcearrest 0,1,1\ncommandblock 0\ndetector_waitforuse 2003,1",
    );
    m.session.police_init.apply_game_init();
    // At 16 ms/frame, the first 20 eligible frames (10 through 29)
    // accumulate 320 ms. Frame 30 crosses the 330 ms records period.
    for _ in 1..=29 {
        m.tick(false);
    }
    assert!(m
        .session
        .police_init
        .human_record_alerted(m.player.identity()));
    assert_eq!(m.session.police_init.records_timer().time_ms(), 320);
    assert_eq!(
        m.session.gameplay_tick.police_tier(),
        PoliceTier::Clear.as_u8()
    );
    m.tick(false);
    assert_eq!(
        m.session.gameplay_tick.police_tier(),
        PoliceTier::Arrest.as_u8()
    );
    assert_eq!(m.session.police_init.records_timer().time_ms(), 6);
    let action = m.session.ai_manager.police.patrol_action.as_ref().unwrap();
    assert!(!action.pursuing(m.player));
    assert!(!action.recently_seen(m.player, m.session.game_inline.get_game_time() as u32));
    m.finish();
}

#[test]
fn force_arrest_stale_actor_retains_the_failing_instruction_and_prior_effects() {
    let mut m = TestMission::open(
        "force-arrest-stale",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\npolicemanager_forcearrest 0,1,1\n\
          detector_setsignal -1,1",
    );
    let stale = ActorReferenceId::from_existing(u32::MAX);
    m.session.game_inline.set_player(Some(stale));
    m.session.police_init.apply_set_active(true, 0, false);
    assert!(m.session.police_init.add_person(stale.identity(), None));
    let mut scripts = MissionScriptTickState::new();
    let report = tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 1).unwrap();
    assert_eq!(report.total_isolated_actors, 1);
    let frontier = &scripts.frontiers[0];
    assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(frontier.program_counter, 3);
    assert_eq!(frontier.opcode, Some(139));
    assert!(!m.world().detector(m.detector).unwrap().signal);
    assert!(!m.session.police_init.has_any_alerted());
    m.session.game_inline.set_player(Some(m.player));
    m.session.gameplay_tick.mission_scripts = scripts;
    m.finish();
}

#[test]
fn forced_patrol_retains_only_the_members_last_sighting_across_clock_wrap() {
    let mut m = patrol_mission(
        "force-arrest-observed",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\npolicemanager_on 123,0\n\
          policemanager_forcearrest 0,1,1\ndim_flt 6\ncommandblock 0\n\
          commandblock 1\nvlvp 0\npoliceitchforplayer 1\ncommandblock 0\n\
          commandblock 1\nvlvp 2\npoliceitchforplayer 3\ncommandblock 0\n\
          commandblock 1\nvlvp 4\npoliceitchforplayer 5\ncommandblock 0",
        -1_999,
    );
    let (other, _) = spawn_dummy_actor(
        &mut m.session,
        m.scene,
        ACTOR_ENTITY,
        [4.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    m.session.tick_script_police(330);
    let frame = m.session.assign_requested_cruiser(m.scene);
    let action = m.session.ai_manager.police.patrol_action.as_ref().unwrap();
    assert_eq!(action.origin, PatrolOrigin::ForceArrest);
    assert!(!action.recently_seen(other, 1));
    assert!(!action.pursuing(other));
    // The cruiser saw the player at -1998. On the first query the
    // unsigned elapsed time is 1999 ms, then 2000 ms on the next.
    assert_eq!(m.session.game_inline.get_game_time(), -1_998);
    m.session.game_inline.set_player_pos([0.0, 0.0, 90.0]);
    m.session.game_inline.set_game_time(0);
    m.script_tick();
    m.script_tick();
    m.session.arena.set_frame_on(frame, 0).unwrap();
    m.script_tick();
    assert_eq!(
        m.fields().floats.as_deref().unwrap(),
        &[1.0, 1.0, 0.0, 1.0, 0.0, 0.0]
    );
    m.finish();
}
