use super::*;
use crate::mission_load_session::game_tick::tests::synthetic_5ds;

pub(super) fn city_step(e: &mut Encounter) {
    let mut city = std::mem::take(&mut e.session.gameplay_tick.city_tick);
    city_tick::tick_city_actors(&mut e.session, &mut city, 50).unwrap();
    e.session.gameplay_tick.city_tick = city;
}

#[test]
fn a_fatal_shot_replaces_the_script_loop_and_late_city_discovery_never_restarts_idle() {
    for discovered in [true, false] {
        let mut e = encounter(
            "hit-script-loop",
            b"commandblock 1\ndim_flt 1\nenemy_playanim \"loop.i3d\",0\ncommandblock 0\nwait 5000",
        );
        let target = e.target;
        let rig = rigged_subject(&mut e);
        for name in ["loop", "breath01a", "smrt stoj bricho A"] {
            e._fixture
                .write(&format!("Anims/{name}.5ds"), &synthetic_5ds(b"base"));
        }
        e.tick();
        assert!(e.session.script_controls_animation(rig.root()));
        if discovered {
            city_step(&mut e);
            assert!(!e.session.gameplay_tick.city_tick.mission_humans[0].defeated);
        }
        let scripted = e
            .session
            .arena
            .original_model_driver_animation_set(rig, 0)
            .unwrap()
            .unwrap();
        assert_eq!(e.hit(shot(5.0, ShotHitPart::Body)), Wounded);
        assert!(e.session.script_controls_animation(rig.root()));
        assert_eq!(e.hit(shot(100.0, ShotHitPart::Body)), Killed);
        assert!(e.world().actor_dead(target).unwrap());
        assert!(!e.session.script_controls_animation(rig.root()));
        e.tick();
        city_step(&mut e);
        let city = &e.session.gameplay_tick.city_tick;
        let presentation = city
            .mission_humans
            .iter()
            .find(|h| h.actor == target)
            .unwrap();
        assert!(presentation.defeated);
        assert!(!presentation.bound_idle_anim);
        assert_eq!(presentation.hit_anim_ms, 0);
        let pose = e
            .session
            .arena
            .original_model_driver_animation_set(rig, 0)
            .unwrap();
        assert_ne!(pose, Some(scripted));
        assert_eq!(pose, Some(city.human_death_anim_set.unwrap()));
        assert!(
            e.session
                .arena
                .original_model_animation_time(rig, 0)
                .unwrap()
                > 0
        );
        let mut city = std::mem::take(&mut e.session.gameplay_tick.city_tick);
        city_tick::release_city_tick_state(&mut e.session, &mut city);
        e.session.human_game_done_in_session(target).unwrap();
        e.finish();
    }
}

#[test]
fn an_unresolved_carry_reports_the_error_after_the_death_event_and_retirement() {
    for carrying_box in [true, false] {
        let mut e = encounter(
            "hit-failed-carry",
            b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"subject\"\n\
              human_setproperty 0,0,Energy\nend\nevent death\ncommandblock 1\n\
              let flt[0] = flt[0] + 1\ncommandblock 0\nreturn",
        );
        let target = e.target;
        let human = e.world_mut().human_mut(target).unwrap();
        if carrying_box {
            human.set_carrying_box(true);
        } else {
            human.set_carrying_dead_body(true);
        }
        let report = step(&mut e);
        assert_eq!(report.newly_isolated_actors, 1);
        let frontier = &e.session.gameplay_tick.mission_scripts.frontiers[0];
        let reason = if carrying_box {
            "carried box"
        } else {
            "carried body"
        };
        assert!(frontier.reason.contains(reason), "{frontier:?}");
        assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(e.fields().get_float_reg(0), 1.0);
        assert!(!e.world().actor_alive(target).unwrap());
        assert!(e.world().actor_dead(target).unwrap());
        assert_eq!(
            e.world().actor_act_state_word(target).unwrap(),
            ACTSTATE_NONE
        );
        let human = e.world().human(target).unwrap();
        assert!(human.runtime.dead && !human.alive());
        assert!(!human.runtime.colls_active);
        assert_eq!(e.hit(shot(5.0, ShotHitPart::Body)), Ignored);
        assert_eq!(step(&mut e).newly_isolated_actors, 0);
        assert_eq!(e.fields().get_float_reg(0), 1.0);
        let human = e.world_mut().human_mut(target).unwrap();
        human.set_carrying_box(false);
        human.set_carrying_dead_body(false);
        e.finish();
    }
}
