use super::*;
use crate::actor_world::{ActorProgramKind, ACTSTATE_ACTIVE};
use crate::combat_gameplay::CombatTarget;
use crate::game_mission_core::ACTOR_DETECTOR;
use crate::mission_load_session::{tick_mission_scripts_in_gameplay, MissionScriptTickState};
use crate::mission_options::OPTION_LOW;

#[test]
fn live_pedestrian_hit_preserves_other_targets_and_reuses_the_city_health() {
    let (_fixture, mut session, scene) = open_pedestrian_session("blast-pedestrians");
    let mut city = CityTickState::default();
    tick_city_actors(&mut session, &mut city, 50).unwrap();
    assert_eq!(city.pedestrians.len(), 2);
    for (ped, x) in city.pedestrians.iter_mut().zip([2.0, 20.0]) {
        ped.pos = [x, 0.0, 0.0];
        session
            .arena
            .set_frame_position(ped.frame, ped.pos)
            .unwrap();
    }
    session.gameplay_tick.city_tick = city;
    session.mission_options.set_game_effects(OPTION_LOW);
    session.mission_options.set_game_sounds(OPTION_LOW);
    let unrelated = CombatTarget {
        id: 155,
        pos_xz: [0.0; 2],
        radius_m: 1.0,
        health: 47,
    };
    session.gameplay_tick.combat_targets.push(unrelated);

    let (source, _) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_DETECTOR,
        Some(b"device"),
        [0.0; 3],
        [0.0, 0.0, 1.0],
    );
    let (world, memory) = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .script_actor_owners();
    world
        .set_actor_act_state(source, ACTSTATE_ACTIVE, Some(&mut false))
        .unwrap();
    world
        .with_program_dispatch_lease(source, ActorProgramKind::Detector, |_, program| {
            program.set_owner(Some(source)).unwrap();
            program
                .set_source_code(
                    Some(b"explosion 4,80\nexplosion 4,120\nwait 5000"),
                    memory.unwrap(),
                )
                .unwrap();
        })
        .unwrap();
    session.actor_lists.active_actors.push(source);
    let mut scripts = MissionScriptTickState::new();
    for health in [60, 0] {
        let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
        assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
        assert_eq!(report.detector_programs_ticked, 1);
        let gameplay = &session.gameplay_tick;
        assert_eq!(gameplay.combat_targets.len(), 2);
        assert_eq!(gameplay.combat_targets[0], unrelated);
        assert_eq!(gameplay.combat_targets[1].health, health);
        assert_eq!(gameplay.combat_targets[1].pos_xz, [2.0, 0.0]);
        let pedestrians = &gameplay.city_tick.pedestrians;
        assert_eq!(pedestrians[0].defeated, health == 0);
        assert_eq!(pedestrians[0].hit_anim_ms > 0, health != 0);
        assert!(!pedestrians[1].defeated);
        assert_eq!(pedestrians[1].hit_anim_ms, 0);
    }
    session.gameplay_tick.mission_scripts = scripts;
    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}
