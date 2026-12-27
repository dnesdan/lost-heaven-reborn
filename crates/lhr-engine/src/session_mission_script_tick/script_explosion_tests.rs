use super::*;
use crate::game_housekeeping::{rnd_mod, GameRandom};
use crate::human_actor::{HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_ENERGY_LEG_R};
use crate::mission_options::{OPTION_HIGH, OPTION_LOW};

fn prepare(m: &mut TestMission) {
    m.session.mission_options.set_game_effects(OPTION_LOW);
    m.session.mission_options.set_game_sounds(OPTION_LOW);
    let player = m.player;
    prepare_human(m, player);
}

fn prepare_human(m: &mut TestMission, actor: ActorReferenceId) {
    m.world_mut()
        .state_mut_inner(actor)
        .unwrap()
        .set_alive(true);
    let human = m.world_mut().human_mut(actor).unwrap();
    human.set_alive(true);
    human.set_wingman(-1, 0);
    human.runtime.car_action_time = -1;
    for property in HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R {
        human
            .properties
            .set_component_bits(property, 100f32.to_bits());
        human
            .current_properties
            .set_component_bits(property, 100f32.to_bits());
    }
}

fn spawn_scripted_entity(m: &mut TestMission, source: &[u8]) -> ActorReferenceId {
    let (victim, _) = spawn_dummy_actor(
        &mut m.session,
        m.scene,
        ACTOR_ENTITY,
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    prepare_human(m, victim);
    m.session.actor_lists.active_actors.push(victim);
    let (world, memory) = m
        .session
        .loader
        .as_mut()
        .unwrap()
        .content
        .script_actor_owners();
    world
        .with_program_dispatch_lease(victim, ActorProgramKind::Entity, |_, program| {
            program.set_owner(Some(victim)).unwrap();
            program
                .set_source_code(Some(source), memory.unwrap())
                .unwrap();
        })
        .unwrap();
    victim
}

#[test]
fn nested_death_use_does_not_run_the_awakened_detector_in_the_outer_pass() {
    let mut m = TestMission::open_with_second(
        "blast-wake",
        b"commandblock 0\nexplosion 2,200\nwait 5000",
        Some([20.0, 0.0, 0.0]),
    );
    prepare(&mut m);
    m.session
        .arena
        .set_frame_position(m.player_frame, [3.0, 0.0, 0.0])
        .unwrap();
    let victim = spawn_scripted_entity(
        &mut m,
        b"commandblock 1\ndim_act 1\nfindactor 0,\"second\"\ncommandblock 0\n\
          label parked\nwait 10000\ngoto parked\nevent death\ncommandblock 1\n\
          enemy_use_detector 0\ncommandblock 0\nreturn",
    );
    m.script_tick();
    let other = m.session.gameplay_tick.mission_scripts.waiting_for_use[0].actor;
    assert_eq!(m.fields_for(other).program_counter(), 2);
    m.script_tick();
    assert!(m.world().actor_dead(victim).unwrap());
    assert_eq!(m.fields_for(other).program_counter(), 3);
    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .waiting_for_use
        .is_empty());
    m.script_tick();
    assert_eq!(m.fields_for(other).floats.as_deref().unwrap(), &[23.0]);
    m.finish();
}

#[test]
fn nested_death_blast_runs_before_the_detector_resumes_and_preserves_the_outer_effects() {
    let mut m = TestMission::open(
        "blast-death",
        b"commandblock 1\ndim_act 1\ndim_flt 1\ngetactiveplayer 0\n\
          dim_frm 1\nfindframe 0,\"device\"\nemitparticle 0,12\nlet flt[0] = 37\nexplosion 2,200\n\
          human_getproperty 0,0,Energy\nemitparticle 0,14\ncommandblock 0\nwait 5000",
    );
    prepare(&mut m);
    m.session
        .arena
        .set_frame_position(m.player_frame, [3.0, 0.0, 0.0])
        .unwrap();
    let victim = spawn_scripted_entity(
        &mut m,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"device\"\ndim_act 1\n\
              findactor 0,\"device\"\ndim_flt 2\ncommandblock 0\n\
              label parked\nwait 10000\ngoto parked\nevent death\ncommandblock 1\n\
              get_remote_float 0,0,0\nsetevent 0,60002,-1\nexplosion 4,50\nget_remote_float 1,0,0\n\
              emitparticle 0,13\ncommandblock 0\nreturn",
    );
    // GameInit builds the active list backwards. The victim must execute
    // its DIM and FINDACTOR instructions before the detector's blast.
    m.session
        .actor_lists
        .rebuild_from_mission_actors(&[m.detector, m.player, victim]);
    let report = step(&mut m);
    let scripts = &m.session.gameplay_tick.mission_scripts;
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(scripts.tick_count, 1);
    assert_eq!(report.detector_programs_ticked, 1);
    assert_eq!(report.entity_programs_ticked, 2);
    // Seven ordinary entity commands, twelve on the detector, and eight
    // nested commands from EVENT through the closing command block.
    assert_eq!(
        report.budget_remaining,
        PER_TICK_SCRIPT_DISPATCH_BUDGET - 27
    );
    assert!(m.world().actor_dead(victim).unwrap());
    assert_eq!(m.world().human(victim).unwrap().runtime.killer, None);
    let fields = &m
        .world()
        .entity(victim)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(fields.get_actor_reg(0), Some(m.detector));
    assert_eq!(fields.floats.as_deref().unwrap(), &[37.0, 37.0]);
    assert_eq!(
        scripts
            .emitted_particles
            .iter()
            .map(|p| p.0)
            .collect::<Vec<_>>(),
        [12, 13, 14]
    );
    m.check(12, &[75.0]);
    let fx = &m.session.gameplay_tick.grenade_explosions.explosions;
    assert_eq!(fx.len(), 2);
    assert_eq!(fx[0].pos, [1.0, 0.0, 0.0]);
    assert_eq!(fx[1].pos, [0.0; 3]);
    m.script_tick();
    assert_eq!(energy(&m), 75.0);
    assert_eq!(
        m.session.gameplay_tick.grenade_explosions.explosions.len(),
        2
    );
    m.finish();
}

#[test]
fn nested_setevent_redirects_the_held_explosion_and_keeps_remote_reads_live() {
    let mut m = TestMission::open(
        "blast-event-redirect",
        b"commandblock 1\ndim_flt 1\nlet flt[0] = 37\nexplosion 2,200\n\
          let flt[0] = -1\ncommandblock 0\nend\nevent 201\nlet flt[0] = 42\ncommandblock 0\nwait 5000",
    );
    prepare(&mut m);
    m.session.arena.set_frame_position(m.player_frame, [3., 0., 0.]).unwrap();
    let victim = spawn_scripted_entity(
        &mut m,
        b"commandblock 1\ndim_act 1\nfindactor 0,\"device\"\ndim_flt 1\ncommandblock 0\n\
          wait 5000\nevent death\ncommandblock 1\nsetevent 0,201,-1\n\
          get_remote_float 0,0,0\nsetevent 0,201,busy\nlet flt[0] = -1\nlabel busy\ncommandblock 0\nreturn",
    );
    m.session.actor_lists.rebuild_from_mission_actors(&[m.detector, m.player, victim]);
    m.script_tick();
    m.check(10, &[42.0]);
    assert_eq!(m.fields().gosub_stack, [0xc003]);
    let runtime = m.world().entity(victim).unwrap().program().unwrap().runtime().unwrap();
    assert_eq!(runtime.fields.get_float_reg(0), 37.0);
    assert!(m.session.gameplay_tick.mission_scripts.session_calls.is_empty());
    assert_eq!(m.session.gameplay_tick.grenade_explosions.explosions.len(), 1);
    m.finish();
}

#[test]
fn failed_explosion_does_not_leave_its_issuers_bank_open_to_remote_reads() {
    let mut m = TestMission::open(
        "blast-failed-reader",
        b"commandblock 1\ndim_flt 1\nlet flt[0] = 37\ncommandblock 0\nexplosion 2,200",
    );
    prepare(&mut m);
    let reader = spawn_scripted_entity(
        &mut m,
        b"commandblock 1\ndim_act 1\nfindactor 0,\"device\"\ndim_flt 1\nlet flt[0] = 17\n\
          commandblock 0\ncommandblock 0\nget_remote_float 0,0,0",
    );
    m.script_tick();
    let issuer = m.detector;
    let frame = m.world_mut().state_mut_inner(issuer).unwrap().frame.take();
    assert_eq!(step(&mut m).newly_isolated_actors, 1);
    m.world_mut().state_mut_inner(issuer).unwrap().frame = frame;
    assert_eq!(step(&mut m).newly_isolated_actors, 1);
    let scripts = &m.session.gameplay_tick.mission_scripts;
    assert!(scripts.session_calls.is_empty());
    let failures = &scripts.frontiers;
    assert_eq!((failures[0].actor, failures[0].opcode), (issuer, Some(49)));
    assert!(failures[0].reason.contains("source frame"));
    assert_eq!((failures[1].actor, failures[1].opcode), (reader, Some(227)));
    assert!(failures[1].reason.contains("source runtime unavailable"));
    m.check(4, &[37.0]);
    let mut changed = false;
    let rejected = m.world_mut().program_set_event(issuer, 60002, Some(&mut changed));
    assert!(format!("{rejected:?}").contains("runtime not ready for event"));
    assert!(!changed);
    m.check(4, &[37.0]);
    let reader = m.world().entity(reader).unwrap().program().unwrap();
    assert_eq!(reader.runtime().unwrap().fields.get_float_reg(0), 17.0);
    m.finish();
}

fn energy(m: &TestMission) -> f32 {
    m.world()
        .human_property(m.player, HUMAN_PROPERTY_ENERGY)
        .unwrap()
        .unwrap()
        .current
}

fn step(m: &mut TestMission) -> MissionScriptTickReport {
    let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
    let report = tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 7).unwrap();
    m.session.gameplay_tick.mission_scripts = scripts;
    report
}

// A single cell, one live AABB at x=2, with two references to that
// primitive. The link resolves to a real frame in the synthetic level.
fn install_wall(m: &mut TestMission, material: u8) {
    install_wall_volumes(m, material, 1);
}

fn install_wall_volumes(m: &mut TestMission, material: u8, count: u32) {
    use crate::game_collision::KLZ_MAGIC;
    use lhr_assets::klz::PrimitiveKind;
    assert!((1..=2).contains(&count));
    let tag = u32::from(PrimitiveKind::Aabb.tag());
    let mut file = [KLZ_MAGIC, 5, 40, 1, 0, 0, 28, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect::<Vec<_>>();
    file.extend(b"device\0\0");
    let mut level = [0u32; 26];
    level[..6].copy_from_slice(&[-10f32, -10., 10., 10., 20., 20.].map(f32::to_bits));
    level[6..9].copy_from_slice(&[1, 1, 20f32.to_bits()]);
    level[16] = count;
    file.extend(level.into_iter().flat_map(u32::to_le_bytes));
    file.extend([0; 20]);
    for _ in 0..count {
        file.extend((tag | (u32::from(material) << 24)).to_le_bytes());
        file.extend(0u32.to_le_bytes());
        file.extend(
            [1.75f32, -0.5, -1.0, 2.25, 0.5, 1.0]
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
    }
    let last = (tag << 24) | ((count - 1) * PrimitiveKind::Aabb.stride() as u32);
    file.extend(
        [0, 2, 0, 0, 10f32.to_bits(), tag << 24, last, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    m._fixture.write("missions/detector_lab/tree.klz", &file);
    m.session
        .load_collision_for_new_mission("detector_lab")
        .unwrap();
    assert_eq!(
        m.session.collision.level().unwrap().volumes[0].frame,
        Some(m.frame)
    );
    m.session
        .arena
        .set_frame_position(m.player_frame, [4.0, 0.0, 0.0])
        .unwrap();
}

#[test]
fn grenade_hits_a_live_entity_and_waiting_detector_once_then_breaks_the_cover() {
    use crate::game_housekeeping::{COLLHF_DISABLED, MAT_GLASS};
    use crate::grenade_explosions::ThrowableKind;
    let mut m = TestMission::open(
        "blast-host-grenade",
        b"commandblock 1\ndim_flt 1\ndetector_waitforhit\nlet flt[0] = 9\nwait 5000",
    );
    prepare(&mut m);
    install_wall(&mut m, MAT_GLASS);
    m.session
        .arena
        .set_dummy_bound_box(m.frame, [[-0.25; 3], [0.25; 3]])
        .unwrap();
    let victim = spawn_scripted_entity(&mut m, b"wait 10000");
    let frame = FrameKey(m.world().state(victim).unwrap().frame.unwrap().identity());
    m.session
        .arena
        .set_frame_position(frame, [-7.5, 0.0, 0.0])
        .unwrap();
    let human = m.world_mut().human_mut(victim).unwrap();
    human
        .properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 500.0f32.to_bits());
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 500.0f32.to_bits());
    m.tick(false);
    assert!(m.world().detector_hit_parked(m.detector));
    let fx = &mut m.session.gameplay_tick.grenade_explosions;
    assert!(fx.throw_projectile(ThrowableKind::FragGrenade, [0.0; 3], [0.0, 0.0, 1.0], 0.0));
    let grenade = &mut fx.projectiles[0];
    grenade.at_rest = true;
    grenade.fuse_remaining_ms = 1;
    let before = m.session.game_inline.random_state();
    m.tick(false);
    assert!(!m.world().detector_hit_parked(m.detector));
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    assert!(m.session.actor_lists.active_actors().contains(&m.detector));
    assert_ne!(
        m.session.collision.level().unwrap().volumes[0].properties & COLLHF_DISABLED,
        0
    );
    // The human is halfway to the edge. The player was behind the glass
    // when the hit pass ran, even though the same event disabled it.
    assert_eq!(
        m.world()
            .human_property(victim, HUMAN_PROPERTY_ENERGY)
            .unwrap()
            .unwrap()
            .current,
        300.0
    );
    assert_eq!(m.world().human(victim).unwrap().runtime.killer, None);
    assert_eq!(energy(&m), 100.0);
    assert_eq!(m.session.game_inline.random_state(), before);
    assert_eq!(
        m.session.gameplay_tick.grenade_explosions.explosions.len(),
        1
    );
    m.tick(false);
    assert_eq!(m.fields().floats.as_deref().unwrap(), &[9.0]);
    assert_eq!(
        m.world()
            .human_property(victim, HUMAN_PROPERTY_ENERGY)
            .unwrap()
            .unwrap()
            .current,
        300.0
    );
    assert_eq!(energy(&m), 100.0);
    m.finish();
}

#[test]
fn molotov_timer_hits_player_and_entity_limbs_but_skips_the_sphere_boundary() {
    use crate::grenade_explosions::ThrowableKind;
    use crate::human_actor::{
        HUMAN_PROPERTY_ENERGY_HAND_L, HUMAN_PROPERTY_ENERGY_HAND_R, HUMAN_PROPERTY_ENERGY_LEG_L,
    };
    let mut m = TestMission::open("blast-fire", b"wait 10000");
    prepare(&mut m);
    let victim = spawn_scripted_entity(&mut m, b"wait 10000");
    let edge = spawn_scripted_entity(&mut m, b"wait 10000");
    let frame = FrameKey(m.world().state(edge).unwrap().frame.unwrap().identity());
    m.session
        .arena
        .set_frame_position(frame, [0.0, 2.5, 0.0])
        .unwrap();
    for actor in [m.player, victim] {
        let body = m.world_mut().human_mut(actor).unwrap();
        for property in HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R {
            body.properties
                .set_component_bits(property, 500.0f32.to_bits());
            body.current_properties
                .set_component_bits(property, 500.0f32.to_bits());
        }
    }
    m.tick(false);
    let fx = &mut m.session.gameplay_tick.grenade_explosions;
    assert!(fx.throw_projectile(ThrowableKind::Molotov, [0.0; 3], [0.0, 0.0, 1.0], 0.0));
    fx.projectiles[0].at_rest = true;
    fx.projectiles[0].bounces = 1;
    m.session.game_inline.seed_random(17);
    let mut expected = GameRandom::default();
    expected.seed(17);
    let period = 450 + rnd_mod(expected.source().next_raw().unwrap(), 100) as u32;
    m.tick(false);
    assert_eq!(m.session.game_inline.random_state(), expected.state());
    assert_eq!(energy(&m), 500.0);
    for _ in 0..(period / 16) {
        m.tick(false);
    }
    assert_eq!(energy(&m), 500.0);
    m.tick(false);
    let remaining = 5000 - ((period / 16) + 1) * 16;
    let damage = (remaining as f32 * 0.001) * 50.0;
    for actor in [m.player, victim] {
        let human = m.world().human(actor).unwrap();
        assert_eq!(human.runtime.killer, None);
        for (property, fraction) in [
            (HUMAN_PROPERTY_ENERGY, 1.0),
            (HUMAN_PROPERTY_ENERGY_HAND_L, 0.3),
            (HUMAN_PROPERTY_ENERGY_HAND_R, 0.3),
            (HUMAN_PROPERTY_ENERGY_LEG_L, 0.5),
            (HUMAN_PROPERTY_ENERGY_LEG_R, 0.5),
        ] {
            assert_eq!(
                human.current_properties.float_component(property),
                500.0 - damage * fraction
            );
        }
    }
    assert_eq!(
        m.world()
            .human_property(edge, HUMAN_PROPERTY_ENERGY)
            .unwrap()
            .unwrap()
            .current,
        100.0
    );
    assert_eq!(m.session.game_inline.random_state(), expected.state());
    m.finish();
}

#[test]
fn direct_actor_hit_wakes_a_parked_detector_after_change_act_state() {
    use crate::game_collision::DynamicCollisionGrid;
    for with_grid in [false, true] {
        let mut m = TestMission::open(
            "blast-hit-wait",
            b"commandblock 1\ndim_flt 1\ndetector_waitforhit\nlet flt[0] = 9\nwait 5000",
        );
        prepare(&mut m);
        m.session
            .arena
            .set_frame_position(m.player_frame, [20.0, 0.0, 0.0])
            .unwrap();
        if with_grid {
            m.session
                .collision
                .install_dynamic_grid_for_test(DynamicCollisionGrid {
                    min_x: -5.0,
                    min_z: -5.0,
                    cell_size_x: 5.0,
                    cell_size_z: 5.0,
                    width: 3,
                    height: 3,
                });
        }
        m.session
            .arena
            .set_dummy_bound_box(m.frame, [[-0.25; 3], [0.25; 3]])
            .unwrap();
        spawn_scripted_entity(&mut m, b"commandblock 0\nexplosion 4,25\nwait 5000");
        m.script_tick();
        m.check(2, &[0.0]);
        assert!(m.world().detector_hit_parked(m.detector));
        assert_eq!(
            m.session.collision.dynamic_entry_count(),
            usize::from(with_grid)
        );
        if with_grid {
            let s = &mut m.session;
            let mut foreign = crate::game_collision::GameCollision::default();
            let error = s
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .detector_explosion_hit(
                    &s.arena,
                    &mut foreign,
                    m.detector,
                    s.game_inline.act_state_changed_mut(),
                )
                .unwrap_err();
            assert!(error.contains("outside its registered grid"), "{error}");
            assert!(m.world().detector_hit_parked(m.detector));
            assert_eq!(m.session.collision.dynamic_entry_count(), 1);
        }
        m.script_tick();
        m.check(3, &[0.0]);
        assert_eq!(m.world().detector(m.detector).unwrap().collision_count(), 0);
        assert_eq!(m.session.collision.dynamic_entry_count(), 0);
        assert!(m.session.actor_lists.active_actors().contains(&m.detector));
        m.script_tick();
        m.check(4, &[9.0]);
        m.finish();
    }
}

#[test]
fn explosion_delivers_detector_hit_without_a_cell_but_projectile_commit_still_requires_it() {
    use crate::game_collision::DynamicCollisionKey;
    let mut m = TestMission::open(
        "blast-hit-event",
        b"commandblock 1\ndim_flt 1\ndetector_createdyncoll\ncommandblock 0\n\
          wait 30000\nevent detector_hit, 0\ncommandblock 1\nlet flt[0] = 45\n\
          detector_erasedyncoll\ncommandblock 0\nreturn",
    );
    prepare(&mut m);
    m.session
        .arena
        .set_dummy_bound_box(m.frame, [[-0.25; 3], [0.25; 3]])
        .unwrap();
    spawn_scripted_entity(&mut m, b"commandblock 0\nexplosion 4,25\nwait 5000");
    m.script_tick();
    m.check(4, &[0.0]);
    assert_eq!(m.session.collision.dynamic_entry_count(), 0);
    let key = DynamicCollisionKey::Actor {
        actor: m.detector,
        slot: 0,
    };
    let selected = m.world().detector_hit_target(key).unwrap();
    let s = &mut m.session;
    let error = s
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .detector_hit(
            &s.arena,
            &mut s.collision,
            selected,
            s.game_inline.act_state_changed_mut(),
        )
        .unwrap_err();
    assert!(error.contains("outside its registered grid"), "{error}");
    assert!(m.fields().gosub_stack.is_empty());
    m.script_tick();
    assert_eq!(m.fields().gosub_stack, [0xc004]);
    // The source is appended after the detector. The blast changes its
    // PC after that turn, then EVENT takes the next turn on its own.
    m.check(5, &[0.0]);
    m.script_tick();
    m.check(6, &[0.0]);
    m.script_tick();
    assert_eq!(m.fields().floats.as_deref().unwrap(), &[45.0]);
    assert_eq!(m.world().detector(m.detector).unwrap().collision_count(), 0);
    m.finish();
}

#[test]
fn static_cover_keeps_the_wait_for_hit_registration_until_an_exposed_blast() {
    let mut m = TestMission::open(
        "blast-hit-wall",
        b"commandblock 1\ndim_flt 1\ndetector_waitforhit\nlet flt[0] = 7\nwait 5000",
    );
    prepare(&mut m);
    install_wall(&mut m, 0);
    m.session
        .arena
        .set_frame_position(m.frame, [4.0, 0.0, 0.0])
        .unwrap();
    m.session
        .arena
        .set_dummy_bound_box(m.frame, [[-0.25; 3], [0.25; 3]])
        .unwrap();
    let source = spawn_scripted_entity(
        &mut m,
        b"commandblock 0\nexplosion 8,40\nexplosion 8,40\nwait 5000",
    );
    m.script_tick();
    assert!(m.world().detector_hit_parked(m.detector));
    m.script_tick();
    m.check(2, &[0.0]);
    assert!(m.world().detector_hit_parked(m.detector));
    assert_eq!(m.world().detector(m.detector).unwrap().collision_count(), 1);
    assert_eq!(energy(&m), 100.0);
    let source_frame = FrameKey(m.world().state(source).unwrap().frame.unwrap().identity());
    m.session
        .arena
        .set_frame_position(source_frame, [3.0, 0.0, 0.0])
        .unwrap();
    m.script_tick();
    m.check(3, &[0.0]);
    assert_eq!(energy(&m), 65.0);
    assert_eq!(m.world().detector(m.detector).unwrap().collision_count(), 0);
    m.script_tick();
    m.check(4, &[7.0]);
    m.finish();
}

#[test]
fn static_cover_blocks_the_root_but_a_visible_direct_visual_admits_the_hit() {
    let mut m = TestMission::open("blast-cover", b"explosion 8,40\nexplosion 8,40\nwait 5000");
    prepare(&mut m);
    install_wall(&mut m, 0);
    let dummy = m.session.arena.create_dummy_frame().unwrap();
    m.session
        .arena
        .link_frame(dummy, Some(m.player_frame), 0)
        .unwrap();
    m.session
        .arena
        .set_frame_position(dummy, [0.0, 3.0, 0.0])
        .unwrap();
    m.script_tick();
    assert_eq!(energy(&m), 100.0);
    // LinkTo prepends. The next visual after a clear one must not
    // refresh its cached world transform during the fallback search.
    let later = m.session.arena.create_visual_object().unwrap();
    m.session
        .arena
        .link_frame(later, Some(m.player_frame), 0)
        .unwrap();
    m.session
        .arena
        .set_frame_position(later, [23.0, 0.0, 0.0])
        .unwrap();
    let unread = m.session.arena.state(later).unwrap().world.elements;
    let visual = m.session.arena.create_visual_object().unwrap();
    m.session
        .arena
        .link_frame(visual, Some(m.player_frame), 0)
        .unwrap();
    m.session
        .arena
        .set_frame_position(visual, [0.0, 3.0, 0.0])
        .unwrap();
    m.script_tick();
    assert_eq!(energy(&m), 80.0);
    assert_eq!(m.session.arena.state(later).unwrap().world.elements, unread);
    assert_eq!(
        m.session.arena.frame_world_position(later).unwrap(),
        [27.0, 0.0, 0.0]
    );
    for frame in [visual, later, dummy] {
        m.session.arena.link_frame(frame, None, 0).unwrap();
        m.session.arena.release(frame).unwrap();
    }
    m.finish();
}

#[test]
fn malformed_later_visual_only_interrupts_when_the_search_reaches_it() {
    let mut m = TestMission::open(
        "blast-late-read",
        b"explosion 8,40\nexplosion 8,40\nwait 5000",
    );
    prepare(&mut m);
    install_wall(&mut m, 0);
    let bad = m.session.arena.create_visual_object().unwrap();
    let clear = m.session.arena.create_visual_object().unwrap();
    // LinkTo prepends. The first shot can stop at the clear visual.
    for (frame, pos) in [(bad, [f32::NAN, 0.0, 0.0]), (clear, [0.0, 3.0, 0.0])] {
        m.session
            .arena
            .link_frame(frame, Some(m.player_frame), 0)
            .unwrap();
        m.session.arena.set_frame_position(frame, pos).unwrap();
    }
    m.script_tick();
    assert_eq!(energy(&m), 80.0);
    m.session.arena.link_frame(clear, None, 0).unwrap();
    m.session.arena.release(clear).unwrap();

    // Without that visual the same invalid transform must surface.
    assert_eq!(step(&mut m).newly_isolated_actors, 1);
    let failed = &m.session.gameplay_tick.mission_scripts.frontiers[0];
    assert_eq!(failed.opcode, Some(49));
    assert!(
        failed.reason.contains("world position"),
        "{}",
        failed.reason
    );
    assert_eq!(energy(&m), 80.0);
    m.session.arena.set_frame_position(bad, [0.0; 3]).unwrap();
    m.session.arena.link_frame(bad, None, 0).unwrap();
    m.session.arena.release(bad).unwrap();
    m.finish();
}

#[test]
fn glass_volume_is_disabled_even_when_the_bound_dummy_is_not_a_pane() {
    use crate::game_housekeeping::{COLLHF_DISABLED, MAT_GLASS};
    let mut m = TestMission::open(
        "blast-glass",
        b"commandblock 1\nexplosion 8,40\nexplosion 8,40\ncommandblock 0",
    );
    prepare(&mut m);
    install_wall(&mut m, MAT_GLASS);
    m.session.arena.set_frame_on(m.frame, 1).unwrap();
    m.script_tick();
    assert_eq!(energy(&m), 80.0);
    assert_ne!(
        m.session.collision.level().unwrap().volumes[0].properties & COLLHF_DISABLED,
        0
    );
    assert!(m.session.arena.graph.frame_is_on(m.frame).unwrap());
    assert!(m.session.gameplay_tick.shattered_glass_frames.is_empty());
    assert_eq!(m.session.game_state().sound_counters().1, 0);
    m.finish();
}

#[test]
fn bad_first_pane_preserves_the_later_pane_broken_first_in_reverse_order() {
    use crate::game_housekeeping::{COLLHF_DISABLED, MAT_GLASS};
    let fixture = ScriptTestFixture::new("blast-late-glass");
    super::super::presentation_tests::write_sample_as(&fixture, "Sounds/lustr1.wav");
    let mut m = TestMission::open_in(fixture, b"explosion 8,40\nwait 5000", None);
    prepare(&mut m);
    install_wall_volumes(&mut m, MAT_GLASS, 2);
    let bad = m.session.arena.create_visual_object().unwrap();
    let good = m.session.arena.create_visual_object().unwrap();
    for (slot, pane, x) in [(0, bad, f32::NAN), (1, good, 2.0)] {
        m.session.arena.link_frame(pane, Some(m.frame), 0).unwrap();
        m.session
            .arena
            .set_frame_position(pane, [x, 0.0, 0.0])
            .unwrap();
        m.session.arena.set_frame_on(pane, 1).unwrap();
        m.session.collision.level_mut().unwrap().volumes[slot].frame = Some(pane);
    }
    assert_eq!(step(&mut m).newly_isolated_actors, 1);
    let failed = &m.session.gameplay_tick.mission_scripts.frontiers[0];
    assert_eq!(failed.opcode, Some(49));
    assert!(
        failed.reason.contains("world position"),
        "{}",
        failed.reason
    );
    let volumes = &m.session.collision.level().unwrap().volumes;
    assert_eq!(volumes[0].properties & COLLHF_DISABLED, 0);
    assert_ne!(volumes[1].properties & COLLHF_DISABLED, 0);
    assert!(m.session.arena.graph.frame_is_on(bad).unwrap());
    assert_eq!(m.session.gameplay_tick.shattered_glass_frames, [(good, 1)]);
    assert_eq!(m.session.game_state().sound_counters().1, 1);
    assert!(m
        .session
        .gameplay_tick
        .grenade_explosions
        .explosions
        .is_empty());
    m.session.arena.set_frame_position(bad, [0.0; 3]).unwrap();
    for pane in [good, bad] {
        m.session.arena.link_frame(pane, None, 0).unwrap();
        m.session.arena.release(pane).unwrap();
    }
    m.finish();
}

#[test]
fn glass_breaks_once_and_plays_the_pane_sample_at_its_world_position() {
    use crate::game_housekeeping::MAT_GLASS;
    use crate::runtime_audio::PlaybackQuery;
    let fixture = ScriptTestFixture::new("blast-pane");
    super::super::presentation_tests::write_sample_as(&fixture, "Sounds/lustr1.wav");
    let mut m = TestMission::open_in(
        fixture,
        b"commandblock 1\nexplosion 8,40\nexplosion 8,40\ncommandblock 0",
        None,
    );
    prepare(&mut m);
    install_wall(&mut m, MAT_GLASS);
    let pane = m.session.arena.create_visual_object().unwrap();
    let pos = [2.0, 0.0, 0.0];
    m.session.arena.link_frame(pane, Some(m.frame), 0).unwrap();
    m.session.arena.set_frame_position(pane, pos).unwrap();
    m.session.arena.set_frame_on(pane, 1).unwrap();
    m.session.collision.level_mut().unwrap().volumes[0].frame = Some(pane);
    m.script_tick();
    assert_eq!(energy(&m), 80.0);
    assert!(!m.session.arena.graph.frame_is_on(pane).unwrap());
    assert_eq!(m.session.gameplay_tick.shattered_glass_frames, [(pane, 1)]);
    assert!(!m.session.gameplay_tick.glass_shards.is_empty());
    assert!(!m.session.gameplay_tick.pending_glass_shatter_sfx);
    assert_eq!(m.session.game_state().sound_counters().1, 1);
    let audio = &m.session.audio;
    let sounds = m
        .session
        .arena
        .host_sound_backend()
        .unwrap()
        .sounds()
        .unwrap();
    let sample = sounds
        .into_iter()
        .find(|&sound| {
            let id = m.session.arena.sound(sound).unwrap().audio_id();
            audio.sound_is_playing(id, PlaybackQuery::Logical).unwrap()
        })
        .unwrap();
    let id = m.session.arena.sound(sample).unwrap().audio_id();
    assert_eq!(audio.sound_range(id).unwrap(), [1.0, 25.0, 0.4, 0.3]);
    assert_eq!(audio.sound_volume(id).unwrap(), 1.0);
    assert_eq!(audio.sound(sample.frame().0).unwrap().position, pos);
    m.session.arena.link_frame(pane, None, 0).unwrap();
    m.session.arena.release(pane).unwrap();
    m.finish();
}

#[test]
fn same_pass_uses_world_positions_and_reads_each_new_energy_before_the_next_command() {
    let mut m = TestMission::open(
        "blast-repeat",
        b"commandblock 1\ndim_act 1\ndim_flt 2\ngetactiveplayer 0\n\
          dim_frm 1\nfindframe 0,\"device\"\nexplosion 10,50\nhuman_getproperty 0,0,Energy\n\
          explosion 10,50\nhuman_getproperty 0,1,Energy\nemitparticle 0,42,3\ncommandblock 0\nwait 5000",
    );
    prepare(&mut m);
    let origin = [12.0, 3.0, -6.0];
    m.session.arena.set_frame_position(m.frame, origin).unwrap();
    m.session
        .arena
        .set_frame_position(m.player_frame, [12.0, 8.0, -6.0])
        .unwrap();
    m.session
        .actor_lists
        .active_actors
        .retain(|&id| id != m.player);
    m.session.actor_lists.inactive_actors.push(m.player);
    let report = step(&mut m);
    assert_eq!(
        report.total_isolated_actors, 0,
        "{:?}",
        m.session.gameplay_tick.mission_scripts.frontiers
    );
    assert_eq!(report.detector_programs_ticked, 1);
    assert_eq!(
        report.budget_remaining,
        PER_TICK_SCRIPT_DISPATCH_BUDGET - 12
    );
    m.check(12, &[75.0, 50.0]);
    assert_eq!(energy(&m), 50.0);
    assert_eq!(m.session.gameplay_tick.combat.player_health, 50);
    let scripts = &m.session.gameplay_tick.mission_scripts;
    assert_eq!(scripts.tick_count, 1);
    assert_eq!(
        scripts.emitted_particles,
        [(42, Some(m.session.arena.lookup_reference(m.frame)), 3)]
    );
    let fx = &m.session.gameplay_tick.grenade_explosions;
    assert_eq!(fx.explosions.len(), 2);
    assert!(fx.smoke_trails.is_empty());
    assert!(fx.explosions.iter().all(|e| e.pos == origin
        && e.radius_m == 10.0
        && e.power == 50.0
        && e.flash_radius_m == 12.0
        && e.flash_remaining_ms == 100));
    m.script_tick();
    assert_eq!(energy(&m), 50.0);
    assert_eq!(
        m.session.gameplay_tick.grenade_explosions.explosions.len(),
        2
    );
    m.finish();
}

#[test]
fn mission_car_and_active_traffic_car_each_take_one_hit_at_their_own_position() {
    use crate::game_mission_core::{ACTOR_CAR, ACTOR_TRAFFIC_CAR};
    use crate::traffic_car_actor::TrafficCarElement;
    let mut m = TestMission::open("blast-cars", b"explosion 4,40\nwait 5000");
    prepare(&mut m);
    m.session
        .arena
        .set_frame_position(m.player_frame, [20.0, 0.0, 0.0])
        .unwrap();
    let mut spawn = |kind, x| {
        let (actor, frame) = spawn_dummy_actor(
            &mut m.session,
            m.scene,
            kind,
            [x, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        m.session.arena.set_frame_on(frame, 1).unwrap();
        (actor, frame)
    };
    let (mission, parked) = spawn(ACTOR_CAR, 1.0);
    let (controller, _) = spawn(ACTOR_TRAFFIC_CAR, 100.0);
    let (car, moving) = spawn(ACTOR_CAR, 2.0);
    let (unused, dormant) = spawn(ACTOR_CAR, 0.5);
    m.session.actor_lists.inactive_actors.push(mission);
    m.session.actor_lists.active_actors.push(controller);
    for (actor, frame, active) in [(car, moving, true), (unused, dormant, false)] {
        m.session
            .traffic_car_statics
            .v_elems_external
            .push(TrafficCarElement {
                active,
                frame: Some(frame),
                car: Some(actor),
                ..Default::default()
            });
    }
    for _ in 0..2 {
        m.script_tick();
        let gameplay = &m.session.gameplay_tick;
        assert_eq!(gameplay.vehicle_health(parked), 70.0);
        assert_eq!(gameplay.vehicle_health(moving), 80.0);
        assert_eq!(gameplay.vehicle_health(dormant), 100.0);
        assert_eq!(gameplay.grenade_explosions.explosions.len(), 1);
    }
    // Both synthetic pool entries borrow ordinary scene actors.
    m.session.traffic_car_statics.v_elems_external.clear();
    m.finish();
}

fn install_smoke_slot(m: &mut TestMission, index: usize) {
    use crate::game_track_resources::{SmokeTrailSlot, TrackFrameHandle};
    let frame = m.session.arena.create_visual_object().unwrap();
    m.session.arena.set_frame_on(frame, 0).unwrap();
    m.session.track_resources.smoke_trails[index] = Some(SmokeTrailSlot::init_and_game_init(
        TrackFrameHandle(frame.0),
    ));
}

fn release_smoke_slots(m: &mut TestMission) {
    for slot in &mut m.session.track_resources.smoke_trails {
        if let Some(trail) = slot.take() {
            m.session.arena.release(FrameKey(trail.frame.0)).unwrap();
        }
    }
}

#[test]
fn missing_and_busy_smoke_slots_do_not_consume_velocity_samples_or_skip_a_slot() {
    use crate::game_track_resources::MAX_SMOKE_TRAILS;
    let mut m = TestMission::open(
        "blast-smoke-slots",
        b"explosion 4,25\nexplosion 4,25\nexplosion 4,25\nexplosion 4,25\nwait 5000",
    );
    prepare(&mut m);
    m.session.mission_options.set_game_effects(OPTION_HIGH);
    m.session
        .arena
        .set_frame_position(m.player_frame, [20.0, 0.0, 0.0])
        .unwrap();
    m.session.game_inline.seed_random(17);
    let mut expected = GameRandom::default();
    expected.seed(17);
    let mut source = expected.source();
    let last = MAX_SMOKE_TRAILS - 1;
    m.session.track_resources.num_smoke_trails = last as i32;
    for (pass, admitted) in [0, 1, 0, 1].into_iter().enumerate() {
        match pass {
            1 => install_smoke_slot(&mut m, last),
            2 => m.session.track_resources.num_smoke_trails = last as i32,
            3 => {
                let events = m
                    .session
                    .gameplay_tick
                    .grenade_explosions
                    .tick(2000, |_, _| 0.0);
                assert!(events.is_empty());
                assert!(m
                    .session
                    .gameplay_tick
                    .grenade_explosions
                    .smoke_trails
                    .is_empty());
            }
            _ => {}
        }
        // One draw for the count, four only on launch, three for the track.
        for _ in 0..(4 + 4 * admitted) {
            source.next_raw().unwrap();
        }
        m.script_tick();
        assert_eq!(m.session.game_inline.random_state(), expected.state());
        assert_eq!(
            m.session.track_resources.num_smoke_trails,
            if admitted == 1 { 0 } else { last as i32 }
        );
        assert_eq!(
            m.session
                .gameplay_tick
                .grenade_explosions
                .smoke_trails
                .len(),
            usize::from(pass > 0)
        );
    }
    release_smoke_slots(&mut m);
    m.finish();
}

#[test]
fn unblocked_single_step_stops_after_the_explosion_and_preserves_the_shared_random_stream() {
    let mut m = TestMission::open(
        "blast-single",
        b"explosion 10,200\nexplosion 10,400\nwait 5000",
    );
    prepare(&mut m);
    m.session.mission_options.set_game_effects(OPTION_HIGH);
    for index in 0..crate::game_track_resources::MAX_SMOKE_TRAILS {
        install_smoke_slot(&mut m, index);
    }
    m.session
        .arena
        .set_frame_position(m.player_frame, [10.0, 0.0, 0.0])
        .unwrap();
    m.session.game_inline.seed_random(13);
    let mut expected = GameRandom::default();
    expected.seed(13);
    let mut source = expected.source();
    let mut total = 0;
    for pc in 1..=2 {
        let count = rnd_mod(source.next_raw().unwrap(), 6) as usize + 8;
        for _ in 0..(4 * count + 3) {
            source.next_raw().unwrap();
        }
        total += count;
        let report = step(&mut m);
        assert_eq!(
            report.total_isolated_actors, 0,
            "{:?}",
            m.session.gameplay_tick.mission_scripts.frontiers
        );
        assert_eq!(report.detector_programs_ticked, 1);
        assert_eq!(report.budget_remaining, PER_TICK_SCRIPT_DISPATCH_BUDGET - 1);
        assert_eq!(m.fields().program_counter(), pc);
        assert_eq!(energy(&m), 100.0);
        let fx = &m.session.gameplay_tick.grenade_explosions;
        assert_eq!(fx.explosions.len(), pc as usize);
        assert_eq!(fx.smoke_trails.len(), total);
        assert_eq!(m.session.track_resources.num_smoke_trails, total as i32);
        assert_eq!(m.session.game_inline.random_state(), expected.state());
    }
    release_smoke_slots(&mut m);
    m.finish();
}

#[test]
fn exhausted_tick_does_not_grant_an_extra_instruction_on_return() {
    let mut m = TestMission::open(
        "blast-budget",
        b"commandblock 1\nexplosion 2,10\nexplosion 2,10\ncommandblock 0",
    );
    prepare(&mut m);
    let mut scripts = MissionScriptTickState::new();
    let mut report = MissionScriptTickReport {
        budget_remaining: 2,
        ..Default::default()
    };
    Pc24PrecisionState::run_owner(
        &mut m.session,
        |s| &mut s.precision,
        |session| {
            bootstrap_actor_programs(session, &mut scripts, &mut report, true).unwrap();
            dispatch_actor_programs(
                session,
                &mut scripts,
                &mut report,
                &mut LiveMissionScriptDiagnostic::default(),
                ScriptPass::Tick(ScriptFrame {
                    dt_ms: 7,
                    player: None,
                }),
            )
            .unwrap();
        },
    );
    assert_eq!(report.budget_remaining, 0);
    assert_eq!(report.newly_isolated_actors, 1);
    assert_eq!(scripts.frontiers[0].program_counter, 2);
    assert_eq!(scripts.frontiers[0].opcode, Some(49));
    assert!(scripts.frontiers[0].reason.contains("BudgetExhausted"));
    assert_eq!(energy(&m), 90.0);
    assert_eq!(
        m.session.gameplay_tick.grenade_explosions.explosions.len(),
        1
    );
    m.session.gameplay_tick.mission_scripts = scripts;
    m.finish();
}

#[test]
fn interrupted_caller_keeps_its_pc_and_prefix_and_the_sibling_runs_once() {
    let mut m = TestMission::open_with_second(
        "blast-interrupted",
        b"commandblock 1\ndim_flt 1\nlet flt[0] = 4\ncommandblock 0\nexplosion 10,200\nlet flt[0] = 9",
        Some([20.0, 0.0, 0.0]),
    );
    prepare(&mut m);
    m.script_tick();
    let actor = m.detector;
    let saved = m.world_mut().state_mut_inner(actor).unwrap().frame.take();
    let report = step(&mut m);
    m.world_mut().state_mut_inner(actor).unwrap().frame = saved;
    assert_eq!(report.newly_isolated_actors, 1);
    let scripts = &m.session.gameplay_tick.mission_scripts;
    assert_eq!(scripts.waiting_for_use.len(), 1);
    assert_eq!(scripts.frontiers[0].actor, actor);
    assert_eq!(scripts.frontiers[0].program_counter, 4);
    assert_eq!(scripts.frontiers[0].opcode, Some(49));
    assert!(scripts.frontiers[0].reason.contains("source frame"));
    assert_eq!(step(&mut m).newly_isolated_actors, 0);
    m.check(4, &[4.0]);
    assert_eq!(energy(&m), 100.0);
    assert!(m
        .session
        .gameplay_tick
        .grenade_explosions
        .explosions
        .is_empty());
    m.finish();
}
