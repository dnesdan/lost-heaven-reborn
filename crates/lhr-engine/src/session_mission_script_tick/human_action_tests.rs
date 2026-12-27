use super::*;
use crate::human_actor::{ANIM_BREATH01A, HUMAN_ACTION_STAND};
use crate::using_object::{UsingObjectEntry, UsingObjectId, UsingObjectMatrix};

#[test]
fn look_skips_missing_registers_and_frameless_targets_but_rejects_stale_frames() {
    let mut a = Actors::open(
        "npc-look-missing",
        "enemy_look -1\nentity_look 3\nenemy_look 2\ncommandblock 0\n\
         commandblock 1\nentity_look 0\nsetnoanimhit 1,1\ncommandblock 0\n\
         commandblock 1\nenemy_look 0\nsetnoanimhit 1,0\ncommandblock 0",
    );
    let (agent, leader) = (a.agent, a.leader);
    let marker = [4.0, 3.0, 2.0];
    let entity = a.world_mut().entity_mut(agent).unwrap();
    entity.game_init_state_mut().look_pos = marker;
    let mut process = entity.process_state();
    process.process_flags = crate::ai_entity_core::ESCRIPTF_ANIM;
    entity.store_process_state(&process);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 8);
    assert_eq!(a.entity().script_flags(), process.process_flags);
    assert_eq!(a.entity().game_init_state().look_pos, marker);
    let frame = a
        .world_mut()
        .actor_frame_mut(leader)
        .unwrap()
        .take()
        .unwrap();
    a.advance(1);
    assert!(a.human().no_anim_hit());
    assert_eq!(a.entity().script_flags(), process.process_flags);
    assert_eq!(a.entity().game_init_state().look_pos, marker);
    *a.world_mut().actor_frame_mut(leader).unwrap() =
        Some(FrameReferenceId::from_existing(frame.identity()));
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].opcode, Some(0x1005));
    assert!(a.state.frontiers[0]
        .reason
        .contains("stale script action frame"));
    assert!(a.human().no_anim_hit());
    *a.world_mut().actor_frame_mut(leader).unwrap() = Some(frame);
    a.finish();
}

#[test]
fn human_commands_skip_a_live_car_and_continue_in_the_same_block() {
    let mut a = Actors::open(
        "npc-human-on-car",
        "findactor 2,\"sedan\"\nsetnoanimhit 2,1\nhuman_createab 2\nhuman_eraseab 2\n\
         human_reset 2\nsetnoanimhit 1,1\ncommandblock 0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [2.0, 0.0, 0.0]);
    let before = a.session.using_object.objects().to_vec();
    a.advance(1);
    assert_eq!(
        a.fields().actors.as_ref().unwrap()[2].reference(),
        Ok(Some(&car))
    );
    assert!(a.human().no_anim_hit());
    assert_eq!(a.session.using_object.objects(), before);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn human_reset_checks_live_headroom_and_only_rearms_breath_for_a_living_human() {
    use crate::human_actor::{HumanPersonAnimRequest, HUMAN_POSEF_NULL_ROTATE};
    use crate::mission_load_session::collision_response::ceiling_at;
    let mut a = Actors::open(
        "npc-reset-headroom",
        "human_reset -1\nhuman_reset 2\nhuman_reset 3\nhuman_reset 1\nhuman_reset 0\ncommandblock 0\n\
         commandblock 1\nhuman_reset 1\ncommandblock 0",
    );
    let (agent, leader) = (a.agent, a.leader);
    a.place(agent, [1.0, 0.0, 0.0]);
    a.session.collision = ceiling_at(1.7);
    let target_frame = a.world().state(leader).unwrap().frame_id();
    for id in [agent, leader] {
        let human = a.world_mut().human_mut(id).unwrap();
        human.apply_do_aimed(true);
        human.set_fire_held(true);
        human.set_look_frame(target_frame);
        human.runtime.pose_neck_dir = [1.0, 0.0, 0.0];
    }
    a.world_mut().human_mut(agent).unwrap().set_crouching(true);
    a.world_mut().human_mut(leader).unwrap().set_alive(false);
    let dead_anim = a.world().human(leader).unwrap().next_anim_id();
    a.advance(1);
    for id in [agent, leader] {
        let human = a.world().human(id).unwrap();
        assert!(!human.aimed() && !human.fire_held());
        assert_eq!(human.look_frame(), None);
        assert_eq!(human.runtime.pose_neck_dir, [0.0, 0.0, 1.0]);
        assert_ne!(human.runtime.pose_flags & HUMAN_POSEF_NULL_ROTATE, 0);
    }
    assert!(a.human().crouching());
    assert_eq!(a.human().next_anim_id(), ANIM_BREATH01A);
    assert_eq!(
        a.human().person_anim_request(),
        Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false
        })
    );
    let dead = a.world().human(leader).unwrap();
    assert_eq!(dead.next_anim_id(), dead_anim);
    assert!(dead.person_anim_request().is_none());
    assert!(a.session.collision.next_coll_owners().is_empty());
    a.session.collision.delete_colls_level().unwrap();
    a.session.collision = ceiling_at(2.5);
    a.advance(1);
    assert!(!a.human().crouching());
    assert!(a.session.collision.next_coll_owners().is_empty());
    a.session.collision.delete_colls_level().unwrap();
    a.finish();
}

#[test]
fn human_reset_restores_the_live_player_mesh_before_an_unavailable_attachment() {
    let mut a = Actors::open_with_setup(
        "npc-reset-player",
        "getactiveplayer 2\nhuman_reset 2\ncommandblock 0\n\
         commandblock 1\nhuman_reset 2\nsetnoanimhit 1,1\ncommandblock 0",
        |fixture| fixture.write("Models/cover.4ds", &scene_actors::cover_mesh()),
    );
    let (player, mesh) = scene_actors::add_player_with_mesh(&mut a.session, a.scene);
    make_live(a.world_mut(), player);
    let object = a
        .session
        .arena
        .frame_object_resources(mesh)
        .unwrap()
        .unwrap();
    let alpha = |a: &Actors| {
        a.session
            .arena
            .loaded_visual_resources()
            .unwrap()
            .objects()
            .object_transparency_of(object)
            .unwrap()
    };
    let fade = |a: &mut Actors| {
        a.world_mut()
            .player_mut(player)
            .unwrap()
            .set_fade_alpha(0.25);
        a.session
            .arena
            .loaded_visual_resources_mut()
            .unwrap()
            .set_object_transparency(object, 0.25)
            .unwrap();
        assert_eq!(alpha(a), 0.25);
    };
    a.world_mut().player_mut(player).unwrap().runtime.alpha_base = Some(mesh);
    fade(&mut a);
    a.advance(1);
    assert_eq!(alpha(&a), 1.0);
    assert_eq!(a.world().player(player).unwrap().fade_alpha(), 1.0);
    fade(&mut a);
    let no_mesh = a.frame(a.leader);
    assert!(a
        .world_mut()
        .player_mut(player)
        .unwrap()
        .add_alpha_object(no_mesh));
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].opcode, Some(221));
    assert!(a.state.frontiers[0]
        .reason
        .contains("alpha object unavailable"));
    assert_eq!(alpha(&a), 1.0);
    assert!(!a.human().no_anim_hit());
    let player = a.world_mut().player_mut(player).unwrap();
    assert!(player.del_alpha_object(no_mesh));
    player.runtime.alpha_base = None;
    a.finish();
}

#[test]
fn naserse_records_provocation_and_refreshes_only_the_latest_smell_contact() {
    use crate::ai_logs_fight_police::{ENTITY_FACTION_POLICE, LOGREL_ENEMY};
    use crate::human_actor::blob_log_push;
    let mut a = Actors::open(
        "npc-naserse",
        "entity_naserse -1\nentity_naserse 2\nentity_naserse 1\nenemy_naserse 0\ncommandblock 0\n\
         commandblock 1\nentity_naserse 0,-12.5\ncommandblock 0",
    );
    let (agent, leader) = (a.agent, a.leader);
    let init = a
        .world_mut()
        .entity_mut(agent)
        .unwrap()
        .game_init_state_mut();
    init.faction = ENTITY_FACTION_POLICE;
    init.logs.init(Some(agent));
    init.sensors.init(Some(agent));
    let push_blob = |a: &mut Actors, x, now| {
        let log = &mut a.world_mut().human_mut(leader).unwrap().runtime.blob_log;
        assert!(blob_log_push(
            log,
            leader.identity(),
            [x, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            now,
            false,
            false,
            0
        ));
    };
    push_blob(&mut a, 1.0, 100);
    push_blob(&mut a, 2.0, 600);
    // Actors::advance advances the game clock by 50 ms before dispatch.
    a.session.game_inline.set_game_time(650);
    a.advance(1);
    let init = a.entity().game_init_state();
    assert_eq!(init.logs.logs.len(), 1);
    let log = init.logs.logs[0];
    assert_eq!(log.character, Some(leader));
    assert_eq!(log.relation, LOGREL_ENEMY);
    assert_eq!(log.provocation, 50.0);
    assert_eq!(
        (log.tick_time, log.contact_time, log.event_time),
        (700, 700, 700)
    );
    assert_eq!(log.contact_end, 30_700);
    assert_eq!(log.encounters, 1);
    let nose = &init.sensors;
    assert_eq!(nose.smell[0].actor, Some(leader));
    assert_eq!(nose.smell[0].blob.as_ref().unwrap().pos, [2.0, 1.0, 0.0]);
    assert_eq!(nose.smell_min_i as usize, nose.smell.len() - 1);
    assert_eq!(nose.smell_max, 1.0);
    let slot = &mut a
        .world_mut()
        .entity_mut(agent)
        .unwrap()
        .game_init_state_mut()
        .sensors
        .smell[0];
    slot.level = 0.5;
    slot.level_change = 0.25;
    push_blob(&mut a, 4.0, 1200);
    a.session.game_inline.set_game_time(-55);
    a.advance(1);
    let init = a.entity().game_init_state();
    assert_eq!(init.logs.logs.len(), 1);
    let log = init.logs.logs[0];
    assert_eq!(log.provocation, 37.5);
    assert_eq!(log.event_time, (-5i32) as u32);
    assert_eq!(
        (log.contact_time, log.contact_end, log.encounters),
        (700, 29_995, 1)
    );
    let slot = &init.sensors.smell[0];
    assert_eq!(slot.first_time, 700);
    assert_eq!(slot.time, (-5i32) as u32);
    assert_eq!(slot.level, 0.5);
    assert_eq!(slot.level_change, 0.3125);
    assert_eq!(slot.blob.as_ref().unwrap().time, 1200);
    assert_eq!(
        init.sensors
            .smell
            .iter()
            .filter(|s| s.blob.is_some())
            .count(),
        1
    );
    assert_eq!(a.energy(leader), 100.0);
    a.world_mut()
        .entity_mut(agent)
        .unwrap()
        .game_init_state_mut()
        .sensors
        .destroy();
    a.finish();
}

#[test]
fn naserse_preserves_player_friendship_and_does_not_invent_a_blob() {
    use crate::ai_logs_fight_police::{ENTITY_FACTION_FRIEND, LOGREL_FRIEND};
    let mut a = Actors::open(
        "npc-naserse-player",
        "getactiveplayer 2\nentity_naserse 2,10\ncommandblock 0",
    );
    let player = scene_actors::add_player(&mut a.session, a.scene, [2.0, 0.0, 0.0]);
    let agent = a.agent;
    a.world_mut()
        .entity_mut(agent)
        .unwrap()
        .game_init_state_mut()
        .faction = ENTITY_FACTION_FRIEND;
    a.advance(1);
    let init = a.entity().game_init_state();
    assert_eq!(init.logs.logs.len(), 1);
    assert_eq!(init.logs.logs[0].character, Some(player));
    assert_eq!(init.logs.logs[0].relation, LOGREL_FRIEND);
    assert_eq!(init.logs.logs[0].provocation, 10.0);
    assert!(!init.sensors.has_live_blobs());
    a.finish();
}

#[test]
fn createab_rereads_self_events_and_replaces_the_embedded_registration() {
    let mut a = Actors::open(
        "npc-createab",
        "human_createab 1\nhuman_createab 0\ncommandblock 0\n\
         commandblock 1\nhuman_createab 1\ncommandblock 0\n\
         commandblock 1\nhuman_eraseab 1\nhuman_eraseab 0\ncommandblock 0\n\
         event use_AB, 123\nevent use_AB, -45\nend",
    );
    a.advance(1);
    let agent = a.agent;
    let id = UsingObjectId::Entity(agent);
    let frame = a.world().state(agent).unwrap().frame_id().unwrap();
    assert!(a.human().runtime.ab_created);
    assert!(a.world().human(a.leader).unwrap().runtime.ab_created);
    assert_eq!(a.session.using_object.objects().len(), 1);
    let button = a.entity().game_init_state().using_object.unwrap();
    assert_eq!(button.item.ammo_loaded, -45);
    assert_eq!(button.item.using_object, Some(id));
    assert_eq!(button.actor, Some(agent));
    assert_eq!(button.matrix, Some(UsingObjectMatrix::FrameWorld(frame)));
    let other = UsingObjectEntry {
        object: UsingObjectId::Entity(a.leader),
        frame: None,
        flags: 0,
    };
    a.session.using_object.add_object(other);
    let slot = a
        .world_mut()
        .entity_mut(agent)
        .unwrap()
        .game_init_state_mut()
        .using_object
        .as_mut()
        .unwrap();
    slot.item.ammo_loaded = 92;
    slot.item.ammo_spare = 37;
    slot.scripted = true;
    a.advance(1);
    let list = a.session.using_object.objects();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0], other);
    assert_eq!(list[1].object, id);
    assert_eq!(list[1].frame, Some(frame));
    let refreshed = a.entity().game_init_state().using_object.unwrap();
    assert_eq!(refreshed.item.ammo_loaded, -45);
    assert_eq!(refreshed.item.ammo_spare, 37);
    assert!(refreshed.scripted);
    a.advance(1);
    assert!(a.session.using_object.objects().is_empty());
    assert!(!a.human().runtime.ab_created);
    assert!(!a.world().human(a.leader).unwrap().runtime.ab_created);
    assert_eq!(a.entity().game_init_state().using_object, Some(refreshed));
    a.finish();
}

#[test]
fn createab_removes_the_previous_entry_before_a_stale_frame_error() {
    let mut a = Actors::open(
        "npc-createab-stale",
        "human_createab 1\ncommandblock 0\nhuman_createab 1\nevent use_AB, 3\nend",
    );
    a.advance(1);
    let agent = a.agent;
    let live = a.world().state(agent).unwrap().frame_id().unwrap();
    assert_eq!(a.session.using_object.objects().len(), 1);
    *a.world_mut().actor_frame_mut(agent).unwrap() =
        Some(FrameReferenceId::from_existing(live.identity()));
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].opcode, Some(134));
    assert!(a.state.frontiers[0]
        .reason
        .contains("stale script action frame"));
    assert!(a.session.using_object.objects().is_empty());
    assert!(a.human().runtime.ab_created);
    *a.world_mut().actor_frame_mut(agent).unwrap() = Some(live);
    a.finish();
}

#[test]
fn stopanim_aliases_settle_the_human_and_clear_only_the_animation_bit() {
    for stop in ["enemy_stopanim", "entity_stopanim"] {
        let mut a = Actors::open_with_setup(
            "npc-stopanim",
            &format!(
                "dim_flt 1\nentity_playanim \"wave.I3D\", 0, SIMPLE\ncommandblock 0\n\
                 commandblock 1\n{stop}\ncommandblock 0"
            ),
            |fixture| fixture.write("Anims/wave.5ds",
                &crate::mission_load_session::game_tick::tests::synthetic_5ds(b"base")),
        );
        let (agent, model) = presentation_tests::attach_entity(&mut a.session, a.scene);
        assert_eq!(a.agent, agent);
        make_live(a.world_mut(), agent);
        a.advance(1);
        assert_eq!(a.entity().script_flags(), 0x12);
        assert_eq!(a.fields().floats.as_deref().unwrap(), [400.0]);
        assert!(a.session.script_controls_animation(model.root()));
        let human = a.world_mut().human_mut(agent).unwrap();
        human.set_dir([0.0, 0.0, 1.0]);
        assert!(human.apply_go_front(true, false));
        assert_ne!(human.velocity(), [0.0; 3]);
        a.advance(1);
        assert_eq!(a.entity().script_flags(), 0x10);
        assert_eq!(a.entity().ai_flags(), 0x41);
        assert!(!a.session.script_controls_animation(model.root()));
        assert_eq!(a.human().action_state(), HUMAN_ACTION_STAND);
        assert_eq!(a.human().velocity(), [0.0; 3]);
        assert_eq!(a.human().anim_id(), 0);
        assert_eq!(a.human().next_anim_id(), ANIM_BREATH01A);
        assert!(a.human().person_anim_request().is_none());
        a.finish();
    }
}

#[test]
fn global_and_actor_commands_share_the_humans_and_the_target_event_table() {
    let fixture = ScriptTestFixture::new("npc-global-actions");
    let mut body = chunk(
        0xae50,
        &program_record(
            b"GameInitStart",
            b"commandblock 1\ndim_act 3\nfindactor 0,\"keeper\"\ngetactiveplayer 1\n\
              setnoanimhit -1,1\nsetnoanimhit 2,1\nsetnoanimhit 0,256\nsetnoanimhit 1,-1\n\
              human_createab 0\nhuman_createab 1\nhuman_createab 2\nhuman_reset 0\nhuman_reset 1\ncommandblock 0",
        ),
    );
    body.extend(entity_actor_chunks(
        b"keeper",
        b"keeper_program",
        b"commandblock 1\ndim_act 2\nfindactor 0,\"keeper\"\ngetactiveplayer 1\ncommandblock 0\n\
          commandblock 1\nsetnoanimhit 0,0\nsetnoanimhit 1,0\nhuman_eraseab 0\ncommandblock 0\n\
          event use_AB, 713\nend",
    ));
    fixture.write_mission(
        "npc_test",
        &four_ds(&[dummy_frame(b"yard")]),
        &scene2(&body),
    );
    let (mut session, scene) = open_test_mission(&fixture, "npc_test");
    let player = scene_actors::add_player(&mut session, scene, [0.0; 3]);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    let keeper = world
        .owned_actor_references()
        .find(|&a| world.entity(a).is_ok())
        .unwrap();
    make_live(world, keeper);
    make_live(world, player);
    world.human_mut(keeper).unwrap().set_fire_held(true);
    world.human_mut(player).unwrap().apply_do_aimed(true);
    world.player_mut(player).unwrap().set_fade_alpha(0.25);
    let mut scripts = MissionScriptTickState::new();
    // ActorsGameInit normally compiles the target before GameInitStart.
    // Reproduce that ordering without executing the keeper's first tick.
    let mut init = MissionScriptTickReport::default();
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| bootstrap_actor_programs(s, &mut scripts, &mut init, true),
    )
    .unwrap();
    assert_eq!(
        init.entity_programs_initialized, 1,
        "{:?}",
        scripts.frontiers
    );
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert!(report.global_init_ran, "{:?}", scripts.global_init_frontier);
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    assert!(world.human(keeper).unwrap().no_anim_hit());
    assert!(world.human(player).unwrap().no_anim_hit());
    assert!(!world.human(keeper).unwrap().fire_held());
    assert!(!world.human(player).unwrap().aimed());
    assert_eq!(world.player(player).unwrap().fade_alpha(), 1.0);
    assert!(!world.human(player).unwrap().runtime.ab_created);
    assert!(world.human(keeper).unwrap().runtime.ab_created);
    assert_eq!(session.using_object.objects().len(), 1);
    assert_eq!(
        world
            .entity(keeper)
            .unwrap()
            .game_init_state()
            .using_object
            .unwrap()
            .item
            .ammo_loaded,
        713
    );
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    assert!(!world.human(keeper).unwrap().no_anim_hit());
    assert!(!world.human(player).unwrap().no_anim_hit());
    assert!(!world.human(keeper).unwrap().runtime.ab_created);
    assert!(session.using_object.objects().is_empty());
    release_mission_script_tick_state(&mut session, &mut scripts);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}
