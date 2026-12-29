use super::*;
use crate::actor_world::TrafficGameInitOwners;
use crate::animation_set_keys::ANIMF_ROT;
use crate::frame_camera::CameraKey;
use crate::game_camera_projection::GameCameraProjection;
use crate::host_message_pump::HostMessagePumpMode;
use crate::host_scene_adapters::InspectionScreen;
use crate::indicators::{IndicatorsState, TimerClock};
use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
use crate::mission_load_session::MissionOwnedCounts;
use crate::mission_open_order::{OpenAttempt, OpenResult};
use crate::model_loading::ModelError;
use crate::road_network::{
    ROAD_LANE_FLAG_OFFSET, ROAD_LANE_NEIGHBOR_OFFSET, ROAD_LANE_STRIDE, ROAD_LINK_ENDPOINT_OFFSET,
    ROAD_LINK_SIZE, ROAD_NODE_SIZE, ROAD_VERSION,
};
use crate::scene_ownership::SceneKey;
use crate::scene_projection::SceneRenderBackend;
use crate::traffic_car_actor::driver::AiDriver;
use crate::traffic_car_actor::TrafficCarElement;

mod ambient_traffic_tests {
    include!("session_city_tick/ambient_traffic_tests.rs");
}

mod script_locomotion_tests {
    include!("session_city_tick/script_locomotion_tests.rs");
}

mod script_vehicle_tests {
    include!("session_city_tick/script_vehicle_tests.rs");
}

mod script_explosion {
    include!("session_city_tick/script_explosion_tests.rs");
}

struct TestFixture(std::path::PathBuf);

impl TestFixture {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "lhr-city-tick-{tag}-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(path.join("missions/mise01")).unwrap();
        std::fs::create_dir_all(path.join("Models")).unwrap();
        Self(path)
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let full = self.0.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, bytes).unwrap();
    }
}

impl Drop for TestFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct DummyDevice;

impl SceneRenderBackend for DummyDevice {
    fn render_scene(&mut self, _arena: &ModelArena, _scene: SceneKey) -> Result<u32, ModelError> {
        Ok(0)
    }
}

impl LoadingScreenDevice for DummyDevice {
    fn set_alpha_blend_state(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn present_loading_screen(&mut self, _frame: LoadingScreenFrame<'_>) -> Result<(), String> {
        Ok(())
    }
}

fn frame_prefix(kind: u8, parent: u16, name: &[u8]) -> Vec<u8> {
    let mut bytes = vec![kind];
    bytes.extend(parent.to_le_bytes());
    for value in [0.0f32, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.push(0);
    bytes.push(u8::try_from(name.len()).unwrap());
    bytes.extend(name);
    bytes.push(0);
    bytes
}

fn dummy_frame_bytes(name: &[u8]) -> Vec<u8> {
    let mut bytes = frame_prefix(6, 0, name);
    bytes.extend([0u8; 24]);
    bytes
}

fn four_ds(frames: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = b"4DS\0".to_vec();
    bytes.extend(29u16.to_le_bytes());
    bytes.extend([0u8; 8]);
    bytes.extend(0u16.to_le_bytes());
    bytes.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
    for frame in frames {
        bytes.extend(frame);
    }
    bytes.push(0);
    bytes
}

fn minimal_scene2() -> Vec<u8> {
    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
            payload,
        ]
        .concat()
    }
    chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]))
}

fn build_road_node(pos: [f32; 3], speed: f32, lanes: &[(u16, u16)]) -> [u8; ROAD_NODE_SIZE] {
    let mut buf = [0u8; ROAD_NODE_SIZE];
    buf[0..4].copy_from_slice(&pos[0].to_le_bytes());
    buf[4..8].copy_from_slice(&pos[1].to_le_bytes());
    buf[8..12].copy_from_slice(&pos[2].to_le_bytes());
    buf[ROAD_NODE_SNAP_OFFSET..ROAD_NODE_SNAP_OFFSET + 4].copy_from_slice(&speed.to_le_bytes());
    for lane in 0..ROAD_LANES {
        let (flag, nbr) = lanes
            .get(lane)
            .copied()
            .unwrap_or((ROAD_INVALID_NODE, ROAD_INVALID_NODE));
        buf[ROAD_LANE_FLAG_OFFSET + lane * 2..ROAD_LANE_FLAG_OFFSET + lane * 2 + 2]
            .copy_from_slice(&flag.to_le_bytes());
        let nbr_off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
        buf[nbr_off..nbr_off + 2].copy_from_slice(&nbr.to_le_bytes());
        if nbr != ROAD_INVALID_NODE {
            let sub = crate::road_network::ROAD_SUBLANE_COUNT_OFFSET + lane * ROAD_LANE_STRIDE;
            buf[sub + 2] = crate::sledovacka::ROAD_LANE_TYPE_TRAFFIC;
            buf[sub + 4..sub + 8].copy_from_slice(&(2.0 * TRAFFIC_LANE_OFFSET_M).to_le_bytes());
        }
    }
    buf
}

fn build_road_link(pos: [f32; 3], speed: f32, e0: u16, e1: u16) -> [u8; ROAD_LINK_SIZE] {
    let mut buf = [0u8; ROAD_LINK_SIZE];
    buf[0..4].copy_from_slice(&pos[0].to_le_bytes());
    buf[4..8].copy_from_slice(&pos[1].to_le_bytes());
    buf[8..12].copy_from_slice(&pos[2].to_le_bytes());
    buf[ROAD_LINK_SNAP_OFFSET..ROAD_LINK_SNAP_OFFSET + 4].copy_from_slice(&speed.to_le_bytes());
    buf[ROAD_LINK_ENDPOINT_OFFSET..ROAD_LINK_ENDPOINT_OFFSET + 2]
        .copy_from_slice(&e0.to_le_bytes());
    buf[ROAD_LINK_ENDPOINT_OFFSET + 2..ROAD_LINK_ENDPOINT_OFFSET + 4]
        .copy_from_slice(&e1.to_le_bytes());
    buf
}

fn build_road_bin(nodes: &[[u8; ROAD_NODE_SIZE]], links: &[[u8; ROAD_LINK_SIZE]]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&ROAD_VERSION.to_le_bytes());
    out.extend_from_slice(&(nodes.len() as u32).to_le_bytes());
    for n in nodes {
        out.extend_from_slice(n);
    }
    out.extend_from_slice(&(links.len() as u32).to_le_bytes());
    for l in links {
        out.extend_from_slice(l);
    }
    out
}

type CheckNodeSpec = ([f32; 3], u16, Vec<(u16, u16, f32)>);

fn build_check_bin(nodes: &[CheckNodeSpec]) -> Vec<u8> {
    let mut out = 0x01ab_cedfu32.to_le_bytes().to_vec();
    out.extend_from_slice(&(nodes.len() as u32).to_le_bytes());
    for (idx, (pos, flags, conns)) in nodes.iter().enumerate() {
        let mut rec = [0u8; 30];
        rec[0..4].copy_from_slice(&pos[0].to_le_bytes());
        rec[4..8].copy_from_slice(&pos[1].to_le_bytes());
        rec[8..12].copy_from_slice(&pos[2].to_le_bytes());
        rec[12..14].copy_from_slice(&flags.to_le_bytes());
        rec[14..16].copy_from_slice(&(idx as u16).to_le_bytes());
        let count = u8::try_from(conns.len()).unwrap();
        rec[28] = count;
        rec[29] = count;
        out.extend_from_slice(&rec);
    }
    for (_, _, conns) in nodes {
        for &(target, cflags, dist) in conns {
            out.extend_from_slice(&target.to_le_bytes());
            out.extend_from_slice(&cflags.to_le_bytes());
            out.extend_from_slice(&dist.to_le_bytes());
        }
    }
    out
}

fn open_city_test_session(fixture: &TestFixture) -> (MissionLoadSession, SceneKey, CameraKey) {
    fixture.write("tables/version.txt", b"en");
    let mut language = vec![0; 56 + 256 * 2];
    language[..4].copy_from_slice(b"Lang");
    language[4..6].copy_from_slice(b"en");
    fixture.write("tables/lang_en.def", &language);
    fixture.write("missions/mise01/scene.4ds", &four_ds(&[]));
    fixture.write("missions/mise01/scene2.bin", &minimal_scene2());
    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    session
        .install_indicators(IndicatorsState::constructed(TimerClock {
            hour: 9,
            minute: 0,
            second: 0,
        }))
        .unwrap();
    session.select_loading_menu_startup_language().unwrap();
    session.create_loading_indicator_assets().unwrap();
    let mut screen = InspectionScreen {
        size: [800, 600],
        viewport: [0, 0, 800, 600],
    };
    assert_eq!(
        session.open_source_in_order(
            &mut OpenAttempt::default(),
            "mise01",
            false,
            &[b"Models"],
            GameCameraProjection {
                global_mode: 0,
                screen_flag_46f4: false,
            },
            &mut screen,
            &mut DummyDevice,
        ),
        Ok(OpenResult::Opened)
    );
    let scene = session.scene().unwrap().unwrap();
    let cam = session
        .driver
        .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
        .unwrap();
    session
        .arena
        .scene_set_active_camera(scene, Some(cam))
        .unwrap();
    session.arena.release(cam.frame()).unwrap();
    (session, scene, cam)
}

fn spawn_dummy_actor(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    actor_kind: u32,
    name: Option<&[u8]>,
    pos: [f32; 3],
    dir: [f32; 3],
) -> (ActorReferenceId, FrameKey) {
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let actor = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(actor_kind);
    let frame = session.arena.create_dummy_frame().unwrap();
    if let Some(n) = name {
        session.arena.set_frame_name(frame, Some(n)).unwrap();
    }
    session.arena.link_frame(frame, Some(primary), 0).unwrap();
    session.arena.set_frame_position(frame, pos).unwrap();
    session.arena.set_frame_direction(frame, dir, 0.0).unwrap();
    session.arena.update_frame(frame).unwrap();
    session.arena.scene_add_frame(scene, frame).unwrap();
    session.arena.release(frame).unwrap();
    let frame_ref = session.arena.lookup_reference(frame);
    let base = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(actor);
    base.frame = Some(frame_ref);
    base.set_pos(pos);
    base.set_dir(dir);
    (actor, frame)
}

fn attach_pooled_traffic_car(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    with_wheels: bool,
) -> (ActorReferenceId, FrameKey, Vec<FrameKey>) {
    let car_actor = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(4);
    let frame = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .set_frame_name(frame, Some(b"traffic_element"))
        .unwrap();
    session.arena.set_frame_on(frame, 0).unwrap();
    let frame_ref = session.arena.lookup_reference(frame);
    let base = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(car_actor);
    base.frame = Some(frame_ref);
    base.set_own_frame(true);

    let mut wheels = Vec::new();
    if with_wheels {
        for wname in [
            b"car.WHL0".as_slice(),
            b"car.WHR0".as_slice(),
            b"car.WHL1".as_slice(),
            b"car.WHR1".as_slice(),
        ] {
            let w = session.arena.create_dummy_frame().unwrap();
            session.arena.set_frame_name(w, Some(wname)).unwrap();
            session.arena.link_frame(w, Some(frame), 0).unwrap();
            session.arena.scene_add_frame(scene, w).unwrap();
            session.arena.release(w).unwrap();
            wheels.push(w);
        }
    }

    let mut ai_driver = AiDriver::new();
    ai_driver.set_car(Some(car_actor), [1.8, 1.5, 4.2], [0.0; 3]);
    session
        .traffic_car_statics
        .v_elems_external
        .push(TrafficCarElement {
            active: false,
            frame: Some(frame),
            car: Some(car_actor),
            driver: Some(ai_driver),
            ..TrafficCarElement::default()
        });
    (car_actor, frame, wheels)
}

#[test]
fn traffic_car_link_traversal_intersection_transitions_wheels_and_player_yield() {
    let fixture = TestFixture::new("traffic-car-flow");
    // Square road loop: 4 crossings (0..3) connected by 4 links (0x8000..0x8003).
    let nodes = [
        build_road_node([0.0, 0.0, 0.0], 11.0, &[(0x8000, 1), (0x8003, 3)]),
        build_road_node([0.0, 0.0, 20.0], 11.0, &[(0x8000, 0), (0x8001, 2)]),
        build_road_node([20.0, 0.0, 20.0], 11.0, &[(0x8001, 1), (0x8002, 3)]),
        build_road_node([20.0, 0.0, 0.0], 11.0, &[(0x8002, 2), (0x8003, 0)]),
    ];
    let links = [
        build_road_link([0.0, 0.0, 10.0], 11.0, 0, 1),
        build_road_link([10.0, 0.0, 20.0], 11.0, 1, 2),
        build_road_link([20.0, 0.0, 10.0], 11.0, 2, 3),
        build_road_link([10.0, 0.0, 0.0], 11.0, 3, 0),
    ];
    fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    // Place player far away initially so the car drives freely.
    let (player, player_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        2,
        Some(b"Tommy"),
        [-80.0, 0.0, -80.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    let (_car_actor, car_frame, wheels) = attach_pooled_traffic_car(&mut session, scene, true);
    assert!(!session.arena.graph.frame_is_on(car_frame).unwrap());

    let mut city_state = CityTickState::default();

    // Tick 1 activates the pooled car onto a road link, enables its frame, and moves it.
    let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(r1.traffic_cars_active, 1);
    assert_eq!(r1.traffic_cars_moved, 1);
    assert!(session.arena.graph.frame_is_on(car_frame).unwrap());
    assert_eq!(city_state.traffic_cars[0].wheel_frames.len(), 4);
    let initial_to = city_state.traffic_cars[0].to_id;
    let initial_pos = session.arena.frame_world_position(car_frame).unwrap();

    // Run ~4 seconds of city driving so the car traverses multiple links and turns at intersections.
    let mut transitioned = false;
    for _ in 0..80 {
        let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(rep.traffic_cars_active, 1);
        assert_eq!(rep.traffic_cars_moved, 1);
        if city_state.traffic_cars[0].to_id != initial_to {
            transitioned = true;
        }
    }
    assert!(
        transitioned,
        "car should transition across road intersections"
    );

    let moved_pos = session.arena.frame_world_position(car_frame).unwrap();
    assert!(is_finite_vec3(moved_pos));
    assert!(
        dist_sq_3d(initial_pos, moved_pos) > 1.0,
        "car should have moved along the road loop"
    );

    // Verify wheel_roll_quat spins the wheel top (+Y) forward (+Z) in LS3DF row-vector layout.
    let mut forward_mat = SMatrix::identity();
    forward_mat.set_rot3(wheel_roll_quat(0.4));
    assert!(
        forward_mat.elements[6] > 0.3,
        "forward wheel roll must move +Y toward +Z: elements[6]={}",
        forward_mat.elements[6]
    );

    // Verify all 4 wheels spun away from identity rotation.
    assert!(city_state.traffic_cars[0].wheel_spin_rad.abs() > 1e-3);
    for &wheel in &wheels {
        let rot = session.arena.graph.frame_rotation(wheel).unwrap();
        assert!(
            rot.wxyz[1].abs() > 1e-4,
            "wheel frame should have non-zero X roll quaternion: {:?}",
            rot.wxyz
        );
    }

    // Move Tommy 4.0m directly ahead of the traffic car: car must brake smoothly.
    let car_pos = city_state.traffic_cars[0].pos;
    let car_dir = sanitize_direction([
        city_state.traffic_cars[0].dir[0],
        0.0,
        city_state.traffic_cars[0].dir[2],
    ]);
    let speed_before_yield = city_state.traffic_cars[0].speed_mps;
    assert!(speed_before_yield > 5.0, "speed={speed_before_yield}");

    let block_pos = [
        car_pos[0] + car_dir[0] * 4.0,
        car_pos[1],
        car_pos[2] + car_dir[2] * 4.0,
    ];
    session
        .arena
        .set_frame_position(player_frame, block_pos)
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();

    for _ in 0..25 {
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    }
    let speed_after_yield = city_state.traffic_cars[0].speed_mps;
    assert!(
        speed_after_yield < speed_before_yield * 0.25,
        "car must yield smoothly for player within 8m: before={speed_before_yield} after={speed_after_yield}"
    );

    // Clean release restores original visibility & parent, and terminal disposal
    // tears down `v_elems_external` via `release_traffic_cars_host` with zero leaks.
    release_city_tick_state(&mut session, &mut city_state);
    assert!(!session.arena.graph.frame_is_on(car_frame).unwrap());
    assert!(city_state.traffic_cars.is_empty());
    assert!(city_state.saved_frames.is_empty());

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn traffic_car_yields_to_car_ahead() {
    let fixture = TestFixture::new("traffic-car-yield-car");
    let nodes = [
        build_road_node([0.0, 0.0, 0.0], 12.0, &[(0x8000, 1)]),
        build_road_node([0.0, 0.0, 100.0], 12.0, &[(0x8000, 0)]),
    ];
    let links = [build_road_link([0.0, 0.0, 50.0], 12.0, 0, 1)];
    fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    let (_c0, f0, _) = attach_pooled_traffic_car(&mut session, scene, false);
    let (_c1, f1, _) = attach_pooled_traffic_car(&mut session, scene, false);

    let mut city_state = CityTickState::default();
    tick_city_actors(&mut session, &mut city_state, 16).unwrap();
    assert_eq!(city_state.traffic_cars.len(), 2);

    // Place car 0 stopped directly 5.0m ahead of car 1 along +Z on the same link.
    city_state.traffic_cars[0].from_id = 0x8000;
    city_state.traffic_cars[0].to_id = 1;
    city_state.traffic_cars[0].seg_length = 50.0;
    city_state.traffic_cars[0].seg_progress = 20.0;
    city_state.traffic_cars[0].pos = [TRAFFIC_LANE_OFFSET_M, 0.0, 70.0];
    city_state.traffic_cars[0].dir = [0.0, 0.0, 1.0];
    city_state.traffic_cars[0].speed_mps = 0.0;
    city_state.traffic_cars[0].target_speed_mps = 0.0;

    city_state.traffic_cars[1].from_id = 0x8000;
    city_state.traffic_cars[1].to_id = 1;
    city_state.traffic_cars[1].seg_length = 50.0;
    city_state.traffic_cars[1].seg_progress = 15.0;
    city_state.traffic_cars[1].pos = [TRAFFIC_LANE_OFFSET_M, 0.0, 65.0];
    city_state.traffic_cars[1].dir = [0.0, 0.0, 1.0];
    city_state.traffic_cars[1].speed_mps = 10.0;
    city_state.traffic_cars[1].target_speed_mps = 10.0;

    for _ in 0..20 {
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    }
    assert!(
        city_state.traffic_cars[1].speed_mps < 2.5,
        "trailing car must brake for car ahead within 8m: speed={}",
        city_state.traffic_cars[1].speed_mps
    );

    release_city_tick_state(&mut session, &mut city_state);
    assert!(!session.arena.graph.frame_is_on(f0).unwrap());
    assert!(!session.arena.graph.frame_is_on(f1).unwrap());
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn open_pedestrian_session(tag: &str) -> (TestFixture, MissionLoadSession, SceneKey) {
    let fixture = TestFixture::new(tag);
    fixture.write("Models/ped01.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    // Sidewalk check.bin loop (non-rail flag 0x0001).
    let walk_nodes = [
        ([0.0, 0.0, 0.0], 0x0001, vec![(1, 0, 10.0)]),
        ([0.0, 0.0, 10.0], 0x0001, vec![(2, 0, 10.0)]),
        ([10.0, 0.0, 10.0], 0x0001, vec![(3, 0, 10.0)]),
        ([10.0, 0.0, 0.0], 0x0001, vec![(0, 0, 10.0)]),
    ];
    fixture.write("missions/mise01/check.bin", &build_check_bin(&walk_nodes));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    let (gen_actor, _gen_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        18,
        Some(b"ped_gen"),
        [5.0, 0.0, 5.0],
        [0.0, 0.0, 1.0],
    );

    // Load C_traffic_generator payload: version=1, enabled=1, 5 scalars, total=2, count=1,
    // 17-byte NUL-terminated name "ped01.i3d", weight=2.
    let mut payload = Vec::new();
    payload.extend_from_slice(&1u32.to_le_bytes()); // version 1
    payload.push(1u8); // enabled
    for scalar in [100.0f32, 100.0, 50.0, 90.0, 50.0] {
        payload.extend_from_slice(&scalar.to_le_bytes());
    }
    payload.extend_from_slice(&2u32.to_le_bytes()); // total (max_active)
    payload.extend_from_slice(&1u32.to_le_bytes()); // count (num_models)
    let mut name_rec = [0u8; 17];
    name_rec[..9].copy_from_slice(b"ped01.i3d");
    payload.extend_from_slice(&name_rec);
    payload.extend_from_slice(&2u32.to_le_bytes()); // weight (2 elements)

    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .load_traffic_generator_for_test(gen_actor, &payload);

    // Run real `C_traffic_generator::GameInit` so elements & poses are genuinely owned.
    {
        let driver = &mut session.driver;
        let resources = &session.resources;
        let mut create_model = |arena: &mut ModelArena| {
            driver
                .create_model_frame(arena, resources, scene)
                .map_err(|error| format!("{error:?}"))
        };
        let caches = &mut session.caches;
        let installation = &session.installation;
        let cache_memory = &mut session.cache_memory;
        let mut open_model = |arena: &mut ModelArena, target: ModelKey, name: &[u8]| {
            caches
                .open_static_model(arena, installation, target, name, cache_memory)
                .map_err(|error| format!("{error:?}"))
        };
        let mut rng = session.game_inline.random_source();
        let mut rand = || rng.next_raw().ok_or_else(|| "rng gone".to_string());
        let mut owners = TrafficGameInitOwners {
            arena: &mut session.arena,
            scene,
            frame_actor_buffer: &mut session.frame_actor_buffer,
            create_model: &mut create_model,
            open_model: &mut open_model,
            rand: &mut rand,
            ratios: &session.traffic_ratios,
            statics: &mut session.traffic_generator,
            don_ocas: session.game_inline.don_ocas(),
        };
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .traffic_generator_game_init(&mut owners, gen_actor)
            .unwrap();
    }
    assert!(session.traffic_generator.tick().all_visible());
    (fixture, session, scene)
}

#[test]
fn pedestrian_walk_advance_and_clean_release() {
    let (_fixture, mut session, _scene) = open_pedestrian_session("pedestrian-walk");
    let mut city_state = CityTickState::default();
    let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(city_state.pedestrians.len(), 2);
    assert_eq!(r1.pedestrians_moved, 2);

    let p0_frame = city_state.pedestrians[0].frame;
    assert!(session.arena.graph.frame_is_on(p0_frame).unwrap());
    let pos_after_1 = session.arena.frame_world_position(p0_frame).unwrap();

    for _ in 0..20 {
        let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert!(rep.pedestrians_moved >= 1);
    }
    let pos_after_21 = session.arena.frame_world_position(p0_frame).unwrap();
    assert!(is_finite_vec3(pos_after_21));
    assert!(
        dist_sq_3d(pos_after_1, pos_after_21) > 0.5,
        "pedestrian should walk cleanly along sidewalk waypoints: p1={pos_after_1:?} p21={pos_after_21:?}"
    );

    // Release city tick state restores visibility & parent, and `discard_terminal`
    // releases every model, pose, and actor slot with zero leaks.
    release_city_tick_state(&mut session, &mut city_state);
    assert!(!session.arena.graph.frame_is_on(p0_frame).unwrap());
    assert!(city_state.pedestrians.is_empty());

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn railway_tram_advances_along_rail_spline_and_updates_wagons() {
    let fixture = TestFixture::new("railway-advance");
    // Closed square `WEBF_RAIL` navigation loop (sorted by X for GetNearNode):
    // 0:(0,0,0) -> 1:(0,0,40) -> 2:(40,0,40) -> 3:(40,0,0) -> 0
    // Forward edges carry flags=0, backward edges carry flags=WEBF_ONEWAY.
    let rail_nodes = [
        (
            [0.0, 0.0, 0.0],
            WEBF_RAIL,
            vec![(1, 0, 40.0), (3, WEBF_ONEWAY, 40.0)],
        ),
        (
            [0.0, 0.0, 40.0],
            WEBF_RAIL,
            vec![(2, 0, 40.0), (0, WEBF_ONEWAY, 40.0)],
        ),
        (
            [40.0, 0.0, 40.0],
            WEBF_RAIL,
            vec![(3, 0, 40.0), (1, WEBF_ONEWAY, 40.0)],
        ),
        (
            [40.0, 0.0, 0.0],
            WEBF_RAIL,
            vec![(0, 0, 40.0), (2, WEBF_ONEWAY, 40.0)],
        ),
    ];
    fixture.write("missions/mise01/check.bin", &build_check_bin(&rail_nodes));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    let (rlw_actor, rlw_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        8,
        Some(b"tram01"),
        [0.0, 0.0, 2.0],
        [0.0, 0.0, 1.0],
    );

    let init_rep = session
        .railway_game_init_in_session(scene, rlw_actor)
        .unwrap();
    assert!(init_rep.placed_on_web);

    let mut city_state = CityTickState::default();
    let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(r1.railways_moved, 1);
    let pos_after_1 = session.arena.frame_world_position(rlw_frame).unwrap();

    for _ in 0..40 {
        let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(rep.railways_moved, 1);
    }

    let end_pos = session.arena.frame_world_position(rlw_frame).unwrap();
    let end_dir = session.arena.frame_world_direction(rlw_frame).unwrap();
    assert!(is_finite_vec3(end_pos));
    assert!(is_finite_vec3(end_dir));
    assert!(
        dist_sq_3d(pos_after_1, end_pos) > 16.0,
        "tram should advance smoothly along rail spline: p1={pos_after_1:?} end={end_pos:?}"
    );

    release_city_tick_state(&mut session, &mut city_state);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn bridge_steps_cleanly_without_corrupting_obbs_or_leaking() {
    let fixture = TestFixture::new("bridge-step");
    let (mut session, scene, _cam) = open_city_test_session(&fixture);

    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let (bridge_actor, _leaf_a) = spawn_dummy_actor(
        &mut session,
        scene,
        20,
        Some(b"LLsklap01"),
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let leaf_b = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .set_frame_name(leaf_b, Some(b"LLsklap02"))
        .unwrap();
    session.arena.link_frame(leaf_b, Some(primary), 0).unwrap();
    session
        .arena
        .set_frame_position(leaf_b, [0.0, 0.0, 20.0])
        .unwrap();
    session.arena.update_frame(leaf_b).unwrap();
    session.arena.scene_add_frame(scene, leaf_b).unwrap();
    session.arena.release(leaf_b).unwrap();
    let leaf_b_ref = session.arena.lookup_reference(leaf_b);

    {
        let b = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .bridge_mut(bridge_actor)
            .unwrap();
        b.other_frame = Some(leaf_b_ref);
        b.index = 0;
        b.down_time = 5_000;
    }

    let init_rep = session
        .bridge_game_init_in_session(scene, bridge_actor)
        .unwrap();
    assert_eq!(init_rep.index, 0);

    let timer_before = session
        .loader
        .as_ref()
        .unwrap()
        .content
        .actors
        .world
        .bridge(bridge_actor)
        .unwrap()
        .timer;

    let mut city_state = CityTickState::default();
    for _ in 0..10 {
        let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(rep.bridges_updated, 1);
    }

    let timer_after = session
        .loader
        .as_ref()
        .unwrap()
        .content
        .actors
        .world
        .bridge(bridge_actor)
        .unwrap()
        .timer;
    assert!(
        timer_after < timer_before,
        "bridge timer should advance cleanly: before={timer_before} after={timer_after}"
    );

    release_city_tick_state(&mut session, &mut city_state);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn release_city_tick_state_is_idempotent_and_restores_visibility() {
    let fixture = TestFixture::new("release-idempotent");
    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    let frame = session.arena.create_dummy_frame().unwrap();
    session.arena.set_frame_on(frame, 0).unwrap();
    session.arena.scene_add_frame(scene, frame).unwrap();
    session.arena.release(frame).unwrap();

    let mut state = CityTickState::default();
    save_frame_state_once(&session.arena, &mut state.saved_frames, frame);
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    session.arena.link_frame(frame, Some(primary), 0).unwrap();
    session.arena.set_frame_on(frame, 1).unwrap();

    release_city_tick_state(&mut session, &mut state);
    assert!(!session.arena.graph.frame_is_on(frame).unwrap());
    assert_eq!(session.arena.links(frame).unwrap().parent, None);
    assert_eq!(state, CityTickState::default());

    // Calling release a second time is a safe no-op.
    release_city_tick_state(&mut session, &mut state);
    assert_eq!(state, CityTickState::default());

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn traffic_car_multi_spawn_spreads_across_links_and_keeps_player_and_car_clearance() {
    let fixture = TestFixture::new("traffic-car-spacing");
    // Avenue of 6 crossings spanning 150 m along +Z with 5 links between them.
    let nodes = [
        build_road_node([0.0, 0.0, 0.0], 11.0, &[(0x8000, 1)]),
        build_road_node([0.0, 0.0, 30.0], 11.0, &[(0x8000, 0), (0x8001, 2)]),
        build_road_node([0.0, 0.0, 60.0], 11.0, &[(0x8001, 1), (0x8002, 3)]),
        build_road_node([0.0, 0.0, 90.0], 11.0, &[(0x8002, 2), (0x8003, 4)]),
        build_road_node([0.0, 0.0, 120.0], 11.0, &[(0x8003, 3), (0x8004, 5)]),
        build_road_node([0.0, 0.0, 150.0], 11.0, &[(0x8004, 4)]),
    ];
    let links = [
        build_road_link([0.0, 0.0, 15.0], 11.0, 0, 1),
        build_road_link([0.0, 0.0, 45.0], 11.0, 1, 2),
        build_road_link([0.0, 0.0, 75.0], 11.0, 2, 3),
        build_road_link([0.0, 0.0, 105.0], 11.0, 3, 4),
        build_road_link([0.0, 0.0, 135.0], 11.0, 4, 5),
    ];
    fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    // Place player directly on the middle link at z = 75.
    let player_pos = [0.0, 0.0, 75.0];
    let (player, _player_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        2,
        Some(b"Tommy"),
        player_pos,
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    let mut car_frames = Vec::new();
    for _ in 0..4 {
        let (_actor, frame, _wheels) = attach_pooled_traffic_car(&mut session, scene, true);
        car_frames.push(frame);
    }

    let mut city_state = CityTickState::default();
    let rep = tick_city_actors(&mut session, &mut city_state, 16).unwrap();
    assert_eq!(rep.traffic_cars_active, 4);
    assert_eq!(rep.traffic_cars_moved, 4);

    // Every spawned car must stay >= 12 m from the player and >= 10 m from other cars
    // (checked with slight 0.5 m tolerance for one 16 ms tick of travel).
    for (i, car) in city_state.traffic_cars.iter().enumerate() {
        let player_dist = dist_sq_xz(car.pos, player_pos).sqrt();
        assert!(
            player_dist >= TRAFFIC_SPAWN_MIN_PLAYER_DIST_M - 0.5,
            "car {i} spawned too close to player: dist={player_dist}"
        );
        for (j, other) in city_state.traffic_cars.iter().enumerate() {
            if i == j {
                continue;
            }
            let car_dist = dist_sq_xz(car.pos, other.pos).sqrt();
            assert!(
                car_dist >= TRAFFIC_SPAWN_MIN_CAR_SPACING_M - 0.5,
                "cars {i} and {j} spawned stacked together: dist={car_dist}"
            );
        }
    }

    release_city_tick_state(&mut session, &mut city_state);
    for frame in car_frames {
        assert!(!session.arena.graph.frame_is_on(frame).unwrap());
    }
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn synthetic_5ds(bone_name: &[u8]) -> Vec<u8> {
    synthetic_5ds_bones(&[bone_name])
}

fn synthetic_5ds_bones(bone_names: &[&[u8]]) -> Vec<u8> {
    let mut key_words: Vec<u16> = vec![ANIMF_ROT as u16, 0, 1, 0];
    for bits in [1.0f32.to_bits(), 0u32, 0u32, 0u32] {
        key_words.push((bits & 0xffff) as u16);
        key_words.push((bits >> 16) as u16);
    }
    let mut payload = Vec::new();
    payload.extend_from_slice(&(bone_names.len() as u16).to_le_bytes()); // num_anims
    payload.extend_from_slice(&10u16.to_le_bytes()); // end_time (400 ms)
    let table = payload.len();
    payload.resize(table + bone_names.len() * 8, 0);
    for (i, bone_name) in bone_names.iter().enumerate() {
        let name_at = payload.len() as u32;
        payload.extend_from_slice(bone_name);
        payload.push(0);
        if !payload.len().is_multiple_of(2) {
            payload.push(0);
        }
        let keys_at = payload.len() as u32;
        for &word in &key_words {
            payload.extend_from_slice(&word.to_le_bytes());
        }
        let entry = table + i * 8;
        payload[entry..entry + 4].copy_from_slice(&name_at.to_le_bytes());
        payload[entry + 4..entry + 8].copy_from_slice(&keys_at.to_le_bytes());
    }

    let mut bytes = b"5DS\0".to_vec();
    bytes.extend_from_slice(&20u16.to_le_bytes());
    bytes.extend_from_slice(&[0u8; 8]);
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&payload);
    bytes
}

#[test]
fn pedestrian_walk_animation_binds_staggers_pauses_on_yield_and_releases_zero_leaks() {
    let fixture = TestFixture::new("pedestrian-walk-anim");
    fixture.write("Models/ped01.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
    let walk_nodes = [
        ([0.0, 0.0, 0.0], 0x0001, vec![(1, 0, 20.0)]),
        ([0.0, 0.0, 20.0], 0x0001, vec![(2, 0, 20.0)]),
        ([20.0, 0.0, 20.0], 0x0001, vec![(3, 0, 20.0)]),
        ([20.0, 0.0, 0.0], 0x0001, vec![(0, 0, 20.0)]),
    ];
    fixture.write("missions/mise01/check.bin", &build_check_bin(&walk_nodes));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    let (player, player_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        2,
        Some(b"Tommy"),
        [-100.0, 0.0, -100.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    let (gen_actor, _gen_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        18,
        Some(b"ped_gen"),
        [10.0, 0.0, 10.0],
        [0.0, 0.0, 1.0],
    );

    let mut payload = Vec::new();
    payload.extend_from_slice(&1u32.to_le_bytes()); // version 1
    payload.push(1u8); // enabled
    for scalar in [100.0f32, 100.0, 50.0, 90.0, 50.0] {
        payload.extend_from_slice(&scalar.to_le_bytes());
    }
    payload.extend_from_slice(&2u32.to_le_bytes()); // total
    payload.extend_from_slice(&1u32.to_le_bytes()); // count
    let mut name_rec = [0u8; 17];
    name_rec[..9].copy_from_slice(b"ped01.i3d");
    payload.extend_from_slice(&name_rec);
    payload.extend_from_slice(&2u32.to_le_bytes()); // weight (2 elements)

    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .load_traffic_generator_for_test(gen_actor, &payload);

    {
        let driver = &mut session.driver;
        let resources = &session.resources;
        let mut create_model = |arena: &mut ModelArena| {
            driver
                .create_model_frame(arena, resources, scene)
                .map_err(|error| format!("{error:?}"))
        };
        let caches = &mut session.caches;
        let installation = &session.installation;
        let cache_memory = &mut session.cache_memory;
        let mut open_model = |arena: &mut ModelArena, target: ModelKey, name: &[u8]| {
            caches
                .open_static_model(arena, installation, target, name, cache_memory)
                .map_err(|error| format!("{error:?}"))
        };
        let mut rng = session.game_inline.random_source();
        let mut rand = || rng.next_raw().ok_or_else(|| "rng gone".to_string());
        let mut owners = TrafficGameInitOwners {
            arena: &mut session.arena,
            scene,
            frame_actor_buffer: &mut session.frame_actor_buffer,
            create_model: &mut create_model,
            open_model: &mut open_model,
            rand: &mut rand,
            ratios: &session.traffic_ratios,
            statics: &mut session.traffic_generator,
            don_ocas: session.game_inline.don_ocas(),
        };
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .traffic_generator_game_init(&mut owners, gen_actor)
            .unwrap();
    }

    // Plant unowned callback flags (`0x1200 | 0x800`) on the first pedestrian's
    // bone child to verify masking during playback and exact restoration on release.
    let first_ped_model = session
        .loader
        .as_ref()
        .unwrap()
        .content
        .actors
        .world
        .traffic_generator(gen_actor)
        .unwrap()
        .elements()
        .unwrap()[0]
        .frame()
        .unwrap();
    let bone_child = session.arena.model(first_ped_model).unwrap().frames[0];
    session
        .arena
        .graph
        .change_flags(bone_child, 0, UNOWNED_ANIM_CALLBACK_FLAGS)
        .unwrap();
    assert_eq!(
        session.arena.state(bone_child).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
        UNOWNED_ANIM_CALLBACK_FLAGS
    );

    let mut city_state = CityTickState::default();
    let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(r1.pedestrians_moved, 2);
    assert_eq!(r1.pedestrians_animated, 2);
    assert!(city_state.pedestrian_walk_anim_attempted);
    assert!(city_state.pedestrian_walk_anim_set.is_some());
    assert_eq!(city_state.animated_ped_models.len(), 2);

    // Callback flags must be masked off during active walk animation playback.
    assert_eq!(
        session.arena.state(bone_child).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
        0
    );
    assert!(city_state
        .saved_ped_callback_flags
        .iter()
        .any(|&(f, bits)| f == bone_child && bits == UNOWNED_ANIM_CALLBACK_FLAGS));

    let m0 = ModelKey(city_state.pedestrians[0].frame);
    let m1 = ModelKey(city_state.pedestrians[1].frame);
    let t0_after_1 = session.arena.original_model_animation_time(m0, 0).unwrap();
    let t1_after_1 = session.arena.original_model_animation_time(m1, 0).unwrap();
    assert_ne!(
        t0_after_1, t1_after_1,
        "pedestrians should start with staggered walk phases: t0={t0_after_1} t1={t1_after_1}"
    );

    // Tick 2: both pedestrians walk and advance their animation clocks.
    let r2 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(r2.pedestrians_moved, 2);
    assert_eq!(r2.pedestrians_animated, 2);
    let t0_after_2 = session.arena.original_model_animation_time(m0, 0).unwrap();
    assert_ne!(t0_after_2, t0_after_1);

    // Place Tommy directly ahead of pedestrian 0 so pedestrian 0 yields and pauses
    // its walk animation, while pedestrian 1 remains far away and keeps animating.
    city_state.pedestrians[1].pos = [50.0, 0.0, 50.0];
    city_state.pedestrians[1].waypoints = vec![[50.0, 0.0, 50.0], [50.0, 0.0, 80.0]];
    city_state.pedestrians[1].waypoint_idx = 1;

    let p0 = &city_state.pedestrians[0];
    let wp0 = p0.waypoints[p0.waypoint_idx % p0.waypoints.len()];
    let dir0 = sanitize_direction([wp0[0] - p0.pos[0], 0.0, wp0[2] - p0.pos[2]]);
    let block_pos = [
        p0.pos[0] + dir0[0] * 1.0,
        p0.pos[1],
        p0.pos[2] + dir0[2] * 1.0,
    ];
    session
        .arena
        .set_frame_position(player_frame, block_pos)
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();

    let t0_before_yield = session.arena.original_model_animation_time(m0, 0).unwrap();
    let t1_before_yield = session.arena.original_model_animation_time(m1, 0).unwrap();
    let r_yield = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(r_yield.pedestrians_moved, 1);
    assert_eq!(r_yield.pedestrians_animated, 1);
    assert_eq!(
        session.arena.original_model_animation_time(m0, 0).unwrap(),
        t0_before_yield,
        "yielding pedestrian must pause walk animation cleanly"
    );
    assert_ne!(
        session.arena.original_model_animation_time(m1, 0).unwrap(),
        t1_before_yield,
        "unblocked pedestrian must keep advancing walk animation"
    );

    // Clean release unbinds animations, restores callback flags, and releases anim set.
    release_city_tick_state(&mut session, &mut city_state);
    assert_eq!(city_state, CityTickState::default());
    assert_eq!(
        session.arena.state(bone_child).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
        UNOWNED_ANIM_CALLBACK_FLAGS
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(m0, 0)
            .unwrap(),
        None
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(m1, 0)
            .unwrap(),
        None
    );

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn nighttime_car_headlights_activate_and_restore_with_zero_leaks() {
    use crate::mission_load_session::{GameTickReport, GameplayInputState};
    use crate::session_world_fx::{build_session_dynamic_lights, GameplayTickSummary};

    let fixture = TestFixture::new("night-headlights");
    let nodes = [
        build_road_node([0.0, 0.0, 0.0], 11.0, &[(0x8000, 1)]),
        build_road_node([0.0, 0.0, 60.0], 11.0, &[(0x8000, 0)]),
    ];
    let links = [build_road_link([0.0, 0.0, 30.0], 11.0, 0, 1)];
    fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    let (player, _player_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        2,
        Some(b"Tommy"),
        [-6.0, 0.0, 30.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    let (player_car, player_car_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        4,
        Some(b"YellowCab"),
        [-4.0, 0.0, 30.0],
        [0.0, 0.0, 1.0],
    );

    // Helper to attach an initially-off child dummy frame under a parent.
    let attach_child =
        |session: &mut MissionLoadSession, parent: FrameKey, name: &[u8]| -> FrameKey {
            let child = session.arena.create_dummy_frame().unwrap();
            session.arena.set_frame_name(child, Some(name)).unwrap();
            session.arena.link_frame(child, Some(parent), 0).unwrap();
            session.arena.set_frame_on(child, 0).unwrap();
            session.arena.scene_add_frame(scene, child).unwrap();
            session.arena.release(child).unwrap();
            child
        };

    let player_headlight = attach_child(&mut session, player_car_frame, b"cab.LIGHTLI0");
    let player_stop = attach_child(&mut session, player_car_frame, b"cab.STOP_R");

    let (_traffic_actor, traffic_frame, _wheels) =
        attach_pooled_traffic_car(&mut session, scene, false);
    let front_light = attach_child(&mut session, traffic_frame, b"car.LIGHTLI0");
    let front_billboard = attach_child(&mut session, front_light, b"BILLBOARD");
    let rear_light = attach_child(&mut session, traffic_frame, b"car.LIGHTRE0");
    let svetlo = attach_child(&mut session, traffic_frame, b"car.SVETLO_L");
    let headlight = attach_child(&mut session, traffic_frame, b"car.HEADLIGHT_R");
    let glow = attach_child(&mut session, traffic_frame, b"car.GLOW_FRONT");
    let brake_light = attach_child(&mut session, traffic_frame, b"car.LIGHTBR0");
    let brake_billboard = attach_child(&mut session, brake_light, b"BILLBOARD");
    let stop_light = attach_child(&mut session, traffic_frame, b"car.STOP_LIGHT");

    let should_light = [
        player_headlight,
        front_light,
        front_billboard,
        rear_light,
        svetlo,
        headlight,
        glow,
    ];
    let should_stay_off = [player_stop, brake_light, brake_billboard, stop_light];

    let spots = |session: &MissionLoadSession, report: &GameTickReport| {
        let summary = GameplayTickSummary::from_report(report);
        build_session_dynamic_lights(session, &summary, 0.0)
            .into_iter()
            .filter(|light| light.spot_outer_cos > -1.0)
            .map(|light| light.radius)
            .collect::<Vec<_>>()
    };
    let toggle = GameplayInputState {
        toggle_headlights: true,
        ..Default::default()
    };
    let interact = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };

    // Pressing L on foot cannot change traffic or pre-arm a parked car.
    session.game_inline.set_night_mission(false);
    let r_day = session.tick_gameplay(50, &toggle).unwrap();
    assert!(!r_day.in_car);
    assert_eq!(r_day.city_tick.traffic_cars_active, 1);
    assert_eq!(r_day.city_tick.headlights_lit, 0);
    assert!(spots(&session, &r_day).is_empty());
    assert!(session
        .gameplay_tick
        .city_tick
        .headlights_override
        .is_none());
    for &f in should_light.iter().chain(should_stay_off.iter()) {
        assert!(!session.arena.graph.frame_is_on(f).unwrap());
    }

    // The driver can light only this car during daytime.
    assert!(session.tick_gameplay(50, &interact).unwrap().in_car);
    assert_eq!(session.player_driven_car(), Some(player_car));
    assert!(!session.headlights_active());
    let r_override_on = session.tick_gameplay(50, &toggle).unwrap();
    assert_eq!(r_override_on.city_tick.headlights_lit, 1);
    assert_eq!(spots(&session, &r_override_on), [34.0, 34.0]);
    for &f in &should_light {
        assert_eq!(
            session.arena.graph.frame_is_on(f).unwrap(),
            f == player_headlight
        );
    }
    for &f in &should_stay_off {
        assert!(!session.arena.graph.frame_is_on(f).unwrap());
    }

    // Interactive headlights override OFF restores original OFF state cleanly.
    let r_override_off = session.tick_gameplay(50, &toggle).unwrap();
    assert_eq!(r_override_off.city_tick.headlights_lit, 0);
    assert!(spots(&session, &r_override_off).is_empty());
    for &f in should_light.iter().chain(should_stay_off.iter()) {
        assert!(!session.arena.graph.frame_is_on(f).unwrap());
    }

    // The same switch cannot extinguish nearby traffic at night.
    session.game_inline.set_night_mission(true);
    let traffic_only = session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        traffic_only.city_tick.headlights_lit,
        should_light.len() - 1
    );
    assert_eq!(spots(&session, &traffic_only), [22.0]);
    for &f in &should_light {
        assert_eq!(
            session.arena.graph.frame_is_on(f).unwrap(),
            f != player_headlight
        );
    }
    let r_night = session.tick_gameplay(50, &toggle).unwrap();
    assert_eq!(r_night.city_tick.headlights_lit, should_light.len());
    assert_eq!(spots(&session, &r_night), [34.0, 34.0, 22.0]);
    for &f in &should_light {
        assert!(
            session.arena.graph.frame_is_on(f).unwrap(),
            "expected headlight frame {f:?} to be lit at night"
        );
    }
    for &f in &should_stay_off {
        assert!(
            !session.arena.graph.frame_is_on(f).unwrap(),
            "excluded brake/stop frame {f:?} must remain off while cruising"
        );
    }

    let parked = session.tick_gameplay(50, &interact).unwrap();
    assert!(!parked.in_car);
    assert!(session
        .gameplay_tick
        .city_tick
        .headlights_override
        .is_none());
    assert!(!session.arena.graph.frame_is_on(player_headlight).unwrap());
    assert_eq!(spots(&session, &parked), [22.0]);
    let back_in = session.tick_gameplay(50, &interact).unwrap();
    assert_eq!(back_in.city_tick.headlights_lit, should_light.len());
    assert!(session.headlights_active());
    assert!(session.arena.graph.frame_is_on(player_headlight).unwrap());

    // Clean release restores original off state & parent links with zero leaks.
    session.release_gameplay_tick_host().unwrap();
    assert_eq!(session.gameplay_tick.city_tick, CityTickState::default());
    for &f in should_light.iter().chain(should_stay_off.iter()) {
        assert!(
            !session.arena.graph.frame_is_on(f).unwrap(),
            "headlight frame {f:?} must be restored to off on release"
        );
    }
    assert_eq!(
        session.arena.links(front_billboard).unwrap().parent,
        Some(front_light)
    );
    assert_eq!(
        session.arena.links(player_headlight).unwrap().parent,
        Some(player_car_frame)
    );

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn spawn_model_actor(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    actor_kind: u32,
    name: &[u8],
    model_name: &[u8],
    pos: [f32; 3],
) -> (ActorReferenceId, ModelKey) {
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let actor = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(actor_kind);
    let model = session
        .driver
        .create_model_frame(&mut session.arena, &session.resources, scene)
        .unwrap();
    session
        .caches
        .open_static_model(
            &mut session.arena,
            &session.installation,
            model,
            model_name,
            &mut session.cache_memory,
        )
        .unwrap();
    let root = model.root();
    session.arena.set_frame_name(root, Some(name)).unwrap();
    session.arena.link_frame(root, Some(primary), 0).unwrap();
    session.arena.set_frame_position(root, pos).unwrap();
    session
        .arena
        .set_frame_direction(root, [0.0, 0.0, 1.0], 0.0)
        .unwrap();
    session.arena.set_frame_on(root, 1).unwrap();
    session.arena.update_frame(root).unwrap();
    session.arena.scene_add_frame(scene, root).unwrap();
    session.arena.release(root).unwrap();
    let frame_ref = session.arena.lookup_reference(root);
    let base = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(actor);
    base.frame = Some(frame_ref);
    base.set_pos(pos);
    base.set_dir([0.0, 0.0, 1.0]);
    (actor, model)
}

#[test]
fn pedestrian_switches_to_breath_idle_on_yield_resumes_walk_with_stride_sync_and_zero_leaks() {
    let fixture = TestFixture::new("pedestrian-idle-switch");
    fixture.write("Models/ped01.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    let walk_nodes = [
        ([0.0, 0.0, 0.0], 0x0001, vec![(1, 0, 20.0)]),
        ([0.0, 0.0, 20.0], 0x0001, vec![(2, 0, 20.0)]),
        ([20.0, 0.0, 20.0], 0x0001, vec![(3, 0, 20.0)]),
        ([20.0, 0.0, 0.0], 0x0001, vec![(0, 0, 20.0)]),
    ];
    fixture.write("missions/mise01/check.bin", &build_check_bin(&walk_nodes));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    let (player, player_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        2,
        Some(b"Tommy"),
        [-100.0, 0.0, -100.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    let (gen_actor, _gen_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        18,
        Some(b"ped_gen"),
        [10.0, 0.0, 10.0],
        [0.0, 0.0, 1.0],
    );

    let mut payload = Vec::new();
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.push(1u8);
    for scalar in [100.0f32, 100.0, 50.0, 90.0, 50.0] {
        payload.extend_from_slice(&scalar.to_le_bytes());
    }
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.extend_from_slice(&1u32.to_le_bytes());
    let mut name_rec = [0u8; 17];
    name_rec[..9].copy_from_slice(b"ped01.i3d");
    payload.extend_from_slice(&name_rec);
    payload.extend_from_slice(&1u32.to_le_bytes());

    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .load_traffic_generator_for_test(gen_actor, &payload);

    {
        let driver = &mut session.driver;
        let resources = &session.resources;
        let mut create_model = |arena: &mut ModelArena| {
            driver
                .create_model_frame(arena, resources, scene)
                .map_err(|error| format!("{error:?}"))
        };
        let caches = &mut session.caches;
        let installation = &session.installation;
        let cache_memory = &mut session.cache_memory;
        let mut open_model = |arena: &mut ModelArena, target: ModelKey, name: &[u8]| {
            caches
                .open_static_model(arena, installation, target, name, cache_memory)
                .map_err(|error| format!("{error:?}"))
        };
        let mut rng = session.game_inline.random_source();
        let mut rand = || rng.next_raw().ok_or_else(|| "rng gone".to_string());
        let mut owners = TrafficGameInitOwners {
            arena: &mut session.arena,
            scene,
            frame_actor_buffer: &mut session.frame_actor_buffer,
            create_model: &mut create_model,
            open_model: &mut open_model,
            rand: &mut rand,
            ratios: &session.traffic_ratios,
            statics: &mut session.traffic_generator,
            don_ocas: session.game_inline.don_ocas(),
        };
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .traffic_generator_game_init(&mut owners, gen_actor)
            .unwrap();
    }

    let mut city_state = CityTickState::default();
    let r1 = tick_city_actors(&mut session, &mut city_state, 33).unwrap();
    assert_eq!(r1.pedestrians_moved, 1);
    assert_eq!(r1.pedestrians_animated, 1);
    let walk_set = city_state.pedestrian_walk_anim_set.unwrap();
    let idle_set = city_state.human_idle_anim_set.unwrap();
    assert_ne!(walk_set, idle_set);
    assert!(city_state.pedestrians[0].is_walking_anim);
    let m0 = ModelKey(city_state.pedestrians[0].frame);
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(m0, 0)
            .unwrap(),
        Some(walk_set)
    );

    // Verify stride-synced delta calculation formula.
    assert_eq!(compute_pedestrian_stride_delta_ms(30, 1.55), 30);
    assert_eq!(compute_pedestrian_stride_delta_ms(50, 1.75), 45);
    assert_eq!(compute_pedestrian_stride_delta_ms(4, 1.25), 6);

    // Block pedestrian with Tommy -> switches from walk1 to breath01a idle.
    let p0 = &city_state.pedestrians[0];
    let wp0 = p0.waypoints[p0.waypoint_idx % p0.waypoints.len()];
    let dir0 = sanitize_direction([wp0[0] - p0.pos[0], 0.0, wp0[2] - p0.pos[2]]);
    let block_pos = [
        p0.pos[0] + dir0[0] * 1.0,
        p0.pos[1],
        p0.pos[2] + dir0[2] * 1.0,
    ];
    session
        .arena
        .set_frame_position(player_frame, block_pos)
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();

    let r_yield = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(r_yield.pedestrians_moved, 0);
    assert_eq!(r_yield.pedestrians_animated, 1);
    assert!(!city_state.pedestrians[0].is_walking_anim);
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(m0, 0)
            .unwrap(),
        Some(idle_set)
    );

    // Move Tommy away -> switches back to walk1 and resumes walking.
    session
        .arena
        .set_frame_position(player_frame, [-100.0, 0.0, -100.0])
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();

    let r_resume = tick_city_actors(&mut session, &mut city_state, 33).unwrap();
    assert_eq!(r_resume.pedestrians_moved, 1);
    assert_eq!(r_resume.pedestrians_animated, 1);
    assert!(city_state.pedestrians[0].is_walking_anim);
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(m0, 0)
            .unwrap(),
        Some(walk_set)
    );

    release_city_tick_state(&mut session, &mut city_state);
    assert_eq!(city_state, CityTickState::default());
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn npc_combat_hit_and_death_reactions_play_once_resume_or_collapse_with_zero_leaks() {
    let fixture = TestFixture::new("npc-combat-reactions");
    fixture.write("Models/ped01.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/zasah Sm bricho.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/smrt stoj bricho A.5ds", &synthetic_5ds(b"base"));
    let walk_nodes = [
        ([0.0, 0.0, 0.0], 0x0001, vec![(1, 0, 25.0)]),
        ([0.0, 0.0, 25.0], 0x0001, vec![(0, 0, 25.0)]),
    ];
    fixture.write("missions/mise01/check.bin", &build_check_bin(&walk_nodes));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    let (gen_actor, _) = spawn_dummy_actor(
        &mut session,
        scene,
        18,
        Some(b"ped_gen"),
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let mut payload = Vec::new();
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.push(1u8);
    for scalar in [100.0f32, 100.0, 50.0, 90.0, 50.0] {
        payload.extend_from_slice(&scalar.to_le_bytes());
    }
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.extend_from_slice(&1u32.to_le_bytes());
    let mut name_rec = [0u8; 17];
    name_rec[..9].copy_from_slice(b"ped01.i3d");
    payload.extend_from_slice(&name_rec);
    payload.extend_from_slice(&1u32.to_le_bytes());
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .load_traffic_generator_for_test(gen_actor, &payload);
    {
        let driver = &mut session.driver;
        let resources = &session.resources;
        let mut create_model = |arena: &mut ModelArena| {
            driver
                .create_model_frame(arena, resources, scene)
                .map_err(|error| format!("{error:?}"))
        };
        let caches = &mut session.caches;
        let installation = &session.installation;
        let cache_memory = &mut session.cache_memory;
        let mut open_model = |arena: &mut ModelArena, target: ModelKey, name: &[u8]| {
            caches
                .open_static_model(arena, installation, target, name, cache_memory)
                .map_err(|error| format!("{error:?}"))
        };
        let mut rng = session.game_inline.random_source();
        let mut rand = || rng.next_raw().ok_or_else(|| "rng gone".to_string());
        let mut owners = TrafficGameInitOwners {
            arena: &mut session.arena,
            scene,
            frame_actor_buffer: &mut session.frame_actor_buffer,
            create_model: &mut create_model,
            open_model: &mut open_model,
            rand: &mut rand,
            ratios: &session.traffic_ratios,
            statics: &mut session.traffic_generator,
            don_ocas: session.game_inline.don_ocas(),
        };
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .traffic_generator_game_init(&mut owners, gen_actor)
            .unwrap();
    }

    let (_guard_actor, guard_model) = spawn_model_actor(
        &mut session,
        scene,
        27,
        b"Guard",
        b"ped01.i3d",
        [15.0, 0.0, 15.0],
    );

    let mut city_state = CityTickState::default();
    tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    let ped_frame = city_state.pedestrians[0].frame;
    let ped_model = ModelKey(ped_frame);
    let walk_set = city_state.pedestrian_walk_anim_set.unwrap();
    let idle_set = city_state.human_idle_anim_set.unwrap();

    // Non-lethal hit on pedestrian & mission guard -> binds hit anim for 450 ms.
    trigger_pedestrian_combat_reaction(&mut session, &mut city_state, ped_frame.0, false);
    trigger_pedestrian_combat_reaction(&mut session, &mut city_state, guard_model.root().0, false);
    let hit_set = city_state
        .human_hit_anim_set
        .expect("human_hit_anim_set should load");
    assert_eq!(city_state.pedestrians[0].hit_anim_ms, 450);
    assert_eq!(city_state.mission_humans[0].hit_anim_ms, 450);
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(ped_model, 0)
            .unwrap(),
        Some(hit_set)
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(guard_model, 0)
            .unwrap(),
        Some(hit_set)
    );

    // During the 450 ms stagger, pedestrian stays put and plays hit anim.
    let pos_during_hit = city_state.pedestrians[0].pos;
    let r_hit = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(r_hit.pedestrians_moved, 0);
    assert_eq!(r_hit.pedestrians_animated, 1);
    assert_eq!(r_hit.mission_humans_animated, 1);
    assert_eq!(city_state.pedestrians[0].pos, pos_during_hit);

    // After 450 ms expires, pedestrian resumes walking and guard resumes idle.
    for _ in 0..8 {
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    }
    assert_eq!(city_state.pedestrians[0].hit_anim_ms, 0);
    assert!(city_state.pedestrians[0].is_walking_anim);
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(ped_model, 0)
            .unwrap(),
        Some(walk_set)
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(guard_model, 0)
            .unwrap(),
        Some(idle_set)
    );

    // Defeat both pedestrian and mission guard -> stop walking, bind death collapse.
    trigger_pedestrian_combat_reaction(&mut session, &mut city_state, ped_frame.0, true);
    trigger_pedestrian_combat_reaction(&mut session, &mut city_state, guard_model.root().0, true);
    let death_set = city_state
        .human_death_anim_set
        .expect("human_death_anim_set should load");
    assert!(city_state.pedestrians[0].defeated);
    assert!(city_state.mission_humans[0].defeated);
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(ped_model, 0)
            .unwrap(),
        Some(death_set)
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(guard_model, 0)
            .unwrap(),
        Some(death_set)
    );

    let pos_at_death = city_state.pedestrians[0].pos;
    let r_dead = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(r_dead.pedestrians_moved, 0);
    assert_eq!(r_dead.pedestrians_animated, 1);
    assert_eq!(r_dead.mission_humans_animated, 1);
    assert_eq!(city_state.pedestrians[0].pos, pos_at_death);

    // Clean release unbinds & releases all anim sets with zero leaks.
    release_city_tick_state(&mut session, &mut city_state);
    assert_eq!(city_state, CityTickState::default());
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(ped_model, 0)
            .unwrap(),
        None
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(guard_model, 0)
            .unwrap(),
        None
    );

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn cutscene_human_animations_discover_actors_and_arena_skeletons_with_zero_leaks() {
    let fixture = TestFixture::new("cutscene-humans");
    fixture.write(
        "Models/detective.4ds",
        &four_ds(&[dummy_frame_bytes(b"base"), dummy_frame_bytes(b"head")]),
    );
    fixture.write(
        "Models/scene_npc.4ds",
        &four_ds(&[dummy_frame_bytes(b"pelvis"), dummy_frame_bytes(b"neck")]),
    );
    fixture.write(
        "Models/crate_prop.4ds",
        &four_ds(&[dummy_frame_bytes(b"box_mesh")]),
    );
    fixture.write(
        "Anims/breath01a.5ds",
        &synthetic_5ds_bones(&[b"base", b"pelvis", b"neck", b"head"]),
    );
    fixture.write(
        "Anims/breath01b.5ds",
        &synthetic_5ds_bones(&[b"base", b"pelvis", b"neck", b"head"]),
    );

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

    // 1. Actor-backed cutscene character (`ActorVtable::Entity`).
    let (_detective_actor, detective_model) = spawn_model_actor(
        &mut session,
        scene,
        27,
        b"Norman",
        b"detective.i3d",
        [2.0, 0.0, 2.0],
    );

    // 2. Non-actor raw `FrameKind::Model` in `session.arena` with human bones (`pelvis`, `neck`).
    let raw_human_model = session
        .driver
        .create_model_frame(&mut session.arena, &session.resources, scene)
        .unwrap();
    session
        .caches
        .open_static_model(
            &mut session.arena,
            &session.installation,
            raw_human_model,
            b"scene_npc.i3d",
            &mut session.cache_memory,
        )
        .unwrap();
    session
        .arena
        .link_frame(raw_human_model.root(), Some(primary), 0)
        .unwrap();
    session
        .arena
        .set_frame_on(raw_human_model.root(), 1)
        .unwrap();
    session
        .arena
        .scene_add_frame(scene, raw_human_model.root())
        .unwrap();
    session.arena.release(raw_human_model.root()).unwrap();

    // 3. Non-human static prop model (no human skeleton bones) must NOT be animated.
    let prop_model = session
        .driver
        .create_model_frame(&mut session.arena, &session.resources, scene)
        .unwrap();
    session
        .caches
        .open_static_model(
            &mut session.arena,
            &session.installation,
            prop_model,
            b"crate_prop.i3d",
            &mut session.cache_memory,
        )
        .unwrap();
    session
        .arena
        .link_frame(prop_model.root(), Some(primary), 0)
        .unwrap();
    session.arena.set_frame_on(prop_model.root(), 1).unwrap();
    session
        .arena
        .scene_add_frame(scene, prop_model.root())
        .unwrap();
    session.arena.release(prop_model.root()).unwrap();

    // Plant unowned callback flags on the non-actor cutscene skeleton bone.
    let raw_bone = session.arena.model(raw_human_model).unwrap().frames[0];
    session
        .arena
        .graph
        .change_flags(raw_bone, 0, UNOWNED_ANIM_CALLBACK_FLAGS)
        .unwrap();

    let mut city_state = CityTickState::default();
    let animated = tick_cutscene_human_animations(&mut session, &mut city_state, 33).unwrap();
    assert_eq!(animated, 2);
    assert!(city_state.human_idle_anim_set.is_some());
    assert!(city_state.human_idle_alt_anim_set.is_some());
    assert_eq!(city_state.cutscene_human_models.len(), 2);

    // Callback flags masked off during playback.
    assert_eq!(
        session.arena.state(raw_bone).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
        0
    );

    // Both human models are bound; prop model remains untouched.
    assert!(session
        .arena
        .original_model_driver_animation_set(detective_model, 0)
        .unwrap()
        .is_some());
    assert!(session
        .arena
        .original_model_driver_animation_set(raw_human_model, 0)
        .unwrap()
        .is_some());
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(prop_model, 0)
            .unwrap(),
        None
    );

    // Clean release restores callback flags, unbinds animations, and releases both idle sets.
    release_city_tick_state(&mut session, &mut city_state);
    assert_eq!(city_state, CityTickState::default());
    assert_eq!(
        session.arena.state(raw_bone).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
        UNOWNED_ANIM_CALLBACK_FLAGS
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(detective_model, 0)
            .unwrap(),
        None
    );
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(raw_human_model, 0)
            .unwrap(),
        None
    );

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn mission_humans_fallback_to_walk1_when_breath01a_missing_and_release_zero_leaks() {
    let fixture = TestFixture::new("mission-humans-fallback");
    fixture.write("Models/paulie.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    let (_npc, npc_model) = spawn_model_actor(
        &mut session,
        scene,
        27,
        b"Paulie",
        b"paulie.i3d",
        [0.0, 0.0, 0.0],
    );

    let mut city_state = CityTickState::default();
    let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(rep.mission_humans_animated, 1);
    assert!(city_state.human_idle_anim_set.is_some());

    release_city_tick_state(&mut session, &mut city_state);
    assert_eq!(city_state, CityTickState::default());
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(npc_model, 0)
            .unwrap(),
        None
    );

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn permissive_ambient_actors_seagull_airplane_bottle_dyn_object_zero_leaks() {
    let fixture = TestFixture::new("permissive-ambient");
    let (mut session, scene, _cam) = open_city_test_session(&fixture);

    let spawn_permissive_base = |session: &mut MissionLoadSession,
                                 actor_type: u32,
                                 name: &[u8],
                                 pos: [f32; 3]|
     -> (ActorReferenceId, FrameKey) {
        let (actor, frame) = spawn_dummy_actor(session, scene, 1, Some(name), pos, [0.0, 0.0, 1.0]);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor)
            .word_10 = actor_type;
        (actor, frame)
    };

    let (_gull_actor, gull_frame) = spawn_permissive_base(
        &mut session,
        ACTOR_TYPE_SEAGULL,
        b"racek01",
        [30.0, 18.0, 40.0],
    );
    let (_plane_actor, plane_frame) = spawn_permissive_base(
        &mut session,
        ACTOR_TYPE_AIRPLANE,
        b"letadlo01",
        [100.0, 80.0, 100.0],
    );
    let prop_frame = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .set_frame_name(prop_frame, Some(b"letadlo01.vrtule"))
        .unwrap();
    session
        .arena
        .link_frame(prop_frame, Some(plane_frame), 0)
        .unwrap();
    session.arena.scene_add_frame(scene, prop_frame).unwrap();
    session.arena.release(prop_frame).unwrap();

    let (_bottle_actor, bottle_frame) =
        spawn_permissive_base(&mut session, ACTOR_TYPE_BOTTLE, b"lahev01", [5.0, 0.0, 5.0]);
    let (_crate_actor, crate_frame) = spawn_permissive_base(
        &mut session,
        ACTOR_TYPE_DYN_OBJECT,
        b"bedna01",
        [6.0, 0.0, 5.0],
    );

    let orig_gull_pos = session.arena.frame_world_position(gull_frame).unwrap();
    let orig_plane_pos = session.arena.frame_world_position(plane_frame).unwrap();
    let orig_prop_rot = session.arena.graph.frame_rotation(prop_frame).unwrap();
    let orig_crate_pos = session.arena.frame_world_position(crate_frame).unwrap();

    let mut city_state = CityTickState::default();
    let rep1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(city_state.ambient_seagulls.len(), 1);
    assert_eq!(city_state.ambient_airplanes.len(), 1);
    assert_eq!(city_state.ambient_airplanes[0].prop_frame, Some(prop_frame));
    assert_eq!(city_state.ambient_bottles.len(), 1);
    assert_eq!(city_state.ambient_dyn_objects.len(), 1);
    assert!(rep1.ambient_actors_updated >= 2);

    // Seagull & airplane fly along circular paths, propeller spins.
    for _ in 0..5 {
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    }
    let gull_moved_pos = session.arena.frame_world_position(gull_frame).unwrap();
    let plane_moved_pos = session.arena.frame_world_position(plane_frame).unwrap();
    let prop_moved_rot = session.arena.graph.frame_rotation(prop_frame).unwrap();
    assert!(dist_sq_3d(orig_gull_pos, gull_moved_pos) > 0.5);
    assert!(dist_sq_3d(orig_plane_pos, plane_moved_pos) > 1.0);
    assert_ne!(prop_moved_rot, orig_prop_rot);

    // Apply impact near bottle & crate: bottle shatters (set_frame_on 0), crate launches!
    let (shattered, launched) =
        apply_ambient_impact(&mut session, &mut city_state, [5.2, 0.0, 5.0], 2.5, 6.0);
    assert_eq!(shattered, 1);
    assert_eq!(launched, 1);
    assert!(!session.arena.graph.frame_is_on(bottle_frame).unwrap());
    assert!(city_state.ambient_dyn_objects[0].active_physics);

    // Tick physics: crate launches up & away, then bounces and settles back onto ground.
    tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    let crate_air_pos = session.arena.frame_world_position(crate_frame).unwrap();
    assert!(
        crate_air_pos[1] > 0.05,
        "crate should pop upward: {crate_air_pos:?}"
    );
    assert!(dist_sq_xz(orig_crate_pos, crate_air_pos) > 0.01);

    // Teardown restores all transforms, propeller rotation, and bottle visibility with zero leaks.
    release_city_tick_state(&mut session, &mut city_state);
    assert_eq!(city_state, CityTickState::default());
    assert!(session.arena.graph.frame_is_on(bottle_frame).unwrap());
    let restored_gull = session.arena.frame_world_position(gull_frame).unwrap();
    let restored_crate = session.arena.frame_world_position(crate_frame).unwrap();
    assert!(dist_sq_3d(orig_gull_pos, restored_gull) < 1e-4);
    assert!(dist_sq_3d(orig_crate_pos, restored_crate) < 1e-4);
    assert_eq!(
        session.arena.graph.frame_rotation(prop_frame).unwrap(),
        orig_prop_rot
    );

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn pedestrian_panic_flees_away_from_gunfire_at_run_speed_and_recovers() {
    let (_fixture, mut session, _scene) = open_pedestrian_session("pedestrian-panic");
    let mut city_state: CitySimulationState = CityTickState::default();
    tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    assert_eq!(city_state.pedestrians.len(), 2);

    // Place pedestrian 0 near the gunfire threat and pedestrian 1 far outside the radius.
    city_state.pedestrians[0].pos = [5.0, 0.0, 0.0];
    city_state.pedestrians[1].pos = [120.0, 0.0, 0.0];
    let ped0_frame = city_state.pedestrians[0].frame;
    let ped1_frame = city_state.pedestrians[1].frame;

    city_state.trigger_pedestrian_panic([0.0, 0.0, 0.0], 30.0);
    assert_eq!(city_state.panicked_pedestrian_count(), 1);
    let panic0 = city_state
        .pedestrian_panic_state(ped0_frame)
        .expect("nearby pedestrian must enter panic");
    assert_eq!(panic0.panic_remaining_ms, PED_PANIC_DURATION_MS);
    assert!(
        panic0.flee_dir[0] > 0.99,
        "must flee along +X away from origin"
    );
    assert!(city_state.pedestrian_panic_state(ped1_frame).is_none());

    // Advance 20 ticks * 50 ms = 1.0 second: fleeing pedestrian runs ~4.1 m along +X.
    for _ in 0..20 {
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    }
    let fled_pos = city_state.pedestrians[0].pos;
    let delta_x = fled_pos[0] - 5.0;
    assert!(
        (delta_x - PED_PANIC_RUN_SPEED_MPS).abs() < 0.15,
        "panicked pedestrian should run at ~4.1 m/s away from threat: delta_x={delta_x}"
    );
    let remaining = city_state
        .pedestrian_panic_state(ped0_frame)
        .unwrap()
        .panic_remaining_ms;
    assert_eq!(remaining, PED_PANIC_DURATION_MS - 1_000);

    // Exhaust remaining 5.5 seconds of panic -> pedestrian exits panic cleanly.
    for _ in 0..115 {
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    }
    assert_eq!(city_state.panicked_pedestrian_count(), 0);
    assert!(city_state.pedestrian_panic_state(ped0_frame).is_none());

    release_city_tick_state(&mut session, &mut city_state);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn ambient_traffic_yields_ahead_of_raised_drawbridge_and_resumes_when_lowered() {
    let fixture = TestFixture::new("traffic-drawbridge-yield");
    let nodes = [
        build_road_node([0.0, 0.0, 0.0], 12.0, &[(0x8000, 1)]),
        build_road_node([0.0, 0.0, 120.0], 12.0, &[(0x8000, 0)]),
    ];
    let links = [build_road_link([0.0, 0.0, 60.0], 12.0, 0, 1)];
    fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

    let (mut session, scene, _cam) = open_city_test_session(&fixture);
    let (_car_actor, car_frame, _) = attach_pooled_traffic_car(&mut session, scene, false);

    let mut city_state: CitySimulationState = CityTickState::default();
    tick_city_actors(&mut session, &mut city_state, 16).unwrap();
    assert_eq!(city_state.traffic_cars.len(), 1);

    // Position car heading +Z at z = 45.0 approaching a raised drawbridge at z = 62.0.
    city_state.traffic_cars[0].from_id = 0;
    city_state.traffic_cars[0].to_id = 0x8000;
    city_state.traffic_cars[0].seg_length = 60.0;
    city_state.traffic_cars[0].seg_progress = 45.0;
    city_state.traffic_cars[0].pos = [TRAFFIC_LANE_OFFSET_M, 0.0, 45.0];
    city_state.traffic_cars[0].dir = [0.0, 0.0, 1.0];
    city_state.traffic_cars[0].speed_mps = 10.0;
    city_state.traffic_cars[0].target_speed_mps = 10.0;

    let bridge_pos = [TRAFFIC_LANE_OFFSET_M, 0.0, 62.0];
    city_state.set_raised_bridge_zones(&[bridge_pos]);
    assert!(car_should_yield_for_raised_bridge(
        city_state.traffic_cars[0].pos,
        city_state.traffic_cars[0].dir,
        &city_state.raised_bridge_zones,
    ));

    for _ in 0..25 {
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    }
    assert!(
        city_state.traffic_cars[0].speed_mps < 0.1,
        "car approaching raised drawbridge must stop cleanly: speed={}",
        city_state.traffic_cars[0].speed_mps
    );
    assert!(
        city_state.traffic_cars[0].pos[2] < bridge_pos[2],
        "car must stop BEFORE driving onto the open drawbridge leaf: z={}",
        city_state.traffic_cars[0].pos[2]
    );

    // Lower drawbridge (clear raised zones) -> waiting car accelerates and resumes crossing!
    let stopped_z = city_state.traffic_cars[0].pos[2];
    city_state.set_raised_bridge_zones(&[]);
    for _ in 0..20 {
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
    }
    assert!(
        city_state.traffic_cars[0].speed_mps > 3.0,
        "car should resume accelerating once drawbridge lowers: speed={}",
        city_state.traffic_cars[0].speed_mps
    );
    assert!(city_state.traffic_cars[0].pos[2] > stopped_z + 1.0);

    release_city_tick_state(&mut session, &mut city_state);
    assert!(!session.arena.graph.frame_is_on(car_frame).unwrap());
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}
