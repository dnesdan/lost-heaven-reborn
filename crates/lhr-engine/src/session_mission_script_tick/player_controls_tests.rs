// Drive theft through the same interaction and script passes as gameplay.
use super::*;
use crate::human_actor::{ANIM_BREATH01A, HUMAN_ACTION_STAND, HUMAN_ACTION_STEAL};
use crate::indicators::{INDF_MAP, INDF_THIEF};
use crate::mission_load_session::game_tick::script_vehicle::tests as vehicles;
use crate::police_pursuit::{PoliceTier, ARREST_FILL_DURATION_MS};

const NEAR_DOOR: [f32; 3] = [10.0, 0.0, 20.0];

fn prepare(
    session: &mut MissionLoadSession,
    scene: SceneKey,
) -> (ActorReferenceId, ActorReferenceId) {
    let player = scene_actors::add_player(session, scene, NEAR_DOOR);
    make_live(
        &mut session.loader.as_mut().unwrap().content.actors.world,
        player,
    );
    session.game_inline.set_player_pos(NEAR_DOOR);
    let (car, _) = vehicles::install_car(session, scene);
    vehicles::install_theft_profile(session, car, 6_000);
    (player, car)
}

fn tick(session: &mut MissionLoadSession, pressed: bool) {
    let input = GameplayInputState {
        enter_exit_car_pressed: pressed,
        ..Default::default()
    };
    let report = session.tick_gameplay(50, &input).unwrap();
    assert!(!report.in_car);
    let scripts = &session.gameplay_tick.mission_scripts;
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert_eq!(scripts.global_init_frontier, None);
}

fn assert_cancelled(session: &MissionLoadSession, player: ActorReferenceId, car: ActorReferenceId) {
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    let human = world.human(player).unwrap();
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    assert_eq!(human.runtime.action_time, -1);
    assert_eq!(human.runtime.stealing_car, None);
    assert_eq!(human.next_anim_id(), ANIM_BREATH01A);
    assert_eq!(session.gameplay_tick.lockpick_progress(), None);
    let hud = session.indicators().unwrap();
    assert!(!hud.is_shown(INDF_THIEF));
    assert!(hud.thief_indicator() > 0.0);
    assert!(!session
        .police_init
        .has_car_steal_flag_for_human(player.identity()));
    assert_eq!(
        session
            .police_init
            .car_steal_time_for_human(player.identity()),
        0
    );
    assert_eq!(world.car(car).unwrap().must_steal(), Some(true));
    assert_eq!(world.car(car).unwrap().seat_owner(0), None);
    assert!(!session.gameplay_tick.unlocked_cars.contains(&car));
    assert_eq!(session.load_save_progress.last_stolen, None);
}

#[test]
fn player_lockcontrols_interrupts_repeated_live_thefts_and_restores_input() {
    let mut a = Actors::open(
        "controls-theft",
        "dim_flt 2\nfindactor 2,\"sedan\"\nlabel observe\nifplayerstealcar 2,0\ncommandblock 0\n\
         commandblock 1\nif flt[0] = 1, locked, observe\nlabel locked\nplayer_lockcontrols 1\n\
         let flt[1] = 9\nifplayerstealcar 2,1\ncommandblock 0\n\
         commandblock 1\nplayer_lockcontrols 0\ncommandblock 0\ncommandblock 1\ngoto observe",
    );
    let (player, car) = prepare(&mut a.session, a.scene);
    a.session.police_init.apply_set_active(true, 0, false);
    assert!(a.session.police_init.add_person(player.identity(), None));
    for _ in 0..3 {
        tick(&mut a.session, true);
        assert_eq!(a.fields().floats.as_deref().unwrap()[0], 1.0);
        let pick = a.session.gameplay_tick.lockpick.unwrap();
        assert_eq!((pick.player_actor, pick.car_actor), (player, car));
        assert_eq!(pick.elapsed_ms, 50);
        let human = a.world().human(player).unwrap();
        assert_eq!(human.action_state(), HUMAN_ACTION_STEAL);
        assert_eq!(human.runtime.stealing_car, Some(car));
        assert_eq!(human.runtime.action_time, 5_950);
        assert!(a
            .session
            .police_init
            .has_car_steal_flag_for_human(player.identity()));
        assert!(a.session.indicators().unwrap().is_shown(INDF_THIEF));
        a.session.indicators.as_mut().unwrap().add_flags(INDF_MAP);

        tick(&mut a.session, false);
        assert!(a.session.player_controls_locked().unwrap());
        assert!(!a.session.indicators().unwrap().is_shown(INDF_MAP));
        assert_eq!(a.fields().floats.as_deref().unwrap(), [1.0, 0.0]);
        assert_cancelled(&a.session, player, car);

        // The input pass precedes the script unlock. E must remain blocked
        // on this frame and work again on the next fresh press.
        tick(&mut a.session, true);
        assert!(!a.session.player_controls_locked().unwrap());
        assert_cancelled(&a.session, player, car);
        tick(&mut a.session, false);
        assert_eq!(a.fields().floats.as_deref().unwrap(), [0.0, 0.0]);
    }
    vehicles::finish(a.session, car);
}

#[test]
fn player_lockcontrols_game_init_cancels_theft_before_the_next_instruction() {
    let fixture = ScriptTestFixture::new("controls-theft-init");
    let global = program_record(
        b"GameInitStart",
        b"dim_act 1\ndim_flt 2\nfindactor 0,\"sedan\"\nplayer_lockcontrols 0\nifplayerstealcar 0,0\n\
          player_lockcontrols 1\nlet flt[1] = 9\nifplayerstealcar 0,1\nplayer_lockcontrols 0",
    );
    fixture.write_mission(
        "theft",
        &four_ds(&[dummy_frame(b"yard")]),
        &scene2(&chunk(0xae50, &global)),
    );
    let (mut session, scene) = open_test_mission(&fixture, "theft");
    let (player, car) = prepare(&mut session, scene);
    session.police_init.apply_set_active(true, 0, false);
    assert!(session.police_init.add_person(player.identity(), None));
    tick(&mut session, true);
    let globals = session.loader().unwrap().content.programs();
    let fields = &globals[0].runtime().unwrap().fields;
    assert_eq!(fields.floats.as_deref().unwrap(), [1.0, 0.0]);
    assert!(!session.player_controls_locked().unwrap());
    assert_cancelled(&session, player, car);
    tick(&mut session, true);
    assert_eq!(session.gameplay_tick.lockpick.unwrap().elapsed_ms, 50);
    let walking = GameplayInputState {
        forward: 1.0,
        ..Default::default()
    };
    session.tick_gameplay(50, &walking).unwrap();
    assert!(session.gameplay_tick.lockpick.is_none());
    let human = session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .human(player)
        .unwrap();
    assert_eq!(human.runtime.action_time, -1);
    assert_eq!(human.runtime.stealing_car, None);
    assert!(!session
        .police_init
        .has_car_steal_flag_for_human(player.identity()));
    vehicles::finish(session, car);
}

#[test]
fn player_lockcontrols_restores_both_weapon_models_before_unlock() {
    let mut a = Actors::open(
        "controls-theft-models",
        "commandblock 0\ncommandblock 1\nplayer_lockcontrols 1\ncommandblock 0\nplayer_lockcontrols 0",
    );
    let (player, car) = prepare(&mut a.session, a.scene);
    tick(&mut a.session, true);
    assert_eq!(a.session.gameplay_tick.lockpick.unwrap().car_actor, car);

    // Install two real, hidden model owners. Dispatch the script in isolation
    // so the normal end-of-frame inventory refresh cannot show them for it.
    let models = [
        a.session.arena.create_model().unwrap(),
        a.session.arena.create_model().unwrap(),
    ];
    for model in models {
        a.session.arena.set_frame_on(model.root(), 0).unwrap();
    }
    let rig = &mut a.world_mut().human_mut(player).unwrap().runtime;
    rig.weapon_model = Some(models[0]);
    rig.weapon_model2 = Some(models[1]);
    let mut scripts = std::mem::take(&mut a.session.gameplay_tick.mission_scripts);
    tick_mission_scripts_in_gameplay(&mut a.session, &mut scripts, 50).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    a.session.gameplay_tick.mission_scripts = scripts;
    assert!(a.session.player_controls_locked().unwrap());
    assert_cancelled(&a.session, player, car);
    for model in models {
        assert!(a.session.arena.graph.frame_is_on(model.root()).unwrap());
    }
    vehicles::finish(a.session, car);
}

#[test]
fn player_lockcontrols_witness_order_alone_keeps_theft_live_until_arrest() {
    let mut a = Actors::open(
        "controls-theft-witness",
        "dim_flt 1\nfindactor 2,\"sedan\"\nifplayerstealcar 2,0\n\
         if flt[0] = 1, seen, done\nlabel seen\nenemy_arrest_player\nlabel done\ncommandblock 0",
    );
    let (player, car) = prepare(&mut a.session, a.scene);
    a.place(a.agent, [8.0, 0.0, 20.0]);
    let frame = a.frame(a.agent);
    a.session.arena.set_frame_on(frame, 1).unwrap();
    a.session.game_inline.seed_random(1);
    a.session.ai_manager.police.zacatek_smeny();
    a.session.ai_manager.groups.init();
    a.session
        .enable_mise01_mission("mise06-mesto", NEAR_DOOR, 0.0);
    assert!(!a.session.police_init.active());
    tick(&mut a.session, true);
    let order = &a.session.ai_manager.police.actions()[0];
    assert_eq!(order.suspect, Some(player));
    assert_eq!(order.members, [a.agent]);
    assert!(a.session.ai_manager.police.patrol_action.is_none());
    assert_eq!(a.session.gameplay_tick.police.tier(), PoliceTier::Arrest);
    assert_eq!(a.session.gameplay_tick.lockpick.unwrap().car_actor, car);
    assert_eq!(
        a.world().human(player).unwrap().runtime.stealing_car,
        Some(car)
    );
    assert!(!a.session.player_controls_locked().unwrap());
    for _ in 0..ARREST_FILL_DURATION_MS / 50 + 2 {
        tick(&mut a.session, false);
        if a.session.gameplay_tick.police.is_busted() {
            break;
        }
    }
    assert!(a.session.gameplay_tick.police.is_busted());
    assert!(a.session.gameplay_tick.combat.game_over);
    assert_eq!(a.world().car(car).unwrap().must_steal(), Some(true));
    vehicles::finish(a.session, car);
}
