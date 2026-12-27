//! Host scene, real car/player owners, live vertex buffers and synthetic VM input.
use super::*;
use crate::combat_gameplay::{CombatTarget, VehicleCondition, VEHICLE_ESCAPE_MS};
use crate::human_actor::HUMAN_PROPERTY_STRENGTH;
use crate::indicators::INDF_CAR_DAMAGE;
use crate::mission_load_session::game_tick::destruction::StrikeContact;
use crate::mission_load_session::game_tick::tests::{
    find_test_child, four_ds_with_material, mesh_frame_bytes, read_level_vertex_positions,
    spawn_model_actor,
};
use crate::vehicle_small_accessors::DEFZONE_BODY;

const MODEL: &str = "Models/HitTarget.4ds";
const NAMES: [&[u8]; 3] = [b"alpha", b"beta", b"gamma"];

#[path = "drive_impact_tests.rs"]
mod drive_impact;

pub(in crate::mission_load_session) fn hit_model() -> Vec<u8> {
    let vertices = [
        [-0.75, 0.1, -1.0],
        [0.0, 0.9, -1.0],
        [0.75, 1.65, -1.0],
        [-0.75, 0.1, 1.0],
        [0.0, 0.9, 1.0],
        [0.75, 1.65, 1.0],
    ];
    let panel = |name: &[u8], x| {
        mesh_frame_bytes(
            0,
            [x, 0.0, 0.0],
            name,
            &vertices,
            &[[0, 1, 2], [3, 4, 5]],
            None,
        )
    };
    four_ds_with_material(&[panel(b"BODY", 0.0), panel(b"SIDE", 1.75)])
}

#[derive(Clone, Copy)]
struct Target {
    actor: ActorReferenceId,
    frame: FrameKey,
    mesh: FrameKey,
    x: f32,
}

fn targets(session: &mut MissionLoadSession, scene: SceneKey) -> (ActorReferenceId, [Target; 3]) {
    session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -100.0,
            min_z: -100.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 20,
            height: 20,
        });
    let (player, _) = spawn_dummy_actor(session, scene, ACTOR_PLAYER, [0.0; 3], FORWARD);
    session.game_inline.set_player(Some(player));
    world_mut(session)
        .human_mut(player)
        .unwrap()
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_STRENGTH, 1.0_f32.to_bits());
    let cars = std::array::from_fn(|i| {
        let x = i as f32 * 15.0;
        let (actor, frame, _) =
            spawn_model_actor(session, scene, ACTOR_CAR, MODEL, [x, 0.0, 2.0], FORWARD);
        session.arena.set_frame_name(frame, Some(NAMES[i])).unwrap();
        let mesh = find_test_child(&session.arena, frame, b"BODY");
        let (state, services) = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .car_and_services_mut(actor)
            .unwrap();
        state.set_test_seats(services, &SEATS);
        state.set_test_hit_zones(services, &mut session.arena, &[(mesh, DEFZONE_BODY)]);
        let init = session.car_game_init_in_session(scene, actor).unwrap();
        assert_eq!(init.dyn_colls_inserted, 2);
        Target {
            actor,
            frame,
            mesh,
            x,
        }
    });
    (player, cars)
}

fn close(mut session: MissionLoadSession, cars: [Target; 3]) {
    session.release_gameplay_tick_host().unwrap();
    for target in cars.into_iter().rev() {
        session.car_game_done_in_session(target.actor).unwrap();
        let (car, services) = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .car_and_services_mut(target.actor)
            .unwrap();
        car.set_test_hit_zones(services, &mut session.arena, &[]);
        car.set_test_seats(services, &[]);
    }
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn setup(
    tag: &str,
) -> (
    TestFixture,
    MissionLoadSession,
    ActorReferenceId,
    [Target; 3],
) {
    let fixture = TestFixture::new(tag);
    fixture.write(MODEL, &hit_model());
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, cars) = targets(&mut session, scene);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    (fixture, session, player, cars)
}

fn energy(s: &mut MissionLoadSession, target: Target) -> f32 {
    let world = world_mut(s);
    let dead = world.actor_dead(target.actor).unwrap();
    let (car, services) = world.car_and_services_mut(target.actor).unwrap();
    car.show_car_energy(services, dead).unwrap()
}

fn damage_bar(s: &MissionLoadSession) -> Option<f32> {
    crate::session_hud_overlay::telemetry_from_session(
        s, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "test", "CHASE", 1,
    )
    .car_damage_bar
}

fn shoot(s: &mut MissionLoadSession, car: Target, side: f32, power: f32) -> Result<(), String> {
    let start = [car.x + side, 0.9, 0.0];
    let end = [car.x + side, 0.9, 4.0];
    let hit = s.first_shot_obstruction(&[car.frame], start, end).unwrap();
    let vehicle = hit.vehicle.unwrap();
    assert_eq!(vehicle.root(), car.frame);
    s.damage_vehicle_on_shot(vehicle, start, hit.point, power)
}

fn strike(s: &mut MissionLoadSession, player: ActorReferenceId) -> Result<(), String> {
    let StrikeContact::Cover { hit, .. } = s
        .plan_player_strike([0.0; 3], 0.0, 0.5)?
        .expect("car in reach")
    else {
        panic!("car was the first obstacle")
    };
    s.strike_vehicle(Some(player), hit.vehicle.unwrap(), hit.point, 0.0)
}

#[test]
fn melee_input_hits_the_nearest_live_car_blocks_a_human_and_reloads_the_watched_mode() {
    let (_fixture, mut s, player, cars) = setup("hit-melee");
    let [a, b, _] = cars;
    let car = a.actor;
    let before = read_level_vertex_positions(&mut s, a.mesh);
    dispatch(&mut s, ShowDamage { car, show: true }).unwrap();
    assert!(!s.indicators().unwrap().is_shown(INDF_CAR_DAMAGE));
    s.gameplay_tick.combat_targets.push(CombatTarget {
        id: 321,
        pos_xz: [0.0, 2.0],
        radius_m: 0.3,
        health: 100,
    });
    s.tick_gameplay(
        16,
        &GameplayInputState {
            select_weapon_slot: Some(4),
            fire_weapon: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        s.gameplay_tick
            .combat_targets
            .iter()
            .find(|t| t.id == 321)
            .unwrap()
            .health,
        100
    );
    assert_eq!(energy(&mut s, a), 0.375);
    assert_eq!(energy(&mut s, b), 1.0);
    assert_ne!(before, read_level_vertex_positions(&mut s, a.mesh));
    assert_eq!(before, read_level_vertex_positions(&mut s, b.mesh));
    let state = world(&s).player(player).unwrap();
    assert_eq!(state.watched_car(), Some(car));
    assert_eq!(state.car_damage_time(), 3000);
    assert!(s.indicators().unwrap().is_shown(INDF_CAR_DAMAGE));
    s.tick_watched_car(Some(player), 1).unwrap();
    assert_eq!(s.indicators().unwrap().car_damage(), 0.625);
    assert_eq!(damage_bar(&s), Some(0.625));
    dispatch(&mut s, ShowDamage { car, show: false }).unwrap();
    dispatch(&mut s, SwitchShowEnergy { car, selector: 2 }).unwrap();
    s.tick_watched_car(Some(player), 2998).unwrap();
    assert_eq!(s.indicators().unwrap().car_damage(), 0.5);
    assert_eq!(world(&s).player(player).unwrap().car_damage_time(), 1);
    world_mut(&mut s).set_actor_dead(car, true).unwrap();
    s.tick_watched_car(Some(player), 1).unwrap();
    assert_eq!(s.indicators().unwrap().car_damage(), 1.0);
    assert!(!s.indicators().unwrap().is_shown(INDF_CAR_DAMAGE));
    assert_eq!(damage_bar(&s), None);
    assert_eq!(world(&s).player(player).unwrap().car_damage_time(), -1);
    world_mut(&mut s).set_actor_dead(car, false).unwrap();
    s.finish_vehicle_hit_step().unwrap();
    strike(&mut s, player).unwrap();
    assert_eq!(world(&s).player(player).unwrap().watched_car(), None);
    assert_eq!(energy(&mut s, a), 0.0);
    close(s, cars);
}

#[test]
fn live_hand_and_strength_control_zone_loss_but_only_the_current_player_starts_the_bar() {
    use crate::human_actor::{
        HumanInventoryItem, GAMEITEM_BASEBALL_BAT, GAMEITEM_CROWBAR, GAMEITEM_KNIFE,
        GAMEITEM_KNUCKLEDUSTER, GAMEITEM_SWORD,
    };
    // At quarter strength a force unit costs 350 / (4 * 5600) of this
    // zone. The car's overall loss is independent of the weapon.
    for (item, expected) in [
        (0, 0.9375),
        (GAMEITEM_KNUCKLEDUSTER, 0.890625),
        (GAMEITEM_KNIFE, 0.90625),
        (GAMEITEM_BASEBALL_BAT, 0.84375),
        (GAMEITEM_SWORD, 0.21875),
        (GAMEITEM_CROWBAR, 0.921875),
    ] {
        let (_fixture, mut s, player, cars) = setup("hit-hand");
        let a = cars[0];
        let car = a.actor;
        s.gameplay_tick.weapon_visual.inventory_owner = Some(player);
        let human = world_mut(&mut s).human_mut(player).unwrap();
        human
            .inventory_mut()
            .set_right_hand(HumanInventoryItem::from_weapon_parts(item, 0, 0));
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_STRENGTH, 0.25_f32.to_bits());
        dispatch(&mut s, ShowDamage { car, show: true }).unwrap();
        let current = item != GAMEITEM_CROWBAR;
        if !current {
            s.game_inline.set_player(None);
        }
        strike(&mut s, player).unwrap();
        assert_eq!(energy(&mut s, a), expected, "item {item}");
        assert_eq!(
            world(&s).player(player).unwrap().watched_car(),
            current.then_some(car)
        );
        assert_eq!(s.indicators().unwrap().is_shown(INDF_CAR_DAMAGE), current);
        dispatch(&mut s, SwitchShowEnergy { car, selector: 2 }).unwrap();
        assert_eq!(energy(&mut s, a), 0.5);
        s.game_inline.set_player(Some(player));
        close(s, cars);
    }
}

#[test]
fn shot_hits_the_mesh_only_and_the_host_fuse_publishes_one_dead_actor_and_repairs_it() {
    let (_fixture, mut s, player, cars) = setup("hit-shot");
    let [a, b, c] = cars;
    let car = a.actor;
    dispatch(&mut s, ShowDamage { car, show: true }).unwrap();
    shoot(&mut s, a, 1.75, 12.0).unwrap();
    assert_eq!(energy(&mut s, a), 1.0);
    let report = s
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                fire_weapon: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(report.shots_fired, 1);
    assert_eq!(energy(&mut s, a), 0.625);
    assert_eq!(energy(&mut s, b), 1.0);
    assert_eq!(world(&s).player(player).unwrap().watched_car(), None);
    assert!(!s.indicators().unwrap().is_shown(INDF_CAR_DAMAGE));
    dispatch(&mut s, SwitchShowEnergy { car, selector: 2 }).unwrap();
    assert_eq!(energy(&mut s, a), 1.0);
    assert_eq!(s.gameplay_tick.vehicle_health(a.frame), 76.0);
    shoot(&mut s, a, 0.0, 80.0).unwrap();
    let mut events = Vec::new();
    let away = [100.0, 0.0, 100.0];
    s.tick_vehicle_damage(16, away, &mut events).unwrap();
    assert_eq!(
        s.gameplay_tick.vehicle_condition(a.frame),
        VehicleCondition::Burning {
            remaining_ms: VEHICLE_ESCAPE_MS
        }
    );
    assert_eq!(energy(&mut s, a), 1.0);
    s.tick_vehicle_damage(VEHICLE_ESCAPE_MS, away, &mut events)
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(energy(&mut s, a), 0.0);
    assert!(world(&s).actor_dead(car).unwrap());
    assert!(!world(&s).actor_dead(b.actor).unwrap());
    world_mut(&mut s).set_actor_dead(c.actor, true).unwrap();
    let snapshot = s.capture_binary_save_snapshot("mise01", &[]);
    s.restore_vehicle_damage().unwrap();
    assert_eq!(energy(&mut s, a), 1.0);
    assert!(world(&s).actor_dead(c.actor).unwrap());
    s.apply_saved_vehicle_damage(&snapshot).unwrap();
    assert_eq!(energy(&mut s, a), 0.0);
    assert_eq!(
        s.gameplay_tick.vehicle_condition(a.frame),
        VehicleCondition::Wreck
    );
    assert_eq!(s.take_vehicle_explosion_audio_trigger(), None);
    close(s, cars);
}

#[test]
fn a_stroke_can_exhaust_car_energy_without_spending_the_last_points_of_the_crash_fuse() {
    let (_fixture, mut s, player, cars) = setup("hit-stroke-fuse");
    let a = cars[0];
    let away = [100.0, 0.0, 100.0];
    dispatch(
        &mut s,
        SwitchShowEnergy {
            car: a.actor,
            selector: 2,
        },
    )
    .unwrap();
    shoot(&mut s, a, 1.75, 99.0).unwrap();
    assert_eq!(energy(&mut s, a), 1.0);
    for expected in [0.5, 0.0] {
        s.finish_vehicle_hit_step().unwrap();
        strike(&mut s, player).unwrap();
        s.tick_vehicle_damage(16, away, &mut Vec::new()).unwrap();
        assert_eq!(energy(&mut s, a), expected);
        assert_eq!(s.gameplay_tick.vehicle_health(a.frame), 1.0);
        assert_eq!(
            s.gameplay_tick.vehicle_condition(a.frame),
            VehicleCondition::Running
        );
        assert!(!world(&s).actor_dead(a.actor).unwrap());
    }
    shoot(&mut s, a, 1.75, 1.0).unwrap();
    s.tick_vehicle_damage(16, away, &mut Vec::new()).unwrap();
    assert_eq!(
        s.gameplay_tick.vehicle_condition(a.frame),
        VehicleCondition::Burning {
            remaining_ms: VEHICLE_ESCAPE_MS
        }
    );
    close(s, cars);
}

#[test]
fn gated_and_dead_targets_do_not_start_a_host_fuse_or_consume_an_unreached_zone() {
    let (_fixture, mut s, _, cars) = setup("hit-gated");
    let a = cars[0];
    let state = world_mut(&mut s).car_mut(a.actor).unwrap();
    let flags = state.detail_flags().unwrap();
    state.set_detail_flags(0).unwrap();
    state.corrupt_test_zone_range(true);
    shoot(&mut s, a, 0.0, 120.0).unwrap();
    world_mut(&mut s)
        .car_mut(a.actor)
        .unwrap()
        .set_detail_flags(flags)
        .unwrap();
    world_mut(&mut s).set_actor_dead(a.actor, true).unwrap();
    shoot(&mut s, a, 0.0, 120.0).unwrap();
    s.tick_vehicle_damage(16, [0.0; 3], &mut Vec::new())
        .unwrap();
    assert_eq!(s.gameplay_tick.vehicle_health(a.frame), 100.0);
    assert_eq!(
        s.gameplay_tick.vehicle_condition(a.frame),
        VehicleCondition::Running
    );
    assert_eq!(energy(&mut s, a), 0.0);
    world_mut(&mut s)
        .car_mut(a.actor)
        .unwrap()
        .corrupt_test_zone_range(false);
    world_mut(&mut s).set_actor_dead(a.actor, false).unwrap();
    assert_eq!(energy(&mut s, a), 1.0);
    close(s, cars);
}

#[test]
fn mixed_fire_blast_and_collision_hit_one_live_actor_in_event_order() {
    use crate::grenade_explosions::ExplosionEvent;
    use crate::mission_load_session::collision_response::VehicleContact;
    let (_fixture, mut s, _, cars) = setup("hit-mixed");
    let [a, b, _] = cars;
    let pos = s.arena.frame_world_position(a.frame).unwrap();
    let mut events = vec![
        ExplosionEvent {
            pos,
            radius: 2.0,
            power: 2.0,
            is_fire: true,
        },
        ExplosionEvent {
            pos,
            radius: 2.0,
            power: 8.0,
            is_fire: false,
        },
    ];
    s.tick_vehicle_damage(16, [100.0; 3], &mut events).unwrap();
    assert_eq!(s.gameplay_tick.vehicle_health(a.frame), 90.0);
    assert_eq!(s.gameplay_tick.vehicle_health(b.frame), 100.0);
    for (selector, expected) in [(0, 0.875), (1, 0.375), (3, 1.0), (2, 0.8)] {
        dispatch(
            &mut s,
            SwitchShowEnergy {
                car: a.actor,
                selector,
            },
        )
        .unwrap();
        assert_eq!(energy(&mut s, a), expected);
    }
    let contact = VehicleContact {
        frame: a.frame,
        point: pos,
        speed_loss_mps: 4.0,
    };
    s.damage_vehicle_at_impact(contact, 14.0).unwrap();
    assert_eq!(energy(&mut s, a), 0.3);
    assert_eq!(energy(&mut s, b), 1.0);
    close(s, cars);
}

#[test]
fn collision_uses_each_live_threshold_below_the_crash_fuse_and_a_seat_cancels_the_watch() {
    use crate::mission_load_session::collision_response::VehicleContact;
    let (_fixture, mut s, player, cars) = setup("hit-two-cars");
    let [a, b, _] = cars;
    dispatch(
        &mut s,
        ShowDamage {
            car: a.actor,
            show: true,
        },
    )
    .unwrap();
    strike(&mut s, player).unwrap();
    assert_eq!(
        world(&s).player(player).unwrap().watched_car(),
        Some(a.actor)
    );
    s.finish_vehicle_hit_step().unwrap();
    dispatch(
        &mut s,
        ForceSeat {
            human: Some(player),
            car: Some(b.actor),
            seat: 0,
        },
    )
    .unwrap();
    s.tick_watched_car(Some(player), 1).unwrap();
    assert_eq!(world(&s).player(player).unwrap().watched_car(), None);
    assert!(!s.indicators().unwrap().is_shown(INDF_CAR_DAMAGE));
    for car in [a.actor, b.actor] {
        dispatch(&mut s, SwitchShowEnergy { car, selector: 2 }).unwrap();
    }
    let contact = VehicleContact {
        frame: a.frame,
        point: s.arena.frame_world_position(a.frame).unwrap(),
        speed_loss_mps: 2.0,
    };
    // The driver's 3 m/s loss is above the native minimum. The target's
    // own 2 m/s loss equals it. Neither crosses the host's 3.5 m/s gate.
    s.damage_vehicles_on_contact(3.0, Some(contact)).unwrap();
    assert_eq!(energy(&mut s, a), 0.5);
    assert_eq!(energy(&mut s, b), 0.625);
    // Neither a repeated player sweep nor the opposite scripted sweep can
    // charge the pair twice, even if the second loss is over the threshold.
    let next = VehicleContact {
        speed_loss_mps: 3.0,
        ..contact
    };
    s.damage_vehicles_on_contact(3.0, Some(next)).unwrap();
    s.damage_driven_vehicle_contact(
        a.frame,
        VehicleContact {
            frame: b.frame,
            ..next
        },
    )
    .unwrap();
    assert_eq!(energy(&mut s, a), 0.5);
    assert_eq!(energy(&mut s, b), 0.625);
    s.clear_vehicle_contacts();
    s.damage_vehicles_on_contact(3.0, Some(next)).unwrap();
    assert_eq!(energy(&mut s, a), 0.125);
    assert_eq!(energy(&mut s, b), 0.25);
    assert_eq!(s.gameplay_tick.vehicle_health(a.frame), 100.0);
    assert_eq!(s.gameplay_tick.vehicle_health(b.frame), 100.0);
    close(s, cars);
}

#[test]
fn hit_failure_preserves_the_watch_prefix_and_a_stale_target_never_updates_its_replacement() {
    let (_fixture, mut s, player, cars) = setup("hit-failure");
    let a = cars[0];
    let car = a.actor;
    dispatch(&mut s, ShowDamage { car, show: true }).unwrap();
    let hud = s.indicators.take();
    assert!(strike(&mut s, player).unwrap_err().contains("HUD"));
    assert_eq!(world(&s).player(player).unwrap().watched_car(), Some(car));
    assert_eq!(energy(&mut s, a), 1.0);
    s.indicators = hud;
    world_mut(&mut s)
        .car_mut(car)
        .unwrap()
        .corrupt_test_zone_range(true);
    assert!(strike(&mut s, player).unwrap_err().contains("range"));
    assert!(s.indicators().unwrap().is_shown(INDF_CAR_DAMAGE));
    assert!(s
        .tick_watched_car(Some(player), 2999)
        .unwrap_err()
        .contains("range"));
    assert_eq!(world(&s).player(player).unwrap().car_damage_time(), 3000);
    assert!(shoot(&mut s, a, 0.0, 20.0).unwrap_err().contains("range"));
    assert_eq!(s.gameplay_tick.vehicle_health(a.frame), 100.0);
    world_mut(&mut s)
        .car_mut(car)
        .unwrap()
        .corrupt_test_zone_range(false);
    let stale = ActorReferenceId::from_existing(car.identity());
    world_mut(&mut s)
        .player_mut(player)
        .unwrap()
        .watch_struck_car(stale);
    s.tick_watched_car(Some(player), 10).unwrap();
    assert_eq!(world(&s).player(player).unwrap().watched_car(), None);
    assert!(!s.indicators().unwrap().is_shown(INDF_CAR_DAMAGE));
    assert_eq!(energy(&mut s, a), 1.0);
    close(s, cars);
}

/// Globals select modes before any hit. The entity then samples the same
/// three actors on two consecutive ticks, with another shot between reads.
pub(in crate::mission_load_session) fn exercise_three_car_hits(
    mut session: MissionLoadSession,
    scene: SceneKey,
) {
    let (player, cars) = targets(&mut session, scene);
    let [a, b, c] = cars;
    let mut budget = DispatchBudget::new(100).unwrap();
    session
        .run_global_program_start(&mut budget, &mut GameInitProgramDiagnostic)
        .unwrap();
    session
        .run_owned_global_program_in_world(
            b"GameInitEnd",
            &mut SessionGameDiffPrograms,
            &mut budget,
            &mut GameInitProgramDiagnostic,
            GAME_INIT_PROGRAM_LOCALES,
        )
        .unwrap();
    assert_eq!(
        session.loader().unwrap().content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap(),
        &[1.0, 1.0, 1.0]
    );
    assert!(world(&session)
        .car(a.actor)
        .unwrap()
        .is_show_damage()
        .unwrap());
    strike(&mut session, player).unwrap();
    session.finish_vehicle_hit_step().unwrap();
    strike(&mut session, player).unwrap();
    shoot(&mut session, b, 0.0, 32.0).unwrap();
    shoot(&mut session, c, 0.0, 16.0).unwrap();
    for second in [false, true] {
        if second {
            shoot(&mut session, c, 0.0, 16.0).unwrap();
        }
        let tick = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(tick.mission_scripts.total_isolated_actors, 0);
        assert_eq!(tick.mission_scripts.entity_programs_ticked, 1);
        let world = world(&session);
        let entity = world
            .owned_actor_references()
            .find(|&a| world.entity(a).is_ok())
            .unwrap();
        let vm = world
            .entity(entity)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap();
        let values = vm.fields.floats.as_deref().unwrap();
        assert_eq!(&values[..3], &[0.0, 0.0, 0.5]);
        if second {
            assert_eq!(&values[3..], &[0.0, 0.0, 0.0, 1.0]);
        }
    }
    for target in cars {
        assert!(!world(&session).actor_dead(target.actor).unwrap());
        assert!(!session.gameplay_tick.vehicle_disabled(target.frame));
    }
    close(session, cars);
}
