use super::{
    scene_actors, wall_at_five, ActorReferenceId, Actors, FrameReferenceId, HUMAN_PROPERTY_SPEED,
};
use crate::mission_components::{WEBF_BLOCKED, WEBF_ONEWAY};

mod route_retries {
    include!("waypoint_retry_tests.rs");
}

/// Synthetic check.bin, with directed connections following the node array.
pub(crate) fn script_web(points: &[(u16, [f32; 3])], links: &[(usize, usize, u16)]) -> Vec<u8> {
    let mut bytes = 0x01ab_cedfu32.to_le_bytes().to_vec();
    bytes.extend((points.len() as u32).to_le_bytes());
    let mut edges = Vec::new();
    for (index, (id, pos)) in points.iter().enumerate() {
        let mut node = [0u8; 30];
        for (i, v) in pos.iter().enumerate() {
            node[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }
        node[12..14].copy_from_slice(&2u16.to_le_bytes());
        node[14..16].copy_from_slice(&id.to_le_bytes());
        for &(_, to, flags) in links.iter().filter(|(from, _, _)| *from == index) {
            node[29] += 1;
            let dist = pos
                .iter()
                .zip(points[to].1)
                .map(|(&a, b)| (a - b) * (a - b))
                .sum::<f32>()
                .sqrt();
            edges.extend((to as u16).to_le_bytes());
            edges.extend(flags.to_le_bytes());
            edges.extend(dist.to_le_bytes());
        }
        bytes.extend(node);
    }
    bytes.extend(edges);
    bytes
}

fn open(
    tag: &str,
    commands: &str,
    points: &[(u16, [f32; 3])],
    links: &[(usize, usize, u16)],
) -> Actors {
    Actors::open_with_setup(tag, commands, |fixture| {
        fixture.write("missions/mise07/check.bin", &script_web(points, links));
    })
}

fn animated_walker(tag: &str, commands: &str) -> (Actors, crate::model_loading::ModelKey) {
    let mut a = Actors::open_with_setup(tag, commands, |fixture| {
        fixture.write(
            "missions/mise07/check.bin",
            &script_web(&[(4, [0., 0., 1.]), (7, [1., 0., 0.])], &[]),
        );
        fixture.write(
            "Anims/wave.5ds",
            &crate::mission_load_session::game_tick::tests::synthetic_5ds(b"base"),
        );
    });
    let (agent, model) = super::presentation_tests::attach_entity(&mut a.session, a.scene);
    assert_eq!(a.agent, agent);
    super::make_live(a.world_mut(), agent);
    a.place(agent, [0.; 3]);
    (a, model)
}

#[test]
fn entity_pose_yields_to_real_steps_and_wait_stays_until_arrival() {
    let (mut a, model) = animated_walker(
        "npc-loop-walk",
        "dim_flt 1\nenemy_playanim \"wave.i3d\",0\ncommandblock 0\n\
         commandblock 1\nenemy_move 4,run\nenemy_look 0\nenemy_wait\nlet flt[0] = 9\ncommandblock 0",
    );
    a.advance(1);
    assert!(a.session.script_controls_animation(model.root()));
    assert_eq!(a.fields().floats.as_deref().unwrap(), [400.]);
    let agent = a.agent;
    a.world_mut()
        .set_human_property(agent, HUMAN_PROPERTY_SPEED, 0.)
        .unwrap();
    a.advance(2);
    assert_eq!(a.position(), [0.; 3]);
    assert!(a.session.script_controls_animation(model.root()));
    assert_eq!(a.entity().game_init_state().walk_retry_time, 100);
    let wait = a.fields().program_counter();
    a.world_mut()
        .set_human_property(agent, HUMAN_PROPERTY_SPEED, 1.)
        .unwrap();
    a.advance(1);
    assert_eq!(a.position(), [0., 0., 0.25]);
    assert_eq!(a.entity().game_init_state().script_walking, 1);
    assert_eq!(a.entity().script_flags() & 0x816, 0x806);
    assert!(!a.session.script_controls_animation(model.root()));
    assert_eq!(
        a.session
            .arena
            .original_model_driver_animation_set(model, 0)
            .unwrap(),
        None
    );
    a.advance(3);
    let reached = a.position();
    assert_eq!(reached, [0., 0., 1.]);
    assert_eq!(a.human().runtime.pos, reached);
    assert_eq!(a.fields().program_counter(), wait);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [400.]);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    // A parked WAIT cleared continuation. It advances to LET on the
    // next process call, then LET executes on the following call.
    a.advance(1);
    assert_eq!(a.fields().program_counter(), wait + 1);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [400.]);
    a.advance(1);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [9.]);
    a.finish();
}

#[test]
fn a_looping_pose_allows_fire_only_after_its_blocking_extension_releases() {
    let (mut a, model) = animated_walker(
        "npc-loop-fire",
        "dim_flt 1\nhuman_addweapon 1,8,2,0\nenemy_playanim \"wave.i3d\",0\ncommandblock 0\n\
         commandblock 1\nentity_action_fire 0,10\nentity_wait\ncommandblock 0",
    );
    a.session.definition_tables = super::synthetic_firearm(40.0);
    a.place(a.leader, [0.0, 0.0, 3.0]);
    a.advance(1);
    assert!(a.session.script_controls_animation(model.root()));
    let agent = a.agent;
    let block = |a: &mut Actors, blocking| {
        let human = a.world_mut().human_mut(agent).unwrap();
        let playback = human.animation_machine.playback_mut().unwrap();
        playback.ext_on = true;
        playback.ext_blocks_ready = blocking;
    };
    block(&mut a, true);
    a.advance(4);
    assert_eq!(a.ammo(), (2, 0));
    assert_eq!(a.energy(a.leader), 100.0);
    let wait = a.fields().program_counter();
    block(&mut a, false);
    a.advance(1);
    assert_eq!(a.ammo(), (1, 0));
    assert_eq!(a.energy(a.leader), 60.0);
    assert_eq!(a.fields().program_counter(), wait);
    a.finish();
}

#[test]
fn a_single_play_in_the_first_slot_finishes_before_walking() {
    let (mut a, model) = animated_walker(
        "npc-once-walk",
        "dim_flt 1\nentity_playanim \"wave.i3d\",0,SIMPLE\nentity_move 4,run\nentity_wait\ncommandblock 0",
    );
    a.advance(7);
    assert_eq!(a.position(), [0.; 3]);
    assert!(a.session.script_controls_animation(model.root()));
    assert_eq!(a.entity().game_init_state().walk_retry_time, 0);
    a.advance(7);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert!(!a.session.script_controls_animation(model.root()));
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.finish();
}

#[test]
fn lookto_can_turn_under_a_pose_but_waits_for_a_blocking_extension() {
    let (mut a, model) = animated_walker(
        "npc-loop-turn",
        "dim_flt 1\nentity_playanim \"wave.i3d\",0\ncommandblock 0\n\
         commandblock 1\nentity_lookto 7\nentity_wait\nlet flt[0] = 9\ncommandblock 0",
    );
    a.advance(1);
    let agent = a.agent;
    let block = |a: &mut Actors, blocking| {
        let human = a.world_mut().human_mut(agent).unwrap();
        let playback = human.animation_machine.playback_mut().unwrap();
        playback.ext_on = true;
        playback.ext_blocks_ready = blocking;
    };
    let dir = a.human().dir();
    block(&mut a, true);
    a.advance(3);
    assert_eq!(a.human().dir(), dir);
    assert_eq!(a.entity().script_flags() & 0x18, 8);
    block(&mut a, false);
    a.advance(18);
    assert!(a.human().dir()[0] > 0.999);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [9.]);
    assert!(a.session.script_controls_animation(model.root()));
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.finish();
}

#[test]
fn move_wait_run_wait_lookto_wait_reach_the_authored_points_in_order() {
    // Both actor register zero and point zero exist. The bare ID must turn
    // the actor left towards the point, away from the leader at +X.
    let mut a = open(
        "npc-walk-turn",
        "dim_flt 2\nlet flt[0] = 6.9\nenemy_move flt[0]\nenemy_wait\n\
        entity_move 17,run\nentity_wait\nenemy_lookto 0\nenemy_wait\n\
        let flt[1] = 9\ncommandblock 0",
        &[
            (0, [-1., 0.12, 1.]),
            (6, [0.34, 0.12, 0.]),
            (17, [0.34, 0.12, 1.]),
        ],
        &[],
    );
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 7);
    assert!((a.position()[0] - 0.085).abs() < 0.0001);
    assert_eq!(a.entity().script_flags() & 0x81c, 0x800);
    a.advance(3);
    assert!((a.position()[0] - 0.34).abs() < 0.0001);
    assert_eq!(a.fields().program_counter(), 7);
    assert_eq!(a.entity().script_flags() & 0x81c, 0x10);
    a.advance(2);
    assert_eq!(a.position()[2], 0.25);
    assert_eq!(a.entity().script_flags() & 0x81c, 0x804);
    a.advance(3);
    let reached = a.position();
    assert!((reached[0] - 0.34).abs() < 0.0001);
    assert_eq!([reached[1], reached[2]], [0., 1.]);
    assert_eq!(a.human().runtime.pos, reached);
    assert_eq!(a.world().state(a.agent).unwrap().pos(), reached);
    assert_eq!(a.fields().program_counter(), 9);
    a.advance(3);
    assert_eq!(a.fields().program_counter(), 11);
    assert_eq!(a.entity().script_flags() & 0x81c, 8);
    assert_eq!(a.fields().floats.as_deref().unwrap()[1], 0.);
    assert!(a.human().dir()[0] < -0.1 && a.human().dir()[2] > 0.9);
    a.advance(15);
    assert_eq!(a.fields().floats.as_deref().unwrap()[1], 9.);
    assert_eq!(a.entity().script_flags() & 0x81c, 0x10);
    assert_eq!(a.position(), reached);
    let dir = a.human().dir();
    assert!(dir[0] < -0.999 && dir[2].abs() < 0.001, "{dir:?}");
    assert_eq!(a.world().state(a.agent).unwrap().dir(), dir);
    let frame = a.frame(a.agent);
    assert!(a.session.arena.frame_world_direction(frame).unwrap()[0] < -0.999);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 3);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn lookto_during_move_waits_for_the_walk_and_speech_ends_independently() {
    let mut a = open(
        "npc-walk-speak",
        "enemy_move 9,run\nentity_lookto 10\nenemy_talk 0,1234,4\nenemy_wait\nentity_stop",
        &[(9, [0., 0., 1.]), (10, [2., 0., 1.])],
        &[],
    );
    a.advance(1);
    assert_eq!(a.entity().script_flags() & 0x83c, 0x82c);
    assert_eq!(a.fields().program_counter(), 7);
    assert!(a
        .entity()
        .game_init_state()
        .action_manager
        .turn_after_move
        .is_some());
    a.advance(3);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert_eq!(a.human().dir(), [0., 0., 1.]);
    assert_eq!(a.entity().script_flags() & 0x83c, 8);
    assert_eq!(a.entity().game_init_state().script_speech, None);
    assert_eq!(a.fields().program_counter(), 7);
    a.advance(1);
    assert!(a.human().dir()[0] > 0.1 && a.human().dir()[2] > 0.9);
    assert_eq!(a.human().velocity(), [0.; 3]);
    a.advance(14);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert!(a.human().dir()[0] > 0.999);
    assert!(a.fields().program_counter() >= 8);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
    a.finish();
}

#[test]
fn lookto_at_the_just_reached_point_normalizes_to_up_and_releases_wait() {
    let mut a = open(
        "npc-coincident-turn",
        "dim_flt 1\nenemy_move 4,run\nenemy_wait\nenemy_lookto 4\nenemy_wait\n\
         let flt[0] = 9\ncommandblock 0",
        &[(4, [0., 0., 1.])],
        &[],
    );
    a.advance(4);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert_eq!(a.human().dir(), [0., 0., 1.]);
    a.advance(3);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [0.]);
    assert!(a.human().dir()[0] > 0.1 && a.human().dir()[2] > 0.9);
    a.advance(16);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [9.]);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert_eq!(a.human().dir(), [0., 1., 0.]);
    assert_eq!(a.world().state(a.agent).unwrap().dir(), a.human().dir());
    assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn vertical_actor_setdir_can_turn_to_a_horizontal_point() {
    let mut a = open(
        "npc-vertical-turn",
        "dim_flt 1\ndim_frm 1\nfindframe 0,\"destination\"\nactor_setdir 1,0\ncommandblock 0\n\
         commandblock 1\nenemy_lookto 4\nenemy_wait\nlet flt[0] = 9\ncommandblock 0",
        &[(4, [13., -4., 10.])],
        &[],
    );
    a.place(a.agent, [13., -4., 9.]);
    a.advance(1);
    assert_eq!(a.human().dir(), [0., 1., 0.]);
    a.advance(18);
    assert_eq!(a.fields().floats.as_deref().unwrap(), [9.]);
    assert_eq!(a.position(), [13., -4., 9.]);
    assert_eq!(a.human().dir(), [0., 0., 1.]);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn directed_web_requires_the_corner_and_ignores_a_blocked_shortcut() {
    let mut a = open(
        "npc-corner",
        "enemy_move 3,run\nenemy_wait\nentity_stop",
        &[(1, [0.; 3]), (2, [0., 0., 1.]), (3, [1., 0., 1.])],
        &[(0, 2, 2 | WEBF_BLOCKED), (0, 1, 2), (1, 2, 2)],
    );
    a.advance(4);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert_eq!(a.entity().script_flags() & 0x810, 0x800);
    assert_eq!(a.fields().program_counter(), 5);
    a.advance(4);
    assert_eq!(a.position(), [1., 0., 1.]);
    assert_eq!(a.entity().script_flags() & 0x810, 0x10);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.finish();
}

#[test]
fn web_point_above_the_soles_preserves_ground_and_waits_for_xz() {
    let mut a = open(
        "npc-web-step",
        "enemy_move 4,run\nenemy_wait\nenemy_stop",
        &[(4, [0., 0.32, 1.])],
        &[],
    );
    a.advance(3);
    assert_eq!(a.position(), [0., 0., 0.75]);
    assert_eq!(a.fields().program_counter(), 5);
    a.advance(1);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn unreachable_floor_and_forbidden_link_hold_the_original_wait() {
    for (points, links) in [
        (vec![(2, [0., 0.56, 0.])], vec![]),
        (vec![(2, [0., 4., 0.])], vec![]),
        (
            vec![(1, [0.; 3]), (2, [1., 0., 0.])],
            vec![(0, 1, 2 | WEBF_ONEWAY)],
        ),
    ] {
        let mut a = open(
            "npc-no-route",
            "enemy_move 2,run\nenemy_wait\nenemy_stop",
            &points,
            &links,
        );
        a.advance(23);
        assert_eq!(a.position(), [0.; 3]);
        assert_eq!(a.human().velocity(), [0.; 3]);
        assert_eq!(a.entity().script_flags() & 0x810, 0x800);
        assert_eq!(a.fields().program_counter(), 5);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
        a.finish();
    }
}

#[test]
fn move_enters_the_reachable_side_of_the_web_when_the_nearest_node_is_behind_a_wall() {
    let mut a = open(
        "npc-web-ingress",
        "enemy_move 4,run\nenemy_wait\nenemy_stop",
        &[
            (4, [0., 0., 6.]),
            (1, [3., 0., 4.]),
            (2, [11., 0., 4.]),
            (3, [11., 0., 6.]),
        ],
        &[(1, 2, 2), (2, 3, 2), (3, 0, 2)],
    );
    a.session.collision = wall_at_five();
    a.place(a.agent, [0., 0., 4.]);
    for (ticks, pos) in [
        (12, [3., 0., 4.]),
        (32, [11., 0., 4.]),
        (8, [11., 0., 6.]),
        (44, [0., 0., 6.]),
    ] {
        a.advance(ticks);
        assert_eq!(a.position(), pos);
        assert_eq!(a.fields().program_counter(), 5);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    }
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 6);
    a.finish();
}

#[test]
fn web_ingress_uses_the_sixteenth_checkpoint_but_never_skips_to_the_seventeenth() {
    for (count, expected_x) in [(15u16, 0.25), (16, 0.)] {
        let mut points = (1..=count)
            .map(|id| (id, [id as f32 * 0.01, 0., 6.]))
            .collect::<Vec<_>>();
        let entry = points.len();
        points.push((count + 1, [3., 0., 4.]));
        let mut a = open(
            "npc-web-ingress-limit",
            "enemy_move 1,run\nenemy_wait\nenemy_stop",
            &points,
            &[(entry, 0, 2)],
        );
        let start = [0., 0., 4.];
        a.session.collision = wall_at_five();
        a.place(a.agent, start);
        a.advance(1);
        assert_eq!(a.position(), [expected_x, 0., 4.]);
        assert_eq!(a.fields().program_counter(), 5);
        // Temporary exclusions do not escape the lookup.
        let web = a.session.navigation.web_path().unwrap();
        assert_eq!(web.get_near_node(start, -1., 0x13).unwrap(), 0);
        assert_eq!(web.node(0).unwrap().flags() & WEBF_BLOCKED, 0);
        a.finish();
    }
}

#[test]
fn physical_block_replans_the_failed_edge_without_reissuing_move_or_losing_the_turn() {
    let mut a = open(
        "npc-web-replan",
        "enemy_move 4,run\nenemy_lookto 3\nenemy_wait\nenemy_stop",
        &[
            (1, [0., 0., 4.]),
            (4, [0., 0., 6.]),
            (2, [11., 0., 4.]),
            (3, [11., 0., 6.]),
        ],
        &[(0, 1, 2), (0, 2, 2), (2, 3, 2), (3, 1, 2)],
    );
    a.place(a.agent, [0., 0., 4.]);
    a.advance(1);
    assert_eq!(a.position(), [0., 0., 4.25]);
    // The short edge remains legal in the web. Its wall arrives after
    // the job started and stays installed throughout the detour.
    a.session.collision = wall_at_five();
    a.advance(6);
    assert_ne!(a.entity().game_init_state().walk_retry_time, 0);
    let mut crossed = false;
    for _ in 0..150 {
        let manager = &a.entity().game_init_state().action_manager;
        assert_eq!(manager.uid, 2);
        if manager.is_empty() {
            break;
        }
        assert_eq!(a.fields().program_counter(), 6);
        a.advance(1);
        let [x, _, z] = a.position();
        if (z - 5.).abs() < 0.2 {
            assert!(x > 10., "crossing at {x}, {z}");
            crossed = true;
        }
    }
    assert!(crossed);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.position(), [0., 0., 6.]);
    assert_eq!(a.human().dir(), [1., 0., 0.]);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 7);
    a.finish();
}

#[test]
fn move_retries_around_a_live_pedestrian_without_changing_their_collisions() {
    use crate::game_collision::DynamicCollisionGrid;
    use crate::human_actor::{create_dyn_colls, erase_dyn_colls};
    let mut a = open(
        "npc-web-pedestrian",
        "enemy_move 4,run\nenemy_wait\nenemy_stop",
        &[
            (1, [0.; 3]),
            (4, [0., 0., 4.]),
            (2, [3., 0., 0.]),
            (3, [3., 0., 4.]),
        ],
        &[(0, 1, 2), (0, 2, 2), (2, 3, 2), (3, 1, 2)],
    );
    let blocker = a.leader;
    let pos = [0., 0., 2.];
    a.place(blocker, pos);
    let frame = a.frame(blocker);
    let reference = a.session.arena.lookup_reference(frame);
    a.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -2.,
            min_z: -2.,
            cell_size_x: 1.,
            cell_size_z: 1.,
            width: 10,
            height: 10,
        });
    let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
    assert!(create_dyn_colls(
        world.human_mut(blocker).unwrap(),
        blocker,
        frame,
        Some(reference),
        Some(frame),
        &mut a.session.collision,
        |_| pos,
    )
    .unwrap());
    a.advance(9);
    assert_ne!(a.entity().game_init_state().walk_retry_time, 0);
    assert_eq!(a.fields().program_counter(), 5);
    a.advance(24);
    assert!(a.position()[0] > 1.);
    assert_eq!(a.fields().program_counter(), 5);
    a.advance(48);
    assert_eq!(a.position(), [0., 0., 4.]);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.session.arena.frame_world_position(frame).unwrap(), pos);
    assert!(a.session.collision.next_coll_owners().is_empty());
    let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
    assert_eq!(
        erase_dyn_colls(world.human_mut(blocker).unwrap(), &mut a.session.collision).unwrap(),
        2
    );
    a.finish();
}

#[test]
fn a_wall_stalls_move_until_the_actual_sweep_reaches_the_destination() {
    let mut a = open(
        "npc-web-wall",
        "enemy_move 4,run\nenemy_wait\nenemy_stop",
        &[(4, [0., 0., 8.])],
        &[],
    );
    a.session.collision = wall_at_five();
    a.advance(45);
    let z = a.position()[2];
    assert!(z > 4. && z < 5., "{z}");
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.entity().script_flags() & 0x810, 0x800);
    assert_ne!(a.entity().game_init_state().walk_retry_time, 0);
    a.session.collision = Default::default();
    a.advance(22);
    assert!((a.position()[2] - 8.).abs() < 0.001);
    assert_eq!(a.human().velocity(), [0.; 3]);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.finish();
}

fn car_pickup_with_pedestrian(tag: &str, pos: [f32; 3]) -> (Actors, ActorReferenceId) {
    let mut a = Actors::open(
        tag,
        "findactor 2,\"sedan\"\nenemy_move_to_car 2,1\nenemy_wait\nentity_usecar 2,1\nentity_wait",
    );
    // The door is at [0, 0, 4]. There are no authored detour nodes here.
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [-1.75, 0., 4.]);
    let blocker = a.leader;
    a.place(blocker, pos);
    add_pedestrian_collisions(&mut a, blocker);
    (a, car)
}

fn add_pedestrian_collisions(a: &mut Actors, actor: ActorReferenceId) {
    let frame = a.frame(actor);
    let pos = a.session.arena.frame_world_position(frame).unwrap();
    let reference = a.session.arena.lookup_reference(frame);
    let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
    assert!(crate::human_actor::create_dyn_colls(
        world.human_mut(actor).unwrap(),
        actor,
        frame,
        Some(reference),
        Some(frame),
        &mut a.session.collision,
        |_| pos,
    )
    .unwrap());
    world
        .sync_on_foot_collisions(&mut a.session.arena, &mut a.session.collision, actor)
        .unwrap();
}

#[test]
fn walker_can_clear_a_grazing_bystander_on_a_single_edge_without_phasing_through_it() {
    for sign in [-1.0, 1.0] {
        let mut a = open(
            "npc-web-grazing",
            "enemy_move 2,run\nenemy_wait\nenemy_stop",
            &[(1, [0.; 3]), (2, [0., 0., 4.])],
            &[(0, 1, 2)],
        );
        a.session.collision.install_dynamic_grid_for_test(
            crate::game_collision::DynamicCollisionGrid {
                min_x: -2.,
                min_z: -2.,
                cell_size_x: 1.,
                cell_size_z: 1.,
                width: 10,
                height: 10,
            },
        );
        let other = a.leader;
        let fixed = [sign * 0.55, 0., 2.];
        a.place(other, fixed);
        add_pedestrian_collisions(&mut a, other);
        let mut side = false;
        for _ in 0..60 {
            let from = a.position();
            a.advance(1);
            let to = a.position();
            side |= to[0] * sign < 0.;
            assert_eq!(
                a.session.on_foot_dynamic_hit(a.agent, from, to).unwrap(),
                None
            );
            if to == [0., 0., 4.] {
                break;
            }
        }
        assert!(side);
        assert_eq!(a.position(), [0., 0., 4.]);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
        assert!(a.entity().game_init_state().ghost.actors.is_empty());
        assert_eq!(
            a.session
                .arena
                .frame_world_position(a.frame(other))
                .unwrap(),
            fixed
        );
        let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
        assert_eq!(
            crate::human_actor::erase_dyn_colls(
                world.human_mut(other).unwrap(),
                &mut a.session.collision
            )
            .unwrap(),
            2
        );
        a.finish();
    }
}

// A swung leaf grazes the walker's leg on approach to the middle node.
// Sitting exactly on that marker is physically impossible. Give it a
// measured reach in check.bin and leave every collision registered.
fn doorway_walker(
    commands: &str,
    width_cm: u16,
    side: f32,
    fence: bool,
) -> (Actors, ActorReferenceId) {
    use crate::game_collision::DynamicCollisionGrid;
    use crate::native_precision::Pc24PrecisionState;
    let mut a = Actors::open_with_setup("npc-web-door", commands, |fixture| {
        let mut bytes = script_web(
            &[
                (1, [0.; 3]),
                (2, [0., 0., 1.5]),
                (3, [-side * 0.35, 0., 3.5]),
            ],
            &[(0, 1, 2), (1, 2, 2)],
        );
        let offset = 8 + 30 + 0x10;
        bytes[offset..offset + 2].copy_from_slice(&width_cm.to_le_bytes());
        // The high half is not part of the navigation width.
        bytes[offset + 2..offset + 4].copy_from_slice(&0xfff0_u16.to_le_bytes());
        fixture.write("missions/mise07/check.bin", &bytes);
    });
    let s = &mut a.session;
    s.collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -5.,
            min_z: -5.,
            cell_size_x: 1.,
            cell_size_z: 1.,
            width: 10,
            height: 10,
        });
    let door = Pc24PrecisionState::run_owner(
        s,
        |s| &mut s.precision,
        |s| {
            // The positive local X panel swings towards +Z, beyond the
            // middle node. Its hinge is inside the walker's swept radius.
            let leaf = scene_actors::add_leaf(s, [side * 0.38, 0., 1.5], 0.8);
            let world = &mut s.loader.as_mut().unwrap().content.actors.world;
            world
                .door_set_open_pose(&mut s.arena, &mut s.collision, leaf, 100.0)
                .unwrap();
            if fence {
                let second = scene_actors::add_leaf(s, [-1.4, 0., 2.8], 2.8);
                let world = &mut s.loader.as_mut().unwrap().content.actors.world;
                world.set_door_locked(second, true).unwrap();
            }
            leaf
        },
    );
    assert_eq!(
        s.navigation()
            .web_path()
            .unwrap()
            .node(1)
            .unwrap()
            .width_meters(),
        f32::from(width_cm) * 0.01
    );
    let agent = a.agent;
    let hit = s
        .on_foot_dynamic_hit(agent, [0.; 3], [0., 0., 1.5])
        .unwrap();
    assert_eq!(
        hit,
        Some(crate::game_collision::DynamicCollisionKey::Actor {
            actor: door,
            slot: 0
        })
    );
    (a, door)
}

#[test]
fn move_finds_a_clear_lane_beside_an_open_leaf_and_keeps_the_final_goal() {
    for side in [-1., 1.] {
        let (mut a, door) =
            doorway_walker("enemy_move 3,walk\nenemy_wait\nenemy_stop", 50, side, false);
        let goal = [-side * 0.35, 0., 3.5];
        let mut skirted = false;
        for _ in 0..110 {
            let from = a.position();
            a.advance(1);
            let to = a.position();
            assert!(a
                .session
                .on_foot_dynamic_hit(a.agent, from, to)
                .unwrap()
                .is_none());
            skirted |= to[0] * side < -0.04 && to[2] < 2.;
            if to == goal {
                break;
            }
        }
        assert!(skirted, "side={side} stopped at {:?}", a.position());
        assert_eq!(a.position(), goal);
        assert!(a.entity().game_init_state().ghost.actors.is_empty());
        assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
        assert!(a.world().door(door).unwrap().coll.in_cell());
        assert_eq!(
            a.world().door(door).unwrap().motion_state(),
            Some(crate::door_actor::DoorMotionState::Open)
        );
        a.finish();
    }
}

#[test]
fn open_leaf_cannot_release_an_unreachable_end_point_or_skip_a_blocked_exit() {
    for (node, width, fence) in [(2, 50, false), (3, 0, false), (3, 50, true)] {
        let (mut a, _) = doorway_walker(
            &format!("enemy_move {node},walk\nenemy_wait\nenemy_stop"),
            width,
            1.,
            fence,
        );
        // Stay blocked through multiple route retries, including when
        // there is no other path to the exact final point.
        for tick in 1..=100 {
            a.advance(1);
            let pos = a.position();
            assert!(
                !a.entity().game_init_state().action_manager.is_empty()
                    && pos[2] < 1.5
                    && pos[0] == 0.,
                "node={node} width={width} fence={fence} tick={tick} pos={pos:?} route={:?}",
                a.entity().game_init_state().action_manager.script_route
            );
            assert!(a.entity().game_init_state().ghost.actors.is_empty());
        }
        a.finish();
    }
}

#[test]
fn opposing_moves_pass_on_the_same_edge_and_release_both_waits() {
    let mut a = Actors::open_with_orders(
        "npc-web-passing",
        "dim_flt 1\nlet flt[0] = 400\nenemy_move 2\nenemy_wait\nlet flt[0] = 9\ncommandblock 0\nwait 5000",
        b"commandblock 1\ndim_flt 1\nlet flt[0] = 400\nentity_move 1\nentity_wait\nlet flt[0] = 7\ncommandblock 0\nwait 5000",
        |fixture| {
            fixture.write(
                "missions/mise07/check.bin",
                &script_web(&[(1, [0.; 3]), (2, [6., 0., 0.])], &[(0, 1, 2), (1, 0, 2)]),
            );
        },
    );
    a.session.collision.install_dynamic_grid_for_test(
        crate::game_collision::DynamicCollisionGrid {
            min_x: -2.,
            min_z: -2.,
            cell_size_x: 1.,
            cell_size_z: 1.,
            width: 10,
            height: 10,
        },
    );
    let walkers = [a.agent, a.leader];
    for actor in walkers {
        add_pedestrian_collisions(&mut a, actor);
    }
    let frames = walkers.map(|actor| a.frame(actor));
    let mut pos = [[0.; 3], [6., 0., 0.]];
    let mut passed = false;
    for _ in 0..90 {
        let report =
            super::tick_mission_scripts_in_gameplay(&mut a.session, &mut a.state, 60).unwrap();
        assert_eq!(report.total_isolated_actors, 0, "{:?}", a.state.frontiers);
        assert_eq!(a.session.collision.dynamic_entry_count(), 4);
        assert!(a.session.collision.next_coll_owners().is_empty());
        for (i, actor) in walkers.into_iter().enumerate() {
            let next = a.session.arena.frame_world_position(frames[i]).unwrap();
            assert!((next[0] - pos[i][0]).hypot(next[2] - pos[i][2]) <= 0.1021);
            pos[i] = next;
            let entity = a.world().entity(actor).unwrap();
            let init = entity.game_init_state();
            assert!(init.ghost.actors.is_empty());
            assert_eq!(init.action_manager.uid, 1);
            if !init.action_manager.is_empty() {
                let fields = &entity.program().unwrap().runtime().unwrap().fields;
                assert_eq!(fields.floats.as_deref().unwrap(), [400.]);
            }
        }
        let dx = pos[0][0] - pos[1][0];
        let dz = pos[0][2] - pos[1][2];
        assert!(dx.hypot(dz) > 0.5, "{pos:?}");
        passed |= dx.abs() < 0.2 && dz.abs() > 0.5;
    }
    assert!(passed);
    for ([x, y, z], goal) in pos.into_iter().zip([6., 0.]) {
        assert_eq!(y, 0.);
        assert!((x - goal).hypot(z) <= 0.001, "{pos:?}");
    }
    for (actor, value) in walkers.into_iter().zip([9., 7.]) {
        let entity = a.world().entity(actor).unwrap();
        assert!(entity.game_init_state().action_manager.is_empty());
        let fields = &entity.program().unwrap().runtime().unwrap().fields;
        assert_eq!(fields.floats.as_deref().unwrap(), [value]);
        let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
        assert_eq!(
            crate::human_actor::erase_dyn_colls(
                world.human_mut(actor).unwrap(),
                &mut a.session.collision,
            )
            .unwrap(),
            2
        );
    }
    a.finish();
}

fn finish_car_pickup(mut a: Actors, car: ActorReferenceId) {
    a.release();
    let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
    assert_eq!(
        crate::human_actor::erase_dyn_colls(
            world.human_mut(a.leader).unwrap(),
            &mut a.session.collision,
        )
        .unwrap(),
        2
    );
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn car_approach_walks_past_a_live_bystander_before_wait_releases_the_seat_command() {
    for sign in [-1.0, 1.0] {
        let pos = [0.15 * sign, 0., 3.3];
        let (mut a, car) = car_pickup_with_pedestrian("npc-pass-bystander", pos);
        let blocker = a.frame(a.leader);
        let mut passed = false;
        for _ in 0..85 {
            let before = a.position();
            a.advance(1);
            let after = a.position();
            assert!((after[0] - before[0]).hypot(after[2] - before[2]) <= 0.0851);
            assert_eq!(
                a.session
                    .on_foot_dynamic_hit(a.agent, before, after)
                    .unwrap(),
                None
            );
            assert_eq!(a.fields().program_counter(), 6);
            assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
            let manager = &a.entity().game_init_state().action_manager;
            assert_eq!(manager.uid, 1);
            passed |= after[0] * sign < -0.35;
            if manager.is_empty() {
                break;
            }
        }
        assert!(passed);
        let end = a.position();
        assert!(end[0].hypot(end[2] - 4.0) <= 0.151, "{end:?}");
        assert!(a.entity().game_init_state().action_manager.is_empty());
        assert!(a.entity().game_init_state().ghost.actors.is_empty());
        assert_eq!(a.session.arena.frame_world_position(blocker).unwrap(), pos);
        assert!(a.session.collision.next_coll_owners().is_empty());
        a.advance(2);
        assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
        assert_eq!(a.human().car(), Some(car));
        finish_car_pickup(a, car);
    }
}

#[test]
fn car_approach_keeps_waiting_when_the_door_itself_is_occupied() {
    let (mut a, car) = car_pickup_with_pedestrian("npc-door-occupied", [0., 0., 4.]);
    a.advance(80);
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.position()[0], 0.);
    assert!(a.position()[2] < 3.5);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    assert_eq!(a.human().velocity(), [0.; 3]);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    let blocker = a.leader;
    a.place(blocker, [2., 0., 4.]);
    let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
    world
        .sync_on_foot_collisions(&mut a.session.arena, &mut a.session.collision, blocker)
        .unwrap();
    a.advance(12);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
    finish_car_pickup(a, car);
}

fn car_across_wall(tag: &str, edge: u16, wait_at_door: bool) -> (Actors, ActorReferenceId) {
    let wait = if wait_at_door { "enemy_wait\n" } else { "" };
    let mut a = open(
        tag,
        &format!(
            "findactor 2,\"sedan\"\nenemy_move_to_car 2,1,run\n{wait}entity_usecar 2,1\nentity_wait"
        ),
        &[(1, [11., 0., 1.]), (2, [11., 0., 9.])],
        &[(0, 1, edge)],
    );
    a.session.collision = wall_at_five();
    a.place(a.agent, [9., 0., 1.]);
    // The seat's door is at [9, 0, 9]. The wall ends at x = 10.
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [7.25, 0., 9.]);
    (a, car)
}

#[test]
fn car_approach_walks_the_web_and_holds_wait_through_the_last_node() {
    let (mut a, car) = car_across_wall("npc-door-route", 2, true);
    for (ticks, pos) in [(8, [11., 0., 1.]), (32, [11., 0., 9.]), (7, [9.25, 0., 9.])] {
        a.advance(ticks);
        assert_eq!(a.position(), pos);
        assert_eq!(a.fields().program_counter(), 6);
        assert_eq!(a.entity().script_flags() & 0x810, 0x800);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
        assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    }
    a.advance(1);
    assert!((a.position()[0] - 9.15).abs() < 0.001);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.entity().script_flags() & 0x810, 0x10);
    a.advance(2);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
    assert_eq!(a.human().car(), Some(car));
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn chained_usecar_routes_the_approach_and_still_requires_a_stopped_car() {
    let (mut a, car) = car_across_wall("npc-door-chain", 2, false);
    a.world_mut().set_car_speed(car, 0.2).unwrap();
    a.advance(40);
    assert_eq!(a.position(), [11., 0., 9.]);
    a.advance(10);
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    a.world_mut().set_car_speed(car, 0.).unwrap();
    a.advance(1);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
    assert_eq!(a.human().car(), Some(car));
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn car_approach_drops_a_stale_route_when_the_door_moves() {
    let (mut a, car) = car_across_wall("npc-door-moved", 2, true);
    a.advance(4);
    assert_eq!(a.position(), [10., 0., 1.]);
    a.place(car, [6.25, 0., 1.]);
    a.advance(1);
    assert_eq!(a.position(), [9.75, 0., 1.]);
    assert!(a
        .entity()
        .game_init_state()
        .action_manager
        .script_route
        .is_empty());
    a.advance(7);
    assert!((a.position()[0] - 8.15).abs() < 0.001);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn a_forbidden_detour_does_not_finish_the_car_approach() {
    let (mut a, car) = car_across_wall("npc-door-blocked", 2 | WEBF_ONEWAY, true);
    a.advance(60);
    let [x, _, z] = a.position();
    assert_eq!(x, 9.);
    assert!(z > 4. && z < 5.);
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.entity().script_flags() & 0x810, 0x800);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn consecutive_moves_without_wait_visit_both_points_once() {
    let mut a = open(
        "npc-web-chain",
        "enemy_move 4,run\nentity_move 5,run\nenemy_wait\nenemy_stop",
        &[(4, [0., 0., 1.]), (5, [1., 0., 1.])],
        &[],
    );
    a.advance(4);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.advance(1);
    assert_eq!(a.position(), [0.25, 0., 1.]);
    assert_eq!(a.fields().program_counter(), 6);
    a.advance(3);
    assert_eq!(a.position(), [1., 0., 1.]);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn invalid_move_ids_do_not_replace_a_job_or_allocate_a_new_uid() {
    let mut a = open(
        "npc-web-id",
        "dim_flt 1\nenemy_move 999\nenemy_move 65542,run\nenemy_move -1\n\
        enemy_move flt[1]\nenemy_wait\nenemy_stop",
        &[(6, [0., 0., 1.]), (6, [1., 0., 0.]), (65535, [2., 0., 0.])],
        &[],
    );
    let agent = a.agent;
    a.world_mut()
        .set_human_property(agent, HUMAN_PROPERTY_SPEED, 0.)
        .unwrap();
    a.advance(4);
    assert_eq!(a.position(), [0.; 3]);
    assert_eq!(a.fields().program_counter(), 9);
    assert_eq!(a.entity().script_flags() & 0x810, 0x800);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.world_mut()
        .set_human_property(agent, HUMAN_PROPERTY_SPEED, 1.)
        .unwrap();
    a.advance(4);
    assert_eq!(a.position(), [0., 0., 1.]);
    assert_eq!(a.entity().script_flags() & 0x810, 0x10);
    a.finish();
}

#[test]
fn replacement_stop_clear_and_death_retire_the_route_and_pending_turn() {
    let points = [(2, [0., 0., 5.]), (3, [1., 0., 5.])];
    for cancel in ["enemy_stop", "entity_actionsclear"] {
        let commands = format!(
            "enemy_action_follow 0,1,crouch,nolink\nenemy_move 2\nenemy_lookto 3\n\
            commandblock 0\n{cancel}"
        );
        let mut a = open("npc-web-cancel", &commands, &points, &[]);
        a.advance(1);
        assert!(a.session.ai_manager.follow.groups().is_empty());
        assert!(!a.human().crouching());
        assert!(a
            .entity()
            .game_init_state()
            .action_manager
            .turn_after_move
            .is_some());
        let pos = a.position();
        a.advance(2);
        assert_eq!(a.position(), pos);
        assert!(a.entity().game_init_state().action_manager.is_empty());
        assert_eq!(a.human().velocity(), [0.; 3]);
        assert_eq!(a.entity().script_flags() & 0x81c, 0x10);
        a.finish();
    }
    let mut a = open(
        "npc-web-dead",
        "enemy_move 2\nenemy_lookto 3\nenemy_wait",
        &points,
        &[],
    );
    a.advance(1);
    let agent = a.agent;
    let pos = a.position();
    a.world_mut().set_actor_dead(agent, true).unwrap();
    a.advance(1);
    assert_eq!(a.position(), pos);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn missing_web_target_and_stale_owner_frame_only_isolate_the_issuer() {
    let mut a = Actors::open("npc-no-web", "enemy_move 2\nenemy_wait");
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].actor, a.agent);
    assert!(a.state.frontiers[0].reason.contains("mission web"));
    a.finish();
    let points = [(2, [0., 0., 5.])];
    let mut a = open("npc-no-lookto", "enemy_lookto 3\nenemy_wait", &points, &[]);
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].actor, a.agent);
    assert!(a.state.frontiers[0]
        .reason
        .contains("LOOKTO web point 3 is missing"));
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
    let mut a = open("npc-web-stale", "enemy_move 2\nenemy_wait", &points, &[]);
    a.advance(1);
    let agent = a.agent;
    let frame = a.world().state(agent).unwrap().frame_id().unwrap();
    *a.world_mut().actor_frame_mut(agent).unwrap() =
        Some(FrameReferenceId::from_existing(frame.identity()));
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].actor, agent);
    assert_eq!(a.state.frontiers[0].opcode, Some(0x1000));
    assert!(a.entity().game_init_state().action_manager.is_empty());
    *a.world_mut().actor_frame_mut(agent).unwrap() = Some(frame);
    a.finish();
}
