use super::super::script_actions::tests as scene_actors;
use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
use super::*;
use crate::actor_world::{ACTSTATE_ACTIVE, ACTSTATE_INACTIVE};
use crate::ai_manager::AiPoliceAction;
use crate::mission_load_session::MissionOwnedCounts;
use crate::original_program::RuntimeFields;
use crate::scene_ownership::SceneKey;
use MissionHumanDamage::*;

#[path = "script_energy_tests.rs"]
mod scripted_death;

struct Encounter {
    session: MissionLoadSession,
    scene: SceneKey,
    player: ActorReferenceId,
    target: ActorReferenceId,
    frame: FrameKey,
    _fixture: TestFixture,
}

fn shot(power: f32, part: ShotHitPart) -> MissionHumanHit {
    MissionHumanHit::Shot {
        power,
        part,
        close_range: false,
    }
}

impl Encounter {
    fn open(tag: &str) -> Self {
        let fixture = TestFixture::new(tag);
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let player = scene_actors::add_player(&mut session, scene, [0.0; 3]);
        let (target, frame) = spawn_dummy_actor(
            &mut session,
            scene,
            ACTOR_ENTITY,
            [3.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        // Open does not run GameInit. Give each actor live banks, including
        // a player with two energy points per displayed life.
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        for (actor, value) in [(player, 200.0f32), (target, 100.0)] {
            world.state_mut_inner(actor).unwrap().set_alive(true);
            let human = world.human_mut(actor).unwrap();
            human.set_alive(true);
            human.set_wingman(-1, 0);
            human.runtime.car_action_time = -1;
            for property in HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R {
                human
                    .properties
                    .set_component_bits(property, value.to_bits());
                human
                    .current_properties
                    .set_component_bits(property, value.to_bits());
            }
        }
        Self {
            session,
            scene,
            player,
            target,
            frame,
            _fixture: fixture,
        }
    }

    fn world(&self) -> &ActorWorld {
        &self.session.loader.as_ref().unwrap().content.actors.world
    }

    fn world_mut(&mut self) -> &mut ActorWorld {
        &mut self.session.loader.as_mut().unwrap().content.actors.world
    }

    fn energy(&self, actor: ActorReferenceId) -> f32 {
        self.world()
            .human_property(actor, HUMAN_PROPERTY_ENERGY)
            .unwrap()
            .unwrap()
            .current
    }

    fn hit(&mut self, hit: MissionHumanHit) -> MissionHumanDamage {
        self.session
            .damage_mission_human(self.player, self.target, hit)
            .unwrap()
    }

    fn hit_player(&mut self, power: f32) -> MissionHumanDamage {
        self.session
            .damage_mission_human(self.target, self.player, shot(power, ShotHitPart::Body))
            .unwrap()
    }

    fn install(&mut self, source: &[u8]) {
        let (world, memory) = self
            .session
            .loader
            .as_mut()
            .unwrap()
            .content
            .script_actor_owners();
        world
            .with_program_dispatch_lease(self.target, ActorProgramKind::Entity, |_, program| {
                program.set_owner(Some(self.target)).unwrap();
                program
                    .set_source_code(Some(source), memory.unwrap())
                    .unwrap();
            })
            .unwrap();
    }

    fn fields(&self) -> &RuntimeFields {
        &self
            .world()
            .entity(self.target)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap()
            .fields
    }

    fn tick(&mut self) {
        let mut state = std::mem::take(&mut self.session.gameplay_tick.mission_scripts);
        let report = mission_script_tick::tick_mission_scripts_in_gameplay(
            &mut self.session,
            &mut state,
            50,
        )
        .unwrap();
        assert_eq!(report.total_isolated_actors, 0, "{:?}", state.frontiers);
        self.session.gameplay_tick.mission_scripts = state;
    }

    fn finish(mut self) {
        let mut state = std::mem::take(&mut self.session.gameplay_tick.mission_scripts);
        mission_script_tick::release_mission_script_tick_state(&mut self.session, &mut state);
        self.session.discard_terminal().unwrap();
        assert_eq!(
            self.session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

#[test]
fn shot_charges_one_live_bank_and_only_the_selected_limb() {
    let mut e = Encounter::open("hit-limb");
    let (player, target) = (e.player, e.target);
    e.world_mut().human_mut(target).unwrap().set_wingman(0, 1);
    e.world_mut()
        .set_human_property(target, HUMAN_PROPERTY_ENERGY_HAND_L, 2.0)
        .unwrap();
    assert_eq!(e.hit(shot(20.0, ShotHitPart::HandL)), Wounded);
    assert_eq!(e.hit(shot(20.0, ShotHitPart::LegR)), Wounded);
    assert_eq!(e.hit(shot(20.0, ShotHitPart::Head)), Wounded);
    let human = e.world().human(target).unwrap();
    assert_eq!(human.runtime.killer, Some(player));
    assert_eq!(
        human
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY_HAND_L),
        0.0
    );
    assert_eq!(
        human
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY_HAND_R),
        100.0
    );
    assert_eq!(
        human
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY_LEG_L),
        100.0
    );
    assert_eq!(
        human
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY_LEG_R),
        90.0
    );
    assert_eq!(e.energy(target), 54.0);
    assert_eq!(
        e.session.indicators.as_ref().unwrap().wingman_lives(0),
        Some(54)
    );
    assert_eq!(e.hit(MissionHumanHit::Stroke { power: 54.0 }), Killed);
    assert_eq!(
        e.session.indicators.as_ref().unwrap().wingman_lives(0),
        Some(0)
    );
    assert!(!e.world().human(target).unwrap().killed_by_shot());
    e.finish();
}

#[test]
fn close_range_uses_strict_world_distance_and_can_die_floor() {
    let mut e = Encounter::open("hit-range");
    let target = e.target;
    let hit = MissionHumanHit::Shot {
        power: 1.0,
        part: ShotHitPart::Body,
        close_range: true,
    };
    assert_eq!(e.hit(hit), Wounded);
    assert_eq!(e.energy(target), 99.0);
    e.session
        .arena
        .set_frame_position(e.frame, [2.99, 0.0, 0.0])
        .unwrap();
    e.session.arena.update_frame(e.frame).unwrap();
    e.session
        .gameplay_tick
        .mission_scripts
        .human_can_die
        .push((Some(target), false));
    assert_eq!(e.hit(hit), Wounded);
    assert_eq!(e.energy(target), 1.0);
    e.world_mut()
        .set_human_property(target, HUMAN_PROPERTY_ENERGY, 0.25)
        .unwrap();
    assert_eq!(e.hit(hit), Wounded);
    assert_eq!(e.energy(target), 0.25);
    e.session
        .gameplay_tick
        .mission_scripts
        .human_can_die
        .clear();
    assert_eq!(e.hit(hit), Killed);
    assert!(e.world().human(target).unwrap().killed_by_shot());
    assert_eq!(e.hit(hit), Ignored);
    assert_eq!(e.hit_player(10.0), Ignored);
    e.finish();
}

#[test]
fn rejected_inputs_and_protected_actors_keep_their_energy() {
    let mut e = Encounter::open("hit-protected");
    let (player, target) = (e.player, e.target);
    assert_eq!(
        e.session
            .damage_mission_human(player, player, shot(10.0, ShotHitPart::Body))
            .unwrap(),
        Ignored
    );
    for hit in [
        shot(f32::NAN, ShotHitPart::Body),
        shot(10.0, ShotHitPart::None),
        MissionHumanHit::Stroke { power: 0.0 },
        MissionHumanHit::Explosion { power: -1.0 },
    ] {
        assert_eq!(e.hit(hit), Ignored);
    }
    e.world_mut().human_mut(target).unwrap().human_type_mask = HUMAN_TYPE_FRIEND;
    e.session.game_inline.set_cheats(GAMEF_INVULNERABLE);
    assert_eq!(e.hit(shot(10.0, ShotHitPart::Body)), Ignored);
    assert_eq!(e.hit_player(10.0), Ignored);
    e.session.game_inline.set_cheats(0);
    e.world_mut()
        .player_mut(player)
        .unwrap()
        .set_controls_locked(true);
    assert_eq!(e.hit_player(10.0), Ignored);
    assert_eq!(e.energy(player), 200.0);
    assert_eq!(e.energy(target), 100.0);
    e.session.ai_manager.police.stage(
        vec![],
        vec![AiPoliceAction {
            suspect: Some(player),
            members: vec![],
        }],
        None,
    );
    assert_eq!(e.hit_player(10.0), Wounded);
    assert_eq!(e.energy(player), 190.0);
    assert_eq!(e.session.gameplay_tick.combat.player_health, 95);
    e.session.ai_manager.police.stage(vec![], vec![], None);
    e.finish();
}

#[test]
fn an_occupied_seat_only_accepts_unscaled_shot_power() {
    let mut e = Encounter::open("hit-car");
    let target = e.target;
    let (car, _) = scene_actors::add_car(&mut e.session, e.scene, [0.0; 3]);
    e.world_mut()
        .car_mut(car)
        .unwrap()
        .claim_seat(1, target)
        .unwrap();
    assert!(e
        .world_mut()
        .human_mut(target)
        .unwrap()
        .apply_intern_use_car(car, 1, 3));
    assert_eq!(e.hit(MissionHumanHit::Stroke { power: 20.0 }), Ignored);
    assert_eq!(e.hit(MissionHumanHit::Explosion { power: 20.0 }), Ignored);
    assert_eq!(e.hit(shot(20.0, ShotHitPart::Head)), Wounded);
    assert_eq!(e.energy(target), 80.0);
    assert!(e
        .world_mut()
        .human_mut(target)
        .unwrap()
        .apply_intern_from_car(true, true));
    e.world_mut().car_mut(car).unwrap().release_seat(target);
    scene_actors::remove_car(&mut e.session, car);
    e.finish();
}

#[test]
fn ai_receives_raw_attack_power_and_scaled_damage_only_for_an_existing_enemy() {
    use crate::ai_logs_fight_police::ENTITY_FACTION_MAFIOSO;
    let mut e = Encounter::open("hit-history");
    let (player, target) = (e.player, e.target);
    e.session.game_inline.advance_tick_counters(50);
    let ai = e
        .world_mut()
        .entity_mut(target)
        .unwrap()
        .game_init_state_mut();
    ai.faction = ENTITY_FACTION_MAFIOSO;
    ai.fight_modes.mode = 0;
    ai.fight_modes.modes[0].weight[4] = 50.0;
    ai.ghost.changed = false;
    assert_eq!(e.hit_player(10.0), Wounded);
    assert!(e
        .world()
        .entity(target)
        .unwrap()
        .game_init_state()
        .logs
        .logs
        .is_empty());
    assert_eq!(e.hit(shot(20.0, ShotHitPart::HandR)), Wounded);
    assert_eq!(e.energy(target), 94.0);
    let ai = e.world().entity(target).unwrap().game_init_state();
    assert!(ai.ghost.changed);
    assert_eq!(ai.logs.logs.len(), 1);
    let log = &ai.logs.logs[0];
    assert_eq!(log.character, Some(player));
    assert_eq!(log.relation, LOGREL_ENEMY);
    assert_eq!(log.damage_taken, 20.0);
    assert_eq!(log.damage_dealt, 0.0);
    assert_eq!(ai.fight_modes.modes[0].hit_stat, -10.0);
    let now = e.session.game_inline.advance_tick_counters(20) as u32;
    assert_eq!(
        e.session
            .damage_mission_human(target, player, shot(30.0, ShotHitPart::LegL))
            .unwrap(),
        Wounded
    );
    let ai = e.world().entity(target).unwrap().game_init_state();
    assert_eq!(ai.logs.logs.len(), 1);
    let log = &ai.logs.logs[0];
    assert_eq!(log.damage_dealt, 15.0);
    assert_eq!(log.damage_taken, 20.0);
    assert_eq!(log.event_time, now);
    assert_eq!(log.contact_end, now + 30_000);
    assert_eq!(log.encounters, 1);
    assert_eq!(ai.fight_modes.modes[0].hit_stat, -2.5);
    assert_eq!(e.world().human(target).unwrap().runtime.hits, 2.0);
    assert_eq!(e.world().human(player).unwrap().runtime.hits, 1.0);
    e.finish();
}

#[test]
fn only_a_local_driver_death_blocks_vehicle_orders() {
    for (tag, seat, net_direct, usable) in [
        ("hit-driver", 0, false, false),
        ("hit-remote", 0, true, true),
        ("hit-passenger", 1, false, true),
    ] {
        let mut e = Encounter::open(tag);
        let target = e.target;
        let (car, _) = scene_actors::add_car(&mut e.session, e.scene, [0.0; 3]);
        let (vehicle, services) = e.world_mut().car_and_services_mut(car).unwrap();
        vehicle.set_test_roadworthy_powertrain();
        assert!(vehicle.script_car_order_usable(services, || false).unwrap());
        vehicle.claim_seat(seat, target).unwrap();
        let human = e.world_mut().human_mut(target).unwrap();
        assert!(human.apply_intern_use_car(car, seat as i32, 3));
        human.runtime.net_direct = net_direct;
        assert_eq!(e.hit(shot(100.0, ShotHitPart::Body)), Killed);
        let (vehicle, services) = e.world_mut().car_and_services_mut(car).unwrap();
        assert_eq!(
            vehicle.script_car_order_usable(services, || false).unwrap(),
            usable
        );
        vehicle.release_seat(target);
        assert!(e
            .world_mut()
            .human_mut(target)
            .unwrap()
            .apply_intern_from_car(true, true));
        scene_actors::remove_car(&mut e.session, car);
        e.finish();
    }
}

#[test]
fn death_releases_owned_vehicle_locks_lightness_and_police_membership() {
    let mut e = Encounter::open("hit-death-owners");
    let target = e.target;
    let frame = e.frame;
    let (car, _) = scene_actors::add_car(&mut e.session, e.scene, [0.0; 3]);
    e.session.police_init.apply_set_active(true, 0, false);
    assert!(e
        .session
        .police_init
        .add_person(target.identity(), Some(car.identity())));
    assert!(crate::game_housekeeping::lightness_add_live(
        &mut e.session.game_lists,
        Some(target),
        Some(frame),
        crate::game_housekeeping::LIGHTNESSF_SUBTREE,
        [0.0; 3],
        &e.session.arena,
    ));
    let (vehicle, services) = e.world_mut().car_and_services_mut(car).unwrap();
    let car_locks = vehicle.car_lock_count();
    let vehicle_locks = vehicle.vehicle_lock_count();
    vehicle.lock_car(true).unwrap();
    vehicle.lock_vehicle(services, true).unwrap();
    let runtime = &mut e.world_mut().human_mut(target).unwrap().runtime;
    runtime.base_frame_key = Some(frame);
    runtime.locked_car = Some(car);
    runtime.locked_vehicle = Some(car);
    assert_eq!(e.hit(MissionHumanHit::Stroke { power: 100.0 }), Killed);
    let vehicle = e.world().car(car).unwrap();
    assert_eq!(vehicle.car_lock_count(), car_locks);
    assert_eq!(vehicle.vehicle_lock_count(), vehicle_locks);
    let runtime = &e.world().human(target).unwrap().runtime;
    assert_eq!(runtime.locked_car, None);
    assert_eq!(runtime.locked_vehicle, None);
    assert!(!e
        .session
        .game_lists
        .live_lightness
        .iter()
        .any(|entry| entry.frame == frame));
    assert!(e
        .session
        .police_init
        .del_person(target.identity())
        .is_none());
    scene_actors::remove_car(&mut e.session, car);
    e.finish();
}

#[test]
fn death_then_game_done_releases_the_shadow_once_and_retains_the_template() {
    use crate::game_collision::DynamicCollisionGrid;
    use crate::game_housekeeping::ShadowTemplateEntry;
    use crate::mission_load_session::human_player_game_init::tests::attach_human_rig;

    let mut e = Encounter::open("hit-shadow");
    let target = e.target;
    let rig = attach_human_rig(&mut e.session, e.scene, target);
    e.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -100.0,
            min_z: -100.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 20,
            height: 20,
        });
    let template = e
        .session
        .driver
        .create_shadow_frame(&mut e.session.arena, &e.session.resources, e.scene)
        .unwrap();
    e.session.game_lists.shadow_temp.push(ShadowTemplateEntry {
        model: template,
        name: None,
    });
    let before = e.session.owned_counts().unwrap();
    let init = e
        .session
        .human_game_init_in_session(e.scene, target, false)
        .unwrap();
    assert!(init.shadow_added);
    // GameInit retained the live model on behalf of the actor. Detaching
    // it from scene ownership does not make it an invalid combat target.
    assert!(e.world().human(target).unwrap().runtime.scene_detached);
    assert_eq!(e.session.resolve_live_actor_frame(target), Some(rig.root()));
    let shadow = e
        .world()
        .human(target)
        .unwrap()
        .runtime
        .shadow_frame
        .unwrap();
    assert_ne!(shadow, template);
    assert!(e.session.arena.frame(shadow).is_ok());
    assert!(e
        .session
        .game_lists
        .live_shadow_items
        .iter()
        .any(|entry| { entry.frame == rig.root() && entry.model == shadow }));

    assert_eq!(e.hit(shot(100.0, ShotHitPart::Body)), Killed);
    assert_eq!(e.world().human(target).unwrap().runtime.shadow_frame, None);
    assert!(e.session.arena.frame(shadow).is_err());
    assert!(e.session.game_lists.live_shadow_items.is_empty());
    assert!(e.world().human(target).unwrap().runtime.scene_detached);
    assert!(e.world().human(target).unwrap().holds_game_init_state());
    e.session.human_game_done_in_session(target).unwrap();
    assert!(!e.world().human(target).unwrap().runtime.scene_detached);
    assert!(!e.world().human(target).unwrap().holds_game_init_state());
    assert!(e.session.arena.frame(template).is_ok());
    let after = e.session.owned_counts().unwrap();
    assert_eq!(after.live_frames, before.live_frames);
    assert_eq!(after.poses, before.poses);
    assert_eq!(
        after.collision_dynamic_objects,
        before.collision_dynamic_objects
    );
    assert_eq!(after.driver_sound_frames, before.driver_sound_frames);
    e.finish();
}

#[test]
fn death_keeps_the_upper_collision_and_awards_the_live_bonus_only_once() {
    use crate::game_collision::{
        DynamicCollisionGrid, DynamicCollisionKey, DynamicCollisionObject, DYNCOLLF_UPPER,
        DYNCOLL_SPHERE,
    };
    let mut e = Encounter::open("hit-collision");
    let target = e.target;
    crate::game_housekeeping::score_set_on(
        e.session.game_inline.score_mut(),
        true,
        &mut mission_script_tick::IndicatorsBonusSink(e.session.indicators.as_mut().unwrap()),
    );
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_score_bonus(true);
    e.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -5.0,
            min_z: -5.0,
            cell_size_x: 1.0,
            cell_size_z: 1.0,
            width: 10,
            height: 10,
        });
    for (slot, flags) in [0, DYNCOLLF_UPPER].into_iter().enumerate() {
        let mut object = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
            actor: target,
            slot: slot as u32,
        });
        object.kind = DYNCOLL_SPHERE;
        object.flags = flags;
        object.sphere_pos = [3.0, 0.5 + slot as f32, 0.0];
        object.sphere_radius = 0.2;
        e.session.collision.dyn_insert(&mut object).unwrap();
        assert!(object.in_cell());
        e.world_mut()
            .human_mut(target)
            .unwrap()
            .runtime
            .coll_objects[slot] = Some(object);
    }
    let lethal = shot(100.0, ShotHitPart::Body);
    assert_eq!(e.hit(lethal), Killed);
    assert_eq!(e.hit(lethal), Ignored);
    assert_eq!(e.session.game_inline.score().get_score(), 500);
    assert_eq!(e.session.indicators.as_ref().unwrap().bonus_count(), 500);
    let human = e.world().human(target).unwrap();
    assert!(!human.colls_active());
    assert!(!human.runtime.colls_active);
    for slot in 0..2 {
        let mut object = e
            .world_mut()
            .human_mut(target)
            .unwrap()
            .runtime
            .coll_objects[slot]
            .take()
            .unwrap();
        assert_eq!(object.in_cell(), slot == 1);
        e.session.collision.dyn_erase(&mut object).unwrap();
    }
    e.session.collision.delete_colls_level().unwrap();
    e.finish();
}

#[test]
fn exhausted_death_dispatch_is_isolated_and_the_actor_still_retires() {
    let mut e = Encounter::open("hit-no-budget");
    let target = e.target;
    e.install(b"commandblock 1\ndim_flt 1\ncommandblock 0\nlabel parked\nwait 10000\ngoto parked\nevent death\nlet flt[0] = 1\nreturn");
    e.tick();
    let mut state = std::mem::take(&mut e.session.gameplay_tick.mission_scripts);
    let mut report = MissionScriptTickReport::default();
    let result = e
        .session
        .damage_mission_human_explosion(&mut state, &mut report, None, target, 100.0)
        .unwrap();
    assert_eq!(result, Killed);
    assert_eq!(report.newly_isolated_actors, 1);
    assert_eq!(report.total_isolated_actors, 1);
    assert_eq!(state.frontiers[0].actor, target);
    assert!(state.frontiers[0].reason.contains("budget"));
    assert_eq!(e.fields().floats.as_deref().unwrap()[0], 0.0);
    assert!(e.world().actor_dead(target).unwrap());
    assert_eq!(
        e.world().actor_act_state_word(target).unwrap(),
        ACTSTATE_NONE
    );
    assert_eq!(e.world().human(target).unwrap().runtime.killer, None);
    e.session.gameplay_tick.mission_scripts = state;
    e.finish();
}

#[test]
fn hit_animation_suppression_does_not_hide_the_terminal_reaction() {
    let mut e = Encounter::open("hit-reaction");
    let target = e.target;
    e.session
        .gameplay_tick
        .city_tick
        .mission_humans
        .push(city_tick::ActiveMissionHumanState {
            actor: target,
            frame: e.frame,
            is_player: false,
            bound_idle_anim: true,
            defeated: false,
            hit_anim_ms: 0,
        });
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_no_anim_hit(true);
    assert_eq!(e.hit(MissionHumanHit::Stroke { power: 5.0 }), Wounded);
    assert_eq!(
        e.session.gameplay_tick.city_tick.mission_humans[0].hit_anim_ms,
        0
    );
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_no_anim_hit(false);
    assert_eq!(e.hit(MissionHumanHit::Stroke { power: 5.0 }), Wounded);
    assert!(e.session.gameplay_tick.city_tick.mission_humans[0].hit_anim_ms > 0);
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_no_anim_hit(true);
    assert_eq!(e.hit(MissionHumanHit::Stroke { power: 90.0 }), Killed);
    let reaction = &e.session.gameplay_tick.city_tick.mission_humans[0];
    assert!(reaction.defeated);
    assert_eq!(reaction.hit_anim_ms, 0);
    assert!(!reaction.bound_idle_anim);
    e.finish();
}

#[test]
fn rejected_hits_leave_theft_running_and_an_accepted_hit_cancels_the_live_action() {
    let mut e = Encounter::open("hit-theft");
    let player = e.player;
    let (car, car_frame) = scene_actors::add_car(&mut e.session, e.scene, [0.0; 3]);
    e.world_mut()
        .human_mut(player)
        .unwrap()
        .begin_car_theft(car, 1200);
    e.session.gameplay_tick.lockpick = Some(super::super::LockpickState {
        player_actor: player,
        car_actor: car,
        car_frame,
        elapsed_ms: 100,
        duration_ms: 1200,
    });
    e.session.police_init.apply_set_active(true, 0, false);
    e.session.police_init.add_person(player.identity(), None);
    e.session
        .police_init
        .set_car_steal(player.identity(), true, false);
    e.session.indicators.as_mut().unwrap().add_flags(INDF_THIEF);
    e.session.game_inline.set_cheats(GAMEF_INVULNERABLE);
    assert_eq!(e.hit_player(12.0), Ignored);
    assert!(e.session.gameplay_tick.lockpick.is_some());
    assert!(e
        .session
        .police_init
        .has_car_steal_flag_for_human(player.identity()));
    e.session.game_inline.set_cheats(0);
    assert_eq!(e.hit_player(12.0), Wounded);
    assert!(e.session.gameplay_tick.lockpick.is_none());
    assert!(!e
        .session
        .police_init
        .has_car_steal_flag_for_human(player.identity()));
    assert!(!e.session.indicators.as_ref().unwrap().is_shown(INDF_THIEF));
    let human = e.world().human(player).unwrap();
    assert_eq!(human.runtime.stealing_car, None);
    assert_eq!(human.runtime.action_time, -1);
    assert_ne!(human.action_state(), HUMAN_ACTION_STEAL);
    scene_actors::remove_car(&mut e.session, car);
    e.finish();
}

#[test]
fn player_mortality_is_checked_before_game_over_and_hud_zero() {
    let mut e = Encounter::open("hit-player-floor");
    let player = e.player;
    e.session
        .gameplay_tick
        .mission_scripts
        .human_can_die
        .push((Some(player), false));
    assert_eq!(e.hit_player(250.0), Wounded);
    assert_eq!(e.energy(player), 1.0);
    assert_eq!(e.session.gameplay_tick.combat.player_health, 1);
    assert_eq!(e.session.indicators.as_ref().unwrap().lives(), 1);
    assert!(!e.session.gameplay_tick.combat.game_over);
    assert!(e.session.gameplay_tick.combat.low_hp_danger);
    assert!(e.world().actor_alive(player).unwrap());
    e.session
        .gameplay_tick
        .mission_scripts
        .human_can_die
        .clear();
    assert_eq!(e.hit_player(1.0), Killed);
    assert_eq!(e.energy(player), 0.0);
    assert_eq!(e.session.gameplay_tick.combat.player_health, 0);
    assert_eq!(e.session.indicators.as_ref().unwrap().lives(), 0);
    assert!(e.session.gameplay_tick.combat.game_over);
    assert!(!e.session.gameplay_tick.combat.low_hp_danger);
    assert_eq!(e.session.camera_runtime.mode(), CAMERA_DEATH);
    assert!(e.world().actor_dead(player).unwrap());
    assert_eq!(e.hit_player(1.0), Ignored);
    e.finish();
}

#[test]
fn scripted_healing_updates_combat_before_the_next_hit_without_healing_idle_frames() {
    let mut e = Encounter::open("hit-first-aid");
    e.install(b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_setproperty 0,100,Energy\ncommandblock 0\nlabel parked\nwait 10000\ngoto parked");
    assert_eq!(e.hit_player(55.0), Wounded);
    assert_eq!(e.energy(e.player), 145.0);
    assert_eq!(e.session.gameplay_tick.combat.player_health, 72);
    e.tick();
    assert_eq!(e.energy(e.player), 200.0);
    assert_eq!(e.session.gameplay_tick.combat.player_health, 100);
    assert_eq!(e.session.indicators.as_ref().unwrap().lives(), 100);
    assert_eq!(e.hit_player(55.0), Wounded);
    assert_eq!(e.session.gameplay_tick.combat.player_health, 72);
    assert!(e.session.damage_host_player(5).unwrap());
    assert_eq!(e.energy(e.player), 135.0);
    e.tick();
    assert_eq!(e.session.gameplay_tick.combat.player_health, 67);
    e.finish();
}

#[test]
fn host_hit_script_first_aid_and_death_share_one_energy_bank() {
    let mut e = Encounter::open("host-hit-property");
    e.install(
        concat!(
            "commandblock 1\ndim_act 1\ndim_flt 2\ngetactiveplayer 0\n",
            "human_getproperty 0,0,Energy\nhuman_setproperty 0,90,Energy\n",
            "human_getproperty 0,1,Energy\ncommandblock 0\nwait 5000",
        )
        .as_bytes(),
    );
    assert!(e.session.damage_host_player(30).unwrap());
    assert_eq!(e.energy(e.player), 140.0);
    assert_eq!(e.session.indicators.as_ref().unwrap().lives(), 70);
    e.tick();
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[70.0, 90.0]);
    assert_eq!(e.energy(e.player), 180.0);
    assert_eq!(e.session.gameplay_tick.combat.player_health, 90);
    assert_eq!(e.session.heal_host_player(50).unwrap(), 10);
    assert_eq!(e.energy(e.player), 200.0);
    assert!(e.session.damage_host_player(100).unwrap());
    assert!(e.world().actor_dead(e.player).unwrap());
    assert_eq!(e.session.camera_runtime.mode(), CAMERA_DEATH);
    assert_eq!(e.session.indicators.as_ref().unwrap().lives(), 0);
    assert!(!e.session.damage_host_player(1).unwrap());
    e.finish();
}

#[test]
fn death_runs_the_victims_event_once_without_a_second_clock_step() {
    let mut e = Encounter::open("hit-death");
    let target = e.target;
    e.install(b"commandblock 1\ndim_flt 1\nlet flt[0] = 0\ncommandblock 0\nlabel parked\nwait 10000\ngoto parked\nevent death\nlet flt[0] = flt[0] + 1\nreturn");
    e.tick();
    let now = e.session.game_inline.get_game_time();
    assert_eq!(e.fields().floats.as_deref().unwrap()[0], 0.0);
    assert_eq!(e.hit(shot(100.0, ShotHitPart::Body)), Killed);
    assert_eq!(e.fields().floats.as_deref().unwrap()[0], 1.0);
    assert_eq!(e.session.game_inline.get_game_time(), now);
    assert_eq!(e.session.gameplay_tick.mission_scripts.tick_count, 1);
    assert_eq!(
        e.world().actor_act_state_word(target).unwrap(),
        ACTSTATE_NONE
    );
    assert!(!e.world().actor_alive(target).unwrap());
    assert!(e.world().actor_dead(target).unwrap());
    assert!(e.world().human(target).unwrap().runtime.dead);
    assert_eq!(e.hit(shot(100.0, ShotHitPart::Body)), Ignored);
    e.tick();
    assert_eq!(e.fields().floats.as_deref().unwrap()[0], 1.0);
    e.finish();
}

#[test]
fn a_pending_hit_event_keeps_its_stack_when_the_same_bullet_is_lethal() {
    let mut e = Encounter::open("hit-death-busy");
    let target = e.target;
    e.install(
        concat!(
            "commandblock 1\ndim_flt 2\ncommandblock 0\nlabel parked\nwait 10000\ngoto parked\n",
            "event hit_from_player\nlet flt[0] = 1\nreturn\n",
            "event death\nlet flt[1] = 1\nreturn",
        )
        .as_bytes(),
    );
    e.tick();
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_human_flag(HUMANF_EVENT_HIT_FROM_PLAYER);
    assert_eq!(e.hit(shot(100.0, ShotHitPart::Body)), Killed);
    // SetEvent(DEATH) reports Busy. The two process calls still service
    // the event that actually owns the return address.
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 0.0]);
    assert!(e.fields().gosub_stack.len() <= 1);
    assert!(e.world().actor_dead(target).unwrap());
    assert!(e.session.gameplay_tick.mission_scripts.frontiers.is_empty());
    e.finish();
}

#[test]
fn stale_references_fail_before_changing_a_live_actor_or_losing_script_state() {
    let mut e = Encounter::open("hit-stale");
    let (player, target) = (e.player, e.target);
    e.session
        .gameplay_tick
        .mission_scripts
        .human_can_die
        .push((Some(target), false));
    for (from, to) in [
        (ActorReferenceId::from_existing(player.identity()), target),
        (player, ActorReferenceId::from_existing(target.identity())),
    ] {
        assert!(e
            .session
            .damage_mission_human(from, to, shot(20.0, ShotHitPart::Head))
            .is_err());
    }
    assert_eq!(e.energy(target), 100.0);
    assert_eq!(e.world().human(player).unwrap().runtime.hits, 0.0);
    assert_eq!(
        e.session.gameplay_tick.mission_scripts.human_can_die,
        vec![(Some(target), false)]
    );
    e.finish();
}

#[test]
fn player_hit_wakes_an_inactive_entity_without_nesting_an_active_event() {
    let mut e = Encounter::open("hit-wake");
    let target = e.target;
    e.install(b"commandblock 1\ndim_flt 1\nlet flt[0] = 0\ncommandblock 0\nlabel parked\nwait 10000\ngoto parked\nevent hit_from_player\nlet flt[0] = flt[0] + 1\nreturn");
    e.tick();
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_human_flag(HUMANF_EVENT_HIT_FROM_PLAYER);
    e.world_mut()
        .set_actor_act_state(target, ACTSTATE_INACTIVE, Some(&mut false))
        .unwrap();
    *e.session.game_inline.act_state_changed_mut() = false;
    assert_eq!(e.hit(shot(10.0, ShotHitPart::Body)), Wounded);
    assert!(e.session.game_inline.act_state_changed());
    assert_eq!(
        e.world().actor_act_state_word(target).unwrap(),
        ACTSTATE_ACTIVE
    );
    assert_eq!(e.fields().gosub_stack.len(), 1);
    assert_eq!(e.hit(shot(10.0, ShotHitPart::Body)), Wounded);
    assert_eq!(e.fields().gosub_stack.len(), 1);
    for _ in 0..3 {
        e.tick();
    }
    assert_eq!(e.fields().floats.as_deref().unwrap()[0], 1.0);
    e.finish();
}
