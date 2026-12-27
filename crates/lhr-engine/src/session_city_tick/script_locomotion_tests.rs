use super::*;
use crate::entity_actor::game_init::ScriptActionJob;
use crate::human_actor::HUMAN_PROPERTY_SPEED;
use crate::original_program::ScriptEntityAction;

#[test]
fn mission_actor_switches_idle_run_walk_idle_and_releases_script_clips() {
    let fixture = TestFixture::new("script-locomotion");
    fixture.write("Models/test.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    for path in ["Anims/breath01a.5ds", "Anims/run1.5ds", "Anims/walk1.5ds"] {
        fixture.write(path, &synthetic_5ds(b"base"));
    }
    let (mut session, scene, _) = open_city_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    let (npc, model) = spawn_model_actor(&mut session, scene, 27, b"actor", b"test.i3d", [0.0; 3]);
    let mut city = CityTickState::default();
    tick_city_actors(&mut session, &mut city, 50).unwrap();
    let idle = city.human_idle_anim_set.unwrap();
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(model, 0)
            .unwrap(),
        Some(idle)
    );

    for (run, code) in [(true, 5), (false, 6)] {
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let (human, entity) = world.human_and_entity_mut(npc).unwrap();
        human.set_alive(true);
        human.set_dir([0.0, 0.0, 1.0]);
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_SPEED, 1.0f32.to_bits());
        assert!(human.apply_go_front(run, false));
        let init = entity.game_init_state_mut();
        init.script_walking = 1;
        init.action_manager.script_job = Some(ScriptActionJob {
            uid: 1,
            program_counter: 0,
            action: ScriptEntityAction::ApproachCar {
                car: ActorReferenceId::scoped(33, 22),
                seat: 1,
                run,
            },
            restore_crouch: false,
            approach_run: None,
            cooldown_ms: 0,
            reload_weapon: None,
        });
        let rep = tick_city_actors(&mut session, &mut city, 50).unwrap();
        assert_eq!(rep.mission_humans_animated, 1);
        let clip = city.script_locomotion.get(code).flatten().unwrap();
        assert_ne!(clip, idle);
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(model, 0)
                .unwrap(),
            Some(clip)
        );
    }

    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    let (human, entity) = world.human_and_entity_mut(npc).unwrap();
    human.stop_script_motion();
    let init = entity.game_init_state_mut();
    init.action_manager.script_job = None;
    init.script_walking = 0;
    tick_city_actors(&mut session, &mut city, 50).unwrap();
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(model, 0)
            .unwrap(),
        Some(idle)
    );
    release_city_tick_state(&mut session, &mut city);
    assert_eq!(city, CityTickState::default());
    assert_eq!(
        session
            .arena
            .original_model_driver_animation_set(model, 0)
            .unwrap(),
        None
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}
