use super::*;
use crate::frame_transform::frame_is_on_flag;
use crate::inventory_system::GameItem;
use crate::mission_load_session::GameplayInputState;
use crate::model_loading::ModelKey;

// Keep the named scene frame that FIND ACTOR resolves. Open alone has no
// GameInit, so give this synthetic actor the two model creator references
// and the same competing hand sockets as an initialized character.
fn rig(a: &mut Actors, actor: ActorReferenceId) -> (ModelKey, FrameKey, FrameKey) {
    let parent = a.frame(actor);
    let arena = &mut a.session.arena;
    let [right, left, gun1, gun2] =
        [b"r_hand".as_slice(), b"l_hand", b"gun1", b"gun2"].map(|name| {
            let frame = arena.create_dummy_frame().unwrap();
            arena.set_frame_name(frame, Some(name)).unwrap();
            arena.link_frame(frame, Some(parent), 0).unwrap();
            arena.scene_add_frame(a.scene, frame).unwrap();
            arena.release(frame).unwrap();
            frame
        });
    let model = arena.create_model().unwrap();
    let model2 = arena.create_model().unwrap();
    let runtime = &mut a.world_mut().human_mut(actor).unwrap().runtime;
    runtime.weapon_model = Some(model);
    runtime.weapon_model2 = Some(model2);
    runtime.right_hand = Some(right);
    runtime.left_hand = Some(left);
    (model, gun1, gun2)
}

#[test]
fn npc_inventory_writes_and_pop_reuse_the_rig_and_reload_even_the_same_id() {
    let mut a = Actors::open_with_setup(
        "npc-hand-model",
        "human_addweapon 1,8,2,0\ninventory_push 1\ncommandblock 0\n\
         commandblock 1\ninventory_pop 1\ncommandblock 0\n\
         commandblock 1\nhuman_delweapon 1,8\ncommandblock 0",
        |fixture| fixture.write("Models/gun.4ds", &four_ds(&[dummy_frame(b"muzzle")])),
    );
    a.session.definition_tables = synthetic_firearm(1.0);
    let actor = a.agent;
    let (model, gun1, gun2) = rig(&mut a, actor);
    a.advance(1);
    let first = a.human().runtime.shot_frame.unwrap();
    assert_eq!(a.human().runtime.right_hand, Some(gun1));
    assert_eq!(a.human().runtime.left_hand, Some(gun2));
    assert_eq!(
        a.session.arena.links(model.root()).unwrap().parent,
        Some(gun1)
    );
    assert_eq!(
        a.session.arena.links(first).unwrap().parent,
        Some(model.root())
    );
    let changes = a.human().del_extended_anim_calls();
    a.advance(1);
    let second = a.human().runtime.shot_frame.unwrap();
    assert_eq!(a.human().del_extended_anim_calls(), changes + 1);
    assert_ne!(second, first);
    assert!(a.session.arena.frame(first).is_err());
    assert_eq!(
        a.session.arena.links(second).unwrap().parent,
        Some(model.root())
    );
    a.advance(1);
    assert_eq!(a.human().inventory().right_hand().item_id(), 0);
    assert_eq!(a.session.arena.links(model.root()).unwrap().parent, None);
    assert!(a.human().runtime.shot_frame.is_none());
    assert!(a.session.arena.frame(second).is_err());
    assert_eq!(a.session.arena.frame(model.root()).unwrap().references, 1);
    a.finish();
}

#[test]
fn fire_draws_a_pocket_weapon_and_refreshes_the_muzzle_before_firing() {
    let mut a = Actors::open_with_setup(
        "npc-fire-model",
        "human_addweapon 1,8,2,2\nhuman_holster 1\ncommandblock 0\n\
         commandblock 1\nentity_action_fire 0,10\nentity_wait\nentity_stop",
        |fixture| fixture.write("Models/gun.4ds", &four_ds(&[dummy_frame(b"muzzle")])),
    );
    a.session.definition_tables = synthetic_firearm(1.0);
    let actor = a.agent;
    let (model, gun1, _) = rig(&mut a, actor);
    a.advance(1);
    assert_eq!(a.human().inventory().right_hand().item_id(), 0);
    assert_eq!(a.session.arena.links(model.root()).unwrap().parent, None);
    a.advance(1);
    assert_eq!(a.human().inventory().right_hand().item_id(), 8);
    let first = a.human().runtime.shot_frame.unwrap();
    assert_eq!(
        a.session.arena.links(model.root()).unwrap().parent,
        Some(gun1)
    );
    assert!(a.human().aimed() && a.human().fire_held());
    assert_eq!(a.ammo(), (1, 2));

    // The running order has no new FIRE instruction to repair a changed rig.
    a.session.arena.link_frame(model.root(), None, 0).unwrap();
    a.advance(1);
    let second = a.human().runtime.shot_frame.unwrap();
    assert_ne!(first, second);
    assert!(a.session.arena.frame(first).is_err());
    assert_eq!(
        a.session.arena.links(model.root()).unwrap().parent,
        Some(gun1)
    );
    assert!(a.human().aimed() && !a.human().fire_held());
    a.advance(1);
    assert!(a.human().fire_held());
    assert_eq!(a.human().runtime.shot_frame, Some(second));
    assert_eq!(a.ammo(), (0, 2));
    a.finish();
}

#[test]
fn absent_npc_geometry_does_not_cancel_fire_or_replay_the_change_during_reload() {
    let mut a = Actors::open(
        "npc-gun-unavailable",
        "human_addweapon 1,8,0,4\nentity_action_fire 0,10\nentity_wait\nentity_stop",
    );
    a.session.definition_tables = synthetic_firearm(1.0);
    let actor = a.agent;
    let (model, _, _) = rig(&mut a, actor);
    a.advance(1);
    assert!(a.human().reloading());
    let changes = a.human().del_extended_anim_calls();
    assert_eq!(a.session.arena.links(model.root()).unwrap().parent, None);
    assert!(a.human().runtime.shot_frame.is_none());
    a.advance(3);
    assert_eq!(a.ammo(), (2, 2));
    a.advance(1);
    assert!(a.human().fire_held());
    assert_eq!(a.ammo(), (1, 2));
    assert_eq!(a.human().del_extended_anim_calls(), changes);
    assert_eq!(a.human().runtime.weapon_model, Some(model));
    assert!(a.session.arena.model(model).unwrap().frames.is_empty());
    a.finish();
}

#[test]
fn npc_driver_keeps_one_pistol_across_seat_and_placement_changes() {
    let mut a = Actors::open_with_setup(
        "npc-driver-model",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
         human_addweapon 1,8,2,2\ncommandblock 0\n\
         commandblock 1\nhuman_force_settocar 1,2,0\ncommandblock 0\n\
         commandblock 1\nactor_setplacement 1,0\ncommandblock 0",
        |fixture| fixture.write("Models/gun.4ds", &four_ds(&[dummy_frame(b"muzzle")])),
    );
    a.session.definition_tables = synthetic_firearm(1.0);
    let actor = a.agent;
    let (model, gun1, gun2) = rig(&mut a, actor);
    let other = a.human().runtime.weapon_model2.unwrap();
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    a.advance(1);
    assert_eq!(
        a.session.arena.links(model.root()).unwrap().parent,
        Some(gun1)
    );
    let changes = a.human().del_extended_anim_calls();
    a.advance(1);
    assert_eq!(a.human().car(), Some(car));
    assert_eq!(a.human().del_extended_anim_calls(), changes + 1);
    assert_eq!(
        a.session.arena.links(model.root()).unwrap().parent,
        Some(gun2)
    );
    for root in [model.root(), other.root()] {
        assert!(!frame_is_on_flag(
            a.session.arena.state(root).unwrap().flags
        ));
    }
    a.advance(1);
    assert_eq!(a.human().car(), None);
    assert_eq!(a.human().del_extended_anim_calls(), changes + 2);
    assert_eq!(
        a.session.arena.links(model.root()).unwrap().parent,
        Some(gun1)
    );
    assert_eq!(a.session.arena.links(gun2).unwrap().child, None);
    for root in [model.root(), other.root()] {
        assert!(frame_is_on_flag(a.session.arena.state(root).unwrap().flags));
        assert_eq!(a.session.arena.frame(root).unwrap().references, 1);
    }
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn player_exit_projects_the_restored_model_once_and_q_unlinks_it() {
    let mut a = Actors::open_with_setup(
        "player-exit-model",
        "findactor 0,\"player_target\"\nfindactor 2,\"sedan\"\ndim_frm 1\n\
         findframe 0,\"destination\"\nhuman_force_settocar 0,2,0\ncommandblock 0\n\
         commandblock 1\nactor_setplacement 0,0\ncommandblock 0\nend",
        |fixture| fixture.write("Models/test.4ds", &four_ds(&[dummy_frame(b"muzzle")])),
    );
    a.session.definition_tables = GameDefinitionTables::for_player_inventory_test();
    let player = scene_actors::add_player(&mut a.session, a.scene, [1., 0., 0.]);
    make_live(a.world_mut(), player);
    let (model, gun1, _) = rig(&mut a, player);
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    a.session.gameplay_tick.bind_player_inventory(player);
    let input = GameplayInputState::default();
    assert!(a.session.tick_gameplay(16, &input).unwrap().in_car);
    let rider = a.world_mut().human_mut(player).unwrap();
    *rider.inventory_mut().system_mut().car_item_mut() = GameItem::new(6, 5, 0);
    let changes = rider.del_extended_anim_calls();
    let report = a.session.tick_gameplay(16, &input).unwrap();
    assert!(!report.in_car);
    assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    let rider = a.world().human(player).unwrap();
    assert_eq!(rider.del_extended_anim_calls(), changes + 1);
    let muzzle = rider.runtime.shot_frame.unwrap();
    let view = &a.session.gameplay_tick.weapon_visual;
    assert_eq!(view.weapon_model_frame, Some(model.root()));
    assert_eq!(view.muzzle_frame, Some(muzzle));
    assert_eq!(view.attached_item, Some(6));
    assert_eq!(
        a.session.arena.links(gun1).unwrap().child,
        Some(model.root())
    );
    assert_eq!(a.session.arena.links(model.root()).unwrap().next, None);
    assert_eq!(a.session.arena.frame(model.root()).unwrap().references, 1);

    a.session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_holster: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(a
        .session
        .gameplay_tick
        .weapon_visual
        .weapon_model_frame
        .is_none());
    assert_eq!(a.session.arena.links(model.root()).unwrap().parent, None);
    assert_eq!(a.session.arena.links(gun1).unwrap().child, None);
    assert!(a.session.arena.frame(muzzle).is_err());
    assert_eq!(
        a.world().human(player).unwrap().runtime.weapon_model,
        Some(model)
    );
    a.session.release_gameplay_tick_host().unwrap();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}
