// Synthetic dynamic cover on the live actor grid, without level collision.
use super::*;

#[test]
fn an_unowned_script_box_stops_the_round_at_its_registered_face() {
    let (mut m, panel) = free_panel(
        "hit-placed",
        b"commandblock 1\nfuckingbox_add 0,\"parcel\"\nfuckingbox_recompile\ndetector_waitforhit\nwait 30000",
    );
    // Let the visual produce both hierarchy bounds and the broad-phase
    // sphere. A stored dummy box alone has a zero-radius sphere.
    let arena = &mut m.session.arena;
    arena.set_frame_name(panel, Some(b"parcel")).unwrap();
    arena.set_frame_position(panel, [0., 1.5, 2.25]).unwrap();
    arena.update_frame(panel).unwrap();
    m.tick(false);
    let placement = m.session.game_lists.boxes[0];
    assert_eq!(placement.frame(), m.session.arena.lookup_reference(panel));
    let object = m
        .world()
        .resolve_dynamic_collision_object(DynamicCollisionKey::BoxPlacement(placement))
        .unwrap();
    assert!(object.in_cell() && object.owner.is_none());
    assert!(object.sphere_radius > 2.);
    assert_eq!(object.sphere_pos, [0., 1.5, 2.25]);
    assert_eq!(
        m.session
            .dynamic_shot_point([0., 1.5, 0.], [0., 1.5, 16.])
            .unwrap(),
        Some([0., 1.5, 2.])
    );
    // The corner misses the visual triangles, but unowned placements
    // stop the bullet at their OBB without an actor's mesh check.
    assert_eq!(
        m.session
            .dynamic_shot_point([0.85, 2.25, 0.], [0.85, 2.25, 16.])
            .unwrap(),
        Some([0.85, 2.25, 2.])
    );
    assert_eq!(m.session.collision.dynamic_entry_count(), 2);
    let point = fire_once(&mut m);
    assert!((point[2] - 2.).abs() < 0.0001, "{point:?}");
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    m.finish();
}

// The front and rear triangles form a solid panel across the centre line
// and leave the top corners of the broad-phase box empty. No static KLZ.
fn panel_mesh(parent: u16) -> Vec<u8> {
    use crate::mission_load_session::game_tick::tests::mesh_frame_bytes;
    mesh_frame_bytes(
        parent,
        [0.; 3],
        b"panel",
        &[
            [-2., -2., -0.25],
            [0., 2., -0.25],
            [2., -2., -0.25],
            [-2., -2., 0.25],
            [0., 2., 0.25],
            [2., -2., 0.25],
        ],
        &[[0, 1, 2], [3, 5, 4]],
        None,
    )
}

fn free_panel(tag: &str, commands: &[u8]) -> (TestMission, FrameKey) {
    use crate::mission_load_session::game_tick::tests::four_ds_with_material;
    let fixture = ScriptTestFixture::new(tag);
    let model = four_ds_with_material(&[dummy_frame_at(b"device", [0., 1.5, 6.]), panel_mesh(1)]);
    let body = detector_actor_chunk(b"device", b"behind", commands);
    fixture.write_mission("hit_prop", &model, &scene2(&body));
    let (session, scene) = open_test_mission(&fixture, "hit_prop");
    let mut m = TestMission::from_loaded(fixture, session, scene);
    grid(&mut m.session.collision);
    let arena = &mut m.session.arena;
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let panel = arena.links(m.frame).unwrap().child.unwrap();
    arena.link_frame(panel, Some(primary), 0).unwrap();
    arena.set_frame_position(panel, [0., 1.5, 3.]).unwrap();
    arena.update_frame(panel).unwrap();
    arena.set_dummy_bound_box(m.frame, BOX).unwrap();
    (m, panel)
}

fn covered_mission(tag: &str, door: bool) -> (TestMission, ActorReferenceId, FrameKey) {
    covered_at(tag, door, [0., 1.5, 3.])
}

fn covered_at(tag: &str, door: bool, pos: [f32; 3]) -> (TestMission, ActorReferenceId, FrameKey) {
    use crate::game_mission_core::ACTOR_BOX_NEW;
    use crate::mission_load_session::game_tick::tests::four_ds_with_material;
    use crate::mission_options::OPTION_LOW;

    let fixture = ScriptTestFixture::new(tag);
    let (kind, payload) = if door {
        let mut data = vec![8, 0, 0, 0, 0, 0, 0];
        data.extend(0.5f32.to_le_bytes());
        data.extend([0, 0]);
        data.extend(0.0078125f32.to_le_bytes());
        data.extend(0.015625f32.to_le_bytes());
        data.extend([0; 49]);
        (crate::door_actor::ACTOR_DOOR, data)
    } else {
        let mut data = vec![0, 1];
        for field in [1.0f32, 1.0, 2.0, 0.45, 0.01] {
            data.extend(field.to_le_bytes());
        }
        (ACTOR_BOX_NEW, data)
    };
    let mut body = chunk(0xae20, &actor_record(b"cover", kind, &payload));
    body.extend(detector_actor_chunk(
        b"device",
        b"behind",
        b"detector_waitforhit\nwait 30000",
    ));
    let model = four_ds_with_material(&[
        dummy_frame_at(b"device", [0., 1.5, 6.]),
        dummy_frame_at(b"cover", pos),
        panel_mesh(2),
    ]);
    fixture.write_mission("hit_cover", &model, &scene2(&body));
    let (mut session, scene) = open_test_mission(&fixture, "hit_cover");
    grid(&mut session.collision);
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    let actor = world
        .owned_actor_references()
        .find(|&id| world.state(id).unwrap().actor_type() == kind)
        .unwrap();
    let root = FrameKey(world.state(actor).unwrap().frame.unwrap().identity());
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    session.arena.link_frame(root, Some(primary), 0).unwrap();
    session.arena.set_frame_on(root, 1).unwrap();
    session.arena.update_frame(root).unwrap();
    let panel = session.arena.links(root).unwrap().child.unwrap();
    assert_eq!(session.arena.state(panel).unwrap().kind, FrameKind::Mesh);
    session.mission_options.set_game_sounds(OPTION_LOW);
    session.mission_options.set_game_effects(OPTION_LOW);
    if door {
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .reset_door_links(actor)
            .unwrap();
        Pc24PrecisionState::run_owner(
            &mut session,
            |s| &mut s.precision,
            |s| s.door_game_init_for_test(actor),
        )
        .unwrap();
    } else {
        session.player_select_for_init().unwrap();
        session.actors_game_init_for_init().unwrap();
        session.actor_lists_for_init().unwrap();
        session.mark_game_initialized_for_init().unwrap();
    }
    let mut m = TestMission::from_loaded(fixture, session, scene);
    m.session.arena.set_dummy_bound_box(m.frame, BOX).unwrap();
    m.session.game_inline.set_act_state_changed(true);
    m.session.rebuild_actor_lists_from_mission().unwrap();
    m.tick(false);
    assert_eq!(m.session.collision.dynamic_entry_count(), 2);
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    (m, actor, panel)
}

fn strike_target(m: &mut TestMission) -> (ActorReferenceId, FrameKey) {
    use crate::human_actor::{HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_STRENGTH};
    let player = m.player;
    m.world_mut()
        .human_mut(player)
        .unwrap()
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_STRENGTH, 1.5f32.to_bits());
    let (actor, frame) = spawn_dummy_actor(
        &mut m.session,
        m.scene,
        ACTOR_ENTITY,
        [0., 0., 2.],
        [0., 0., 1.],
    );
    let world = m.world_mut();
    world.state_mut_inner(actor).unwrap().set_alive(true);
    let human = world.human_mut(actor).unwrap();
    human.set_alive(true);
    human.set_wingman(-1, 0);
    human.runtime.car_action_time = -1;
    human
        .properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 100f32.to_bits());
    human.current_properties = human.properties.clone();
    (actor, frame)
}

fn energy(m: &TestMission, actor: ActorReferenceId) -> f32 {
    m.world()
        .human(actor)
        .unwrap()
        .current_properties()
        .float_component(crate::human_actor::HUMAN_PROPERTY_ENERGY)
}

fn swing(m: &mut TestMission, bat: bool) {
    let state = &mut m.session.gameplay_tick;
    if bat {
        state.weapons.select_and_draw(4);
    }
    assert_eq!(state.weapons.holstered, !bat);
    state.combat.fire_cooldown_ms = 0;
    let input = GameplayInputState {
        fire_weapon: true,
        ..Default::default()
    };
    let report = m.session.tick_gameplay(16, &input).unwrap();
    assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    let state = &m.session.gameplay_tick;
    assert!(state.combat.is_melee_swinging());
    assert!(state.combat.fire_cooldown_ms > 0);
    assert_eq!(state.combat.shots_fired, 0);
    assert!(state.ballistics_fx.tracers.is_empty());
}

#[test]
fn fists_and_bats_stop_at_the_nearest_door_or_box_before_a_live_human() {
    for (tag, door, bat) in [
        ("strike-door-fist", true, false),
        ("strike-door-bat", true, true),
        ("strike-box-fist", false, false),
        ("strike-box-bat", false, true),
    ] {
        let (mut m, cover, panel) = covered_at(tag, door, [0., 1.5, 1.]);
        let (victim, frame) = strike_target(&mut m);
        let power = if bat { 15. } else { 6. };
        if door {
            // Only the child has glass. A stroke delivers the collider's
            // frame, while gunfire would name the intersected child.
            m.session
                .arena
                .set_frame_property(panel, Some(b"glass"))
                .unwrap();
        }
        swing(&mut m, bat);
        assert_eq!(energy(&m, victim), 100., "{tag}");
        assert_eq!(m.session.gameplay_tick.combat.hits_landed, 0);
        assert_eq!(m.session.gameplay_tick.crosshair_hit_flash_ms, 0);
        if door {
            assert!(m.world().door(cover).unwrap().coll.in_cell());
            assert!(m.session.arena.graph.frame_is_on(panel).unwrap());
        } else {
            let bx = m.world().box_new(cover).unwrap();
            assert_eq!(bx.hit, 1);
            assert!(m.session.actor_lists.active_actors().contains(&cover));
            // Gravity can change the vertical component on the actor pass.
            assert!((bx.thing.velocity[2] * bx.thing.weight - power * 2.).abs() < 0.0001);
            assert_ne!(bx.thing.rot_velocity, [0.; 3]);
        }
        // The same swing must reach a person on the near side.
        m.session
            .arena
            .set_frame_position(frame, [0., 0., 0.5])
            .unwrap();
        m.session.arena.update_frame(frame).unwrap();
        swing(&mut m, bat);
        assert_eq!(energy(&m, victim), 100. - power, "{tag}");
        assert_eq!(m.session.gameplay_tick.combat.hits_landed, 1);
        assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
        m.finish();
    }
}

#[test]
fn a_stroke_hits_the_glass_door_collider_even_in_a_gap_in_the_visual() {
    let (mut m, door, _) = covered_at("strike-door-glass", true, [1.75, 1.5, 1.]);
    let root = FrameKey(m.world().door(door).unwrap().coll.frame.unwrap().identity());
    m.session
        .arena
        .set_frame_property(root, Some(b"glass"))
        .unwrap();
    let (victim, _) = strike_target(&mut m);
    assert_eq!(
        m.session
            .dynamic_shot_point([0., 0.9, 0.], [0., 0.9, 2.])
            .unwrap(),
        None
    );
    assert!(m.session.arena.graph.frame_is_on(root).unwrap());
    swing(&mut m, true);
    assert!(!m.session.arena.graph.frame_is_on(root).unwrap());
    assert_eq!(energy(&m, victim), 100.);
    m.finish();
}

#[test]
fn a_melee_contact_wakes_one_detector_without_a_ballistic_draw() {
    use crate::collision_queries::COLF2_SHOT_PASS;
    use crate::mission_load_session::collision_response::filtered_wall;
    let mut m = mission("strike-wait", b"detector_waitforhit\nwait 30000");
    // A loaded level would make a horizontal firearm ray draw a mask.
    m.session.collision = filtered_wall(COLF2_SHOT_PASS);
    grid(&mut m.session.collision);
    place(&mut m, [0., 1.5, 2.]);
    m.tick(false);
    let (victim, _) = strike_target(&mut m);
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    let before = m.session.game_inline.random_state();
    swing(&mut m, false);
    assert_eq!(m.session.game_inline.random_state(), before);
    assert_eq!(energy(&m, victim), 100.);
    assert_eq!(m.fields().program_counter(), 1);
    assert!(!m.world().detector(m.detector).unwrap().wait_for_hit);
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    swing(&mut m, false);
    assert_eq!(energy(&m, victim), 94.);
    m.finish();
}

#[test]
fn closed_door_uses_the_struck_visual_and_only_a_glass_hit_opens_a_gap() {
    let (mut m, actor, panel) = covered_mission("hit-closed-door", true);
    let door = m.world().door(actor).unwrap();
    assert!(door.coll.in_cell());
    assert_eq!(
        door.motion_state(),
        Some(crate::door_actor::DoorMotionState::Closed)
    );
    let root = FrameKey(door.coll.frame.unwrap().identity());
    // The door is not an unconditional veto. From the other direction
    // the detector is the closest contact, before the same opaque leaf.
    let (near, reverse) = m
        .session
        .plan_detector_shot([0., 1.5, 8.], [0., 1.5, 0.], None)
        .unwrap()
        .unwrap();
    assert_eq!(near.actor(), m.detector);
    assert_eq!(reverse, [0., 1.5, 7.]);
    m.session
        .arena
        .set_frame_property(root, Some(b"glass"))
        .unwrap();
    m.session
        .arena
        .set_frame_property(panel, Some(b"Glass"))
        .unwrap();
    // Inside the registered leaf's OBB, but outside its triangles.
    let gap = m
        .session
        .dynamic_shot_point([0.85, 2.25, 0.], [0.85, 2.25, 16.])
        .unwrap()
        .unwrap();
    assert_eq!(gap[2], 5.);
    assert!(shot(&mut m, 0., 16.).is_none());
    assert!((fire_once(&mut m)[2] - 2.75).abs() < 0.0001);
    assert!(m.session.arena.graph.frame_is_on(panel).unwrap());
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    m.session
        .arena
        .set_frame_property(panel, Some(b"panel=glass_clear"))
        .unwrap();
    assert_eq!(
        m.session
            .dynamic_shot_point([0., 1.5, 0.], [0., 1.5, 16.])
            .unwrap(),
        Some([0., 1.5, 2.75])
    );
    assert!(m.session.arena.graph.frame_is_on(panel).unwrap());
    assert!((fire_once(&mut m)[2] - 2.75).abs() < 0.0001);
    assert!(!m.session.arena.graph.frame_is_on(panel).unwrap());
    assert!(m.session.arena.graph.frame_is_on(root).unwrap());
    assert!(m.world().door(actor).unwrap().coll.in_cell());
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    assert!((fire_once(&mut m)[2] - 5.).abs() < 0.0001);
    assert_eq!(m.fields().program_counter(), 1);
    m.finish();
}

#[test]
fn a_registered_scene_box_intercepts_the_shot_and_receives_one_impulse() {
    let (mut m, actor, _) = covered_mission("hit-scene-box", false);
    for _ in 0..2 {
        let surface = m
            .session
            .dynamic_shot_point([0., 1.5, 0.], [0., 1.5, 16.])
            .unwrap();
        assert_eq!(surface, Some([0., 1.5, 2.75]));
        assert!(shot(&mut m, 0., 16.).is_none());
    }
    let before = m.world().box_new(actor).unwrap();
    assert_eq!(before.hit, 0);
    assert_eq!(before.thing.velocity, [0.; 3]);
    assert!(m.session.actor_lists.inactive_actors().contains(&actor));
    assert!((fire_once(&mut m)[2] - 2.75).abs() < 0.0001);
    let after = m.world().box_new(actor).unwrap();
    assert_eq!(after.hit, 1);
    assert!(after.thing.velocity[2] > 0.);
    let impulse = crate::native_transform::vector_length(after.thing.velocity) * after.thing.weight;
    assert!((impulse - crate::combat_gameplay::COLT_DAMAGE as f32 * 0.5).abs() < 0.0001);
    assert!(m.session.actor_lists.active_actors().contains(&actor));
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    assert_eq!(m.session.gameplay_tick.combat.hits_landed, 0);
    m.finish();
}

#[test]
fn script_physics_covers_the_detector_and_receives_the_measured_impulse() {
    let (mut m, panel) = free_panel(
        "hit-script-box",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"panel\"\ncreate_physicalobject 0,0,0,2\ndetector_waitforhit\nwait 30000",
    );
    m.session.game_initialized = true;
    m.session
        .mission_options
        .set_game_sounds(crate::mission_options::OPTION_LOW);
    m.tick(false);
    let [actor]: [_; 1] = m.world().public_physics_actors().try_into().unwrap();
    let body = m.world().public_physics(actor).unwrap();
    assert_eq!(
        body.coll.frame,
        Some(m.session.arena.lookup_reference(panel))
    );
    assert_eq!(body.velocity, [0.; 3]);
    assert!(body.coll.in_cell());
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    assert!((fire_once(&mut m)[2] - 2.75).abs() < 0.0001);
    let body = m.world().public_physics(actor).unwrap();
    assert!(body.velocity[2] > 0.);
    assert_ne!(body.rot_velocity, [0.; 3]);
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    m.finish();
}

#[test]
fn return_fire_hits_the_other_side_of_the_door_and_only_hurts_the_player_in_a_gap() {
    use crate::combat_gameplay::HostileCombatant;

    let (mut m, _, panel) = covered_mission("hit-return", true);
    // The fixture creates the player without GameInit. Populate the current
    // energy bank so the normal damage path can charge a real hit.
    let player = m.player;
    let human = m.world_mut().human_mut(player).unwrap();
    human.current_properties = human.properties.clone();
    let (_, current, maximum) = m.session.script_player_energy().unwrap();
    assert_eq!(current, maximum);
    // The shooter stands on the near side of the detector, behind the leaf.
    let mut shooter = HostileCombatant::new(72, [0., 0., 4.5], 100);
    shooter.fire_timer_ms = 1;
    shooter.base_accuracy = 1.;
    assert!(m.session.gameplay_tick.hostile_ai.register_shooter(shooter));
    let repeat = m.session.gameplay_tick.hostile_ai.clone();
    m.tick(false);
    let state = &m.session.gameplay_tick;
    let tracer = state.ballistics_fx.tracers.last().unwrap();
    assert!(tracer.is_enemy);
    assert!((tracer.world_end.unwrap()[2] - 3.25).abs() < 0.0001);
    assert_eq!(state.combat.player_health, 100);
    assert_eq!(state.combat.damage_flash_ms, 0);
    assert_eq!(
        m.session.script_player_energy(),
        Some((player, current, maximum))
    );
    m.session.gameplay_tick.hostile_ai = repeat;
    m.session.arena.set_frame_on(panel, 0).unwrap();
    assert_eq!(
        m.session
            .dynamic_shot_point([0., 1.35, 4.5], [0., 1.35, 0.])
            .unwrap(),
        None
    );
    m.tick(false);
    let state = &m.session.gameplay_tick;
    let end = state
        .ballistics_fx
        .tracers
        .last()
        .unwrap()
        .world_end
        .unwrap();
    assert!(end[2].abs() < 0.0001, "{end:?}");
    assert!(state.combat.damage_flash_ms > 0);
    assert_eq!(
        state.combat.player_health,
        100 - i32::from(shooter.weapon_damage)
    );
    assert_eq!(
        m.session.script_player_energy(),
        Some((
            player,
            current - maximum * f32::from(shooter.weapon_damage) / 100.,
            maximum
        ))
    );
    assert!(m.world().detector(m.detector).unwrap().wait_for_hit);
    m.finish();
}

#[test]
fn registered_wagon_body_blocks_the_ray_but_a_window_alone_does_not() {
    use crate::game_collision::{DynamicCollisionMatrix, DYNCOLLF_RAIL};
    use crate::game_mission_core::ACTOR_RAILWAY;
    use crate::railway_actor::{RailWindow, RailwayRuntimeState};

    let (mut m, panel) = free_panel("hit-rail", b"detector_waitforhit\nwait 30000");
    m.script_tick();
    let pos = [0., 1.5, 3.];
    let (rail, root) = spawn_dummy_actor(&mut m.session, m.scene, ACTOR_RAILWAY, pos, [0., 0., 1.]);
    let arena = &mut m.session.arena;
    arena.link_frame(panel, Some(root), 0).unwrap();
    arena.set_frame_position(panel, [0.; 3]).unwrap();
    arena.set_frame_on(root, 1).unwrap();
    arena.update_frame(root).unwrap();
    let reference = arena.lookup_reference(root);
    let mut body = DynamicCollisionObject::zeroed(key(rail, 0));
    body.owner = Some(rail);
    body.frame = Some(reference);
    body.kind = DYNCOLL_OBB;
    body.flags = DYNCOLLF_RAIL;
    body.bbox = [[-2., -2., -1.], [2., 2., 1.]];
    body.sphere_pos = pos;
    body.sphere_radius = 3.;
    body.matrix = Some(DynamicCollisionMatrix::FrameWorld(reference));
    body.inv_matrix = Some(DynamicCollisionMatrix::RailwayInvMatrix {
        actor: rail,
        index: 0,
    });
    m.session.collision.dyn_insert(&mut body).unwrap();
    let mut runtime = RailwayRuntimeState::default();
    runtime
        .inv_matrices
        .push(arena.world_matrix(root).unwrap().inverse().unwrap().0);
    runtime.colls.push(body);
    m.world_mut()
        .railway_mut(rail)
        .unwrap()
        .set_runtime(Some(runtime));
    let hit = m
        .session
        .dynamic_shot_point([0., 1.5, 0.], [0., 1.5, 16.])
        .unwrap()
        .unwrap();
    assert!((hit[2] - 2.75).abs() < 0.0001);
    let runtime = m
        .world_mut()
        .railway_mut(rail)
        .unwrap()
        .runtime_mut()
        .unwrap();
    runtime.glass.windows.push(RailWindow {
        frame: Some(panel),
        wagon_num: 0,
        ..Default::default()
    });
    assert_eq!(shot(&mut m, 0., 16.).unwrap().0.actor(), m.detector);
    let state = m.world_mut().railway_mut(rail).unwrap();
    let mut body = state.runtime_mut().unwrap().colls.pop().unwrap();
    state.set_runtime(None);
    m.session.collision.dyn_erase(&mut body).unwrap();
    m.finish();
}
