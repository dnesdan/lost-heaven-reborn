// The detector and a recording's GlobalProgramRun share the very same
// generator, rail and car owners. There is no separate script-visible bit.
use super::*;
use crate::mission_load_session::{
    city_tick::{ActivePedestrianState, ActiveTrafficCarState},
    game_tick::{script_actions::tests as scene_actors, tests::spawn_dummy_actor},
};
use crate::traffic_car_actor::TrafficCarElement;
use crate::vehicle_small_accessors::VLIGHT_MAIN;

fn tick(session: &mut MissionLoadSession) {
    session.tick_cutscene_scene_frame(16).unwrap();
    let scripts = &session.gameplay_tick.mission_scripts;
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert_eq!(scripts.global_init_frontier, None);
}

#[test]
fn actor_hides_live_traffic_and_a_recorded_program_reactivates_only_active_slots() {
    let fixture = ScriptTestFixture::new("traffic-record");
    fixture.write("records/show.rep", &recording(&[(24, b"Show")]));
    let mut s = open(
        &fixture,
        b"commandblock 1\nsetcitytrafficvisible 0\nrecloadfull \"show\"\nrecwaitforend\ncommandblock 0",
        &[(b"Show", b"commandblock 1\nsetcitytrafficvisible 1\ncommandblock 0")],
    );
    let scene = s.scene().unwrap().unwrap();
    s.traffic_generator.set_visible(true).unwrap();
    s.game_inline.set_night_mission(true);
    let pos = [8., 0., 10.];
    let dir = [0., 0., 1.];
    let (generator, ped) = spawn_dummy_actor(&mut s, scene, 18, [2., 0., 2.], dir);
    let (car, frame) = scene_actors::add_car(&mut s, scene, pos);
    let state = s
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_mut(car)
        .unwrap();
    state.set_dynamic_colls_on(true, true);
    let lights = state.light_requests().unwrap();
    state.store_light_requests(lights | VLIGHT_MAIN).unwrap();
    s.traffic_car_statics
        .v_elems_external
        .push(TrafficCarElement {
            active: true,
            frame: Some(frame),
            car: Some(car),
            ..Default::default()
        });
    let city = &mut s.gameplay_tick.city_tick;
    city.traffic_cars.push(ActiveTrafficCarState {
        pool_index: 0,
        frame,
        car_actor: Some(car),
        from_id: 0,
        to_id: 1,
        seg_progress: 0.,
        seg_length: 10.,
        pos,
        dir,
        speed_mps: 0.,
        target_speed_mps: 0.,
        lane_offset_m: 0.,
        wheel_spin_rad: 0.,
        wheel_frames: Vec::new(),
    });
    city.pedestrians.push(ActivePedestrianState {
        generator,
        element_index: 0,
        frame: ped,
        origin: [2., 0., 2.],
        waypoints: Vec::new(),
        waypoint_idx: 0,
        pos: [2., 0., 2.],
        yaw: 0.,
        speed_mps: 0.,
        is_walking_anim: false,
        defeated: false,
        hit_anim_ms: 0,
    });
    s.sync_pedestrian_combat_target(0).unwrap().health = 47;
    let unused = s.arena.create_dummy_frame().unwrap();
    s.arena.set_frame_on(unused, 0).unwrap();
    s.traffic_car_statics
        .v_elems_external
        .push(TrafficCarElement {
            frame: Some(unused),
            ..Default::default()
        });
    for visible in [false, true] {
        tick(&mut s);
        assert_eq!(s.city_traffic_visible(), visible);
        assert_eq!(s.traffic_generator.tick().all_visible(), visible);
        assert_eq!(s.railway_globals.salina_v_kine, !visible);
        assert_eq!(s.arena.graph.frame_is_on(ped).unwrap(), visible);
        assert_eq!(s.arena.graph.frame_is_on(frame).unwrap(), visible);
        assert!(!s.arena.graph.frame_is_on(unused).unwrap());
        let state = s.loader().unwrap().content.actors.world.car(car).unwrap();
        assert_eq!(state.dynamic_colls_on(), visible);
        assert!(state.dynamic_colls_unknown());
        assert_eq!(s.visible_traffic_cars().len(), usize::from(visible));
        assert_eq!(s.live_vehicle_frames().contains(&frame), visible);
        let targets = &s.gameplay_tick.combat_targets;
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].health, 47);
        assert_eq!(
            crate::combat_gameplay::CombatState::ray_hit_test_xz([2., 0.], 0.0, 5., targets),
            visible.then_some(0),
        );
        assert_eq!(state.light_requests().unwrap() & VLIGHT_MAIN != 0, visible);
    }
    assert_eq!(s.gameplay_tick.cutscene_host.recorder.programs.last, 0);
    s.traffic_car_statics.v_elems_external.clear();
    s.gameplay_tick.city_tick.traffic_cars.clear();
    s.gameplay_tick.city_tick.pedestrians.clear();
    s.arena.release(unused).unwrap();
    scene_actors::remove_car(&mut s, car);
    close(s);
}

#[test]
fn repeated_hides_still_reach_the_car_pool_and_railways() {
    let fixture = ScriptTestFixture::new("traffic-duplicate");
    let mut s = open(
        &fixture,
        b"commandblock 1\nsetcitytrafficvisible 0\ncommandblock 0\nsetcitytrafficvisible 0\nwait 5000",
        &[],
    );
    // A repeat still writes the two vehicle flags, even though the
    // pedestrian generator's early return takes effect.
    tick(&mut s);
    assert!(!s.city_traffic_visible());
    s.traffic_car_statics.scipni_vcil = false;
    s.railway_globals.set_salina_v_kine(false);
    tick(&mut s);
    assert!(!s.city_traffic_visible());
    assert!(s.railway_globals.salina_v_kine);
    close(s);
}
