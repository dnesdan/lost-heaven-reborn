use super::*;
use crate::animation_set_store::AnimationSetKey;
use crate::mission_load_session::{
    city_tick::{release_city_tick_state, tick_city_actors, CityTickState},
    game_tick::tests::synthetic_5ds,
};
use crate::model_loading::ModelKey;

fn assert_clip(
    session: &MissionLoadSession,
    model: ModelKey,
    slot: u32,
    bone: &[u8],
) -> AnimationSetKey {
    let set = session
        .arena
        .original_model_driver_animation_set(model, slot)
        .unwrap()
        .unwrap();
    let link = session
        .arena
        .animation_sets()
        .get(set)
        .unwrap()
        .anim_link(0)
        .unwrap();
    assert_eq!(link.strip_suffix(b"\0").unwrap_or(link), bone);
    set
}

#[test]
fn walking_entity_switches_clips_through_register_aliases_and_restores_the_cached_walk() {
    let mut a = Actors::open_with_setup(
        "changeanim-walk",
        "findactor 2,\"agent\"\nenemy_move 4\ncommandblock 0\n\
         commandblock 1\nhuman_changeanim 1,\"WaLk1.i3D\",\"step?.i3d\"\ncommandblock 0\n\
         commandblock 1\nhuman_changeanim 2,\"walk1.i3d\",\"Other.I3D\"\ncommandblock 0\n\
         commandblock 1\nhuman_changeanim 1,\"WALK1.I3D\"\ncommandblock 0\nenemy_wait",
        |fixture| {
            fixture.write(
                "missions/mise07/check.bin",
                &script_web(&[(4, [0., 0., 3.])], &[]),
            );
            fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
            fixture.write("Anims/stepR.5ds", &synthetic_5ds(b"neck"));
            fixture.write("Anims/other.5ds", &synthetic_5ds(b"back2"));
        },
    );
    let (agent, model) = presentation_tests::attach_entity(&mut a.session, a.scene);
    assert_eq!(agent, a.agent);
    make_live(a.world_mut(), agent);
    a.world_mut().human_mut(agent).unwrap().runtime.anim_left = false;
    a.place(agent, [0.; 3]);
    a.session.arena.set_frame_on(model.root(), 1).unwrap();
    let mut city = CityTickState::default();
    let mut sets = Vec::new();
    for bone in [b"base".as_slice(), b"neck", b"back2", b"base"] {
        a.advance(1);
        assert_eq!(a.entity().game_init_state().script_walking, 1);
        let report = tick_city_actors(&mut a.session, &mut city, 50).unwrap();
        assert_eq!(report.mission_humans_animated, 1);
        sets.push(assert_clip(&a.session, model, 0, bone));
        let now = a
            .session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap();
        tick_city_actors(&mut a.session, &mut city, 50).unwrap();
        assert_ne!(
            a.session
                .arena
                .original_model_animation_time(model, 0)
                .unwrap(),
            now
        );
        assert_eq!(city.script_locomotion.get(6), Some(Some(sets[0])));
    }
    assert_ne!(sets[0], sets[1]);
    assert_ne!(sets[1], sets[2]);
    assert_eq!(sets[0], sets[3]);
    assert!(a.human().runtime.move_anims.is_empty());
    assert_eq!(city.script_locomotion.len(), 3);
    release_city_tick_state(&mut a.session, &mut city);
    assert_eq!(city, CityTickState::default());
    assert_eq!(
        a.session
            .arena
            .original_model_driver_animation_set(model, 0)
            .unwrap(),
        None
    );
    a.finish();
}

#[test]
fn player_override_is_lazy_and_blends_back_while_the_program_actor_stays_unchanged() {
    let mut a = Actors::open_with_setup(
        "changeanim-player",
        "findactor 2,\"subject\"\nhuman_changeanim 2,\"breath01a.i3d\",\"alt.i3d\"\n\
         commandblock 0\ncommandblock 1\nhuman_changeanim 2,\"breath01a.i3d\",\"missing.i3d\"\n\
         commandblock 0\ncommandblock 1\nhuman_changeanim 2,\"breath01a.i3d\"\n\
         commandblock 0\nwait 1000",
        |fixture| {
            fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
            fixture.write("Anims/alt.5ds", &synthetic_5ds(b"neck"));
        },
    );
    let (player, model) = presentation_tests::attach_player(&mut a.session, a.scene);
    let input = GameplayInputState::default();
    let mut sets = Vec::new();
    let mut weights = Vec::new();
    for bone in [b"base".as_slice(), b"neck", b"neck", b"base"] {
        let report = a.session.tick_gameplay(50, &input).unwrap();
        assert!(report.player_anim_ticked);
        assert!(a.session.gameplay_tick.mission_scripts.frontiers.is_empty());
        let slot = a.session.gameplay_tick.player_anim_blender.active_slot;
        weights.push(a.session.gameplay_tick.player_anim_blender.slot_weights[slot as usize]);
        sets.push(assert_clip(&a.session, model, slot, bone));
        assert!(a.human().runtime.move_anims.is_empty());
    }
    assert_ne!(sets[0], sets[1]);
    assert_eq!(sets[1], sets[2]);
    assert!(weights[2] > weights[1]);
    assert_eq!(sets[0], sets[3]);
    assert!(a
        .world()
        .human(player)
        .unwrap()
        .runtime
        .move_anims
        .is_empty());
    a.session.release_gameplay_tick_host().unwrap();
    for slot in 0..2 {
        assert_eq!(
            a.session
                .arena
                .original_model_driver_animation_set(model, slot)
                .unwrap(),
            None
        );
    }
    a.session.discard_terminal().unwrap();
    assert_eq!(
        a.session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn active_script_playback_keeps_its_slot_until_the_changed_motion_resumes() {
    let mut a = Actors::open_with_setup(
        "changeanim-explicit",
        "dim_flt 1\nperson_playanim 1,\"script.i3d\",0,SIMPLE,0\n\
         human_changeanim 1,\"breath01a.i3d\",\"alt.i3d\"\ncommandblock 0\n\
         commandblock 1\nperson_stopanim 1\ncommandblock 0\n\
         commandblock 1\nhuman_changeanim 1,\"breath01a.i3d\"\ncommandblock 0",
        |fixture| {
            fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
            fixture.write("Anims/alt.5ds", &synthetic_5ds(b"neck"));
            fixture.write("Anims/script.5ds", &synthetic_5ds(b"back2"));
        },
    );
    let (agent, model) = presentation_tests::attach_entity(&mut a.session, a.scene);
    make_live(a.world_mut(), agent);
    a.session.arena.set_frame_on(model.root(), 1).unwrap();
    let mut city = CityTickState::default();
    a.advance(1);
    assert!(a.session.script_controls_animation(model.root()));
    let script = assert_clip(&a.session, model, 0, b"back2");
    let report = tick_city_actors(&mut a.session, &mut city, 50).unwrap();
    assert_eq!(report.mission_humans_animated, 0);
    assert_eq!(assert_clip(&a.session, model, 0, b"back2"), script);
    assert!(city.script_locomotion.is_empty());
    for bone in [b"neck", b"base"] {
        a.advance(1);
        assert!(!a.session.script_controls_animation(model.root()));
        let report = tick_city_actors(&mut a.session, &mut city, 50).unwrap();
        assert_eq!(report.mission_humans_animated, 1);
        assert_clip(&a.session, model, 0, bone);
    }
    release_city_tick_state(&mut a.session, &mut city);
    a.finish();
}

#[test]
fn changed_name_and_catalog_key_can_share_a_set_without_sharing_an_actor_override() {
    let mut a = Actors::open_with_setup(
        "changeanim-alias",
        "human_changeanim 0,\"walk1.i3d\",\"outside.i3d\"\n\
         human_changeanim 1,\"breath01a.i3d\",\"WALK1.I3D\"\ncommandblock 0\n\
         commandblock 1\nhuman_changeanim 1,\"breath01a.i3d\",\"walk1.i3d\"\ncommandblock 0",
        |fixture| {
            fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
        },
    );
    let agent = a.agent;
    a.world_mut()
        .human_mut(agent)
        .unwrap()
        .change_anim(b"run1.i3d", b"before.i3d")
        .unwrap();
    let (_, model) = presentation_tests::attach_entity(&mut a.session, a.scene);
    assert!(a.human().runtime.move_anims.is_empty());
    a.session.arena.set_frame_on(model.root(), 1).unwrap();
    let mut city = CityTickState::default();
    let mut refs = Vec::new();
    for _ in 0..2 {
        a.advance(1);
        tick_city_actors(&mut a.session, &mut city, 50).unwrap();
        let set = assert_clip(&a.session, model, 0, b"base");
        assert_eq!(city.human_idle_anim_set, Some(set));
        assert_eq!(city.script_locomotion.len(), 1);
        refs.push(a.session.arena.animation_sets().ref_count(set).unwrap());
        assert_eq!(
            a.world().human(a.leader).unwrap().runtime.move_anims[0].name,
            "outside.i3d"
        );
        assert_eq!(a.human().runtime.move_anims.len(), 1);
    }
    assert_eq!(refs[0], refs[1]);
    release_city_tick_state(&mut a.session, &mut city);
    a.session.human_game_done_in_session(agent).unwrap();
    assert!(a.human().runtime.move_anims.is_empty());
    assert_eq!(
        a.world().human(a.leader).unwrap().runtime.move_anims.len(),
        1
    );
    a.finish();
}

#[test]
fn missing_clip_keeps_the_bound_set_and_host_failure_does_not_poison_the_name_cache() {
    let mut a = Actors::open_with_setup(
        "changeanim-missing",
        "human_changeanim 1,\"breath01a.i3d\",\"other.i3d\"\ncommandblock 0\n\
         commandblock 1\nhuman_changeanim 1,\"breath01a.i3d\",\"absent.i3d\"\ncommandblock 0\n\
         commandblock 1\nhuman_changeanim 1,\"breath01a.i3d\"\ncommandblock 0",
        |fixture| {
            fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
            fixture.write("Anims/other.5ds", &synthetic_5ds(b"neck"));
        },
    );
    let (agent, model) = presentation_tests::attach_entity(&mut a.session, a.scene);
    a.session.arena.set_frame_on(model.root(), 1).unwrap();
    let mut city = CityTickState::default();
    a.advance(1);
    tick_city_actors(&mut a.session, &mut city, 50).unwrap();
    let old = assert_clip(&a.session, model, 0, b"neck");
    let earlier = a
        .session
        .arena
        .original_model_animation_time(model, 0)
        .unwrap();
    a.advance(1);
    let report = tick_city_actors(&mut a.session, &mut city, 50).unwrap();
    assert_eq!(report.mission_humans_animated, 1);
    assert_eq!(assert_clip(&a.session, model, 0, b"neck"), old);
    assert_ne!(
        a.session
            .arena
            .original_model_animation_time(model, 0)
            .unwrap(),
        earlier
    );
    let human = a.world_mut().human_mut(agent).unwrap();
    assert!(human.change_anim(b"breath01a.i3d", b"\xff").is_err());
    assert_eq!(human.runtime.move_anims[0].name, "absent.i3d");
    human
        .change_anim(b"breath01a.i3d", "é.i3d".as_bytes())
        .unwrap();
    let before = city.script_locomotion.len();
    let error = tick_city_actors(&mut a.session, &mut city, 50).unwrap_err();
    assert!(error.contains("anim_cache.Create"), "{error}");
    assert_eq!(city.script_locomotion.len(), before);
    assert_eq!(assert_clip(&a.session, model, 0, b"neck"), old);
    a.advance(1);
    tick_city_actors(&mut a.session, &mut city, 50).unwrap();
    assert_eq!(
        Some(assert_clip(&a.session, model, 0, b"base")),
        city.human_idle_anim_set
    );
    release_city_tick_state(&mut a.session, &mut city);
    a.finish();
}

#[test]
fn nonhuman_register_skips_the_change_and_a_later_rebinding_selects_the_live_target() {
    let mut a = Actors::open(
        "changeanim-car",
        "findactor 2,\"sedan\"\nhuman_changeanim 2,\"walk1.i3d\",\"wrong.i3d\"\n\
         findactor 2,\"leader\"\nhuman_changeanim 2,\"walk1.i3d\",\"right.i3d\"\ncommandblock 0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [7., 0., 0.]);
    a.advance(1);
    assert!(a.human().runtime.move_anims.is_empty());
    assert_eq!(
        a.world().human(a.leader).unwrap().runtime.move_anims[0].name,
        "right.i3d"
    );
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}
