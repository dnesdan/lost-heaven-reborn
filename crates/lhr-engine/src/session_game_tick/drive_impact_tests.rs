//! Real session drivetrain, HUNT admission and MOVETO sweeps. The cars
//! share the synthetic model's calibrated body and motor damage banks.
use super::*;
use crate::human_actor::ACTOR_ENTITY;
use crate::mission_load_session::game_tick::script_actions::borrow_actions;
use crate::original_program::{ScriptControl, ScriptDriveOrder, ScriptDriveStatus};

struct Crew {
    session: MissionLoadSession,
    cars: [Target; 3],
    player: ActorReferenceId,
    driver: ActorReferenceId,
    _fixture: TestFixture,
}

impl Crew {
    fn open(tag: &str, separation: f32) -> Self {
        let fixture = TestFixture::new(tag);
        fixture.write(MODEL, &hit_model());
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (player, cars) = targets(&mut session, scene);
        let (driver, _) = spawn_dummy_actor(&mut session, scene, ACTOR_ENTITY, [20.0; 3], FORWARD);
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        let [player_car, mover, goal] = cars;
        for (target, z) in [(mover, 2.0 + separation), (goal, -12.0)] {
            let pos = [0.0, 0.0, z];
            session.arena.set_frame_position(target.frame, pos).unwrap();
            session.arena.update_frame(target.frame).unwrap();
            let matrix = session.arena.world_matrix(target.frame).unwrap();
            let world = world_mut(&mut session);
            world.state_mut_inner(target.actor).unwrap().set_pos(pos);
            let car = world.car_mut(target.actor).unwrap();
            car.set_drive_pose(&matrix, FORWARD, 0.0).unwrap();
            car.set_test_analog_brake();
        }
        for (rider, car) in [(player, player_car), (driver, mover)] {
            dispatch(
                &mut session,
                ForceSeat {
                    human: Some(rider),
                    car: Some(car.actor),
                    seat: 0,
                },
            )
            .unwrap();
            assert_eq!(session.script_human_seat(rider), Some(0));
        }
        Self {
            session,
            cars,
            player,
            driver,
            _fixture: fixture,
        }
    }

    fn issue(&mut self, order: ScriptDriveOrder) -> ScriptDriveStatus {
        let s = &mut self.session;
        borrow_actions!(s)
            .drive(
                &mut s.loader.as_mut().unwrap().content.actors.world,
                &mut s.arena,
                &mut borrow_vehicles!(s),
                s.indicators.as_mut(),
                self.driver,
                self.cars[1].actor,
                order,
            )
            .unwrap()
    }

    fn finish(mut self) {
        self.session.release_script_actions();
        self.session.leave_gameplay_seat(Some(self.driver)).unwrap();
        close(self.session, self.cars);
    }
}

fn tick_drives(s: &mut MissionLoadSession) {
    let mut state = MissionScriptTickState::new();
    let mut report = MissionScriptTickReport::default();
    crate::native_precision::Pc24PrecisionState::run_owner(
        s,
        |s| &mut s.precision,
        |s| s.tick_script_actions(&mut state, &mut report, 50),
    );
    assert!(state.frontiers.is_empty(), "{:?}", state.frontiers);
}

#[test]
fn hunt_rechecks_motor_energy_at_the_strict_threshold_and_restores_the_hud_selector() {
    let mut crew = Crew::open("hunt-motor-energy", 25.0);
    let car = crew.cars[1].actor;
    let order = ScriptDriveOrder::Hunt {
        target: crew.player,
        flags: 0,
    };
    assert_eq!(crew.issue(order), ScriptDriveStatus::Running);
    let s = &mut crew.session;
    dispatch(s, SwitchShowEnergy { car, selector: 2 }).unwrap();
    // A dormant car skips the energy and target reads, even while the
    // scene binding is temporarily unavailable.
    let active = world(s).actor_act_state_word(car).unwrap();
    world_mut(s)
        .set_actor_act_state(car, crate::actor_world::ACTSTATE_INACTIVE, Some(&mut false))
        .unwrap();
    let frame = world_mut(s).actor_frame_mut(car).unwrap().take();
    tick_drives(s);
    assert_eq!(s.sledovacka.action_status(car), 0);
    *world_mut(s).actor_frame_mut(car).unwrap() = frame;
    world_mut(s)
        .set_actor_act_state(car, active, Some(&mut false))
        .unwrap();
    // The test motor's installed capacity is 16. The player's model is
    // close enough for the damaged hunter to finish its chase.
    for (fraction, expected) in [
        (0.15, 0),
        (0.149, crate::sledovacka::SledovackaStatus::Done as u32),
    ] {
        world_mut(s)
            .car_mut(car)
            .unwrap()
            .set_test_motor_energy(16.0 * fraction);
        tick_drives(s);
        assert_eq!(s.sledovacka.action_status(car), expected);
        let vehicle = world(s).car(car).unwrap();
        assert_eq!(vehicle.show_energy_selector().unwrap(), 2);
        assert!(vehicle.drive_engine_on().unwrap());
        assert_eq!(vehicle.script_speed_mps(), 0.0);
    }
    crew.finish();
}

#[test]
fn reverse_power_is_cleared_on_release_and_never_uses_the_forward_channel() {
    let mut crew = Crew::open("hunt-player-reverse", 18.0);
    let car = crew.cars[0].actor;
    let s = &mut crew.session;
    let reverse = GameplayInputState {
        backward: 1.0,
        ..Default::default()
    };
    for _ in 0..10 {
        s.tick_gameplay(50, &reverse).unwrap();
    }
    assert!(s.gameplay_tick.car_speed_mps < 0.0);
    assert_eq!(
        world(s).car(car).unwrap().test_applied_throttles(),
        [0.0, 1.0]
    );
    s.tick_gameplay(50, &GameplayInputState::default()).unwrap();
    assert_eq!(
        world(s).car(car).unwrap().test_applied_throttles(),
        [0.0; 2]
    );
    crew.finish();
}

#[test]
fn live_player_power_keeps_near_hunt_running_and_is_released_by_brakes_and_locks() {
    let mut crew = Crew::open("hunt-powered-player", 8.0);
    let car = crew.cars[0].actor;
    let drive = GameplayInputState {
        forward: 1.0,
        ..Default::default()
    };
    let powered =
        |s: &MissionLoadSession| world(s).car(car).unwrap().drive_power_applied().unwrap();
    for _ in 0..4 {
        crew.session.tick_gameplay(50, &drive).unwrap();
    }
    assert!(crew.session.gameplay_tick.car_speed_mps > 0.0);
    assert!(powered(&crew.session));
    assert_eq!(
        world(&crew.session)
            .car(car)
            .unwrap()
            .test_applied_throttles(),
        [1.0, 0.0]
    );
    let order = ScriptDriveOrder::Hunt {
        target: crew.player,
        flags: 0,
    };
    assert_eq!(crew.issue(order), ScriptDriveStatus::Running);
    assert!(crew.session.sledovacka.has_car(crew.cars[1].actor));
    crew.session
        .tick_gameplay(
            50,
            &GameplayInputState {
                handbrake: true,
                ..drive
            },
        )
        .unwrap();
    assert!(!powered(&crew.session));
    crew.session.release_script_actions();
    assert_eq!(crew.issue(order), ScriptDriveStatus::Done);
    crew.session.tick_gameplay(50, &drive).unwrap();
    assert!(powered(&crew.session));
    dispatch(
        &mut crew.session,
        Lock {
            car,
            owner: None,
            all: false,
            lock: true,
        },
    )
    .unwrap();
    crew.session.tick_gameplay(50, &drive).unwrap();
    assert!(!powered(&crew.session));
    crew.finish();
}

#[test]
fn removing_a_chase_from_the_players_car_keeps_the_live_drivetrain() {
    let mut crew = Crew::open("remove-player-car", 10.0);
    let car = crew.cars[0].actor;
    let s = &mut crew.session;
    for _ in 0..4 {
        s.tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let speed = s.gameplay_tick.car_speed_mps;
    assert!(speed > 0.0);
    world_mut(s).car_mut(car).unwrap().set_test_analog_brake();
    s.sledovacka.push_hunt(car, None, 0, 15000, [0.0; 3], 1.0);
    s.sledovacka.elements_mut()[0].script_owner = Some(crew.driver);
    assert_eq!(s.controlled_collision_cars().len(), 1);
    let frame = crew.cars[0].frame;
    s.arena.set_frame_on(frame, 0).unwrap();
    assert!(s.controlled_collision_cars().is_empty());
    s.arena.set_frame_on(frame, 1).unwrap();
    let live = s.arena.lookup_reference(frame);
    *world_mut(s).actor_frame_mut(car).unwrap() = Some(
        crate::script_scheduler::FrameReferenceId::from_existing(live.identity()),
    );
    assert!(s.controlled_collision_cars().is_empty());
    *world_mut(s).actor_frame_mut(car).unwrap() = Some(live);
    borrow_actions!(s)
        .control(
            &mut s.loader.as_mut().unwrap().content.actors.world,
            &mut s.arena,
            &mut borrow_vehicles!(s),
            s.game_inline.act_state_changed_mut(),
            ScriptControl::RemoveDriver { car },
        )
        .unwrap();
    assert!(!s.sledovacka.has_car(car));
    let live = world(s).car(car).unwrap();
    assert_eq!(live.script_speed_mps(), speed);
    assert!(live.drive_power_applied().unwrap());
    assert_eq!(live.seat_owner(0), Some(crew.player));
    crew.finish();
}

#[test]
fn moveto_stops_at_the_healthy_player_car_and_damages_both_live_bodies_once() {
    // This reverse node requests 2.5 m/s. The host slows an overspeed car
    // by 0.2 m/s in 50 ms before the sweep, so the contact is at 5 m/s.
    // The 1000 kg body loses 5/8 and the host fuse loses 5 * 3.2 points.
    check_reverse_impact("moveto-player-impact", -5.2, 0.375, 84.0);
}

#[test]
fn moveto_does_not_charge_the_approach_deceleration_to_either_car() {
    // Keep the 4.75 m/s approach too. Only 4.55 m/s reaches the bumper.
    check_reverse_impact("moveto-player-coast", -4.75, 1.0 - 4.55 / 8.0, 85.44);
}

fn check_reverse_impact(tag: &str, approach: f32, body: f32, health: f32) {
    let mut crew = Crew::open(tag, 4.25);
    let [player, mover, goal] = crew.cars;
    let destination = crew.session.arena.lookup_reference(goal.frame);
    let order = ScriptDriveOrder::MoveTo {
        destination,
        backwards: true,
        stop: true,
        flags: 0,
    };
    assert_eq!(crew.issue(order), ScriptDriveStatus::Running);
    let s = &mut crew.session;
    assert_eq!(s.sledovacka.elements()[0].driver.path[1].speed, 2.5);
    let candidates = s.controlled_collision_cars();
    assert_eq!(candidates.len(), 2);
    assert!(candidates.iter().any(|c| c.car_actor == Some(player.actor)));
    assert!(candidates.iter().any(|c| c.car_actor == Some(mover.actor)));
    for target in [player, mover] {
        dispatch(
            s,
            SwitchShowEnergy {
                car: target.actor,
                selector: 2,
            },
        )
        .unwrap();
        assert_eq!(energy(s, target), 1.0);
    }
    let parked = s.arena.frame_world_position(player.frame).unwrap();
    let start = s.arena.frame_world_position(mover.frame).unwrap();
    world_mut(s)
        .car_mut(mover.actor)
        .unwrap()
        .set_drive_motion(approach, FORWARD)
        .unwrap();
    tick_drives(s);
    let stopped = s.arena.frame_world_position(mover.frame).unwrap();
    assert!(stopped[2] < start[2] && stopped[2] - parked[2] >= 4.1);
    assert_eq!(s.arena.frame_world_position(player.frame).unwrap(), parked);
    assert_eq!(s.gameplay_tick.in_car, Some(player.actor));
    assert_eq!(
        world(s).car(player.actor).unwrap().seat_owner(0),
        Some(crew.player)
    );
    assert_eq!(s.gameplay_tick.combat.car_health, health);
    assert_eq!(s.sledovacka.action_status(mover.actor), 0);
    assert_eq!(s.sledovacka.elements()[0].driver.next_node, 1);
    let vehicle = world(s).car(mover.actor).unwrap();
    assert_eq!(vehicle.seat_owner(0), Some(crew.driver));
    assert_eq!(vehicle.script_speed_mps(), 0.0);
    assert_eq!(vehicle.test_applied_throttles(), [0.0; 2]);
    for target in [player, mover] {
        assert_eq!(energy(s, target), body);
        assert_eq!(s.gameplay_tick.vehicle_health(target.frame), health);
    }
    assert_eq!(s.gameplay_tick.vehicle_health(goal.frame), 100.0);
    crew.finish();
}
