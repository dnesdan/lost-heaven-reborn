//! Test-only scene helpers for entity programs in the mission script fixture.
use super::super::tests::{
    four_ds_with_material, mesh_frame_bytes, spawn_dummy_actor, spawn_model_actor,
};
use super::*;
use crate::game_collision::DynamicCollisionGrid;
use crate::human_actor::{ACTOR_CAR, ACTOR_PLAYER};
use crate::scene_ownership::SceneKey;

const FORWARD: [f32; 3] = [0.0, 0.0, 1.0];
pub(in crate::mission_load_session) const SEATS: [[f32; 3]; 3] =
    [[-0.45, 0.65, 0.0], [0.45, 0.65, 0.0], [-0.45, 0.65, -1.0]];

pub(in crate::mission_load_session) fn assert_no_spare_hostile(session: &mut MissionLoadSession) {
    assert!(session
        .claim_scene_hostile_actor(None, None, None)
        .is_none());
}

pub(in crate::mission_load_session) fn cover_mesh() -> Vec<u8> {
    four_ds_with_material(&[mesh_frame_bytes(
        0,
        [0.0; 3],
        b"body",
        &[[-0.8, 0.1, -0.5], [0.8, 0.1, -0.5], [0.0, 1.8, 0.5]],
        &[[0, 1, 2]],
        None,
    )])
}

pub(in crate::mission_load_session) fn add_cover(
    session: &mut MissionLoadSession,
    scene: SceneKey,
) -> FrameKey {
    spawn_model_actor(
        session,
        scene,
        ACTOR_CAR,
        "Models/cover.4ds",
        [3.0, 0.0, 0.0],
        FORWARD,
    )
    .1
}

pub(in crate::mission_load_session) fn add_leaf(
    s: &mut MissionLoadSession,
    hinge: [f32; 3],
    width: f32,
) -> ActorReferenceId {
    let scene = s.scene().unwrap().unwrap();
    let (id, frame) = spawn_dummy_actor(s, scene, crate::door_actor::ACTOR_DOOR, hinge, FORWARD);
    // Derive the hinge frame's sphere and box from a child as GameInit
    // does for a mesh, then leave both the frame and collision live.
    let panel = s.arena.create_dummy_frame().unwrap();
    s.arena.link_frame(panel, Some(frame), 0).unwrap();
    s.arena.scene_add_frame(scene, panel).unwrap();
    s.arena.release(panel).unwrap();
    s.arena.set_hr_bounds_for_test(
        panel,
        [[width.min(0.0), 0.0, -0.04], [width.max(0.0), 2.0, 0.04]],
    );
    s.action_world_mut().unwrap().reset_door_links(id).unwrap();
    s.door_game_init_for_test(id).unwrap();
    let leaf = s.action_world().unwrap().door(id).unwrap();
    assert!(leaf.coll.in_cell());
    assert!(leaf.coll.sphere_radius > 0.0);
    id
}

pub(in crate::mission_load_session) fn add_player(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    pos: [f32; 3],
) -> ActorReferenceId {
    let (player, frame) = spawn_dummy_actor(session, scene, ACTOR_PLAYER, pos, FORWARD);
    session
        .arena
        .set_frame_name(frame, Some(b"player_target"))
        .unwrap();
    session.game_inline.set_player(Some(player));
    player
}

pub(in crate::mission_load_session) fn add_player_with_mesh(
    session: &mut MissionLoadSession,
    scene: SceneKey,
) -> (ActorReferenceId, FrameKey) {
    let (player, root, _) = spawn_model_actor(
        session,
        scene,
        ACTOR_PLAYER,
        "Models/cover.4ds",
        [0.0; 3],
        FORWARD,
    );
    let mesh = session.arena.links(root).unwrap().child.unwrap();
    session.game_inline.set_player(Some(player));
    (player, mesh)
}

pub(in crate::mission_load_session) fn add_car(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    pos: [f32; 3],
) -> (ActorReferenceId, FrameKey) {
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
    let (car, frame) = spawn_dummy_actor(session, scene, ACTOR_CAR, pos, FORWARD);
    session.arena.set_frame_name(frame, Some(b"sedan")).unwrap();
    let (vehicle, services) = session
        .action_world_mut()
        .unwrap()
        .car_and_services_mut(car)
        .unwrap();
    vehicle.set_test_seats(services, &SEATS);
    session.car_game_init_in_session(scene, car).unwrap();
    (car, frame)
}

pub(in crate::mission_load_session) fn remove_car(
    session: &mut MissionLoadSession,
    car: ActorReferenceId,
) {
    session.car_game_done_in_session(car).unwrap();
    let (vehicle, services) = session
        .action_world_mut()
        .unwrap()
        .car_and_services_mut(car)
        .unwrap();
    vehicle.set_test_seats(services, &[]);
}

pub(in crate::mission_load_session) fn hit_driver(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    shooter: ActorReferenceId,
    driver: ActorReferenceId,
) -> super::super::human_damage::MissionHumanDamage {
    use super::super::human_damage::MissionHumanHit;
    use crate::mission_load_session::mission_script_tick::PER_ACTOR_SCRIPT_DISPATCH_BUDGET;
    let mut report = MissionScriptTickReport {
        budget_remaining: PER_ACTOR_SCRIPT_DISPATCH_BUDGET,
        ..Default::default()
    };
    crate::native_precision::Pc24PrecisionState::run_owner(
        session,
        |s| &mut s.precision,
        |s| {
            s.apply_mission_human_hit(
                state,
                &mut report,
                Some(shooter),
                driver,
                MissionHumanHit::Shot {
                    power: 100.0,
                    part: crate::actor_shot::ShotHitPart::Body,
                    close_range: false,
                },
            )
            .unwrap()
        },
    )
}

/// Exercise the regular exit job on a city actor with no VM program.
pub(in crate::mission_load_session) fn leave_car(
    session: &mut MissionLoadSession,
    actor: ActorReferenceId,
    car: ActorReferenceId,
) {
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    install(
        world,
        &mut session.arena,
        &mut borrow_actions!(session),
        &mut session.collision,
        actor,
        0,
        Action::LeaveCar { car },
    )
    .unwrap();
    let job = world
        .entity(actor)
        .unwrap()
        .game_init_state()
        .action_manager
        .script_job
        .unwrap();
    assert!(session.tick_script_car_order(actor, job, 50).unwrap());
    session.stop_script_order(actor);
    assert_eq!(session.script_human_seat(actor), None);
}
