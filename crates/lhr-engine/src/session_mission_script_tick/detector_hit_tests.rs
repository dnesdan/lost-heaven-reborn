use super::*;
use crate::actor_world::{DetectorHit, ACTSTATE_ACTIVE};
use crate::frame_transform::FrameKind;
use crate::game_collision::{
    DynamicCollisionGrid, DynamicCollisionKey, DynamicCollisionObject, GameCollision,
    DYNCOLLF_TRIGGER, DYNCOLLF_UPPER, DYNCOLL_OBB,
};
use crate::script_scheduler::FrameReferenceId;

const BOX: [[f32; 3]; 2] = [[-1.0; 3], [1.0; 3]];

fn grid(collision: &mut GameCollision) {
    collision.install_dynamic_grid_for_test(DynamicCollisionGrid {
        min_x: -20.,
        min_z: -20.,
        cell_size_x: 5.,
        cell_size_z: 5.,
        width: 10,
        height: 10,
    });
}

fn mission(tag: &str, script: &[u8]) -> TestMission {
    let mut m = TestMission::open(tag, script);
    grid(&mut m.session.collision);
    m.session.arena.set_dummy_bound_box(m.frame, BOX).unwrap();
    place(&mut m, [0., 1.5, 6.]);
    m
}

fn pair(tag: &str, commands: &[u8]) -> (TestMission, ActorReferenceId) {
    let fixture = ScriptTestFixture::new(tag);
    let mut body = detector_actor_chunk(b"near", b"first", commands);
    body.extend(detector_actor_chunk(
        b"far",
        b"second",
        b"detector_waitforhit\nwait 30000",
    ));
    fixture.write_mission(
        "hit_pair",
        &four_ds(&[
            dummy_frame_at(b"near", [0., 1.5, 6.]),
            dummy_frame_at(b"far", [0., 1.5, 10.]),
        ]),
        &scene2(&body),
    );
    let (session, scene) = open_test_mission(&fixture, "hit_pair");
    let mut m = TestMission::from_loaded(fixture, session, scene);
    grid(&mut m.session.collision);
    let far = m
        .world()
        .owned_actor_references()
        .find(|&a| a != m.detector && m.world().detector(a).is_ok())
        .unwrap();
    let frame = FrameKey(m.world().state(far).unwrap().frame.unwrap().identity());
    for key in [m.frame, frame] {
        m.session.arena.set_dummy_bound_box(key, BOX).unwrap();
    }
    (m, far)
}

fn fire_once(m: &mut TestMission) -> [f32; 3] {
    let state = &mut m.session.gameplay_tick;
    state.weapons.select_and_draw(1);
    state.combat.fire_cooldown_ms = 0;
    let ammo = state.weapons.active().loaded;
    let shots = state.combat.shots_fired;
    let fire = GameplayInputState {
        fire_weapon: true,
        ..Default::default()
    };
    let report = m.session.tick_gameplay(16, &fire).unwrap();
    assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    let state = &m.session.gameplay_tick;
    assert_eq!(state.weapons.active().loaded, ammo - 1);
    assert_eq!(state.combat.shots_fired, shots + 1);
    state
        .ballistics_fx
        .tracers
        .last()
        .unwrap()
        .world_end
        .unwrap()
}

fn place(m: &mut TestMission, pos: [f32; 3]) {
    m.session.arena.set_frame_position(m.frame, pos).unwrap();
    m.session.arena.update_frame(m.frame).unwrap();
}

fn key(actor: ActorReferenceId, slot: u32) -> DynamicCollisionKey {
    DynamicCollisionKey::Actor { actor, slot }
}

fn object(m: &TestMission, slot: u32) -> &DynamicCollisionObject {
    m.world()
        .resolve_dynamic_collision_object(key(m.detector, slot))
        .unwrap()
}

fn shot(m: &mut TestMission, x: f32, end: f32) -> Option<(DetectorHit, [f32; 3])> {
    m.session
        .plan_detector_shot([x, 1.5, 0.], [x, 1.5, end], None)
        .unwrap()
}

fn commit(m: &mut TestMission, hit: DetectorHit) -> Result<bool, String> {
    let s = &mut m.session;
    s.loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .detector_hit(
            &s.arena,
            &mut s.collision,
            hit,
            s.game_inline.act_state_changed_mut(),
        )
}

#[test]
fn wait_polls_once_and_an_old_shot_cannot_wake_a_new_wait_at_the_same_slot() {
    let mut m = mission(
        "hit-rearm",
        b"commandblock 1\ndim_flt 1\ndetector_waitforhit\nlet flt[0] = 9\ndetector_waitforhit\nend",
    );
    let actor = m.detector;
    m.script_tick();
    m.check(2, &[0.]);
    let time = m.fields().command_time;
    let (hit, point) = shot(&mut m, 0., 16.).unwrap();
    let matrix = object(&m, 0).matrix.unwrap();
    let inverse = object(&m, 0).inv_matrix.unwrap();
    assert_eq!(point, [0., 1.5, 5.]);
    assert_eq!(object(&m, 0).kind, DYNCOLL_OBB);
    assert_eq!(object(&m, 0).flags, DYNCOLLF_TRIGGER | DYNCOLLF_UPPER);
    assert_eq!(
        m.world().state(actor).unwrap().act_state(),
        ACTSTATE_INACTIVE
    );
    assert!(m.session.actor_lists.inactive_actors().contains(&actor));
    for _ in 0..3 {
        m.script_tick();
        m.check(2, &[0.]);
        assert_eq!(m.fields().command_time, time);
        assert_eq!(m.world().detector(actor).unwrap().collision_count(), 1);
        assert_eq!(m.session.collision.dynamic_entry_count(), 1);
        assert_eq!(shot(&mut m, 0., 16.).unwrap().0, hit);
    }
    // Both direct host passes must respect the same parked owner and budget.
    for permissive in [false, true] {
        m.session.set_permissive_original_data(permissive);
        let mut budget = DispatchBudget::new(8).unwrap();
        let stepped = m
            .session
            .tick_owned_detector_programs(
                20,
                &mut budget,
                &mut LiveMissionScriptDiagnostic::default(),
                GAME_INIT_PROGRAM_LOCALES,
            )
            .unwrap();
        assert_eq!((stepped, budget.remaining()), (0, 8));
        assert_eq!(m.fields().command_time, time);
        assert_eq!(shot(&mut m, 0., 16.).unwrap().0, hit);
    }
    // Both an off-axis shot and a finite segment ending at the box miss.
    assert!(shot(&mut m, 3., 16.).is_none());
    assert!(shot(&mut m, 0., 5.).is_none());
    m.session
        .collision
        .dyn_set_next_coll_owner(Some(key(actor, 0)), 1);
    assert!(shot(&mut m, 0., 16.).is_none());
    assert_eq!(m.session.collision.next_coll_owners(), &[key(actor, 0)]);
    m.session.collision.dyn_set_next_coll_owner(None, 0);

    assert_eq!(commit(&mut m, hit), Ok(true));
    m.check(3, &[0.]);
    assert_eq!((m.fields().last_pc, m.fields().command_time), (2, 0));
    assert_eq!(m.world().state(actor).unwrap().act_state(), ACTSTATE_ACTIVE);
    assert!(m.session.game_inline.act_state_changed());
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert_eq!(commit(&mut m, hit), Ok(false));
    // This direct hit changed the state word outside the actor pass.
    // ChangeActState must first append the detector to the active list.
    assert!(m.session.actor_lists.inactive_actors().contains(&actor));
    m.script_tick();
    m.check(3, &[0.]);
    assert!(m.session.actor_lists.active_actors().contains(&actor));
    m.script_tick();
    m.check(4, &[9.]);
    m.script_tick();
    m.check(4, &[9.]);
    let new_hit = shot(&mut m, 0., 16.).unwrap().0;
    assert_ne!(new_hit, hit);
    let session = &mut m.session;
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    for expired in [matrix, inverse] {
        assert!(world
            .resolve_dynamic_collision_matrix(&mut session.arena, expired)
            .is_err());
    }
    assert_eq!(commit(&mut m, hit), Ok(false));
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    assert_eq!(commit(&mut m, new_hit), Ok(true));
    m.check(5, &[9.]);
    m.finish();
}

#[test]
fn only_a_committed_firearm_round_triggers_the_waiting_detector() {
    let mut m = mission(
        "hit-live-shot",
        b"commandblock 1\ndim_flt 1\ndetector_waitforhit\ndetector_waitforhit\nlet flt[0] = 13\nend",
    );
    m.tick(false);
    m.check(2, &[0.]);
    m.session.gameplay_tick.weapons.select_and_draw(1);
    m.session.gameplay_tick.combat.fire_cooldown_ms = 80;
    let fire = GameplayInputState {
        fire_weapon: true,
        ..Default::default()
    };
    let ammo = m.session.gameplay_tick.weapons.active().loaded;
    m.session.tick_gameplay(16, &fire).unwrap();
    m.check(2, &[0.]);
    assert_eq!(m.session.gameplay_tick.weapons.active().loaded, ammo);
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    m.session.gameplay_tick.combat.fire_cooldown_ms = 0;
    let report = m.session.tick_gameplay(16, &fire).unwrap();
    assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    assert_eq!(m.session.gameplay_tick.weapons.active().loaded, ammo - 1);
    assert!(!m.world().detector(m.detector).unwrap().wait_for_hit);
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert!(m.session.actor_lists.active_actors().contains(&m.detector));
    m.check(3, &[0.]);
    assert_eq!((m.fields().last_pc, m.fields().command_time), (2, 0));
    m.tick(false);
    // Consecutive waits require separate registrations and separate shots.
    m.check(3, &[0.]);
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    m.session.gameplay_tick.combat.fire_cooldown_ms = 0;
    let report = m.session.tick_gameplay(16, &fire).unwrap();
    assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    assert_eq!(m.session.gameplay_tick.weapons.active().loaded, ammo - 2);
    m.check(4, &[0.]);
    assert_eq!((m.fields().last_pc, m.fields().command_time), (3, 0));
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    m.tick(false);
    m.check(5, &[13.]);
    m.finish();
}

#[test]
fn a_detector_moved_off_the_shot_by_the_actor_pass_does_not_receive_a_hit() {
    let (mut m, far) = pair(
        "hit-moving-shot",
        b"detector_createdyncoll\nwait 30000\nevent detector_hit, 0\nreturn",
    );
    // The chase camera looks down through the first box and below the
    // second one. Publish a level first-person sight through both faces.
    m.session.gameplay_tick.camera_distance_mode = 2;
    m.tick(false);
    let (eye, axis) = m.session.gameplay_tick.camera_ray().unwrap();
    assert_eq!(axis, [0., 0., 1.]);
    assert!((0.5..2.5).contains(&eye[1]));
    let far_ray = [eye[0], eye[1], 16.];
    let near_face = m.session.dynamic_shot_point(eye, far_ray).unwrap().unwrap();
    assert!((near_face[2] - 5.).abs() < 0.0001);
    m.session
        .collision
        .dyn_set_next_coll_owner(Some(key(m.detector, 0)), 1);
    let far_face = m.session.dynamic_shot_point(eye, far_ray).unwrap().unwrap();
    assert!((far_face[2] - 9.).abs() < 0.0001);
    m.session.collision.dyn_set_next_coll_owner(None, 0);
    assert_eq!(m.session.collision.dynamic_entry_count(), 2);
    assert!(m.world().detector(far).unwrap().wait_for_hit);
    m.session.gameplay_tick.weapons.select_and_draw(1);
    let fire = GameplayInputState {
        fire_weapon: true,
        ..Default::default()
    };
    let ammo = m.session.gameplay_tick.weapons.active().loaded;
    place(&mut m, [10., 1.5, 6.]);
    // The registered OBB still crosses the shot until C_detector::Update.
    assert_eq!(shot(&mut m, 0., 16.).unwrap().0.actor(), m.detector);
    let report = m.session.tick_gameplay(16, &fire).unwrap();
    assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    assert_eq!(m.session.gameplay_tick.weapons.active().loaded, ammo - 1);
    assert_eq!(
        m.fields_for(far).program_counter(),
        1,
        "camera {eye:?} {axis:?}, tracer {:?}",
        m.session.gameplay_tick.ballistics_fx.tracers.last()
    );
    assert!(!m.world().detector(far).unwrap().wait_for_hit);
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    let state = &m.session.gameplay_tick;
    assert_eq!(state.combat.shots_fired, 1);
    assert_eq!(state.ballistics_fx.tracers.len(), 1);
    assert!((state.ballistics_fx.tracers[0].world_end.unwrap()[2] - 9.).abs() < 0.0001);
    assert!(shot(&mut m, 0., 16.).is_none());
    assert!(m.fields().gosub_stack.is_empty());
    assert_eq!(m.fields().program_counter(), 1);
    place(&mut m, [0., 1.5, 6.]);
    m.tick(false);
    m.session.gameplay_tick.combat.fire_cooldown_ms = 0;
    let report = m.session.tick_gameplay(16, &fire).unwrap();
    assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    assert_eq!(m.session.gameplay_tick.weapons.active().loaded, ammo - 2);
    assert_eq!(m.fields().gosub_stack, [0xc001]);
    assert_eq!(m.fields().program_counter(), 2);
    m.finish();
}

#[test]
fn rescan_keeps_the_original_penetration_draw_and_wall_limit() {
    use crate::collision_queries::COLF2_SHOT_PASS_HALF;
    use crate::mission_load_session::collision_response::filtered_wall;

    // Both seeds change the half-pass decision on their next draw.
    for (seed, blocked) in [(1, true), (3, false)] {
        let (mut m, far) = pair("hit-rescan-wall", b"detector_createdyncoll\nwait 30000");
        m.session.collision = filtered_wall(COLF2_SHOT_PASS_HALF);
        grid(&mut m.session.collision);
        m.session.gameplay_tick.camera_distance_mode = 2;
        place(&mut m, [0., 1.5, 4.]);
        m.tick(false);
        place(&mut m, [10., 1.5, 4.]);
        assert_eq!(shot(&mut m, 0., 16.).unwrap().0.actor(), m.detector);
        let mut expected = crate::game_housekeeping::GameRandom::default();
        expected.seed(seed);
        assert_eq!(expected.source().next_raw().unwrap() & 8 != 0, blocked);
        m.session.game_inline.seed_random(seed);
        let end = fire_once(&mut m);
        assert_eq!(m.session.game_inline.random_state(), expected.state());
        let expected_z = if blocked { 5. } else { 9. };
        assert!((end[2] - expected_z).abs() < 0.0001, "{seed} {end:?}");
        assert_eq!(m.world().detector(far).unwrap().wait_for_hit, blocked);
        assert_eq!(m.fields_for(far).program_counter(), u32::from(!blocked));
        m.finish();
    }
}

#[test]
fn moved_detector_exposes_the_original_combat_target_and_accounts_for_one_round() {
    use crate::combat_gameplay::{CombatTarget, COLT_DAMAGE};
    let mut m = mission("hit-moving-combat", b"detector_createdyncoll\nwait 30000");
    m.tick(false);
    m.session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 21,
        pos_xz: [0., 10.],
        radius_m: 0.4,
        health: 100,
    });
    place(&mut m, [10., 1.5, 6.]);
    assert!(shot(&mut m, 0., 16.).is_some());
    let point = fire_once(&mut m);
    let state = &m.session.gameplay_tick;
    assert_eq!(point[2], 10.);
    assert_eq!(
        state
            .combat_targets
            .iter()
            .find(|t| t.id == 21)
            .unwrap()
            .health,
        100 - COLT_DAMAGE
    );
    assert_eq!(state.combat.hits_landed, 1);
    assert_eq!(state.combat.enemies_defeated, 0);
    assert!(state.crosshair_hit_flash_ms > 0);
    assert_eq!(state.ballistics_fx.tracers.len(), 1);
    m.finish();
}

#[test]
fn a_single_detector_entering_the_shot_protects_the_original_combat_target() {
    use crate::combat_gameplay::CombatTarget;
    let mut m = mission(
        "hit-moving-in",
        b"detector_createdyncoll\nwait 30000\nevent detector_hit, 0\nreturn",
    );
    place(&mut m, [10., 1.5, 6.]);
    m.tick(false);
    m.session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 21,
        pos_xz: [0., 10.],
        radius_m: 0.4,
        health: 100,
    });
    place(&mut m, [0., 1.5, 6.]);
    // The only cell is still off-axis. The camera and the first pass
    // through the muzzle both have a clear path to the assisted target.
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    assert!(shot(&mut m, 0., 16.).is_none());
    assert!(m.fields().gosub_stack.is_empty());
    let point = fire_once(&mut m);
    assert!((point[2] - 5.).abs() < 0.0001, "{point:?}");
    assert_eq!(m.fields().gosub_stack, [0xc001]);
    assert_eq!(m.fields().program_counter(), 2);
    let state = &m.session.gameplay_tick;
    assert_eq!(
        state
            .combat_targets
            .iter()
            .find(|t| t.id == 21)
            .unwrap()
            .health,
        100
    );
    assert_eq!(state.combat.hits_landed, 0);
    assert_eq!(state.combat.enemies_defeated, 0);
    assert_eq!(state.crosshair_hit_flash_ms, 0);
    assert_eq!(state.ballistics_fx.tracers.len(), 1);
    m.finish();
}

#[test]
fn a_new_wait_in_an_initially_empty_grid_can_intercept_a_round_before_the_wall() {
    use crate::mission_load_session::collision_response::filtered_wall;
    let mut m = mission("hit-first-wait", b"detector_waitforhit\nwait 30000");
    m.session.collision = filtered_wall(0);
    grid(&mut m.session.collision);
    place(&mut m, [0., 1.5, 4.]);
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert!(!m.world().detector(m.detector).unwrap().wait_for_hit);
    let mut expected = crate::game_housekeeping::GameRandom::default();
    expected.seed(3);
    expected.source().next_raw().unwrap();
    m.session.game_inline.seed_random(3);
    let point = fire_once(&mut m);
    assert!((point[2] - 3.).abs() < 0.0001, "{point:?}");
    assert_eq!(m.session.game_inline.random_state(), expected.state());
    assert_eq!(m.fields().program_counter(), 1);
    assert!(!m.world().detector(m.detector).unwrap().wait_for_hit);
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert_eq!(m.session.gameplay_tick.ballistics_fx.tracers.len(), 1);
    m.finish();
}

#[test]
fn an_accepted_reload_cannot_also_draw_a_shot_mask_or_wake_a_wait() {
    use crate::mission_load_session::collision_response::filtered_wall;
    let mut m = mission("hit-reload", b"detector_waitforhit\nwait 30000");
    m.session.collision = filtered_wall(0);
    grid(&mut m.session.collision);
    place(&mut m, [0., 1.5, 4.]);
    m.tick(false);
    let weapons = &mut m.session.gameplay_tick.weapons;
    weapons.select_and_draw(1);
    weapons.slots[0].loaded -= 1;
    let ammo = weapons.active().loaded;
    assert!(weapons.can_reload_now() && weapons.can_fire_now());
    let before = m.session.game_inline.random_state();
    let input = GameplayInputState {
        fire_weapon: true,
        reload_weapon: true,
        ..Default::default()
    };
    m.session.tick_gameplay(16, &input).unwrap();
    let state = &m.session.gameplay_tick;
    assert!(state.combat.is_reloading());
    assert_eq!(state.weapons.active().loaded, ammo);
    assert_eq!(state.combat.shots_fired, 0);
    assert!(state.ballistics_fx.tracers.is_empty());
    assert_eq!(m.session.game_inline.random_state(), before);
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    assert_eq!(m.fields().program_counter(), 0);
    m.finish();
}

#[test]
fn rescanning_a_round_skips_a_rearmed_slot_and_keeps_the_far_detector_eligible() {
    let (mut m, far) = pair("hit-rearm-far", b"detector_waitforhit\ndetector_waitforhit");
    m.script_tick();
    let old = shot(&mut m, 0., 16.).unwrap().0;
    assert_eq!(old.actor(), m.detector);
    assert!(commit(&mut m, old).unwrap());
    m.script_tick();
    m.script_tick();
    let fresh = shot(&mut m, 0., 16.).unwrap().0;
    assert_ne!(old, fresh);
    assert_eq!(old.actor(), fresh.actor());
    let (next, point) = m
        .session
        .plan_detector_shot([0., 1.5, 0.], [0., 1.5, 16.], Some(old))
        .unwrap()
        .unwrap();
    assert_eq!(next.actor(), far);
    assert_eq!(point, [0., 1.5, 9.]);
    assert!(commit(&mut m, next).unwrap());
    assert_eq!(m.fields_for(far).program_counter(), 1);
    assert_eq!(m.fields().program_counter(), 1);
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    assert_eq!(shot(&mut m, 0., 16.).unwrap().0, fresh);
    m.finish();
}

#[test]
fn stale_references_and_foreign_grids_cannot_consume_or_remove_a_registration() {
    let mut m = mission("hit-stale", b"detector_waitforhit");
    let actor = m.detector;
    m.script_tick();
    let hit = shot(&mut m, 0., 16.).unwrap().0;
    let stale = ActorReferenceId::from_existing(actor.identity());
    assert!(m.world().detector_hit_target(key(stale, 0)).is_none());
    assert!(m.world_mut().detector_erase_colls(stale, None).is_err());
    let mut foreign = GameCollision::default();
    grid(&mut foreign);
    std::mem::swap(&mut m.session.collision, &mut foreign);
    assert!(commit(&mut m, hit).is_err());
    assert_eq!(m.fields().program_counter(), 0);
    assert!(m.world().detector(actor).unwrap().wait_for_hit);
    std::mem::swap(&mut m.session.collision, &mut foreign);
    assert!(m
        .world_mut()
        .detector_erase_colls(actor, Some(&mut foreign))
        .is_err());
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    assert_eq!(foreign.dynamic_entry_count(), 0);
    let original = m.world().state(actor).unwrap().frame.unwrap();
    m.world_mut().state_mut_inner(actor).unwrap().frame =
        Some(FrameReferenceId::from_existing(original.identity()));
    assert_eq!(commit(&mut m, hit), Ok(false));
    assert!(shot(&mut m, 0., 16.).is_none());
    assert_eq!(m.fields().program_counter(), 0);
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    m.world_mut().state_mut_inner(actor).unwrap().frame = Some(original);
    m.session.detector_game_done_in_session(actor).unwrap();
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert_eq!(m.world().detector(actor).unwrap().collision_count(), 0);
    assert_eq!(commit(&mut m, hit), Ok(false));
    m.finish();
}

#[test]
fn teardown_retains_a_foreign_cell_until_the_registering_grid_is_available() {
    let mut m = mission("hit-retained", b"detector_waitforhit");
    m.script_tick();
    let mut original = std::mem::take(&mut m.session.collision);
    grid(&mut m.session.collision);
    let error = m.session.release_gameplay_tick_host().unwrap_err();
    assert!(error.contains("another grid"), "{error}");
    assert_eq!(original.dynamic_entry_count(), 1);
    assert_eq!(m.world().detector(m.detector).unwrap().collision_count(), 1);
    assert!(m
        .world()
        .detector(m.detector)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .is_none());
    std::mem::swap(&mut m.session.collision, &mut original);
    m.session.release_gameplay_tick_host().unwrap();
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    m.finish();
}

#[test]
fn interrupted_dynamic_update_never_replays_even_via_direct_vm_dispatch() {
    let mut m = mission("hit-update-error", b"detector_createdyncoll\nwait 30000");
    m.script_tick();
    let hit = shot(&mut m, 0., 16.).unwrap().0;
    let mut original = std::mem::take(&mut m.session.collision);
    grid(&mut m.session.collision);
    place(&mut m, [10., 1.5, 6.]);

    // DynUpdate sees a foreign cell after the new sphere and matrix stores.
    let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
    let report = tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 16).unwrap();
    assert_eq!(
        (report.newly_isolated_actors, report.total_isolated_actors),
        (1, 1)
    );
    assert_eq!(scripts.frontiers[0].actor, m.detector);
    assert_eq!(scripts.frontiers[0].stage, RuntimeStage::ProcessInterrupted);
    assert!(scripts.frontiers[0].reason.contains("ForeignCell"));
    assert_eq!(original.dynamic_entry_count(), 1);
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert_eq!(object(&m, 0).sphere_pos, [10., 1.5, 6.]);
    let time = m.fields().command_time;
    std::mem::swap(&mut m.session.collision, &mut original);
    assert_eq!(commit(&mut m, hit), Ok(false));
    let report = tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 16).unwrap();
    assert_eq!(
        (report.newly_isolated_actors, report.total_isolated_actors),
        (0, 1)
    );
    m.session.gameplay_tick.mission_scripts = scripts;
    let mut budget = DispatchBudget::new(8).unwrap();
    assert!(m
        .session
        .tick_owned_detector_programs(
            20,
            &mut budget,
            &mut LiveMissionScriptDiagnostic::default(),
            GAME_INIT_PROGRAM_LOCALES,
        )
        .is_err());
    assert_eq!((m.fields().command_time, budget.remaining()), (time, 8));
    assert_eq!(
        m.session.collision.dynamic_cell(object(&m, 0)).unwrap().x,
        4
    );
    m.finish();
}

#[test]
fn hit_after_an_event_changed_the_pc_clears_the_wait_without_skipping_the_handler() {
    let mut m = mission(
        "hit-event-pc",
        b"detector_waitforhit\nend\nevent 432, 0\nreturn",
    );
    m.script_tick();
    let hit = shot(&mut m, 0., 16.).unwrap().0;
    let actor = m.detector;
    let mut changed = false;
    assert!(m
        .world_mut()
        .program_set_event(actor, 432, Some(&mut changed))
        .unwrap());
    assert!(changed);
    assert_eq!(m.fields().program_counter(), 2);
    assert_eq!(commit(&mut m, hit), Ok(true));
    assert_eq!(m.fields().program_counter(), 2);
    assert_eq!(m.fields().gosub_stack, [0xc000]);
    assert!(!m.world().detector(actor).unwrap().wait_for_hit);
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    m.finish();
}

#[test]
fn dynamic_collision_moves_with_the_hierarchy_and_busy_event_does_not_nest() {
    let mut m = mission("hit-event",
        b"commandblock 1\ndim_flt 1\ndetector_createdyncoll\ndetector_createdyncoll\n\
          detector_waitforhit\ncommandblock 0\nwait 30000\nevent detector_hit, 0\n\
          commandblock 1\nlet flt[0] = 42\ndetector_erasedyncoll\ndetector_erasedyncoll\ncommandblock 0\nreturn");
    m.script_tick();
    m.check(6, &[0.]);
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    assert!(m.world().detector(m.detector).unwrap().dyn_colls);
    assert!(!m.world().detector(m.detector).unwrap().wait_for_hit);
    assert_eq!(object(&m, 0).sphere_pos, [0., 1.5, 6.]);
    assert_eq!(
        m.session.collision.dynamic_cell(object(&m, 0)).unwrap().x,
        4
    );
    place(&mut m, [10., 1.5, 6.]);
    // Update reads the hierarchy box even on a dummy, while the actual OBB
    // keeps the creation-time extents.
    m.session
        .arena
        .set_hr_bounds_for_test(m.frame, [[-2.; 3], [2.; 3]]);
    m.script_tick();
    assert_eq!(object(&m, 0).bbox, BOX);
    assert_eq!(object(&m, 0).sphere_pos, [10., 1.5, 6.]);
    assert_eq!(object(&m, 0).sphere_radius, 12.0_f32.sqrt());
    assert_eq!(
        m.session.collision.dynamic_cell(object(&m, 0)).unwrap().x,
        6
    );
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    assert!(shot(&mut m, 0., 16.).is_none());
    let (hit, point) = shot(&mut m, 10., 16.).unwrap();
    assert_eq!(point, [10., 1.5, 5.]);
    assert_eq!(commit(&mut m, hit), Ok(true));
    m.check(7, &[0.]);
    assert_eq!(m.fields().gosub_stack, [0xc006]);
    assert_eq!(commit(&mut m, hit), Ok(true));
    assert_eq!(m.fields().gosub_stack, [0xc006]);
    assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    // EVENT and its first command block run on successive VM passes.
    m.script_tick();
    m.script_tick();
    assert_eq!(m.fields().floats.as_deref().unwrap(), &[42.]);
    assert!(!m.world().detector(m.detector).unwrap().dyn_colls);
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert_eq!(commit(&mut m, hit), Ok(false));
    m.finish();
}

#[test]
fn dynamic_hit_without_an_event_is_consumed_and_terminal_close_removes_it() {
    let mut m = mission("hit-no-event", b"detector_createdyncoll\nwait 30000");
    m.script_tick();
    let hit = shot(&mut m, 0., 16.).unwrap().0;
    for _ in 0..2 {
        assert_eq!(commit(&mut m, hit), Ok(true));
        assert_eq!(m.fields().program_counter(), 1);
        assert!(m.fields().gosub_stack.is_empty());
        assert_eq!(m.session.collision.dynamic_entry_count(), 1);
    }
    m.session
        .discard_terminal_after_interrupted_init_host()
        .unwrap();
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert_eq!(
        m.session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn static_dummies_use_exact_prefix_exclude_the_root_and_keep_registration_transforms() {
    let mut m = mission("hit-child", b"detector_waitforhit");
    m.session
        .arena
        .set_frame_property(m.frame, Some(b"DYNB"))
        .unwrap();
    for (x, property) in [(-8., b"DYNB-left".as_slice()), (0., b"dynb"), (8., b"DYNB")] {
        let arena = &mut m.session.arena;
        let child = arena.create_dummy_frame().unwrap();
        if x < 0. {
            arena
                .set_dummy_bound_box(child, [[-0.5, -1., -1.], [1.5, 1., 1.]])
                .unwrap();
            arena.graph.assign_scale(child, [2., 3., 1.]).unwrap();
        } else {
            arena.set_dummy_bound_box(child, BOX).unwrap();
        }
        arena.set_frame_property(child, Some(property)).unwrap();
        arena.link_frame(child, Some(m.frame), 0).unwrap();
        arena.set_frame_position(child, [x, 0., 0.]).unwrap();
        arena.update_frame(child).unwrap();
        arena.scene_add_frame(m.scene, child).unwrap();
        arena.release(child).unwrap();
    }
    m.script_tick();
    assert_eq!(m.world().detector(m.detector).unwrap().collision_count(), 2);
    assert_eq!(m.session.collision.dynamic_entry_count(), 2);
    for slot in 0..2 {
        let obj = object(&m, slot);
        assert_eq!(obj.flags, DYNCOLLF_TRIGGER);
        assert_eq!(obj.owner, Some(m.detector));
        assert_eq!(obj.frame, Some(m.session.arena.lookup_reference(m.frame)));
        assert_eq!(obj.sphere_pos[0].abs(), 8.);
        if obj.sphere_pos[0] < 0. {
            // DYNB uses the child origin even when the box is off center,
            // and scales the sphere by Y while the box uses all axes.
            assert_eq!(obj.bbox, [[-1., -3., -1.], [3., 3., 1.]]);
            assert_eq!(obj.sphere_radius, 3.0_f32.sqrt() * 3.);
        }
    }
    place(&mut m, [4., 1.5, 6.]);
    m.script_tick();
    assert!(shot(&mut m, 0., 16.).is_none());
    let hit = shot(&mut m, 8., 16.).unwrap().0;
    assert!(shot(&mut m, -8., 16.).is_some());
    assert_eq!(commit(&mut m, hit), Ok(true));
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert!(shot(&mut m, -8., 16.).is_none());
    m.finish();
}

mod cover {
    include!("detector_cover_tests.rs");
}

#[test]
fn model_requires_a_visible_triangle_and_a_rejected_box_does_not_hide_the_next_detector() {
    use crate::mission_load_session::game_tick::tests::mesh_frame_bytes;

    let mesh = mesh_frame_bytes(
        0,
        [0., 0., 6.],
        b"plate",
        &[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        &[[0, 1, 2]],
        None,
    );
    check_plate("hit-model", mesh, FrameKind::Mesh);
}

#[test]
fn mirror_detector_reads_its_own_one_sided_triangles_without_a_mesh() {
    let mut mirror = vec![1, 8, 0, 0, 0, 0];
    let mut floats = [0.0f32, 0., 6., 1., 1., 1., 1., 0., 0., 0.];
    mirror.extend(floats.into_iter().flat_map(f32::to_le_bytes));
    mirror.extend([0x11, 5]);
    mirror.extend(b"plate\0");
    // Local bound, view box, color, range, vertex count and face count.
    floats = [0., 0., 0., 1., 1., 0., 0.5, 0.5, 0., 1.];
    mirror.extend(floats.into_iter().flat_map(f32::to_le_bytes));
    let view = crate::native_transform::SMatrix::identity();
    mirror.extend(view.elements.into_iter().flat_map(f32::to_le_bytes));
    mirror.extend([1., 1., 1., 10.].into_iter().flat_map(f32::to_le_bytes));
    mirror.extend(3u32.to_le_bytes());
    mirror.extend(1u32.to_le_bytes());
    mirror.extend(
        [0., 0., 0., 1., 0., 0., 0., 1., 0.]
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    mirror.extend([0u16, 1, 2].into_iter().flat_map(u16::to_le_bytes));
    check_plate("hit-mirror", mirror, FrameKind::Model);
}

fn check_plate(tag: &str, mesh: Vec<u8>, expected_kind: FrameKind) {
    use crate::mission_load_session::game_tick::tests::four_ds_with_material;

    let fixture = ScriptTestFixture::new(tag);
    let mut body = detector_actor_chunk(b"plate", b"first", b"detector_waitforhit");
    body.extend(detector_actor_chunk(
        b"behind",
        b"second",
        b"detector_waitforhit",
    ));
    fixture.write_mission(
        "hit_plate",
        &four_ds_with_material(&[mesh, dummy_frame_at(b"behind", [0.5, 0.5, 2.])]),
        &scene2(&body),
    );
    let (mut session, scene) = open_test_mission(&fixture, "hit_plate");
    grid(&mut session.collision);
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    let mut plate = None;
    let mut behind = None;
    for actor in world
        .owned_actor_references()
        .filter(|&a| world.detector(a).is_ok())
    {
        let frame = FrameKey(world.state(actor).unwrap().frame.unwrap().identity());
        session.arena.link_frame(frame, Some(primary), 0).unwrap();
        session.arena.set_frame_on(frame, 1).unwrap();
        session.arena.update_frame(frame).unwrap();
        match session.arena.state(frame).unwrap().kind {
            kind if kind == expected_kind => {
                if kind == FrameKind::Model {
                    let mirror = session.arena.mirror_state(frame).unwrap();
                    assert_eq!(mirror.verts, [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]);
                    assert_eq!(mirror.faces, [[0, 1, 2]]);
                    assert!(session
                        .arena
                        .frame_object_resources(frame)
                        .unwrap()
                        .is_none());
                }
                plate = Some(frame);
            }
            FrameKind::Dummy => {
                session.arena.set_dummy_bound_box(frame, BOX).unwrap();
                behind = Some(frame);
            }
            other => panic!("unexpected detector frame: {other:?}"),
        }
    }
    let plate = plate.unwrap();
    let behind = behind.unwrap();
    let mut scripts = MissionScriptTickState::new();
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(session.collision.dynamic_entry_count(), 2);
    let select = |session: &mut MissionLoadSession, xy| {
        let (hit, point) = session
            .plan_detector_shot([xy, xy, 10.], [xy, xy, -6.], None)
            .unwrap()
            .unwrap();
        (FrameKey(hit.frame.identity()), point)
    };
    assert_eq!(select(&mut session, 0.25), (plate, [0.25, 0.25, 6.]));
    assert_eq!(
        session.arena.hierarchy_bounds_snapshot(plate).unwrap().bbox,
        [[0., 0., 0.], [1., 1., 0.]]
    );
    assert_eq!(
        session
            .arena
            .hierarchy_world_bounds_snapshot(plate)
            .unwrap()
            .bbox,
        [[0., 0., 6.], [1., 1., 6.]]
    );
    // Reverse the ray, starting between the plate and the next detector.
    assert!(session
        .plan_detector_shot([0.25, 0.25, 4.], [0.25, 0.25, 10.], None)
        .unwrap()
        .is_none());
    // Inside the same square bound, but outside its only triangle.
    assert_eq!(select(&mut session, 0.75), (behind, [0.75, 0.75, 3.]));
    session.arena.set_frame_on(plate, 0).unwrap();
    assert_eq!(select(&mut session, 0.25), (behind, [0.25, 0.25, 3.]));
    assert_eq!(session.collision.dynamic_entry_count(), 2);
    release_mission_script_tick_state(&mut session, &mut scripts);
    assert_eq!(session.collision.dynamic_entry_count(), 0);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}
