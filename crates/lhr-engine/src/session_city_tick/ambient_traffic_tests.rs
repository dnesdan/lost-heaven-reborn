use super::*;
use crate::mission_load_session::collision_response::{
    resolve_vehicle_move, VEHICLE_DEFAULT_HALF_LENGTH_M, VEHICLE_DEFAULT_HALF_WIDTH_M,
};
use crate::road_network::{
    emit_chain, RoadLink, RoadNode, ROAD_SUBLANES, ROAD_SUBLANE_COUNT_OFFSET, ROAD_SUBLANE_STRIDE,
};
use crate::sledovacka::{ROAD_LANE_TYPE_INNER, ROAD_LANE_TYPE_SIDE, ROAD_LANE_TYPE_TRAFFIC};

fn crossing(x: f32, z: f32, exits: &[(u16, u16)]) -> RoadNode {
    RoadNode {
        bytes: build_road_node([x, 0.0, z], 12.0, exits),
    }
}

fn link(x: f32, z: f32, a: u16, b: u16) -> RoadLink {
    RoadLink {
        bytes: build_road_link([x, 0.0, z], 12.0, a, b),
    }
}

fn car(
    net: &RoadNetwork,
    pool_index: usize,
    from: u16,
    to: u16,
    progress: f32,
    lane: f32,
) -> ActiveTrafficCarState {
    let a = road_point_position(net, from).unwrap();
    let b = road_point_position(net, to).unwrap();
    let length = dist_sq_3d(a, b).sqrt();
    let (pos, dir) = compute_segment_pose(a, b, progress, length, lane);
    ActiveTrafficCarState {
        frame: FrameKey(pool_index as u32),
        pool_index,
        car_actor: None,
        from_id: from,
        to_id: to,
        seg_progress: progress,
        seg_length: length,
        pos,
        dir,
        speed_mps: TRAFFIC_SPEED_MAX_MPS,
        target_speed_mps: TRAFFIC_SPEED_MAX_MPS,
        lane_offset_m: lane,
        wheel_spin_rad: 0.0,
        wheel_frames: Vec::new(),
    }
}

fn advance(
    net: &RoadNetwork,
    cars: &mut [ActiveTrafficCarState],
    player: Option<ambient_traffic::Obstacle>,
    ms: u32,
    rng: &mut u32,
) {
    let mut occupied: Vec<_> = cars
        .iter()
        .map(|car| ambient_traffic::Obstacle::traffic(car, Some(net)))
        .collect();
    let collision = GameCollision::default();
    for (index, car) in cars.iter_mut().enumerate() {
        ambient_traffic::drive(
            car,
            net,
            &collision,
            &occupied,
            index,
            player,
            false,
            ms as f32 * 0.001,
            rng,
        );
        occupied[index].commit(car);
    }
}

#[test]
fn ambient_spawns_and_turns_require_directed_traffic_lanes_through_the_whole_chain() {
    // Two access links lie closest to the anchor. One direction is inner
    // only, the reverse still has a first point and type 2 but no terminal.
    let mut net = RoadNetwork {
        nodes: vec![
            crossing(0.0, -40.0, &[(0x8000, 1)]),
            crossing(0.0, 0.0, &[(0x8001, 2), (0x8002, 3), (4, 4)]),
            crossing(0.0, 40.0, &[]),
            crossing(40.0, 0.0, &[(0x8003, 1)]),
            crossing(-40.0, 0.0, &[(1, 1)]),
        ],
        links: vec![
            link(0.0, -20.0, 0, 1),
            link(0.0, 20.0, 2, 1),
            link(10.0, 0.0, 1, 0x8003),
            link(25.0, 0.0, 3, 0x8002),
            link(21.0, 1.0, 2, 3), // Orphan geometry is not a connection.
        ],
    };
    let first = ROAD_SUBLANE_COUNT_OFFSET + 2;
    net.nodes[1].bytes[first] = ROAD_LANE_TYPE_INNER;
    net.nodes[1].bytes[first + ROAD_SUBLANE_STRIDE] = ROAD_LANE_TYPE_TRAFFIC;
    net.nodes[1].bytes[first + ROAD_LANE_STRIDE] = ROAD_LANE_TYPE_INNER;
    net.nodes[1].bytes[first + 2 * ROAD_LANE_STRIDE] = ROAD_LANE_TYPE_SIDE;
    net.nodes[3].set_lane_terminal(0, ROAD_INVALID_NODE);
    let mut segments: Vec<_> = collect_candidate_road_segments(&net, [21.0, 0.0, 0.0])
        .iter()
        .map(|s| (s.from_id, s.to_id))
        .collect();
    segments.sort_unstable();
    assert_eq!(
        segments,
        [(0, 0x8000), (1, 0x8001), (4, 1), (0x8000, 1), (0x8001, 2)]
    );
    for mut seed in 1..=16 {
        let mut cars = [car(&net, 0, 0x8000, 1, 19.9, TRAFFIC_LANE_OFFSET_M)];
        advance(&net, &mut cars, None, 60, &mut seed);
        assert_eq!((cars[0].from_id, cars[0].to_id), (1, 0x8001));
    }
    // The very same road is still available to the script path owner.
    let mut path = Vec::new();
    emit_chain(&net, 1, 0x8002, &mut path, ROAD_INVALID_NODE, 3).unwrap();
    assert_eq!(path, [1, 0x8002, 0x8003, 3]);
}

#[test]
fn missing_mismatched_and_disconnected_traffic_chains_do_not_spawn_partial_paths() {
    let mut net = RoadNetwork {
        nodes: vec![
            crossing(0.0, 0.0, &[(0x8000, 1)]),
            crossing(0.0, 30.0, &[]),
            crossing(30.0, 0.0, &[]),
        ],
        links: vec![],
    };
    for (a, b) in [
        (0, ROAD_INVALID_NODE),
        (0, 2),
        (1, 2),
        (0, 0x8000),
        (0, 0x8abc),
    ] {
        net.links = vec![link(0.0, 15.0, a, b)];
        assert!(collect_candidate_road_segments(&net, [0.0; 3]).is_empty());
    }
}

#[test]
fn a_full_road_does_not_waive_player_or_pool_clearance() {
    let net = RoadNetwork {
        nodes: vec![crossing(0.0, 0.0, &[(1, 1)]), crossing(0.0, 20.0, &[])],
        links: Vec::new(),
    };
    let candidates = collect_candidate_road_segments(&net, [0.0; 3]);
    let select = |player, active: &[ActiveTrafficCarState], staged: &[ActiveTrafficCarState]| {
        let mut rng = DEFAULT_PRNG_SEED;
        select_traffic_spawn_candidate(
            &net,
            &GameCollision::default(),
            &candidates,
            0,
            player,
            active,
            staged,
            &mut rng,
        )
    };
    assert!(select(None, &[], &[]).is_some());
    assert!(select(Some([0.0, 0.0, 10.0]), &[], &[]).is_none());
    let front = car(&net, 0, 0, 1, 15.0, TRAFFIC_LANE_OFFSET_M);
    let rear = car(&net, 1, 0, 1, 5.0, TRAFFIC_LANE_OFFSET_M);
    assert!(select(None, &[front], &[rear]).is_none());
}

fn straight() -> RoadNetwork {
    RoadNetwork {
        nodes: vec![
            crossing(0.0, 0.0, &[(1, 1)]),
            crossing(0.0, 100.0, &[(0, 0)]),
        ],
        links: Vec::new(),
    }
}

#[test]
fn an_unclassified_exit_does_not_open_a_reverse_lane_on_a_typed_network() {
    let mut net = straight();
    for kind in [0, u8::MAX] {
        for i in 0..ROAD_SUBLANES {
            net.nodes[1].bytes[ROAD_SUBLANE_COUNT_OFFSET + 2 + i * ROAD_SUBLANE_STRIDE] = kind;
        }
        let segments = collect_candidate_road_segments(&net, [0.0; 3]);
        assert_eq!(segments.len(), 1);
        assert_eq!((segments[0].from_id, segments[0].to_id), (0, 1));
        let mut cars = [car(&net, 0, 0, 1, 99.95, TRAFFIC_LANE_OFFSET_M)];
        let mut rng = DEFAULT_PRNG_SEED;
        advance(&net, &mut cars, None, 60, &mut rng);
        assert_eq!((cars[0].from_id, cars[0].to_id), (0, 1));
        assert_eq!(cars[0].seg_progress, 100.0);
        assert_eq!(cars[0].speed_mps, 0.0);
    }
}

#[test]
fn a_blocked_turn_waits_then_crosses_the_lane_offset_within_the_step_budget() {
    let net = RoadNetwork {
        nodes: vec![
            crossing(0.0, -40.0, &[(1, 1)]),
            crossing(0.0, 0.0, &[(2, 2)]),
            crossing(40.0, 0.0, &[]),
        ],
        links: Vec::new(),
    };
    // Outside the inbound lane but obstructing the new heading.
    let parked = ambient_traffic::Obstacle::player([-1.6, 0.0, 0.0], Some([1.0, 0.0, 0.0]));
    for ms in [16, 60, 83] {
        let mut rng = DEFAULT_PRNG_SEED;
        let mut cars = [car(&net, 0, 0, 1, 40.0, TRAFFIC_LANE_OFFSET_M)];
        let start = cars[0].pos;
        advance(&net, &mut cars, Some(parked), ms, &mut rng);
        assert_eq!(cars[0].pos, start);
        assert_eq!((cars[0].from_id, cars[0].to_id), (0, 1));
        assert_eq!(cars[0].seg_progress, 40.0);
        assert_eq!(cars[0].speed_mps, 0.0);
        for _ in 0..(2_000 / ms) {
            let before = cars[0].pos;
            advance(&net, &mut cars, None, ms, &mut rng);
            let budget = cars[0].speed_mps * ms as f32 * 0.001;
            assert!(dist_sq_xz(cars[0].pos, before).sqrt() <= budget + 0.001);
        }
        assert_eq!((cars[0].from_id, cars[0].to_id), (1, 2));
        assert!(cars[0].pos[0] > 4.0);
        assert_eq!(cars[0].pos[2], -TRAFFIC_LANE_OFFSET_M);
    }
}

#[test]
fn a_close_follower_can_still_let_the_lead_car_pull_away_on_a_bend() {
    let net = straight();
    for (x, z, yaw) in [(0.0, 45.86, 0.0), (-2.15, 46.27, PI / 6.0)] {
        let mut rng = DEFAULT_PRNG_SEED;
        let mut cars = [car(&net, 0, 0, 1, 50.0, 0.0)];
        cars[0].speed_mps = 0.0;
        let rear = ambient_traffic::Obstacle::player([x, 0.0, z], Some(direction_from_yaw(yaw)));
        advance(&net, &mut cars, Some(rear), 16, &mut rng);
        assert!(cars[0].pos[2] > 50.0);
    }
}

#[test]
fn ambient_car_stops_outside_a_stationary_vehicle_but_actual_impacts_still_register() {
    let net = straight();
    let collision = GameCollision::default();
    for ms in [16, 60, 83] {
        for yaw in [PI, PI - 0.35] {
            let mut cars = [car(&net, 0, 0, 1, 37.0, TRAFFIC_LANE_OFFSET_M)];
            let parked = [TRAFFIC_LANE_OFFSET_M + 0.5, 0.0, 50.0];
            let player = ambient_traffic::Obstacle::player(parked, Some(direction_from_yaw(yaw)));
            let mut rng = DEFAULT_PRNG_SEED;
            for _ in 0..(5_000 / ms) {
                advance(&net, &mut cars, Some(player), ms, &mut rng);
                let result = resolve_vehicle_move(
                    &collision,
                    parked,
                    parked,
                    yaw,
                    0.0,
                    VEHICLE_DEFAULT_HALF_WIDTH_M,
                    VEHICLE_DEFAULT_HALF_LENGTH_M,
                    &cars,
                    None,
                    None,
                );
                assert!(!result.hit_traffic);
                assert_eq!(result.pos, parked);
            }
            assert!(cars[0].pos[2] > 45.0);
            assert!(cars[0].speed_mps < 0.01);
            let hit = resolve_vehicle_move(
                &collision,
                parked,
                [parked[0], 0.0, 48.0],
                yaw,
                8.0,
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
                &cars,
                None,
                None,
            );
            assert!(hit.hit_traffic);
            assert_eq!(hit.vehicle_contact.unwrap().frame, cars[0].frame);
        }
    }
}

#[test]
fn approaching_drivers_cannot_both_use_the_same_gap_and_adjacent_lanes_stay_open() {
    let net = straight();
    for ms in [16, 60, 83] {
        let mut rng = DEFAULT_PRNG_SEED;
        let mut cars = [car(&net, 0, 0, 1, 47.5, 0.0), car(&net, 1, 1, 0, 47.5, 0.0)];
        for _ in 0..40 {
            advance(&net, &mut cars, None, ms, &mut rng);
            assert!(cars[1].pos[2] - cars[0].pos[2] >= 2.0 * VEHICLE_DEFAULT_HALF_LENGTH_M);
        }
        assert!(cars.iter().all(|c| c.speed_mps < 0.01));
        let mut passing = [
            car(&net, 0, 0, 1, 47.5, TRAFFIC_LANE_OFFSET_M),
            car(&net, 1, 1, 0, 47.5, TRAFFIC_LANE_OFFSET_M),
        ];
        let bridge = ambient_traffic::Obstacle::player(
            [TRAFFIC_LANE_OFFSET_M, 5.0, 50.0],
            Some([0.0, 0.0, 1.0]),
        );
        for _ in 0..(1_000 / ms) {
            advance(&net, &mut passing, Some(bridge), ms, &mut rng);
        }
        assert!(passing[0].pos[2] > passing[1].pos[2]);
        assert!(passing.iter().all(|c| c.speed_mps == TRAFFIC_SPEED_MAX_MPS));
    }
}

#[test]
fn disabled_pool_car_loses_right_of_way_but_keeps_its_footprint() {
    let fixture = TestFixture::new("traffic-wreck-crossing");
    let nodes = [
        crossing(0.0, -40.0, &[(1, 1)]).bytes,
        crossing(0.0, 0.0, &[(2, 2)]).bytes,
        crossing(0.0, 80.0, &[]).bytes,
        crossing(-40.0, 0.0, &[(1, 1)]).bytes,
    ];
    fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &[]));
    let (mut session, scene, _) = open_city_test_session(&fixture);
    let (near, near_frame, _) = attach_pooled_traffic_car(&mut session, scene, false);
    let (far, far_frame, _) = attach_pooled_traffic_car(&mut session, scene, false);
    let mut city = CityTickState::default();
    let tick = |session: &mut MissionLoadSession, city: &mut CityTickState| {
        assert_eq!(
            tick_city_actors(session, city, 50)
                .unwrap()
                .traffic_cars_active,
            2
        );
    };
    tick(&mut session, &mut city);
    let net = session.roads.network().unwrap();
    let stopped = ActiveTrafficCarState {
        frame: near_frame,
        car_actor: Some(near),
        speed_mps: 0.0,
        target_speed_mps: 0.0,
        ..car(net, 0, 3, 1, 31.0, 0.0)
    };
    let approaching = ActiveTrafficCarState {
        frame: far_frame,
        car_actor: Some(far),
        ..car(net, 1, 0, 1, 29.0, 0.0)
    };
    let following = ActiveTrafficCarState {
        frame: far_frame,
        car_actor: Some(far),
        ..car(net, 1, 3, 1, 24.0, 0.0)
    };
    city.traffic_cars[0] = stopped;
    city.traffic_cars[1] = approaching.clone();
    // At 11 m the second driver yields to the live approach 9 m away,
    // including when that car is momentarily stopped.
    for _ in 0..40 {
        tick(&mut session, &mut city);
    }
    assert_eq!(city.traffic_cars[0].pos, [-9.0, 0.0, 0.0]);
    assert!(city.traffic_cars[1].pos[2] <= -TRAFFIC_YIELD_DIST_M);
    assert_eq!(city.traffic_cars[1].speed_mps, 0.0);
    session
        .script_car_explosion(
            &mut crate::mission_load_session::MissionScriptTickState::new(),
            &mut crate::mission_load_session::MissionScriptTickReport::default(),
            near,
        )
        .unwrap();
    assert!(session.gameplay_tick.vehicle_disabled(near_frame));
    city.traffic_cars[1] = approaching;
    for _ in 0..80 {
        tick(&mut session, &mut city);
    }
    assert_eq!(city.traffic_cars[0].pos, [-9.0, 0.0, 0.0]);
    assert_eq!(city.traffic_cars[1].to_id, 2);
    assert!(city.traffic_cars[1].pos[2] > 10.0);

    // Approaching the same wreck from behind must still stop at its bumper.
    city.traffic_cars[1] = following;
    for _ in 0..40 {
        tick(&mut session, &mut city);
        assert!(city.traffic_cars[1].pos[0] <= -9.0 - 2.0 * VEHICLE_DEFAULT_HALF_LENGTH_M);
    }
    assert!(city.traffic_cars[1].pos[0] > -16.0);
    assert!(city.traffic_cars[1].speed_mps < 0.01);
    release_city_tick_state(&mut session, &mut city);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn competing_approaches_clear_the_crossing_instead_of_blocking_each_other() {
    check_merge([0.0, 80.0], 1);
    check_merge([64.0, -48.0], 0);
    check_merge([56.0, -56.0], 0);
}

fn check_merge(exit: [f32; 2], first: usize) {
    let net = RoadNetwork {
        nodes: vec![
            crossing(0.0, -40.0, &[(0x8000, 1)]),
            crossing(0.0, 0.0, &[(2, 2)]),
            crossing(exit[0], exit[1], &[]),
            crossing(-40.0, 0.0, &[(1, 1)]),
        ],
        links: vec![link(0.0, -3.0, 0, 1)],
    };
    for ms in [16, 60, 83] {
        let mut rng = DEFAULT_PRNG_SEED;
        let mut cars = [
            car(&net, first, 3, 1, 29.0, TRAFFIC_LANE_OFFSET_M),
            car(&net, 1 - first, 0, 0x8000, 29.0, TRAFFIC_LANE_OFFSET_M),
        ];
        for _ in 0..(5_000 / ms) {
            advance(&net, &mut cars, None, ms, &mut rng);
            let contact = resolve_vehicle_move(
                &GameCollision::default(),
                cars[0].pos,
                cars[0].pos,
                cars[0].dir[0].atan2(cars[0].dir[2]),
                0.0,
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
                &cars[1..],
                None,
                None,
            );
            assert!(!contact.hit_traffic);
        }
        assert!(cars.iter().all(|c| c.to_id == 2 && c.seg_progress > 10.0));
        assert!(cars[first].seg_progress > cars[1 - first].seg_progress);
    }
}
