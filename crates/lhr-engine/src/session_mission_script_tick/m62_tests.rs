// Live gameplay integration tests for M62-D:
// - All 20 `SetpieceOpKind` variants wired into live gameplay
// - `SetNpcKillEvent` wildcard NPC death event listeners
// - `RemoteRegisterWrite` + synchronous `set_remote_register` / `get_remote_*`
// - All 11 M62-A `RuntimeLookupWorld` queries on `MissionLookupWorld`
// - 20 / 20 Story Chapters native `scene2.bin` VM ownership (63/63 scenes) +
//   retail intermezzo progression chain (`intermezzo02`, `intermezzo03`,
//   `intermezzo04`, `fmv intermezzo05`) + `mise14-parnik` native VM default
// - Zero-leak teardown verified across all 44 `MissionOwnedCounts` fields.

use super::*;
use crate::actor_world::ActorProgramKind;
use crate::airplane_actor::{AIRPLANE_ACTOR_TYPE, AIRPLANE_INDF_REFULLING, AIRPLANE_STATE_FLYING};
use crate::campaign_missions::{
    is_dedicated_campaign_mission, is_story_intermezzo, next_campaign_scene, script_owns_chapter,
    CAMPAIGN_CHAPTERS, STORY_INTERMEZZO_LINKS,
};
use crate::human_actor::{
    ACTOR_CAR, HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_ENERGY_LEG_R, HUMAN_PROPERTY_SPEED,
};
use crate::pumper_actor::PUMPER_STATE_PANIC;

const M62_ACTOR_RAILWAY: u32 = 8;
const M62_ACTOR_BRIDGE: u32 = 20;
const M62_ACTOR_AIRPLANE: u32 = AIRPLANE_ACTOR_TYPE as u32;
const M62_ACTOR_PUMPER: u32 = 25;
const M62_ACTOR_WAGON: u32 = 30;

fn m62_prepare_human(m: &mut TestMission, actor: ActorReferenceId) {
    m.world_mut()
        .state_mut_inner(actor)
        .unwrap()
        .set_alive(true);
    let human = m.world_mut().human_mut(actor).unwrap();
    human.set_alive(true);
    human.set_wingman(-1, 0);
    human.runtime.car_action_time = -1;
    human
        .properties
        .set_component_bits(HUMAN_PROPERTY_SPEED, 1.0f32.to_bits());
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_SPEED, 1.0f32.to_bits());
    for prop in HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R {
        human
            .properties
            .set_component_bits(prop, 100.0f32.to_bits());
        human
            .current_properties
            .set_component_bits(prop, 100.0f32.to_bits());
    }
}

fn m62_spawn_named(
    m: &mut TestMission,
    actor_type: u32,
    name: &[u8],
    pos: [f32; 3],
    dir: [f32; 3],
) -> (ActorReferenceId, FrameKey) {
    let (actor, frame) = spawn_dummy_actor(&mut m.session, m.scene, actor_type, pos, dir);
    m.session.arena.set_frame_name(frame, Some(name)).unwrap();
    let primary = m
        .session
        .arena
        .scene_primary_sector(m.scene)
        .unwrap()
        .frame();
    m.session.arena.link_frame(frame, Some(primary), 0).unwrap();
    m.session.arena.update_frame(frame).unwrap();
    if matches!(actor_type, ACTOR_ENTITY | ACTOR_PLAYER) {
        m62_prepare_human(m, actor);
    } else {
        m.world_mut()
            .state_mut_inner(actor)
            .unwrap()
            .set_alive(true);
    }
    (actor, frame)
}

fn m62_attach_entity_program(m: &mut TestMission, actor: ActorReferenceId, source: &[u8]) {
    let (world, memory) = m
        .session
        .loader
        .as_mut()
        .unwrap()
        .content
        .script_actor_owners();
    world
        .with_program_dispatch_lease(actor, ActorProgramKind::Entity, |_, program| {
            program.set_owner(Some(actor)).unwrap();
            program
                .set_source_code(Some(source), memory.unwrap())
                .unwrap();
        })
        .unwrap();
    world
        .set_actor_act_state(actor, ACTSTATE_ACTIVE, None)
        .unwrap();
    m.session.actor_lists.active_actors.push(actor);
}

fn m62_spawn_child_frame(
    m: &mut TestMission,
    parent: FrameKey,
    name: &[u8],
    local_pos: [f32; 3],
) -> FrameKey {
    let child = m.session.arena.create_dummy_frame().unwrap();
    m.session.arena.set_frame_name(child, Some(name)).unwrap();
    m.session.arena.link_frame(child, Some(parent), 0).unwrap();
    m.session
        .arena
        .set_frame_position(child, local_pos)
        .unwrap();
    m.session.arena.update_frame(child).unwrap();
    m.session.arena.scene_add_frame(m.scene, child).unwrap();
    m.session.arena.release(child).unwrap();
    child
}

#[test]
fn m62d_airplane_start_flight_damage_hud_and_destroyed_query() {
    let source = concat!(
        "commandblock 1\n",
        "dim_act 1\n",
        "dim_flt 3\n",
        "findactor 0, \"morello_plane\"\n",
        "airplane_start 0, 2, 180.0\n",
        "airplane_start2 0\n",
        "airplaneshowdamage 0, 1\n",
        "airplane_isdestroyed 0, 0\n",
        "commandblock 0\n",
        "wait 100\n",
        "commandblock 1\n",
        "airplane_isdestroyed 0, 1\n",
        "airplaneshowdamage 0, 0\n",
        "commandblock 0\n",
        "end\n",
    );
    let mut m = TestMission::open("m62d-airplane", source.as_bytes());
    m.session.set_permissive_original_data(true);
    m.world_mut().set_permissive_original_data(true);
    let (plane, plane_frame) = m62_spawn_named(
        &mut m,
        M62_ACTOR_AIRPLANE,
        b"morello_plane",
        [0.0, 20.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let prop_frame = m62_spawn_child_frame(&mut m, plane_frame, b"vrtule_01", [0.0, 0.0, 3.0]);

    m.tick(false);
    let plane_st = m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .airplanes
        .get(&plane.identity())
        .expect("airplane state created");
    assert_eq!(plane_st.state, AIRPLANE_STATE_FLYING);
    assert!(plane_st.show_damage);
    assert!(!plane_st.destroyed);
    assert!(m
        .session
        .indicators()
        .unwrap()
        .is_shown(AIRPLANE_INDF_REFULLING));
    assert_eq!(m.fields().floats.as_deref().unwrap()[0], 0.0);

    // Advance flight a few ticks -> airplane moves along +Z and propeller spins.
    for _ in 0..4 {
        m.tick(false);
    }
    let pos_after = m.session.arena.frame_world_position(plane_frame).unwrap();
    assert!(
        pos_after[2] > 0.5,
        "flying airplane must advance forward, got {pos_after:?}"
    );
    let prop_angle = m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .airplanes
        .get(&plane.identity())
        .unwrap()
        .propeller_angle_rad;
    assert!(prop_angle > 0.0, "propeller must spin while flying");
    assert!(m.session.arena.frame(prop_frame).is_ok());

    // Destroy both engines -> tick marks airplane destroyed and script reads 1.0.
    {
        let st = m
            .session
            .gameplay_tick
            .mission_scripts
            .m62
            .airplanes
            .get_mut(&plane.identity())
            .unwrap();
        st.engine_energy_left = 0.0;
        st.engine_energy_right = 0.0;
    }
    for _ in 0..8 {
        m.tick(false);
    }
    assert_eq!(m.fields().floats.as_deref().unwrap()[1], 1.0);
    assert!(!m
        .session
        .indicators()
        .unwrap()
        .is_shown(AIRPLANE_INDF_REFULLING));

    m.finish();
}

#[test]
fn m62d_wagon_setevent_and_getlastnode_fire_on_node_reach() {
    let source = concat!(
        "commandblock 1\n",
        "dim_act 1\n",
        "dim_flt 2\n",
        "findactor 0, \"cisterna\"\n",
        "wagon_setevent 0, 77\n",
        "wagon_getlastnode 0, 0\n",
        "commandblock 0\n",
        "wait 500\n",
        "end\n",
        "event 77\n",
        "commandblock 1\n",
        "wagon_getlastnode 0, 1\n",
        "commandblock 0\n",
        "end\n",
    );
    let fixture = ScriptTestFixture::new("m62d-wagon");
    fixture.write(
        "missions/detector_lab/check.bin",
        &action_tests::script_web(&[(14, [12.0, 0.0, 24.0])], &[]),
    );
    let mut m = TestMission::open_in(fixture, source.as_bytes(), None);
    m.session.set_permissive_original_data(true);
    m.world_mut().set_permissive_original_data(true);
    let (wagon, wagon_frame) = m62_spawn_named(
        &mut m,
        M62_ACTOR_WAGON,
        b"cisterna",
        [100.0, 0.0, 100.0],
        [0.0, 0.0, 1.0],
    );

    // First tick registers WAGON_SETEVENT while wagon is far from node 14 -> last_node == -1.
    m.tick(false);
    assert_eq!(m.fields().floats.as_deref().unwrap()[0], -1.0);
    let w = m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .wagons
        .get(&wagon.identity())
        .expect("wagon tracked");
    assert_eq!(w.event_id, 77);
    assert!(!w.event_fired);

    // Move wagon onto web node 14 -> tick 2 detects node 14 and fires event 77;
    // ticks 3-4 step past the `event 77` header and run its handler block.
    m.session
        .arena
        .set_frame_position(wagon_frame, [12.0, 0.0, 24.0])
        .unwrap();
    m.session.arena.update_frame(wagon_frame).unwrap();
    m.tick(false);
    m.tick(false);
    m.tick(false);
    assert!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .wagons
            .get(&wagon.identity())
            .unwrap()
            .event_fired
    );
    assert_eq!(m.fields().floats.as_deref().unwrap()[1], 14.0);

    m.finish();
}

#[test]
fn m62d_entity_use_and_exit_railway_board_and_restore_cleanly() {
    let mut m = TestMission::open("m62d-railway", b"end\n");
    let (tram, tram_frame) = m62_spawn_named(
        &mut m,
        M62_ACTOR_RAILWAY,
        b"tram_01",
        [5.0, 0.0, 5.0],
        [0.0, 0.0, 1.0],
    );
    let (npc, npc_frame) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"commuter",
        [6.0, 0.0, 5.0],
        [0.0, 0.0, 1.0],
    );
    m62_attach_entity_program(
        &mut m,
        npc,
        b"enemy_use_railway 25.0\nwait 40\nenemy_exit_railway\nend\n",
    );

    m.tick(false);
    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .railway_riders
        .contains_key(&npc.identity()));
    assert_eq!(m.world().human(npc).unwrap().car(), Some(tram));
    assert_eq!(
        m.session.arena.links(npc_frame).unwrap().parent,
        Some(tram_frame)
    );

    // Wait past 40 ms so entity disembarks cleanly.
    for _ in 0..4 {
        m.tick(false);
    }
    assert!(!m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .railway_riders
        .contains_key(&npc.identity()));
    assert_eq!(m.world().human(npc).unwrap().car(), None);
    assert_ne!(
        m.session.arena.links(npc_frame).unwrap().parent,
        Some(tram_frame)
    );

    m.finish();
}

#[test]
fn m62d_entity_box_goto_take_put_human_havebox_and_car_box_count() {
    let source = concat!(
        "commandblock 1\n",
        "dim_act 2\n",
        "dim_flt 5\n",
        "findactor 0, \"loader_npc\"\n",
        "findactor 1, \"cargo_truck\"\n",
        "commandblock 0\n",
        "wait 10\n",
        "commandblock 1\n",
        "human_havebox 0, 0\n",
        "human_havebox 0, 1, 2\n",
        "commandblock 0\n",
        "wait 80\n",
        "commandblock 1\n",
        "human_havebox 0, 3\n",
        "poczkurvenychbedencar 1, 4, 3\n",
        "commandblock 0\n",
        "end\n",
    );
    let mut m = TestMission::open("m62d-boxes", source.as_bytes());
    let (truck, _truck_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"cargo_truck",
        [4.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    let (npc, _npc_frame) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"loader_npc",
        [2.0, 0.0, 4.0],
        [1.0, 0.0, 0.0],
    );

    m62_attach_entity_program(
        &mut m,
        npc,
        b"commandblock 1\nenemy_box_goto 3\nenemy_box_take 3\ncommandblock 0\nwait 50\ncommandblock 1\nenemy_box_put\ncommandblock 0\nend\n",
    );

    // Tick 1: NPC runs enemy_box_goto + enemy_box_take (carrying group 3).
    m.tick(false);
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .entity_carried_boxes
            .get(&npc.identity()),
        Some(&Some(3))
    );

    // Tick 2-3: Detector reads HUMAN_HAVEBOX while NPC carries crate 3.
    m.tick(false);
    m.tick(false);
    let flts = m.fields().floats.as_deref().unwrap();
    assert_eq!(flts[0], 1.0, "2-arg HUMAN_HAVEBOX must report carrying");
    assert_eq!(flts[1], 3.0, "3-arg HUMAN_HAVEBOX must report group id 3");

    // Subsequent ticks: NPC runs ENEMY_BOX_PUT into cargo_truck -> detector reads 0 carried and 1 crate on truck!
    for _ in 0..8 {
        m.tick(false);
    }
    let flts = m.fields().floats.as_deref().unwrap();
    assert_eq!(flts[3], 0.0, "after ENEMY_BOX_PUT human must carry no box");
    assert_eq!(
        flts[4], 1.0,
        "POCZKURVENYCHBEDENCAR must report 1 crate loaded on truck"
    );
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .car_box_counts
            .get(&(truck.identity(), 3)),
        Some(&1)
    );

    m.finish();
}

#[test]
fn m62d_car_door_open_spec_coll_model_to_car_and_human_enter_truck() {
    let source = concat!(
        "commandblock 1\n",
        "dim_act 2\n",
        "dim_frm 1\n",
        "findactor 0, \"truck_01\"\n",
        "findactor 1, \"sam_npc\"\n",
        "findframe 0, \"cargo_prop\"\n",
        "car_setdooropen 0, 1, 100.0\n",
        "car_setspeccoll 0, 1\n",
        "setmodeltocar 0\n",
        "human_entertotruck 1, 0, 1\n",
        "commandblock 0\n",
        "wait 40\n",
        "commandblock 1\n",
        "human_entertotruck 1, 0, 0\n",
        "commandblock 0\n",
        "end\n",
    );
    let mut m = TestMission::open("m62d-car-truck", source.as_bytes());
    let (truck, truck_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"truck_01",
        [10.0, 0.0, 10.0],
        [0.0, 0.0, 1.0],
    );
    {
        let (state, services) = m.world_mut().car_and_services_mut(truck).unwrap();
        state.set_test_seats(services, &[[-0.8, 0.5, 0.0], [0.8, 0.5, 0.0]]);
    }
    let door_frame = m62_spawn_child_frame(&mut m, truck_frame, b"DOOR1_R", [0.8, 0.5, 0.0]);
    let orig_door_rot = m.session.arena.graph.frame_rotation(door_frame).unwrap();
    let (sam, sam_frame) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"sam_npc",
        [11.0, 0.0, 10.0],
        [0.0, 0.0, 1.0],
    );
    let primary = m
        .session
        .arena
        .scene_primary_sector(m.scene)
        .unwrap()
        .frame();
    let prop_frame = m62_spawn_child_frame(&mut m, primary, b"cargo_prop", [10.0, 1.0, 9.5]);

    m.tick(false);
    let m62 = &m.session.gameplay_tick.mission_scripts.m62;
    assert_eq!(m62.car_door_open.get(&(truck.identity(), 1)), Some(&1.0));
    assert_eq!(m62.car_spec_colls.get(&truck.identity()), Some(&true));
    assert!(m.world().car(truck).unwrap().special_dynamic_colls());
    let door_reqs = m.world().car(truck).unwrap().door_open_requests();
    assert_eq!(door_reqs.len(), 1);
    assert_eq!(door_reqs[0].door, 1);
    assert!(
        door_reqs[0].unknown,
        "CAR_SETDOOROPEN must pass script flag = true"
    );
    assert_ne!(
        m.session.arena.graph.frame_rotation(door_frame).unwrap(),
        orig_door_rot,
        "door frame must rotate when CAR_SETDOOROPEN opens it"
    );
    assert_eq!(
        m.session.arena.links(prop_frame).unwrap().parent,
        Some(truck_frame),
        "SETMODELTOCAR must bind prop frame to nearest car"
    );
    assert!(m62.truck_riders.contains_key(&sam.identity()));
    assert_eq!(
        m.session.arena.links(sam_frame).unwrap().parent,
        Some(truck_frame)
    );
    assert_eq!(m.world().human(sam).unwrap().car(), Some(truck));

    // Wait past 40 ms -> human dismounts from truck cargo bed.
    for _ in 0..4 {
        m.tick(false);
    }
    assert!(!m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .truck_riders
        .contains_key(&sam.identity()));
    assert_eq!(m.world().human(sam).unwrap().car(), None);

    {
        let (state, services) = m.world_mut().car_and_services_mut(truck).unwrap();
        state.set_test_seats(services, &[]);
    }
    m.finish();
}

#[test]
fn m62d_camera_swing_player_wfall_event_and_bridge_shutdown() {
    let source = concat!(
        "commandblock 1\n",
        "dim_act 2\n",
        "dim_frm 1\n",
        "dim_flt 2\n",
        "findactor 0, \"drawbridge\"\n",
        "findactor 1, \"device\"\n",
        "findframe 0, \"device\"\n",
        "camera_setswing 1, 50.0, 0\n",
        "setplayerwfallevent 1, 55\n",
        "bridge_shutdown 0, 1\n",
        "commandblock 0\n",
        "wait 200\n",
        "commandblock 1\n",
        "camera_setswing 0, 0.0, 0\n",
        "commandblock 0\n",
        "end\n",
        "event 55\n",
        "commandblock 1\n",
        "let flt[0] = 1\n",
        "commandblock 0\n",
        "end\n",
    );
    let mut m = TestMission::open("m62d-swing-bridge", source.as_bytes());
    let (bridge, _bridge_frame) = m62_spawn_named(
        &mut m,
        M62_ACTOR_BRIDGE,
        b"drawbridge",
        [30.0, 0.0, 30.0],
        [0.0, 0.0, 1.0],
    );

    m.tick(false);
    let swing = m.session.gameplay_tick.mission_scripts.m62.camera_swing;
    assert!(swing.enabled);
    assert!((swing.amplitude - 0.5).abs() < 1e-4);
    assert!(swing.phase_rad > 0.0, "camera swing phase must advance");
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .shutdown_bridges
            .get(&bridge.identity()),
        Some(&true)
    );
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .player_wfall_event,
        Some((m.detector, 55))
    );

    // Simulate player falling below water plane -> fires SETPLAYERWFALLEVENT (55) cleanly!
    m.session.gameplay_tick.detected_water_plane_y = Some(5.0);
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 0.0, 0.0])
        .unwrap();
    m.session.arena.update_frame(m.player_frame).unwrap();
    m.tick(false);
    m.tick(false);
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .player_wfall_fired_count,
        1
    );
    assert_eq!(m.fields().floats.as_deref().unwrap()[0], 1.0);

    m.finish();
}

#[test]
fn m62d_actor_duplicate_delete_npc_kill_event_and_m7_stop_police() {
    let source = concat!(
        "commandblock 1\n",
        "dim_act 4\n",
        "dim_flt 2\n",
        "findactor 0, \"target_car\"\n",
        "findactor 1, \"device\"\n",
        "actor_duplicate 0, 2, 0\n",
        "actor_delete 2\n",
        "setnpckillevent 1, 88, \"guard_*\"\n",
        "m7_zastavzkurvenepolise\n",
        "commandblock 0\n",
        "wait 500\n",
        "end\n",
        "event 88\n",
        "commandblock 1\n",
        "let flt[0] = 42\n",
        "commandblock 0\n",
        "end\n",
    );
    let mut m = TestMission::open("m62d-dup-del-kill", source.as_bytes());
    let (car, _car_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"target_car",
        [10.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let (car_dup, car_dup_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"target_carD",
        [15.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let (guard, _guard_frame) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"guard_south",
        [4.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );

    m.tick(false);
    // ACTOR_DUPLICATE resolved target_carD, then ACTOR_DELETE hid & deactivated it.
    assert_eq!(m.fields().get_actor_reg(2), Some(car_dup));
    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .duplicated_actors
        .iter()
        .any(|&(src, dst, _)| src == car && dst == car_dup));
    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .deleted_actors
        .contains(&car_dup.identity()));
    assert!(!m.session.arena.graph.frame_is_on(car_dup_frame).unwrap());
    assert!(m.world().actor_dead(car_dup).unwrap());

    // M7_ZASTAVZKURVENEPOLISE disables motorized police immediately.
    assert!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .m7_police_stopped
    );
    assert!(!m.session.police_enabled());

    // Killing guard_south triggers SETNPCKILLEVENT ("guard_*" -> event 88).
    let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
    let mut report = MissionScriptTickReport::default();
    m.session
        .finish_human_death(&mut scripts, &mut report, guard)
        .unwrap();
    m.session.gameplay_tick.mission_scripts = scripts;
    m.tick(false);
    m.tick(false);
    assert_eq!(m.fields().floats.as_deref().unwrap()[0], 42.0);
    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .fired_npc_kill_events
        .iter()
        .any(|&(listener, ev, victim)| listener == m.detector && ev == 88 && victim == guard));

    m.finish();
}

#[test]
fn m62d_remote_register_set_and_get_float_frame_actor() {
    let source = concat!(
        "wait 10\n",
        "commandblock 1\n",
        "dim_act 3\n",
        "dim_frm 2\n",
        "dim_flt 3\n",
        "findactor 0, \"peer_entity\"\n",
        "findactor 1, \"device\"\n",
        "findframe 0, \"device\"\n",
        "let flt[0] = 33.5\n",
        "set_remote_float 0, 0, 0\n",
        "set_remote_frame 0, 0, 0\n",
        "set_remote_actor 1, 0, 0\n",
        "get_remote_float 1, 0, 0\n",
        "get_remote_frame 1, 0, 0\n",
        "get_remote_actor 2, 0, 0\n",
        "commandblock 0\n",
        "end\n",
    );
    let mut m = TestMission::open("m62d-remote-regs", source.as_bytes());
    let (peer, _peer_frame) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"peer_entity",
        [3.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    // Peer allocates 1 float, 1 frame, 1 actor register on tick 1 and parks on wait.
    m62_attach_entity_program(
        &mut m,
        peer,
        b"commandblock 1\ndim_flt 1\ndim_frm 1\ndim_act 1\ncommandblock 0\nwait 1000\nend\n",
    );

    // Tick 1: peer allocates its register banks while detector waits 10ms.
    // Tick 2: detector wakes and runs SET_REMOTE_* + GET_REMOTE_* synchronously!
    m.tick(false);
    m.tick(false);

    let device_frame_ref = m.session.arena.lookup_reference(m.frame);
    let peer_fields = &m
        .world()
        .entity(peer)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(peer_fields.floats.as_deref().unwrap()[0], 33.5);
    assert_eq!(peer_fields.get_frame_reg(0), Some(device_frame_ref));
    assert_eq!(peer_fields.get_actor_reg(0), Some(m.detector));

    // Detector read back the exact values written to peer!
    assert_eq!(m.fields().floats.as_deref().unwrap()[1], 33.5);
    assert_eq!(m.fields().get_frame_reg(1), Some(device_frame_ref));
    assert_eq!(m.fields().get_actor_reg(2), Some(m.detector));

    m.finish();
}

#[test]
fn m62d_tutorial_freeride_extreme_opcodes_ctrl_taxi_pumper_water_phone_cache() {
    let source = concat!(
        "commandblock 1\n",
        "dim_act 2\n",
        "dim_frm 2\n",
        "dim_flt 12\n",
        "findactor 0, \"wet_car\"\n",
        "findactor 1, \"dry_car\"\n",
        "findframe 0, \"telbudka_01\"\n",
        "findframe 1, \"device\"\n",
        "car_inwater 0, 0\n",
        "car_inwater 1, 1\n",
        "frameistelephone 0, 2\n",
        "frameistelephone 1, 3\n",
        "pumper_canwork 7, 4\n",
        "pumper_canwork 8, 5\n",
        "pumper_canwork 99, 6\n",
        "taxidriver_enable 0\n",
        "isvalidtaxipassenger 7\n",
        "taxidriver_enable 1\n",
        "isvalidtaxipassenger 8\n",
        "citycaching_tick\n",
        "ctrl_read 9, FIRE\n",
        "ctrl_readex 10, FIRE\n",
        "commandblock 0\n",
        "ctrl_readex 11, FIRE\n",
        "end\n",
    );
    let mut m = TestMission::open("m62d-freeride-extreme", source.as_bytes());
    m.session.gameplay_tick.detected_water_plane_y = Some(2.0);

    let (_wet_car, _) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"wet_car",
        [0.0, 0.5, 10.0],
        [0.0, 0.0, 1.0],
    );
    let (_dry_car, _) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"dry_car",
        [0.0, 5.0, 10.0],
        [0.0, 0.0, 1.0],
    );
    let primary = m
        .session
        .arena
        .scene_primary_sector(m.scene)
        .unwrap()
        .frame();
    let _phone_frame = m62_spawn_child_frame(&mut m, primary, b"telbudka_01", [5.0, 0.0, 5.0]);

    // Spawn 2 pumpers: id 7 available, id 8 panicked; plus 1 taxi passenger NPC.
    let (pumper_ok, _) = m62_spawn_named(
        &mut m,
        M62_ACTOR_PUMPER,
        b"pumper_7",
        [20.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    m.world_mut().pumper_mut(pumper_ok).unwrap().id = 7;

    let (pumper_panic, _) = m62_spawn_named(
        &mut m,
        M62_ACTOR_PUMPER,
        b"pumper_8",
        [22.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    {
        let p = m.world_mut().pumper_mut(pumper_panic).unwrap();
        p.id = 8;
        p.state = PUMPER_STATE_PANIC;
    }

    let (_passenger, _) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"taxi_fare",
        [3.0, 0.0, 3.0],
        [0.0, 0.0, 1.0],
    );

    // Tick 1: press FIRE (rising edge -> CTRL_READ == 1.0, CTRL_READEX == 1.0).
    let fire_held = GameplayInputState {
        fire_weapon: true,
        ..Default::default()
    };
    let r1 = m.session.tick_gameplay(16, &fire_held).unwrap();
    assert_eq!(r1.mission_scripts.total_isolated_actors, 0);

    // Tick 2: hold FIRE again (no rising edge -> CTRL_READEX == 0.0).
    let r2 = m.session.tick_gameplay(16, &fire_held).unwrap();
    assert_eq!(r2.mission_scripts.total_isolated_actors, 0);

    let flts = m.fields().floats.as_deref().unwrap();
    assert_eq!(flts[0], 1.0, "wet_car below water plane must be in water");
    assert_eq!(flts[1], 0.0, "dry_car above water plane must be dry");
    assert_eq!(flts[2], 1.0, "telbudka_01 must be detected as telephone");
    assert_eq!(flts[3], 0.0, "device frame is not a telephone");
    assert_eq!(flts[4], 1.0, "pumper 7 is available");
    assert_eq!(flts[5], 0.0, "pumper 8 is panicked");
    assert_eq!(flts[6], -1.0, "pumper 99 is missing");
    assert_eq!(flts[7], 0.0, "taxi passenger invalid while mode disabled");
    assert_eq!(
        flts[8], 1.0,
        "taxi passenger valid once taxidriver_enable 1"
    );
    assert_eq!(flts[9], 1.0, "CTRL_READ FIRE held");
    assert_eq!(flts[10], 1.0, "CTRL_READEX FIRE rising edge on tick 1");
    assert_eq!(flts[11], 0.0, "CTRL_READEX FIRE held on tick 2 must be 0");
    assert!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .taxi_driver_enabled
    );
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .city_caching_ticks,
        1
    );
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .pending_city_caching_steps,
        0,
        "CITYCACHING_TICK must drain cleanly outside PC24 scope"
    );

    m.finish();
}

#[test]
fn m62d_all_twenty_story_chapters_native_vm_and_intermezzo_chain() {
    let mut story_chapters = std::collections::BTreeSet::new();
    let mut story_scene_count = 0usize;
    let mut total_scene_count = 0usize;
    for desc in CAMPAIGN_CHAPTERS {
        total_scene_count += 1;
        assert!(
            script_owns_chapter(desc.scene_id),
            "scene {} (Ch {}) must be native VM owned",
            desc.scene_id,
            desc.chapter_number
        );
        assert!(
            is_dedicated_campaign_mission(desc.scene_id),
            "scene {} (Ch {}) must be dedicated VM mission",
            desc.scene_id,
            desc.chapter_number
        );
        if (1..=20).contains(&desc.chapter_number) {
            story_chapters.insert(desc.chapter_number);
            story_scene_count += 1;
        } else {
            assert!(
                matches!(desc.chapter_number, 0 | 99),
                "non-story scenes must only be TUTORIAL (0) or EXTREME (99)"
            );
        }
    }
    assert_eq!(story_chapters.len(), 20, "all 20/20 story chapters native");
    assert_eq!(story_scene_count, 63, "all 63/63 story scenes native");
    assert_eq!(
        total_scene_count, 65,
        "all 65 scenes (TUTORIAL + 63 story + EXTREME) native VM owned"
    );

    // Verify authentic retail 4-chapter intermezzo progression chain:
    // Ch 4 (mise04-krajina) -> intermezzo02 -> Ch 5 (MISE05-SALIERY),
    // Ch 8 -> intermezzo03 -> Ch 9 (MISE09-SALIERY),
    // Ch 12 -> intermezzo4 (alias intermezzo04) -> Ch 13 (MISE13-MESTO),
    // Ch 16 -> fmv intermezzo05 -> Ch 17 (mise17-saliery).
    assert_eq!(STORY_INTERMEZZO_LINKS.len(), 4);
    assert_eq!(next_campaign_scene("MISE04-KRAJINA"), Some("intermezzo02"));
    assert_eq!(next_campaign_scene("intermezzo02"), Some("MISE05-SALIERY"));
    assert_eq!(next_campaign_scene("intermezzo2"), Some("MISE05-SALIERY"));
    assert_eq!(next_campaign_scene("intermezzo03"), Some("MISE09-SALIERY"));
    assert_eq!(next_campaign_scene("intermezzo3"), Some("MISE09-SALIERY"));
    assert_eq!(next_campaign_scene("intermezzo4"), Some("MISE13-MESTO"));
    assert_eq!(next_campaign_scene("intermezzo04"), Some("MISE13-MESTO"));
    assert_eq!(
        next_campaign_scene("fmv intermezzo05"),
        Some("mise17-saliery")
    );
    for &(intermezzo, _) in STORY_INTERMEZZO_LINKS {
        assert!(is_story_intermezzo(intermezzo));
    }
    for alias in ["intermezzo2", "intermezzo3", "intermezzo4", "intermezzo04"] {
        assert!(is_story_intermezzo(alias));
    }

    // Verify `mise14-parnik` defaults to native VM ownership and only activates
    // `Mise14ParnikState` when explicitly invoked via `enable_synthetic_parnik_mission`.
    let mut m = TestMission::open("m62d-parnik-native", b"end\n");
    m.session
        .enable_mise01_mission("mise14-parnik", [0.0; 3], 0.0);
    assert!(!m.session.gameplay_tick.mise14_parnik.active);
    assert!(!m.session.gameplay_tick.campaign_chapter.active);
    m.session.enable_synthetic_parnik_mission([0.0; 3], 0.0);
    assert!(m.session.gameplay_tick.mise14_parnik.active);
    m.finish();
}

#[test]
fn m62d_enemy_watch_threshold_above_one_see_through_and_dynamic_occluder() {
    use crate::collision_queries::{COLF2_SEE_THROUGH, DYNCOLLF_VEHICLE, DYNCOLL_AABB};
    use crate::game_collision::{
        DynamicCollisionGrid, DynamicCollisionKey, DynamicCollisionObject,
    };

    let watcher_script = concat!(
        "commandblock 1\n",
        "dim_act 2\n",
        "dim_flt 1\n",
        "findactor 0, \"guard_watch\"\n",
        "getactiveplayer 1\n",
        "commandblock 0\n",
        "label loop\n",
        "commandblock 1\n",
        "enemy_watch act[0], act[1], flt[0], 1.5, 25.0\n",
        "commandblock 0\n",
        "wait 16\n",
        "goto loop\n",
    );
    let mut m = TestMission::open("m62d-watch-retail", b"wait 10000\n");
    let player = m.player;
    m62_prepare_human(&mut m, player);
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 0.0, 10.0])
        .unwrap();
    m.session.arena.update_frame(m.player_frame).unwrap();

    let (watcher, _) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"guard_watch",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    m62_attach_entity_program(&mut m, watcher, watcher_script.as_bytes());

    let sample_watch = |m: &mut TestMission| -> f32 {
        for _ in 0..3 {
            m.tick(false);
        }
        m.world()
            .entity(watcher)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap()[0]
    };

    // 1. Retail threshold > 1.0 (1.5) succeeds with clear LOS (seen = (1.0 + 1.0) * 1.0 = 2.0).
    assert_eq!(sample_watch(&mut m), 1.0);

    // 2. COLF2_SEE_THROUGH glass wall at z=5 must NOT block guard vision.
    m.session.collision =
        crate::mission_load_session::collision_response::filtered_wall(COLF2_SEE_THROUGH);
    assert_eq!(sample_watch(&mut m), 1.0);

    // 3. Dynamic car collider placed at z=5 MUST occlude guard vision.
    m.session.collision = Default::default();
    m.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -50.0,
            min_z: -50.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 10,
            height: 10,
        });
    let (blocker_car, blocker_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"blocker_car",
        [0.0, 0.0, 5.0],
        [0.0, 0.0, 1.0],
    );
    let blocker_fref = m.session.arena.lookup_reference(blocker_frame);
    let mut car_coll = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
        actor: blocker_car,
        slot: 0,
    });
    car_coll.kind = DYNCOLL_AABB;
    car_coll.flags = DYNCOLLF_VEHICLE;
    car_coll.frame = Some(blocker_fref);
    car_coll.owner = Some(blocker_car);
    car_coll.sphere_pos = [0.0, 1.5, 5.0];
    car_coll.sphere_radius = 4.0;
    car_coll.bbox = [[-3.0, 0.0, 3.5], [3.0, 3.0, 6.5]];
    m.session.collision.dyn_insert(&mut car_coll).unwrap();
    {
        let handles = m
            .world_mut()
            .car_mut(blocker_car)
            .unwrap()
            .session_handles_mut();
        handles.dyn_colls.push(car_coll.key());
        handles.dyn_coll_objects.push(car_coll);
    }
    assert_eq!(
        sample_watch(&mut m),
        0.0,
        "closed car dynamic collider must occlude ENEMY_WATCH"
    );

    // Clean up test dynamic collider before zero-leak teardown.
    {
        let mut objs = {
            let handles = m
                .world_mut()
                .car_mut(blocker_car)
                .unwrap()
                .session_handles_mut();
            handles.dyn_colls.clear();
            std::mem::take(&mut handles.dyn_coll_objects)
        };
        for obj in &mut objs {
            if obj.in_cell() {
                m.session.collision.dyn_erase(obj).unwrap();
            }
        }
    }
    m.finish();
}

#[test]
fn m62d_actor_duplicate_no_alias_and_actor_delete_guards_and_colliders() {
    use crate::collision_queries::{COLLHF_DISABLED, DYNCOLLF_VEHICLE, DYNCOLL_AABB};
    use crate::game_collision::{
        DynamicCollisionGrid, DynamicCollisionKey, DynamicCollisionObject,
    };

    let source = concat!(
        "commandblock 1\n",
        "dim_act 5\n",
        "findactor 0, \"solo_car\"\n",
        "getactiveplayer 1\n",
        "findactor 2, \"pair_car\"\n",
        "actor_duplicate 0, 3, 0\n",
        "actor_delete 1\n",
        "actor_delete 0\n",
        "actor_duplicate 2, 4, 0\n",
        "actor_delete 4\n",
        "commandblock 0\n",
        "end\n",
    );
    let mut m = TestMission::open("m62d-dup-guards", source.as_bytes());
    m.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -50.0,
            min_z: -50.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 10,
            height: 10,
        });
    let (solo_car, solo_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"solo_car",
        [5.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let (_pair_car, _) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"pair_car",
        [10.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let (pair_dup, pair_dup_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"pair_carD",
        [15.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let dup_fref = m.session.arena.lookup_reference(pair_dup_frame);
    let mut dup_coll = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
        actor: pair_dup,
        slot: 0,
    });
    dup_coll.kind = DYNCOLL_AABB;
    dup_coll.flags = DYNCOLLF_VEHICLE;
    dup_coll.frame = Some(dup_fref);
    dup_coll.owner = Some(pair_dup);
    dup_coll.sphere_pos = [15.0, 1.0, 0.0];
    dup_coll.sphere_radius = 2.5;
    dup_coll.bbox = [[14.0, 0.0, -2.0], [16.0, 1.5, 2.0]];
    m.session.collision.dyn_insert(&mut dup_coll).unwrap();
    {
        let handles = m
            .world_mut()
            .car_mut(pair_dup)
            .unwrap()
            .session_handles_mut();
        handles.dyn_colls.push(dup_coll.key());
        handles.dyn_coll_objects.push(dup_coll);
    }

    m.tick(false);
    // ACTOR_DUPLICATE without `solo_carD` must yield Empty (None), never alias `solo_car`.
    assert_eq!(m.fields().get_actor_reg(3), None);
    // ACTOR_DELETE refused both player and un-duplicated `solo_car`.
    assert!(!m.world().actor_dead(m.player).unwrap());
    assert!(m.session.arena.graph.frame_is_on(m.player_frame).unwrap());
    assert!(!m.world().actor_dead(solo_car).unwrap());
    assert!(m.session.arena.graph.frame_is_on(solo_frame).unwrap());
    // ACTOR_DELETE succeeded on genuine duplicate `pair_carD` and disabled/erased its dynamic collider.
    assert_eq!(m.fields().get_actor_reg(4), Some(pair_dup));
    assert!(m.world().actor_dead(pair_dup).unwrap());
    assert!(!m.session.arena.graph.frame_is_on(pair_dup_frame).unwrap());
    {
        let handles = m.world().car(pair_dup).unwrap().session_handles();
        assert_eq!(handles.dyn_coll_objects.len(), 1);
        assert_ne!(handles.dyn_coll_objects[0].flags & COLLHF_DISABLED, 0);
        assert!(!handles.dyn_coll_objects[0].in_cell());
    }

    // Teardown restores saved dynamic collider state cleanly; release synthetic test collider afterwards.
    let mut m62 = std::mem::take(&mut m.session.gameplay_tick.mission_scripts.m62);
    m.session.restore_m62_setpiece_frames(&mut m62);
    {
        let mut objs = {
            let handles = m
                .world_mut()
                .car_mut(pair_dup)
                .unwrap()
                .session_handles_mut();
            assert_eq!(handles.dyn_coll_objects[0].flags & COLLHF_DISABLED, 0);
            assert!(handles.dyn_coll_objects[0].in_cell());
            handles.dyn_colls.clear();
            std::mem::take(&mut handles.dyn_coll_objects)
        };
        for obj in &mut objs {
            if obj.in_cell() {
                m.session.collision.dyn_erase(obj).unwrap();
            }
        }
    }
    m.finish();
}

#[test]
fn m62d_wagon_setevent_waits_for_real_node_transition_and_door_bounds_guarded() {
    let source = concat!(
        "commandblock 1\n",
        "dim_act 2\n",
        "dim_flt 1\n",
        "findactor 0, \"cisterna\"\n",
        "findactor 1, \"sedan_2seat\"\n",
        "wagon_setevent 0, 79\n",
        "car_setdooropen 1, 5, 100.0\n",
        "car_setdooropen 1, 1, 100.0\n",
        "commandblock 0\n",
        "wait 500\n",
        "end\n",
        "event 79\n",
        "commandblock 1\n",
        "let flt[0] = 99\n",
        "commandblock 0\n",
        "end\n",
    );
    let fixture = ScriptTestFixture::new("m62d-wagon-door-bounds");
    fixture.write(
        "missions/detector_lab/check.bin",
        &action_tests::script_web(&[(10, [0.0, 0.0, 0.0]), (11, [20.0, 0.0, 0.0])], &[]),
    );
    let mut m = TestMission::open_in(fixture, source.as_bytes(), None);
    m.session.set_permissive_original_data(true);
    m.world_mut().set_permissive_original_data(true);
    // Wagon starts DIRECTLY on web node 10!
    let (wagon, wagon_frame) = m62_spawn_named(
        &mut m,
        M62_ACTOR_WAGON,
        b"cisterna",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let (car, car_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"sedan_2seat",
        [10.0, 0.0, 10.0],
        [0.0, 0.0, 1.0],
    );
    {
        let (state, services) = m.world_mut().car_and_services_mut(car).unwrap();
        state.set_test_seats(services, &[[-0.8, 0.5, 0.0], [0.8, 0.5, 0.0]]);
    }
    // Only left door exists; right seat (1) must NOT fallback-rotate DOOR0_L.
    let left_door = m62_spawn_child_frame(&mut m, car_frame, b"DOOR0_L", [-0.8, 0.5, 0.0]);
    let orig_left_rot = m.session.arena.graph.frame_rotation(left_door).unwrap();

    // Tick 1..3: wagon has not moved off starting node 10 -> must NOT fire spuriously.
    for _ in 0..3 {
        m.tick(false);
    }
    let wst = m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .wagons
        .get(&wagon.identity())
        .unwrap();
    assert_eq!(wst.initial_node, Some(10));
    assert!(
        !wst.event_fired,
        "WAGON_SETEVENT must not fire on starting node before moving"
    );
    assert_eq!(m.fields().floats.as_deref().unwrap()[0], 0.0);

    // Out-of-range seat 5 was rejected; valid seat 1 recorded with script flag=true
    // without fallback-rotating unrelated left door DOOR0_L.
    assert!(!m
        .session
        .gameplay_tick
        .mission_scripts
        .m62
        .car_door_open
        .contains_key(&(car.identity(), 5)));
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .car_door_open
            .get(&(car.identity(), 1)),
        Some(&1.0)
    );
    let reqs = m.world().car(car).unwrap().door_open_requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].door, 1);
    assert!(reqs[0].unknown);
    assert_eq!(
        m.session.arena.graph.frame_rotation(left_door).unwrap(),
        orig_left_rot,
        "unmatched right seat must not fallback-rotate left door"
    );

    // Move wagon to node 11 -> now event 79 fires!
    m.session
        .arena
        .set_frame_position(wagon_frame, [20.0, 0.0, 0.0])
        .unwrap();
    m.session.arena.update_frame(wagon_frame).unwrap();
    for _ in 0..3 {
        m.tick(false);
    }
    assert!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .wagons
            .get(&wagon.identity())
            .unwrap()
            .event_fired
    );
    assert_eq!(m.fields().floats.as_deref().unwrap()[0], 99.0);

    {
        let (state, services) = m.world_mut().car_and_services_mut(car).unwrap();
        state.set_test_seats(services, &[]);
    }
    m.finish();
}

#[test]
fn m62d_entity_setstate_timed_expiry_and_group_disband_cleanup() {
    use crate::entity_actor::game_init::ENTITYF_NOSTATESWITCH;

    let mut m = TestMission::open("m62d-setstate-disband", b"wait 10000\n");
    let player = m.player;
    m62_prepare_human(&mut m, player);

    let (timed_npc, _) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"timed_npc",
        [2.0, 0.0, 2.0],
        [0.0, 0.0, 1.0],
    );
    {
        let ent = m.world_mut().entity_mut(timed_npc).unwrap();
        let mut proc_state = ent.process_state();
        proc_state.visibility_bits = 0x10;
        ent.store_process_state(&proc_state);
    }
    m62_attach_entity_program(
        &mut m,
        timed_npc,
        b"commandblock 1\nentity_setstate FREEZE, 0.05\ncommandblock 0\nwait 10000\n",
    );

    let (leader, _) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"squad_lead",
        [4.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    let (mate, _) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"squad_wing",
        [6.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    m62_attach_entity_program(
        &mut m,
        leader,
        concat!(
            "commandblock 1\n",
            "dim_act 2\n",
            "dim_flt 1\n",
            "findactor 0, \"squad_wing\"\n",
            "getactiveplayer 1\n",
            "enemy_group_new flt[0]\n",
            "enemy_group_add flt[0], act[0]\n",
            "enemy_group_chcipni_hajzle flt[0], act[1]\n",
            "entity_setstate HOSTILE\n",
            "commandblock 0\n",
            "wait 20\n",
            "commandblock 1\n",
            "group_disband flt[0]\n",
            "commandblock 0\n",
            "wait 10000\n",
        )
        .as_bytes(),
    );

    // Tick 1: timed_npc enters FREEZE for 50ms preserving visibility_bits 0x10;
    // squad_lead + squad_wing enter hostile combat.
    m.tick(false);
    {
        let ent = m.world().entity(timed_npc).unwrap();
        assert_eq!(
            ent.process_state().visibility_bits,
            0x10 | ENTITYF_NOSTATESWITCH
        );
        assert_ne!(
            ent.game_init_state().ai_state_flags & ENTITYF_NOSTATESWITCH,
            0
        );
        assert_eq!(
            m.world()
                .entity(leader)
                .unwrap()
                .game_init_state()
                .fight_target,
            Some(player)
        );
        assert_eq!(
            m.world()
                .entity(mate)
                .unwrap()
                .game_init_state()
                .fight_target,
            Some(player)
        );
    }

    // Advance > 60ms: timed_npc timer expires clearing ENTITYF_NOSTATESWITCH while preserving 0x10,
    // and group_disband clears combat orders, targets, logs, and ENTITYF_NOSTATESWITCH!
    for _ in 0..6 {
        m.tick(false);
    }
    {
        let ent = m.world().entity(timed_npc).unwrap();
        assert_eq!(ent.process_state().visibility_bits, 0x10);
        assert_eq!(
            ent.game_init_state().ai_state_flags & ENTITYF_NOSTATESWITCH,
            0
        );
    }
    for member in [leader, mate] {
        let ent = m.world().entity(member).unwrap();
        let ai = ent.game_init_state();
        assert_eq!(ai.group_id, 0);
        assert_eq!(ai.fight_target, None);
        assert_eq!(ai.flee_from, None);
        assert!(ai.logs.logs.is_empty());
        assert_eq!(ai.ai_state_flags & ENTITYF_NOSTATESWITCH, 0);
        assert_eq!(
            ent.process_state().visibility_bits & ENTITYF_NOSTATESWITCH,
            0
        );
        assert_ne!(ai.ai_state, crate::ai_entity_core::ENTITY_STATE_HOSTILE);
    }

    m.finish();
}

#[test]
fn m62d_lookup_bridge_reads_world_translation_under_translated_parent() {
    let mut m = TestMission::open("m62d-world-pos-bridge", b"end\n");
    let primary = m
        .session
        .arena
        .scene_primary_sector(m.scene)
        .unwrap()
        .frame();
    // Parent frame translated to [200, 0, 0]; car local pos is [0, 0, 0], so
    // frame_local_position is [0, 0, 0] while true world pos is [200, 0, 0].
    let translated_parent =
        m62_spawn_child_frame(&mut m, primary, b"translated_sector_rig", [200.0, 0.0, 0.0]);
    let (car, car_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"rigged_car",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let (npc, _npc_frame) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"nearby_npc",
        [201.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    m.session
        .arena
        .link_frame(car_frame, Some(translated_parent), 0)
        .unwrap();
    m.session
        .arena
        .set_frame_position(car_frame, [0.0, 0.0, 0.0])
        .unwrap();
    m.session.arena.update_frame(car_frame).unwrap();

    let bridge = m62_setpieces::M62LookupBridge::from_session_and_state(
        &m.session,
        &m.session.gameplay_tick.mission_scripts.m62,
    );
    assert_eq!(
        bridge.borrow().nearest_car_by_entity.get(&npc.identity()),
        Some(&car),
        "M62LookupBridge must use world translation from arena.state(k), not frame_local_position"
    );

    m.session
        .arena
        .link_frame(car_frame, Some(primary), 0)
        .unwrap();
    m.finish();
}

#[test]
fn m63_live_wiring_setpieces_phobj_impuls_and_lookup_queries() {
    use crate::ai_entity_core::{
        AIACTION_NORMALFIGHT, ESCRIPTF_JOB_DONE2, NORMALFIGHT_STATE_WATCH,
    };
    use crate::entity_actor::game_init::{AiActionRecord, OfficerOrder, FIGHTMODE_CORNER};
    use crate::human_actor::ACTOR_BOX_NEW;

    let mut m = TestMission::open("m63-live-opcodes", b"end\n");

    let (player, _player_frame) = m62_spawn_named(
        &mut m,
        ACTOR_PLAYER,
        b"tommy",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    m.session.game_inline.set_player(Some(player));

    let (npc, npc_frame) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"guard_m63",
        [2.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let (_target_npc, _target_frame) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"target_m63",
        [10.0, 0.0, 4.0],
        [0.0, 0.0, -1.0],
    );
    let (car, _car_frame) = m62_spawn_named(
        &mut m,
        ACTOR_CAR,
        b"car_m63",
        [0.0, 0.0, 12.0],
        [0.0, 0.0, 1.0],
    );
    let (crate_box, _box_frame) = m62_spawn_named(
        &mut m,
        ACTOR_BOX_NEW,
        b"box_m63",
        [4.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    {
        let bx = m.world_mut().box_new_mut(crate_box).unwrap();
        bx.thing.weight = 10.0;
        bx.thing.center = [4.0, 0.5, 4.0];
        bx.thing.inv_inertia = [0.2, 0.2, 0.2];
        bx.thing.velocity = [0.0; 3];
        bx.thing.rot_velocity = [0.0; 3];
        let mut changed = false;
        m.world_mut()
            .set_actor_act_state(crate_box, ACTSTATE_INACTIVE, Some(&mut changed))
            .unwrap();
    }

    let primary = m
        .session
        .arena
        .scene_primary_sector(m.scene)
        .unwrap()
        .frame();
    let look_point = m62_spawn_child_frame(&mut m, primary, b"look_pt", [5.0, 1.25, 8.0]);
    let look_point_ref = m.session.arena.lookup_reference(look_point);
    // Attach a real sound frame with a live audio id so SOUND_GETVOLUME reads it.
    let sound_handle = m
        .session
        .driver
        .create_sound_frame(&mut m.session.arena, &m.session.resources, m.scene)
        .unwrap();
    let sound_key = sound_handle.frame();
    m.session
        .arena
        .set_frame_name(sound_key, Some(b"snd_m63"))
        .unwrap();
    m.session
        .arena
        .link_frame(sound_key, Some(primary), 0)
        .unwrap();
    m.session
        .arena
        .scene_add_frame(m.scene, sound_key)
        .unwrap();
    m.session.arena.release(sound_key).unwrap();
    let sound_audio_id = m
        .session
        .arena
        .sound(sound_handle)
        .unwrap()
        .audio_id()
        .clone();
    m.session
        .arena
        .host_sound_backend()
        .unwrap()
        .audio
        .set_sound_volume(&sound_audio_id, 0.625)
        .unwrap();

    // Seed entity AI state: NormalFight watching + group membership + corner weights.
    {
        let ent = m.world_mut().entity_mut(npc).unwrap();
        let gi = ent.game_init_state_mut();
        gi.fight_modes.init(Some(npc));
        gi.group_id = 7;
        gi.action_manager.jobs.push(AiActionRecord {
            action_type: AIACTION_NORMALFIGHT,
            uid: 1,
            parent_uid: 0,
            flags: 0,
            officer_order: OfficerOrder::NormalFight {
                state: NORMALFIGHT_STATE_WATCH,
            },
        });
    }
    m.session
        .gameplay_tick
        .mission_scripts
        .ai_groups
        .push((7, npc));

    // Script exercising:
    // - SOUND_GETVOLUME (325) -> flt[0] == 0.625
    // - GETCARLINENUMFROMTABLE (381) -> flt[1] == 0.0 (empty table miss returns 0)
    // - ENEMY_GETHOSTILESTATE (382) -> flt[2] == 1.0 (watching entity), flt[3] stays 9.0 (non-entity)
    // - HUMAN_LOOKTOFRAME (83) mode 1 (set_look_frame), mode 0 (PoseSetPoseNormal), clear (pose_null_rotate)
    // - CAR_SETPROJECTOR (199)
    // - HUMAN_THROWGRENADE (345) with PC quirk -60 -> +45 deg
    // - NPC_SHUTUP (379)
    // - HUMAN_SHUTUP (383)
    // - PHOBJ_IMPULS (349)
    // - ENTITY_GROUP_DEL (0x102c)
    // - ENEMY_NAROHYSEVYSER (0x1038)
    // - ENEMY_ACTION_SIDELOOK (0x1017) & ENEMY_ACTION_BACKLOOK (0x1018)
    let script = concat!(
        "commandblock 1\n",
        "dim_flt 12\n",
        "dim_frm 2\n",
        "dim_act 4\n",
        "let flt[3] = 9\n",
        "findframe 0, \"snd_m63\"\n",
        "findframe 1, \"look_pt\"\n",
        "findactor 0, \"guard_m63\"\n",
        "findactor 1, \"car_m63\"\n",
        "findactor 2, \"box_m63\"\n",
        "findactor 3, \"target_m63\"\n",
        "sound_getvolume 0, 0\n",
        "getcarlinenumfromtable 1, 1\n",
        "enemy_gethostilestate 0, 2\n",
        "enemy_gethostilestate 1, 3\n",
        "human_looktoframe 0, 1, 1\n",
        "car_setprojector 1, 12.5, 8.0, 20.0\n",
        "human_throwgrenade 0, -60.0, 10.0\n",
        "npc_shutup 1\n",
        "human_shutup 0, 1\n",
        "vect_set 4, 4.0, 0.5, 4.0\n",
        "vect_set 7, 20.0, 0.0, 0.0\n",
        "phobj_impuls 2, 4, 7\n",
        "let flt[10] = 7\n",
        "enemy_group_del flt[10], act[0]\n",
        "enemy_narohysevyser\n",
        "commandblock 0\n",
        "enemy_action_sidelook 3, 40\n",
        "end\n",
    );
    m62_attach_entity_program(&mut m, npc, script.as_bytes());

    // Tick 1 executes the atomic commandblock; Tick 2 enters `enemy_action_sidelook 3, 40`.
    m.tick(false);
    m.tick(false);

    let rt = m
        .world()
        .entity(npc)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    let floats = rt.fields.floats.as_deref().unwrap();
    assert!((floats[0] - 0.625).abs() < 1e-4, "SOUND_GETVOLUME={}", floats[0]);
    assert_eq!(floats[1], 0.0, "GETCARLINENUMFROMTABLE={}", floats[1]);
    assert_eq!(floats[2], 1.0, "ENEMY_GETHOSTILESTATE entity={}", floats[2]);
    assert_eq!(floats[3], 9.0, "ENEMY_GETHOSTILESTATE non-entity untouched");

    // Verify HumanLookToFrame(mode=1), HumanShutUp, HumanThrowGrenade (PC quirk -60 -> +45 deg).
    {
        let human = m.world().human(npc).unwrap();
        assert_eq!(human.look_frame(), Some(look_point_ref));
        assert!(human.shut_up());
        assert!(!human.runtime.throw_swung);
        let expected_y = 45.0_f32.to_radians().sin() * 10.0;
        assert!(
            (human.runtime.throw_dir[1] - expected_y).abs() < 1e-3,
            "throw_dir={:?} expected_y={expected_y}",
            human.runtime.throw_dir
        );
    }
    assert_eq!(
        m.session.gameplay_tick.grenade_explosions.projectiles.len(),
        1,
        "HUMAN_THROWGRENADE must spawn a live throwable projectile"
    );

    // Verify CarSetProjector.
    assert_eq!(
        m.world().car(car).unwrap().projector_size(),
        [12.5, 8.0, 20.0]
    );
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .car_projectors
            .get(&car.identity()),
        Some(&[12.5, 8.0, 20.0])
    );

    // Verify NpcShutUp(1) => valid_scream == false.
    assert!(!m.session.traffic_flags().valid_scream());

    // Verify PhObjImpuls woke BoxNew and imparted linear velocity = impulse / weight = [2, 0, 0].
    assert_eq!(
        m.world().state(crate_box).unwrap().act_state(),
        ACTSTATE_ACTIVE
    );
    let box_vel = m.world().box_new(crate_box).unwrap().thing.velocity;
    assert!(
        (box_vel[0] - 2.0).abs() < 1e-3,
        "PHOBJ_IMPULS velocity={box_vel:?}"
    );

    // Verify EntityGroupDel & EnemyIgnoreCorners.
    assert!(m.session.gameplay_tick.mission_scripts.ai_groups.is_empty());
    assert_eq!(m.world().entity(npc).unwrap().game_init_state().group_id, 0);
    assert_eq!(
        m.world()
            .entity(npc)
            .unwrap()
            .game_init_state()
            .fight_modes
            .modes[FIGHTMODE_CORNER as usize]
            .weight,
        [0.0; 5]
    );

    // Advance > 40ms so SideLook expires and sets ESCRIPTF_JOB_DONE2, unparking the entity.
    m.session
        .gameplay_tick
        .mission_scripts
        .m62
        .entity_look_jobs
        .get(&npc.identity())
        .expect("SideLook job active");
    for _ in 0..4 {
        m.tick(false);
    }
    assert!(
        !m.session
            .gameplay_tick
            .mission_scripts
            .m62
            .entity_look_jobs
            .contains_key(&npc.identity()),
        "SideLook timed job must complete and clear"
    );
    // Ensure `npc_frame` is used cleanly and zero leaks on teardown.
    assert!(m.session.arena.frame(npc_frame).is_ok());
    m.finish();

    // Exercise HumanLookToFrame(mode=0) with NO +1.7 Y offset and clear (pose_null_rotate)
    // plus EntityBackLook (2000ms) and NpcShutUp(0) => valid_scream == true.
    let mut m2 = TestMission::open("m63-wiring-b", b"end\n");
    m2.session.traffic_flags_mut().set_valid_scream(false);
    let primary2 = m2
        .session
        .arena
        .scene_primary_sector(m2.scene)
        .unwrap()
        .frame();
    let look_point2 = m62_spawn_child_frame(&mut m2, primary2, b"look_pt", [5.0, 1.25, 8.0]);
    let look_point2_ref = m2.session.arena.lookup_reference(look_point2);

    let (npc2, _) = m62_spawn_named(
        &mut m2,
        ACTOR_ENTITY,
        b"guard_m63_b",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    m62_attach_entity_program(
        &mut m2,
        npc2,
        b"commandblock 1\ndim_frm 1\ndim_act 1\nfindframe 0, \"look_pt\"\nfindactor 0, \"guard_m63_b\"\nhuman_looktoframe 0, 0, 0\nnpc_shutup 0\ncommandblock 0\nenemy_action_backlook 9999\nend\n",
    );

    // Also verify HumanLookToFrame clear (out-of-range frame reg) calls pose_null_rotate.
    let (npc3, _) = m62_spawn_named(
        &mut m2,
        ACTOR_ENTITY,
        b"guard_m63_c",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    m2.world_mut()
        .human_mut(npc3)
        .unwrap()
        .set_look_frame(Some(look_point2_ref));
    m62_attach_entity_program(
        &mut m2,
        npc3,
        b"commandblock 1\ndim_act 1\nfindactor 0, \"guard_m63_c\"\nhuman_looktoframe 0, -1\ncommandblock 0\nend\n",
    );

    // Tick 1 runs both commandblocks; Tick 2 enters `enemy_action_backlook 9999` (2000ms job).
    m2.tick(false);
    m2.tick(false);
    assert!(m2.session.traffic_flags().valid_scream());
    assert!(
        (m2.world().human(npc2).unwrap().runtime.pose_pos[1] - 1.25).abs() < 1e-4,
        "HUMAN_LOOKTOFRAME mode=0 must use exact frame world_pos with NO +1.7 Y offset"
    );
    assert_eq!(m2.world().human(npc3).unwrap().look_frame(), None);
    assert_eq!(
        m2.session
            .gameplay_tick
            .mission_scripts
            .m62
            .entity_look_jobs
            .get(&npc2.identity())
            .map(|j| j.remaining_ms),
        Some(2000 - 16),
        "EntityBackLook starts 2000ms timer and ticks down"
    );
    // Advance past 2000ms so BackLook completes and sets ESCRIPTF_JOB_DONE2.
    let mut scripts = std::mem::take(&mut m2.session.gameplay_tick.mission_scripts);
    m2.session.tick_m62_setpieces(&mut scripts, 2000);
    m2.session.gameplay_tick.mission_scripts = scripts;
    assert!(
        m2.world()
            .entity_process_state(npc2)
            .unwrap()
            .process_flags
            & ESCRIPTF_JOB_DONE2
            != 0,
        "EntityBackLook expiry must set ESCRIPTF_JOB_DONE2"
    );

    m2.finish();
}

#[test]
fn m63_derived_airplane_wagon_turnout_live_sync_and_zero_leak_teardown() {
    use crate::derived_scene_actors::{
        TurnoutRailState, ACTOR_AIRPLANE, ACTOR_TURNOUT, ACTOR_WAGON,
    };

    let mut m = TestMission::open("m63-derived-sync", b"end\n");
    let primary = m
        .session
        .arena
        .scene_primary_sector(m.scene)
        .unwrap()
        .frame();

    // 1. Spawn real derived `ActorVtable::Airplane` with custom CT_ACTORDATA & `vrt`/`on_vrt` frames.
    let (plane, plane_frame) = m62_spawn_named(
        &mut m,
        ACTOR_AIRPLANE,
        b"plane_m63",
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    assert_eq!(m.world().state(plane).unwrap().vtable, ActorVtable::Airplane);
    let vrt = m62_spawn_child_frame(&mut m, plane_frame, b"vrt1", [0.0, 0.0, 2.0]);
    let on_vrt = m62_spawn_child_frame(&mut m, plane_frame, b"on_vrt1", [0.0, 0.0, 2.0]);
    m.session.arena.set_frame_on(vrt, 1).unwrap();
    m.session.arena.set_frame_on(on_vrt, 0).unwrap();
    {
        let p = m.world_mut().airplane_mut(plane).unwrap();
        p.acceleration = 12.0;
        p.max_speed = 40.0;
        p.max_energy = 500.0;
        p.taxi_speed = 8.0;
        p.apply_game_init(
            vec![(vrt, true)],
            vec![(on_vrt, false)],
            Some([0.0, 0.0, 1.0]),
            [None; 4],
        );
    }

    // 2. Spawn real derived `ActorVtable::Turnout` with `rail1`/`rail2` frames.
    let (turnout, _turnout_frame) = m62_spawn_named(
        &mut m,
        ACTOR_TURNOUT,
        b"turnout_m63",
        [0.0, 0.0, 10.0],
        [0.0, 0.0, 1.0],
    );
    assert_eq!(m.world().state(turnout).unwrap().vtable, ActorVtable::Turnout);
    let rail1 = m62_spawn_child_frame(&mut m, primary, b"rail1", [0.0, 0.0, 10.0]);
    let rail2 = m62_spawn_child_frame(&mut m, primary, b"rail2", [2.0, 0.0, 10.0]);
    m.session.arena.set_frame_on(rail1, 1).unwrap();
    m.session.arena.set_frame_on(rail2, 0).unwrap();
    {
        let t = m.world_mut().turnout_mut(turnout).unwrap();
        t.max_angle = 0.5;
        t.turn_speed = 0.05;
        t.apply_game_init(Some((rail1, true)), Some((rail2, false)));
        assert!(t.start_switch());
        assert_eq!(t.state, TurnoutRailState::ToRail2);
    }

    // 3. Spawn real derived `ActorVtable::Wagon` with a `kolo01` wheel frame.
    let (wagon, wagon_frame) = m62_spawn_named(
        &mut m,
        ACTOR_WAGON,
        b"wagon_m63",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    assert_eq!(m.world().state(wagon).unwrap().vtable, ActorVtable::Wagon);
    let wheel = m62_spawn_child_frame(&mut m, wagon_frame, b"kolo01", [0.0, 0.4, 1.0]);
    {
        let w = m.world_mut().wagon_mut(wagon).unwrap();
        w.apply_game_init([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], vec![wheel], 2.0);
        w.drive_speed = 4.0;
    }

    // Start airplane via script (`AIRPLANE_START` + `AIRPLANESHOWDAMAGE`) and tick.
    let (ctrl, _) = m62_spawn_named(
        &mut m,
        ACTOR_ENTITY,
        b"ctrl_m63",
        [0.0, 0.0, -5.0],
        [0.0, 0.0, 1.0],
    );
    m62_attach_entity_program(
        &mut m,
        ctrl,
        b"commandblock 1\ndim_act 2\nfindactor 0, \"plane_m63\"\nfindactor 1, \"wagon_m63\"\nairplane_start 0, 1, 30.0\nairplaneshowdamage 0, 1\nwagon_setevent 1, 77\ncommandblock 0\nend\n",
    );
    m.tick(false);
    // Tick turnout until switch finishes (`ToRail2` -> `Rail2`) & airplane accelerates.
    let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
    m.session.tick_m62_setpieces(&mut scripts, 50);
    m.session.gameplay_tick.mission_scripts = scripts;

    {
        let p = m.world().airplane(plane).unwrap();
        assert!(p.active_flight);
        assert!(p.show_damage);
        assert!(p.speed > 8.0, "airplane must accelerate using CT_ACTORDATA");
        assert!(p.show_on_vrt && !p.show_vrt);
    }
    {
        let t = m.world().turnout(turnout).unwrap();
        assert_eq!(t.state, TurnoutRailState::Rail2);
        assert!(t.switched);
        assert!(!m.session.arena.graph.frame_is_on(rail1).unwrap());
        assert!(m.session.arena.graph.frame_is_on(rail2).unwrap());
    }
    {
        let w = m.world().wagon(wagon).unwrap();
        assert_eq!(w.event_id, 77);
    }

    // Teardown calls `derived_scene_actor_game_done` and restores rail/propeller visibility with zero leaks.
    m.finish();
}
