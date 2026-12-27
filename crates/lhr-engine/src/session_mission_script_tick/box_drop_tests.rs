//! Synthetic picks and drops run against the session's actual object owners.
use super::*;
use crate::human_actor::{HumanCarriedFrame, HUMAN_PROPERTY_ENERGY};

const NO_DESTINATION: &[u8] =
    b"commandblock 1\nfuckingbox_add 7,\"parcel\"\nfuckingbox_recompile\ncommandblock 0\nwait 3000";

fn interact() -> GameplayInputState {
    GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    }
}

fn prepare_carrier(session: &mut MissionLoadSession, player: ActorReferenceId) {
    let actors = &mut session.loader.as_mut().unwrap().content.actors.world;
    actors
        .state_mut_inner(player)
        .unwrap()
        .set_dir([1.0, 0.0, 0.0]);
    let human = actors.human_mut(player).unwrap();
    human
        .properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 100f32.to_bits());
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 100f32.to_bits());
}

fn dropped_actor(session: &MissionLoadSession, parcel: FrameKey) -> ActorReferenceId {
    let slot = get_frame_actor(&session.arena, parcel).unwrap().unwrap();
    let actor = session.arena.actor_data_record(slot).unwrap().unwrap();
    assert_eq!(
        world(session).actor_type_word(actor).unwrap(),
        crate::game_mission_core::ACTOR_DROP_IN_WEAPON
    );
    let body = world(session).public_physics(actor).unwrap();
    assert_eq!(body.thing_type, PHTHING_BOX);
    assert_eq!(body.weight, 10.0);
    assert_eq!(body.friction, 0.45);
    assert_eq!(body.coll.bbox, [[-0.1; 3], [0.1; 3]]);
    assert!(body.coll.sphere_radius > 0.1);
    assert_eq!(
        body.coll.frame,
        Some(session.arena.lookup_reference(parcel))
    );
    assert_eq!(body.coll.flags, crate::game_collision::DYNCOLLF_DROPPED);
    assert!(body.coll.in_cell());
    assert!(session.actor_lists.active_actors().contains(&actor));
    assert!(session
        .world_item(UsingObjectId::DroppedWeapon(actor))
        .is_none());
    assert!(session.game_lists.boxes.is_empty());
    actor
}

fn put_to_sleep(session: &mut MissionLoadSession, actor: ActorReferenceId) {
    // Supply the physics owner's sleep transition, then let its normal
    // tick remove the actor and publish a fresh placement and use action.
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_actor_act_state(
            actor,
            ACTSTATE_INACTIVE,
            Some(session.game_inline.act_state_changed_mut()),
        )
        .unwrap();
}

#[test]
fn e_then_q_without_a_destination_releases_the_hand_and_republishes_the_box_at_rest() {
    let (fixture, mut session, player, hand, parcel) =
        carrier_program("boxes-no-destination", true, NO_DESTINATION);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    let old = session.game_lists.boxes[0];
    session.tick_gameplay(16, &interact()).unwrap();
    assert_eq!(session.arena.links(parcel).unwrap().parent, Some(hand));
    assert_eq!(world(&session).human(player).unwrap().runtime.box_index, -1);
    assert!(session.game_lists.box_dest_object.is_none());
    // Use the line-query fixture's X-sorted floor and 1 m high platform.
    // QA places the carrier on it. Physics must settle the box unaided.
    fixture.write(
        "missions/object_test/tree.klz",
        &crate::game_collision::query::tests::build_minimal_klz(true, [0.0, 1.0]),
    );
    session
        .load_collision_for_new_mission("object_test")
        .unwrap();
    assert!(session.apply_saved_player_pose([1.0, 1.0, 1.0], 0.0));
    prepare_carrier(&mut session, player);
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_holster: true,
                ..Default::default()
            },
        )
        .unwrap();
    let human = world(&session).human(player).unwrap();
    assert_eq!(human.carried_box(), HumanCarriedFrame::Absent);
    assert!(human.runtime.move_anims.is_empty());
    assert_eq!(session.using_object.invalid_items(), &[12345]);
    assert_ne!(session.arena.links(parcel).unwrap().parent, Some(hand));
    let actor = dropped_actor(&session, parcel);
    assert!(world(&session).public_physics(actor).unwrap().velocity[0] > 0.0);
    for _ in 0..400 {
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        if world(&session).state(actor).is_err() {
            break;
        }
    }
    let pos = session.arena.frame_world_position(parcel).unwrap();
    assert!(world(&session).state(actor).is_err(), "{pos:?}");
    assert!(pos[0] > 1.0 && (1.0..1.25).contains(&pos[1]), "{pos:?}");
    assert!(!session.actor_lists.active_actors().contains(&actor));
    assert!(!session.has_world_items());
    let [placed] = session.game_lists.boxes.as_slice() else {
        panic!("missing resting box")
    };
    assert_ne!(*placed, old);
    assert_eq!(placed.frame(), old.frame());
    assert_eq!(world(&session).placed_boxes[placed].id, -1);
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(old))
        .is_none());
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(*placed))
        .is_some());
    assert!(session.gameplay_tick.mission_scripts.frontiers.is_empty());
    close_carrier(session);
}

#[test]
fn carrying_walks_despite_sprint_crouch_and_jump_and_blocks_the_tram_prompt_and_use() {
    use crate::human_actor::USING_ACTION_BOARD_TRAIN;

    let (_fixture, mut session, player, _, _) =
        carrier_program("boxes-movement", true, NO_DESTINATION);
    let scene = session.scene().unwrap().unwrap();
    let (tram, _) = spawn_dummy_actor(&mut session, scene, 8, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    let at = session.tick_gameplay(16, &interact()).unwrap().player_pos;
    assert!(world(&session).human(player).unwrap().carrying_box());
    assert!(session.gameplay_tick.interaction_prompt().is_none());
    // A rebuild can have cleared the invalid list. A live box alone
    // still blocks boarding and the unarmed host attack.
    session
        .using_object
        .set_action_invalid(USING_ACTION_BOARD_TRAIN, false);
    let moved = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                sprint_or_handbrake: true,
                crouch: true,
                jump_pressed: true,
                fire_weapon: true,
                ..interact()
            },
        )
        .unwrap()
        .player_pos;
    assert!(!session.gameplay_tick.is_crouching());
    assert!(!session.gameplay_tick.airborne);
    assert!(!session.gameplay_tick.is_in_tram());
    assert!(session.gameplay_tick.interaction_prompt().is_none());
    assert_eq!(session.gameplay_tick.combat.fire_cooldown_ms, 0);
    assert!(!session.gameplay_tick.combat.is_melee_swinging());
    assert!(
        (moved[2] - at[2] - 0.0875).abs() < 0.001,
        "{at:?} -> {moved:?}"
    );
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_holster: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        session.gameplay_tick.interaction_prompt(),
        Some("[E] Nastoupit do tramvaje")
    );
    // The independently registered restriction also works without a box.
    session
        .using_object
        .set_action_invalid(USING_ACTION_BOARD_TRAIN, true);
    session.tick_gameplay(16, &interact()).unwrap();
    assert!(!session.gameplay_tick.is_in_tram());
    assert!(session.gameplay_tick.interaction_prompt().is_none());
    session
        .using_object
        .set_action_invalid(USING_ACTION_BOARD_TRAIN, false);
    session.tick_gameplay(16, &interact()).unwrap();
    assert_eq!(session.gameplay_tick.in_tram, Some(tram));
    close_carrier(session);
}

#[test]
fn rejected_hits_keep_the_box_but_a_nonlethal_hit_releases_it() {
    use crate::human_actor::GAMEF_INVULNERABLE;
    use crate::mission_load_session::game_tick::human_damage::MissionHumanDamage;
    let (_fixture, mut session, player, hand, parcel) =
        carrier_program("boxes-wound", true, NO_DESTINATION);
    let mut scripts = MissionScriptTickState::new();
    prepare_carrier(&mut session, player);
    step(&mut session, &mut scripts, 16);
    let placement = session.game_lists.boxes[0];
    session
        .use_box_action(player, UsingObjectId::BoxPlacement(placement))
        .unwrap();
    let mut hit = |session: &mut MissionLoadSession| {
        Pc24PrecisionState::run_owner(
            session,
            |s| &mut s.precision,
            |s| {
                s.damage_mission_human_explosion(
                    &mut scripts,
                    &mut MissionScriptTickReport::default(),
                    None,
                    player,
                    5.0,
                )
                .unwrap()
            },
        )
    };
    session.game_inline.set_cheats(GAMEF_INVULNERABLE);
    assert_eq!(hit(&mut session), MissionHumanDamage::Ignored);
    assert_eq!(session.arena.links(parcel).unwrap().parent, Some(hand));
    assert!(!session.has_world_items());
    session.game_inline.set_cheats(0);
    assert_eq!(hit(&mut session), MissionHumanDamage::Wounded);
    let human = world(&session).human(player).unwrap();
    assert!(human.alive() && !human.carrying_box());
    assert_eq!(
        human
            .current_properties()
            .float_component(HUMAN_PROPERTY_ENERGY),
        95.0
    );
    assert_eq!(session.using_object.invalid_items(), &[12345]);
    dropped_actor(&session, parcel);
    close(session, scripts);
}

#[test]
fn failed_temporary_actor_init_retires_the_transferred_box_and_finishes_death() {
    use crate::actor_frames::FrameUserData;

    let (_fixture, mut session, player, hand, parcel) = carrier_scene("boxes-init-failure", true);
    let mut scripts = MissionScriptTickState::new();
    prepare_carrier(&mut session, player);
    step(&mut session, &mut scripts, 16);
    let key = session.game_lists.boxes[0];
    session
        .use_box_action(player, UsingObjectId::BoxPlacement(key))
        .unwrap();
    let actors = world(&session).owned_actor_references().count();
    // The box is bound to the right hand. Only the new actor's Init
    // reads this opaque slot, after the frame has moved to the sector.
    let previous = session.arena.user_data(parcel).unwrap();
    session
        .arena
        .set_user_data(parcel, FrameUserData::Opaque)
        .unwrap();
    let failure = Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            s.damage_mission_human_explosion(
                &mut scripts,
                &mut MissionScriptTickReport::default(),
                None,
                player,
                100.0,
            )
        },
    )
    .unwrap_err();
    assert!(failure.contains("frame_actor_data"), "{failure}");
    assert_eq!(
        session.arena.user_data(parcel).unwrap(),
        FrameUserData::Opaque
    );
    assert_ne!(session.arena.links(parcel).unwrap().parent, Some(hand));
    assert_eq!(world(&session).owned_actor_references().count(), actors);
    assert!(!session.has_world_items());
    assert!(session.game_lists.box_dest_object.is_none());
    assert_eq!(session.using_object.invalid_items(), &[12345]);
    let human = world(&session).human(player).unwrap();
    assert!(human.runtime.dead && !human.alive());
    assert!(!human.carrying_box());
    assert!(human.runtime.move_anims.is_empty());
    assert!(world(&session).actor_dead(player).unwrap());
    session.arena.set_user_data(parcel, previous).unwrap();
    close(session, scripts);
}

#[test]
fn setproperty_kills_a_real_carrier_and_the_airborne_box_keeps_its_destination_id() {
    let (_fixture, mut session, player, hand, parcel) = carrier_program(
        "boxes-energy",
        true,
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nfuckingbox_add 7,\"parcel\"\n\
          fuckingbox_add_dest 7,\"button\"\nfuckingbox_recompile\ncommandblock 0\n\
          human_setproperty 0,0,Energy\nwait 3000",
    );
    prepare_carrier(&mut session, player);
    let mut scripts = MissionScriptTickState::new();
    step(&mut session, &mut scripts, 16);
    let key = session.game_lists.boxes[0];
    session
        .use_box_action(player, UsingObjectId::BoxPlacement(key))
        .unwrap();
    assert_eq!(session.arena.links(parcel).unwrap().parent, Some(hand));
    let dest = session.game_lists.box_dests[0].frame;
    step(&mut session, &mut scripts, 16);
    assert!(world(&session).actor_dead(player).unwrap());
    assert!(!world(&session).actor_alive(player).unwrap());
    let human = world(&session).human(player).unwrap();
    assert!(!human.alive() && human.runtime.dead);
    assert!(!human.carrying_box());
    assert!(!human.runtime.colls_active);
    assert!(session
        .box_action(UsingObjectId::BoxDestination(dest))
        .is_none());
    assert_eq!(session.game_lists.box_dests[0].frame, dest);
    assert_eq!(session.using_object.invalid_items(), &[12345]);
    let actor = dropped_actor(&session, parcel);
    assert_eq!(
        world(&session).public_physics(actor).unwrap().velocity,
        [1.0, 0.0, 0.0]
    );
    put_to_sleep(&mut session, actor);
    step(&mut session, &mut scripts, 16);
    let placement = session.game_lists.boxes[0];
    assert_eq!(world(&session).placed_boxes[&placement].id, 7);
    assert_ne!(placement, key);
    assert_eq!(placement.frame(), key.frame());
    assert!(world(&session).state(actor).is_err());
    close(session, scripts);
}

#[test]
fn a_drop_over_a_car_restores_the_start_or_delivers_to_the_nearer_destination() {
    for deliver in [false, true] {
        let (_fixture, mut session, player, hand, parcel) = carrier_scene("boxes-car-drop", true);
        // Use exactly representable distances. At the midpoint the
        // start wins, past it the box must snap to the destination.
        let start = [0.0, 0.9, 0.75];
        let end = [0.0, 0.9, 1.0];
        session.arena.set_frame_position(parcel, start).unwrap();
        session.arena.update_frame(parcel).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        let key = session.game_lists.boxes[0];
        session
            .use_box_action(player, UsingObjectId::BoxPlacement(key))
            .unwrap();
        let pos = [0.0, 0.9, if deliver { 0.9375 } else { 0.875 }];
        session.arena.set_frame_position(hand, pos).unwrap();
        session.arena.update_frame(hand).unwrap();
        let scene = session.scene().unwrap().unwrap();
        let (car, truck) = spawn_dummy_actor(&mut session, scene, ACTOR_CAR, pos, [1.0, 0.0, 0.0]);
        session
            .arena
            .set_hr_bounds_for_test(truck, [[-0.1; 3], [0.1; 3]]);
        let (actors, memory) = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .script_actor_owners();
        actors
            .add_actor_to_global(Some(car), memory.unwrap())
            .unwrap();
        actors
            .set_actor_act_state(
                car,
                ACTSTATE_INACTIVE,
                Some(session.game_inline.act_state_changed_mut()),
            )
            .unwrap();
        Pc24PrecisionState::run_owner(
            &mut session,
            |s| &mut s.precision,
            |s| {
                s.drop_carried_box(player).unwrap();
            },
        );
        assert_eq!(
            session.arena.frame_world_position(parcel).unwrap(),
            if deliver { end } else { start }
        );
        assert!(!world(&session).human(player).unwrap().carrying_box());
        assert!(session.game_lists.box_dest_object.is_none());
        assert!(!session.has_world_items());
        assert_eq!(session.game_lists.box_dests.is_empty(), deliver);
        if !deliver {
            assert!(session.game_lists.box_placement_temp.is_empty());
            let restored = session.game_lists.boxes[0];
            assert_ne!(restored, key);
            assert_eq!(restored.frame(), key.frame());
            assert!(session
                .box_action(UsingObjectId::BoxPlacement(restored))
                .is_some());
        }
        close_carrier(session);
    }
}
