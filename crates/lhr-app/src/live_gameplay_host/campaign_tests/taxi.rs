//! Installation-only taxi shift. The QA driver supplies pedals and steering.
//! Boarding, fare timers, stops, curb placement and the scene change belong
//! to the installed scripts. Only a VM request may start the alley scene.
#![forbid(unsafe_code)]

use super::*;
use glam::{Vec2, Vec3};
use lhr_engine::actor_world::{ACTSTATE_ACTIVE, ACTSTATE_INACTIVE};
use lhr_engine::indicators::INDF_TIMER;
use lhr_engine::police_pursuit::SPEEDING_THRESHOLD_KMH;
use lhr_engine::road_network::{
    dijkstra_zones, edge_lane, emit_chain, road_node_base, road_node_has_zone, RoadNetwork,
    ROAD_INVALID_NODE,
};
use lhr_engine::script_scheduler::{ActorReferenceId, FrameReferenceId};
use lhr_engine::session_vehicle_audio_bridge::VehicleDriveParams;

const STEP_MS: u32 = 60;

// Only the choice of crossings is authored here. The streets and the stop
// positions come from the loaded city. Cross the bridge for Sarah, go around
// the block for the guard, then take the bridge and tunnel for the last fare.
const FARES: [(&str, &str, &[u16]); 5] = [
    ("SalMan", "CIL1", &[36, 117]),
    ("Bookmaker", "CIL2", &[117, 56]),
    ("Sarah", "CIL3", &[56, 86, 21, 19]),
    ("Guard", "CIL4", &[18, 30, 15, 17, 19, 21, 86, 169, 174]),
    ("Delnik", "CIL5", &[175, 93, 86, 21, 6, 194, 143]),
];

fn xz([x, _, z]: [f32; 3]) -> Vec2 {
    Vec2::new(x, z)
}

fn streets(roads: &RoadNetwork, via: &[u16], start: Vec2, stop: Vec2) -> Result<Vec<Vec2>, String> {
    let mut ids = Vec::new();
    let mut tunnel = 0..0;
    for leg in via.windows(2) {
        let crossings = dijkstra_zones(roads, usize::from(leg[0]), usize::from(leg[1]))
            .map_err(|e| format!("taxi route {leg:?}: {e:?}"))?;
        for pair in crossings.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let lane = edge_lane(roads, from, to, true)
                .map_err(|e| format!("taxi lane: {e:?}"))?
                .ok_or_else(|| format!("missing street {from} -> {to}"))?;
            let first = roads.nodes[usize::from(from)].lane_flag(lane);
            let begin = ids.len();
            emit_chain(roads, from, first, &mut ids, ROAD_INVALID_NODE, to)
                .map_err(|e| format!("taxi street: {e:?}"))?;
            if ids.pop() != Some(to) {
                return Err(format!("broken street {from} -> {to}"));
            }
            if (from, to) == (6, 194) {
                tunnel = begin..ids.len();
            }
        }
    }
    ids.push(*via.last().ok_or("empty taxi route")?);
    let mut path = vec![start];
    path.extend(ids.into_iter().map(|id| {
        xz(if road_node_has_zone(id) {
            roads.links[usize::from(road_node_base(id))].position()
        } else {
            roads.nodes[usize::from(id)].position()
        })
    }));
    // Pull in to the curb before the last intersection.
    while path.len() > 2 && path.last().unwrap().distance(stop) < 18.0 {
        path.pop();
    }
    path.push(stop);

    // Stay right of the divider inside the tunnel. Keep the two endpoints
    // fixed and use the unshifted road tangent for each intermediate point.
    let mut prev = start;
    for i in 1..path.len() - 1 {
        let travel = path[i + 1] - prev;
        prev = path[i];
        let lane = if tunnel.contains(&(i - 1)) { 3.7 } else { 1.3 };
        path[i] -= travel.normalize_or_zero().perp() * lane;
    }
    Ok(path)
}

struct Driver {
    path: Vec<Vec2>,
    edge: usize,
    car: VehicleDriveParams,
}

impl Driver {
    fn new(
        s: &MissionLoadSession,
        via: &[u16],
        stop: [f32; 3],
        station: bool,
    ) -> Result<Self, String> {
        let mut path = streets(
            s.roads().network().ok_or("no city roads")?,
            via,
            xz(s.game_state().player_pos()),
            xz(stop),
        )?;
        if station {
            // Approach the station curb from the east, leaving room to
            // turn south through the same intersection on departure.
            path.pop();
            path.push(xz(scene_actor(s, "target_passenger2")?.1));
            path.push(xz(scene_actor(s, "place_passenger2")?.1));
        }
        let taxi = s.gameplay_tick_state().in_car.ok_or("no taxi")?;
        Ok(Self {
            path,
            edge: 0,
            car: VehicleDriveParams::from_session_car(s, taxi),
        })
    }

    fn input(&mut self, s: &MissionLoadSession) -> GameplayInputState {
        let state = s.gameplay_tick_state();
        let speed = state.car_speed_mps;
        let pos = xz(s.game_state().player_pos());
        let points = &self.path;
        if pos.distance(*points.last().unwrap()) < 2.0 {
            return GameplayInputState {
                handbrake: true,
                ..Default::default()
            };
        }
        // Follow adjacent segments only. The guard's trip crosses the same
        // junction twice and the bridge passes above several other streets.
        let mut nearest = Vec2::splat(f32::INFINITY);
        for i in self.edge..(self.edge + 4).min(points.len() - 1) {
            let line = points[i + 1] - points[i];
            let t = (pos - points[i]).dot(line) / line.length_squared().max(0.001);
            let candidate = points[i] + line * t.clamp(0.0, 1.0);
            if pos.distance_squared(candidate) < pos.distance_squared(nearest) {
                self.edge = i;
                nearest = candidate;
            }
        }

        // Observe the city speed limit so police do not arrest the driver
        // during a stop. Reserve half the service brake for bends and stops.
        let look = 5.5 + speed.max(0.0) * 0.36;
        let mut aim = nearest;
        let mut distance = 0.0;
        let mut limit = SPEEDING_THRESHOLD_KMH / 3.6;
        let mut prev = nearest;
        for i in self.edge + 1..points.len() {
            let here = points[i];
            let leg = here - prev;
            if distance < look {
                aim = prev + leg.clamp_length_max(look - distance);
            }
            distance += leg.length();
            if distance > 70.0 {
                break;
            }
            let (target, margin) = if i + 1 == points.len() {
                (0.0, 0.8)
            } else {
                let incoming = (here - points[i - 1]).normalize_or_zero();
                let outgoing = (points[i + 1] - here).normalize_or_zero();
                let bend = incoming.distance(outgoing).max(0.001);
                (7.5 * (1.4 / bend).sqrt(), 10.0)
            };
            let brake = self.car.brake_decel_mps2 * (distance - margin).max(0.0);
            limit = limit.min((target * target + brake).sqrt());
            prev = here;
        }
        let toward = aim - pos;
        let (sin, cos) = state.player_yaw.sin_cos();
        let lateral = Vec2::new(cos, -sin).dot(toward);
        let blend = (speed / self.car.max_forward_speed_mps).clamp(0.0, 1.0);
        let lock =
            self.car.steer_max_slow_rad * (1.0 - blend) + self.car.steer_max_fast_rad * blend;
        let angle = (2.0 * self.car.wheelbase_m * lateral).atan2(toward.length_squared());
        let steer = (angle / lock).clamp(-1.0, 1.0);
        let pedal = (limit - speed).clamp(-1.0, 1.0);
        GameplayInputState {
            forward: pedal.max(0.0),
            backward: (-pedal).max(0.0),
            left: (-steer).max(0.0),
            right: steer.max(0.0),
            ..Default::default()
        }
    }
}

fn check_scripts(s: &MissionLoadSession) -> Result<(), String> {
    let state = s.gameplay_tick_state();
    let vm = &state.mission_scripts;
    if vm.global_init_frontier.is_some()
        || !vm.frontiers.is_empty()
        || vm.mission_end_status.is_some()
        || state.combat.game_over
    {
        return Err(format!(
            "VM tick {} init={:?} errors={:?} end={:?} game_over={} toast={:?}",
            vm.tick_count,
            vm.global_init_frontier,
            vm.frontiers,
            vm.mission_end_status,
            state.combat.game_over,
            state.combat.status_toast
        ));
    }
    Ok(())
}

fn tick(s: &mut MissionLoadSession, input: &GameplayInputState) -> Result<(), String> {
    s.tick_gameplay(STEP_MS, input)?;
    check_scripts(s)
}

fn frame(s: &MissionLoadSession, name: &str) -> Result<FrameReferenceId, String> {
    let actor = scene_actor(s, name)?.0;
    s.loader()
        .unwrap()
        .content
        .actors
        .world
        .state(actor)
        .unwrap()
        .frame
        .ok_or_else(|| format!("missing frame for {name}"))
}

fn seated(s: &MissionLoadSession, taxi: ActorReferenceId, passenger: ActorReferenceId) -> bool {
    let world = &s.loader().unwrap().content.actors.world;
    let car = world.car(taxi).unwrap();
    let player = s.player_select().unwrap().player.unwrap();
    assert_eq!(s.gameplay_tick_state().in_car, Some(taxi));
    assert_eq!(car.seat_owner(0), Some(player));
    assert_eq!(world.human_car(player), Ok(Some(Some(taxi))));
    assert_eq!(world.human(player).unwrap().seat(), 0);
    let rider = car.seat_owner(3);
    assert!(
        rider.is_none() || rider == Some(passenger),
        "unexpected rider {rider:?}"
    );
    assert_eq!(world.human_car(passenger), Ok(Some(rider.map(|_| taxi))));
    if rider.is_some() {
        assert_eq!(world.human(passenger).unwrap().seat(), 3);
    }
    rider.is_some()
}

fn serve(s: &mut MissionLoadSession, taxi: ActorReferenceId, index: usize) -> Result<(), String> {
    let (name, destination, via) = FARES[index];
    let passenger = scene_actor(s, name)?.0;
    let (sensor, stop) = scene_actor(s, destination)?;
    let objective = 2_960_005 + index as u32;
    let last = index == FARES.len() - 1;
    let interval = if last { 480 } else { 300 };
    let mut targets = Vec::new();
    if last {
        targets.push(frame(s, "detector_GB")?);
        targets.push(frame(s, "TUNEL")?);
    }
    targets.push(frame(s, destination)?);
    let mut targets = targets.into_iter();
    let mut target = targets.next().unwrap();
    let diagnostic = |s: &MissionLoadSession| {
        let world = &s.loader().unwrap().content.actors.world;
        let approach = world.inspect_entity(passenger).map(|entity| {
            let state = entity.game_init_state();
            (state.walk_target, state.walk_retry_time)
        });
        format!(
            "{name} -> {destination}, taxi={:?}, rider={:?}, walk (target, retry ms)={approach:?}, objectives={:?}, {}",
            s.game_state().player_pos(),
            world.state(passenger).map(|state| state.pos()),
            s.game_state().objectives(),
            probe_state(s, &[name, destination, "objectives", "konec"])
        )
    };
    let idle = GameplayInputState::default();
    for _ in 0..600 {
        tick(s, &idle)?;
        assert!(s.pending_mission_change().is_none());
        if seated(s, taxi, passenger) && s.game_state().objectives() == [objective] {
            break;
        }
    }
    if !seated(s, taxi, passenger) || s.game_state().objectives() != [objective] {
        return Err(format!("no pickup: {}", diagnostic(s)));
    }
    let timer = s.game_state().timer_request().ok_or("no fare timer")?;
    assert_eq!(
        (timer.hour, timer.minute, timer.second, timer.interval),
        (1, 15 + index as u32 * 5, 0, interval)
    );
    let clock = s.indicators().unwrap();
    assert!(clock.is_shown(INDF_TIMER));
    let initial_ms = clock.timer_interval_ms();
    assert!(initial_ms > 0 && initial_ms <= interval * 1000);
    assert_eq!(
        s.gameplay_tick_state().mission_scripts.compass_target,
        Some(target)
    );
    let world = &s.loader().unwrap().content.actors.world;
    assert_eq!(world.state(sensor).unwrap().act_state(), ACTSTATE_ACTIVE);
    assert!(!world.detector_signal(sensor).unwrap());

    let mut driver = Driver::new(s, via, stop, index == 1)?;
    let mut moving = false;
    let mut parked = false;
    for _ in 0..interval * 1000 / STEP_MS {
        let input = driver.input(s);
        tick(s, &input)?;
        assert!(s.pending_mission_change().is_none());
        assert!(seated(s, taxi, passenger));
        assert_eq!(s.game_state().objectives(), [objective]);
        let state = s.gameplay_tick_state();
        moving |= state.car_speed_mps > 5.0;
        let compass = state.mission_scripts.compass_target;
        if compass != Some(target) {
            target = targets
                .next()
                .ok_or_else(|| format!("unexpected compass change: {}", diagnostic(s)))?;
            assert_eq!(compass, Some(target), "{}", diagnostic(s));
        }
        let world = &s.loader().unwrap().content.actors.world;
        if world.detector_signal(sensor).unwrap() && state.car_speed_mps == 0.0 {
            let distance =
                Vec3::from_array(world.state(taxi).unwrap().pos()).distance(Vec3::from_array(stop));
            assert!(
                moving && distance < 10.0,
                "{name} stopped {distance} m from {destination}"
            );
            assert_eq!(targets.len(), 0);
            let remaining = s.indicators().unwrap().timer_interval_ms();
            assert!(remaining > 0 && remaining < initial_ms);
            eprintln!(
                "{name} objective {objective} stopped {distance:.2} m from {destination}, {remaining} ms left"
            );
            parked = true;
            break;
        }
    }
    if !parked {
        return Err(format!("no full stop: {}", diagnostic(s)));
    }
    for _ in 0..500 {
        tick(s, &idle)?;
        assert!(s.pending_mission_change().is_none());
        if !seated(s, taxi, passenger) {
            let world = &s.loader().unwrap().content.actors.world;
            assert_eq!(world.state(sensor).unwrap().act_state(), ACTSTATE_INACTIVE);
            assert!(s.game_state().timer_request().is_none());
            assert!(!s.indicators().unwrap().is_shown(INDF_TIMER));
            eprintln!(
                "{name} left the taxi at {destination}, VM tick {}",
                s.gameplay_tick_state().mission_scripts.tick_count
            );
            return Ok(());
        }
    }
    Err(format!("passenger did not leave: {}", diagnostic(s)))
}

fn drive_shift(scene: &mut MissionLoadSession) -> Result<(), String> {
    let taxi = scene_actor(scene, "taxi")?.0;
    for index in 0..FARES.len() {
        serve(scene, taxi, index)?;
    }
    // The start and four intermediate stops stage checkpoints in memory.
    let checkpoints: Vec<_> = scene
        .game_state()
        .autosave_log()
        .saves
        .iter()
        .map(|save| (save.head.mission_name_id, save.full))
        .collect();
    assert_eq!(
        checkpoints,
        [
            (5005, false),
            (5010, true),
            (5015, true),
            (5020, true),
            (5025, true)
        ]
    );
    for _ in 0..300 {
        tick(scene, &GameplayInputState::default())?;
        if let Some(change) = scene.pending_mission_change() {
            assert!(scene.game_state().mission_passed());
            assert!(change.entry().is_none());
            assert_eq!(change.speed_kmh(), 0.0);
            eprintln!("VM selected {} after {checkpoints:?}", change.target());
            return Ok(());
        }
    }
    Err(format!(
        "no CHANGE_MISSION: {}",
        probe_state(scene, &["Delnik", "konec"])
    ))
}

fn play_alley_intro(next: &mut MissionLoadSession) -> Result<(), String> {
    let mut intro = false;
    // Let the recording run to completion. The next objective must be
    // published by the new scene's own program after playback ends.
    for _ in 0..90_000 / STEP_MS {
        tick(next, &GameplayInputState::default())?;
        assert!(next.pending_mission_change().is_none());
        let cutscene = &next.gameplay_tick_state().cutscene_host;
        if cutscene.is_playing() {
            assert_eq!(cutscene.active_rep_name.as_deref(), Some("record02a.rep"));
            intro = true;
        } else if intro && next.game_state().objectives() == [2_960_001] {
            assert!(next.player_select().unwrap().player.is_some());
            eprintln!(
                "Alley objective after playback at VM tick {}",
                next.gameplay_tick_state().mission_scripts.tick_count
            );
            return Ok(());
        }
    }
    Err(format!(
        "alley intro observed={intro}, objectives={:?}, {}",
        next.game_state().objectives(),
        probe_state(next, &["animace"])
    ))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_campaign_vm_drives_five_taxi_fares_to_the_alley() -> Result<(), String> {
    let mut scene = boot("mise02a-taxi", None)?;
    if let Err(error) = drive_shift(&mut scene) {
        close(scene).map_err(|why| format!("{error}, teardown: {why}"))?;
        return Err(error);
    }
    let mut next = follow(scene, "mise02-ulicka")?;
    let result = play_alley_intro(&mut next);
    close(next)?;
    result
}
