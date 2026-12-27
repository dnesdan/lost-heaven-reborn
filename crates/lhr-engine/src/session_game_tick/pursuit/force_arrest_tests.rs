use super::*;
use crate::human_actor::{ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER};
use crate::police_pursuit::{PolicePursuitInput, ARREST_EVASION_DURATION_MS};
use crate::police_state::forced_arrest::PatrolOrigin;

impl MissionLoadSession {
    // Let detector tests run the same road, pool, collision escalation and
    // dispatch as the pursuit tests. No staged sighting or police record.
    pub(in crate::mission_load_session) fn patrol_test_roads() -> Vec<u8> {
        encode_road_network(&streets())
    }

    pub(in crate::mission_load_session) fn assign_requested_cruiser(
        &mut self,
        scene: SceneKey,
    ) -> FrameKey {
        self.assign_requested_cruiser_at(scene, 20.0)
    }

    pub(in crate::mission_load_session) fn assign_requested_cruiser_at(
        &mut self,
        scene: SceneKey,
        progress: f32,
    ) -> FrameKey {
        assert_eq!(self.gameplay_tick.police.tier(), PoliceTier::Arrest);
        let frame = pooled_car(self, scene, car_state(&streets(), 1, 3, progress), true);
        self.update_police_response(self.game_inline.player_pos(), 16);
        assert_eq!(
            self.gameplay_tick.police_pursuers().next().unwrap().frame,
            frame
        );
        frame
    }

    pub(in crate::mission_load_session) fn dispatch_test_cruiser(
        &mut self,
        scene: SceneKey,
    ) -> FrameKey {
        let cruiser = car_state(&streets(), 1, 3, 20.0);
        let [x, y, z] = cruiser.pos;
        let frame = pooled_car(self, scene, cruiser, true);
        let start = [x, y, z - 5.0];
        let (car, own) = spawn_dummy_actor(self, scene, ACTOR_CAR, start, [0.0, 0.0, 1.0]);
        let hit = self.resolve_session_vehicle_move(start, [x, y, z - 3.8], 0.0, 10.0, car, own);
        assert_eq!(hit.vehicle_contact.unwrap().frame, frame);
        let rammed_police = self.rammed_police(Some(hit));
        assert!(rammed_police);
        let was_clear = self.gameplay_tick.police.tier() == PoliceTier::Clear;
        let event = self.prepare_police_response(rammed_police).tick(
            &mut self.gameplay_tick.police,
            PolicePursuitInput {
                enabled: true,
                dt_ms: 16,
                rammed_police,
                ..Default::default()
            },
            None,
        );
        assert_eq!(event.escalated_to, was_clear.then_some(PoliceTier::Arrest));
        assert_eq!(self.gameplay_tick.police.tier(), PoliceTier::Arrest);
        self.update_police_response([0.0; 3], 16);
        assert_eq!(
            self.gameplay_tick.police_pursuers().next().unwrap().frame,
            frame
        );
        frame
    }
}

fn register_player(s: &mut MissionLoadSession, scene: SceneKey) -> ActorReferenceId {
    let (player, _) = spawn_dummy_actor(s, scene, ACTOR_PLAYER, [0.0; 3], [0.0, 0.0, 1.0]);
    s.game_inline.set_player(Some(player));
    s.game_inline.set_player_pos([0.0; 3]);
    s.game_inline.set_init_frames(10);
    s.police_init.apply_game_init();
    assert!(s.police_init.apply_set_active(true, 0, false));
    assert!(s.police_init.add_person(player.identity(), None));
    player
}

#[test]
fn dispatched_city_driver_obeys_car_locks_and_the_live_motor_brake() {
    let f = fixture("patrol-brakes");
    let (mut s, scene, _) = open_gameplay_test_session(&f);
    register_player(&mut s, scene);
    s.traffic_car_statics.scipni_vcil = false;
    let frame = pooled_car(&mut s, scene, car_state(&streets(), 1, 3, 20.0), true);
    s.gameplay_tick
        .police
        .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
    s.update_police_response([0.0, 0.0, 40.0], 16);
    assert_eq!(
        s.gameplay_tick.police_pursuers().next().unwrap().frame,
        frame
    );
    let mut city = std::mem::take(&mut s.gameplay_tick.city_tick);
    let actor = city.traffic_cars[0].car_actor.unwrap();
    let start = city.traffic_cars[0].pos;
    let car = s
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_mut(actor)
        .unwrap();
    car.reset_script_controls().unwrap();
    car.lock_car(true).unwrap();
    city_tick::tick_city_actors(&mut s, &mut city, 50).unwrap();
    assert_eq!(city.traffic_cars[0].speed_mps, 0.0);
    assert_eq!(city.traffic_cars[0].pos, start);
    s.loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_mut(actor)
        .unwrap()
        .lock_car(false)
        .unwrap();
    city_tick::tick_city_actors(&mut s, &mut city, 50).unwrap();
    assert!((city.traffic_cars[0].speed_mps - 0.3).abs() < 1e-5);
    assert!(city.traffic_cars[0].pos[2] > start[2]);
    let car = s
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_mut(actor)
        .unwrap();
    car.set_destroy_motor(true).unwrap();
    city.traffic_cars[0].speed_mps = 5.0;
    let progress = city.traffic_cars[0].seg_progress;
    city_tick::tick_city_actors(&mut s, &mut city, 50).unwrap();
    let cruiser = &city.traffic_cars[0];
    assert!((cruiser.speed_mps - 4.3).abs() < 1e-5);
    assert!((cruiser.seg_progress - progress - 4.3 * 0.05).abs() < 1e-5);
    city.traffic_cars[0].speed_mps = 0.9;
    city_tick::tick_city_actors(&mut s, &mut city, 50).unwrap();
    assert!((city.traffic_cars[0].speed_mps - 1.2).abs() < 1e-5);
    s.gameplay_tick.city_tick = city;
    close(s);
}

#[test]
fn ordinary_pursuit_survives_manager_join_and_withdrawal_without_losing_the_witness() {
    let f = fixture("ordinary-patrol");
    let (mut s, scene, _) = open_gameplay_test_session(&f);
    s.enable_mise01_mission("MISE01", [0.0; 3], 0.0);
    let player = register_player(&mut s, scene);
    let id = player.identity();
    s.game_inline.set_game_time(10_000);
    let frame = s.dispatch_test_cruiser(scene);
    let patrol = s.ai_manager.police.patrol_action.as_ref().unwrap();
    assert_eq!(patrol.origin, PatrolOrigin::Ordinary);
    assert!(patrol.pursuing(player));
    assert!(patrol.recently_seen(player, 10_000));
    assert!(!s.police_init.has_force_arrest_flag_for_human(id));
    assert!(s.police_init.apply_force_arrest_for_human(id, true, true));
    s.tick_script_police(331);
    assert_eq!(
        s.ai_manager.police.patrol_action.as_ref().unwrap().origin,
        PatrolOrigin::Shared
    );
    assert!(s.police_init.del_person(id).is_some());
    s.tick_script_police(1);
    let patrol = s.ai_manager.police.patrol_action.as_ref().unwrap();
    assert_eq!(patrol.origin, PatrolOrigin::Ordinary);
    assert!(patrol.recently_seen(player, 10_001));
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Arrest);
    s.arena.set_frame_on(frame, 0).unwrap();
    s.update_police_response([0.0; 3], 16);
    assert!(s.ai_manager.police.patrol_action.is_none());
    assert_eq!(s.gameplay_tick.police_pursuers().count(), 0);
    close(s);
}

#[test]
fn dismounted_officers_are_witnesses_but_their_empty_cruiser_is_not() {
    let f = fixture("patrol-on-foot");
    let (mut s, scene, _) = open_gameplay_test_session(&f);
    let player = register_player(&mut s, scene);
    s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
    let car = pooled_car(&mut s, scene, car_state(&streets(), 1, 3, 5.0), true);
    s.gameplay_tick
        .police
        .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
    s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
    assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
    assert_eq!(s.gameplay_tick.hostile_visuals.len(), 2);
    let now = s.game_inline.get_game_time() as u32;
    let patrol = s.ai_manager.police.patrol_action.as_ref().unwrap();
    assert_eq!(patrol.origin, PatrolOrigin::Ordinary);
    assert!(patrol.pursuing(player));
    assert!(patrol.recently_seen(player, now));
    for officer in &s.gameplay_tick.hostile_visuals {
        s.arena.set_frame_on(officer.frame, 0).unwrap();
    }
    s.refresh_script_patrol();
    assert_eq!(s.gameplay_tick.police_pursuers().next().unwrap().frame, car);
    assert!(s.ai_manager.police.patrol_action.is_none());
    close(s);
}

#[test]
fn ramming_a_cruiser_keeps_the_response_after_the_manager_case_is_removed() {
    let f = fixture("manager-before-ram");
    let (mut s, scene, _) = open_gameplay_test_session(&f);
    let player = register_player(&mut s, scene);
    assert!(s
        .police_init
        .apply_force_arrest_for_human(player.identity(), true, true));
    s.tick_script_police(331);
    assert_eq!(
        s.ai_manager.police.patrol_action.as_ref().unwrap().origin,
        PatrolOrigin::ForceArrest
    );
    s.dispatch_test_cruiser(scene);
    assert_eq!(
        s.ai_manager.police.patrol_action.as_ref().unwrap().origin,
        PatrolOrigin::Shared
    );
    assert!(s.police_init.del_person(player.identity()).is_some());
    s.tick_script_police(1);
    let action = s.ai_manager.police.patrol_action.as_ref().unwrap();
    assert_eq!(action.origin, PatrolOrigin::Ordinary);
    assert!(action.pursuing(player));
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Arrest);
    close(s);
}

#[test]
fn firing_a_live_inventory_weapon_respects_the_script_chapter_manager() {
    use crate::inventory_system::GameItem;
    use crate::mission_load_session::game_tick::player_inventory::tests::with_player;

    for scene in ["MISE01", "mise20-galery", "mise08-hotel", "mise08-mesto"] {
        for active in [false, true] {
            with_player(|s| {
                s.enable_mise01_mission(scene, [0.0; 3], 0.0);
                s.police_init.apply_game_init();
                let player = s.game_inline.get_player().unwrap();
                if active {
                    assert!(s.police_init.apply_set_active(true, 0, false));
                    assert!(s.police_init.add_person(player.identity(), None));
                }
                let world = &mut s.loader.as_mut().unwrap().content.actors.world;
                let inventory = world
                    .human_mut(player)
                    .unwrap()
                    .inventory_mut()
                    .system_mut();
                *inventory.pocket_mut(0).unwrap() = GameItem::new(6, 6, 0);
                let input = GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..Default::default()
                };
                s.tick_gameplay(16, &input).unwrap();
                assert_eq!(s.gameplay_tick.combat.shots_fired, 1, "{scene}");
                let expected = if active {
                    PoliceTier::Shootout
                } else {
                    PoliceTier::Clear
                };
                assert_eq!(s.gameplay_tick.police.tier(), expected, "{scene}");
                if !active {
                    assert!(!s.has_police_response(), "{scene}");
                }
            });
        }
    }
}

#[test]
fn automatic_crimes_obey_the_live_chapter_manager_and_freeride_density() {
    let f = fixture("vm-police-activation");
    let (mut s, scene, _) = open_gameplay_test_session(&f);
    let player = register_player(&mut s, scene);
    let shot = PolicePursuitInput {
        enabled: true,
        dt_ms: 16,
        fired_weapon: true,
        ..Default::default()
    };
    s.enable_mise01_mission("MISE01", [0.0; 3], 0.0);
    s.dispatch_test_cruiser(scene);
    assert!(s.police_init.apply_set_active(false, 0, false));
    let disabled = s.prepare_police_response(true);
    assert_eq!(disabled, PoliceResponse::Disabled);
    let event = disabled.tick(&mut s.gameplay_tick.police, shot, None);
    assert!(!event.spawn_roadblock_requested);
    assert_eq!(event.escalated_to, None);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Clear);
    assert!(!s.has_police_response());
    assert_eq!(s.game_inline.get_player(), Some(player));
    s.enable_mise01_mission("freeride", [0.0; 3], 0.0);
    s.freeride_selection_adopted = true;
    s.freeride.police_density = 0.0;
    assert_eq!(s.prepare_police_response(true), PoliceResponse::Disabled);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Clear);
    s.freeride.police_density = 1.0;
    let response = s.prepare_police_response(false);
    assert_eq!(response, PoliceResponse::Automatic);
    assert_eq!(
        response
            .tick(&mut s.gameplay_tick.police, shot, None)
            .escalated_to,
        Some(PoliceTier::Shootout)
    );
    close(s);
}

#[test]
fn force_arrest_waits_for_the_record_timer_and_dispatches_a_real_patrol_until_evasion() {
    let f = fixture("force-arrest-patrol");
    let (mut s, scene, _) = open_gameplay_test_session(&f);
    let player = register_player(&mut s, scene);
    let id = player.identity();
    assert!(s.police_init.apply_force_arrest_for_human(id, true, true));
    s.game_inline.set_init_frames(9);
    s.tick_script_police(331);
    s.game_inline.set_init_frames(10);
    s.game_inline.set_cheats(1 << 6);
    s.tick_script_police(331);
    s.game_inline.set_cheats(0);
    assert_eq!(s.police_init.records_timer().time_ms(), 0);
    assert!(s.police_init.has_force_arrest_flag_for_human(id));
    s.tick_script_police(330);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Clear);
    s.tick_script_police(1);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Arrest);
    assert!(!s.police_init.has_filed_state_for_human(id));
    assert!(!s.police_init.has_pending_state_for_human(id));
    let action = s.ai_manager.police.patrol_action.as_ref().unwrap();
    assert!(!action.pursuing(player));
    assert!(!action.recently_seen(player, 0));

    let car = pooled_car(&mut s, scene, car_state(&streets(), 1, 3, 20.0), true);
    s.update_police_response([0.0; 3], 16);
    assert_eq!(s.gameplay_tick.police_pursuers().next().unwrap().frame, car);
    s.game_inline.set_game_time(1_000);
    s.refresh_script_patrol();
    s.tick_script_police(330);
    let action = s.ai_manager.police.patrol_action.as_ref().unwrap();
    assert!(action.pursuing(player));
    assert!(action.recently_seen(player, 2_999));
    assert!(!action.recently_seen(player, 3_000));
    assert!(s.police_init.is_arrest_state_for_human(id));
    assert!(s.police_init.apply_force_arrest_for_human(id, false, false));
    s.tick_script_police(330);
    assert!(s.police_init.human_record_alerted(id));
    assert!(s.police_init.is_arrest_state_for_human(id));
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Arrest);
    assert!(s.police_init.apply_force_arrest_for_human(id, true, false));
    s.gameplay_tick.police.tick(PolicePursuitInput {
        enabled: true,
        dt_ms: ARREST_EVASION_DURATION_MS,
        ..Default::default()
    });
    s.update_police_response([0.0; 3], 16);
    s.tick_script_police(330);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Clear);
    assert!(s.ai_manager.police.patrol_action.is_none());
    assert_eq!(s.gameplay_tick.police_pursuers().count(), 0);
    assert!(!s.police_init.has_filed_state_for_human(id));
    assert!(!s.police_init.human_record_alerted(id));
    assert!(!s.police_init.has_force_arrest_flag_for_human(id));
    close(s);
}

#[test]
fn force_arrest_unalerted_needs_local_police_and_cannot_redirect_an_entity_case() {
    let f = fixture("force-arrest-local");
    let (mut s, scene, _) = open_gameplay_test_session(&f);
    let player = register_player(&mut s, scene);
    let id = player.identity();
    let (other, _) = spawn_dummy_actor(&mut s, scene, ACTOR_ENTITY, [2.0; 3], [0.0, 0.0, 1.0]);
    assert!(s.police_init.add_person(other.identity(), None));
    assert!(s
        .police_init
        .apply_force_arrest_for_human(other.identity(), true, true));
    assert!(s.police_init.apply_force_arrest_for_human(id, true, true));
    assert!(s.police_init.apply_force_arrest_for_human(id, false, false));
    s.tick_script_police(331);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Clear);
    assert!(s
        .police_init
        .has_force_arrest_flag_for_human(other.identity()));
    assert!(s.police_init.human_record_alerted(id));
    s.police_init.release_script_arrest(player, false);
    assert!(s.police_init.apply_force_arrest_for_human(id, true, false));
    pooled_car(&mut s, scene, car_state(&streets(), 1, 3, 10.0), false);
    s.tick_script_police(330);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Clear);
    pooled_car(&mut s, scene, car_state(&streets(), 1, 3, 25.0), true);
    s.tick_script_police(330);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Arrest);
    s.ai_manager.police.stage(vec![], vec![], None);
    s.tick_script_police(1);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Clear);
    assert!(s.ai_manager.police.patrol_action.is_none());
    assert!(!s.police_init.has_force_arrest_flag_for_human(id));
    close(s);
}

#[test]
fn force_arrest_preserves_an_independent_pursuit_and_bust_progress() {
    let f = fixture("force-arrest-existing");
    let (mut s, scene, _) = open_gameplay_test_session(&f);
    let id = register_player(&mut s, scene).identity();
    s.gameplay_tick
        .police
        .restore_from_save(PoliceTier::Arrest.as_u8(), 0.7);
    s.gameplay_tick.police.tick(PolicePursuitInput {
        enabled: true,
        dt_ms: 500,
        nearest_officer_dist_m: Some(2.0),
        ..Default::default()
    });
    let before = s.gameplay_tick.police;
    assert!(before.arrest_progress() > 0.0);
    assert!(s.police_init.apply_force_arrest_for_human(id, true, true));
    s.tick_script_police(331);
    assert_eq!(s.gameplay_tick.police, before);
    assert!(s.police_init.del_person(id).is_some());
    s.tick_script_police(1);
    assert!(s.ai_manager.police.patrol_action.is_none());
    assert_eq!(s.gameplay_tick.police, before);
    s.gameplay_tick
        .police
        .restore_from_save(PoliceTier::Shootout.as_u8(), 0.5);
    assert!(s.police_init.add_person(id, None));
    assert!(s.police_init.apply_force_arrest_for_human(id, true, true));
    s.tick_script_police(330);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Shootout);
    s.police_init.apply_set_active(false, 0, false);
    s.tick_script_police(1);
    assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Shootout);
    close(s);
}
