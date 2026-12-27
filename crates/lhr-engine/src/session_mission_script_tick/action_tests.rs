use super::*;
use crate::entity_actor::{EntityProcessState, EntityState};
use crate::frame_transform::FrameKey;
use crate::game_definition_tables::{GameDefinitionTables, ITEM_DEFINITION_STRIDE};
use crate::human_actor::{
    HumanState, HUMAN_ACTION_CAR, HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_SPEED,
};
use crate::mission_load_session::{
    collision_response::wall_at_five, game_tick::script_actions::tests as scene_actors,
};
use crate::original_program::RuntimeFields;

mod human_actions {
    include!("human_action_tests.rs");
}
mod event_jobs {
    include!("event_job_tests.rs");
}
mod human_changeanim {
    include!("human_changeanim_tests.rs");
}
mod recorded_humans {
    include!("recorded_human_tests.rs");
}
mod drive_actions {
    include!("drive_action_tests.rs");
}
mod control_actions {
    include!("control_action_tests.rs");
}
mod weapon_models {
    include!("weapon_model_tests.rs");
}
mod entity_control {
    include!("entity_control_tests.rs");
}
mod waypoint_tests {
    include!("waypoint_tests.rs");
}
pub(super) use waypoint_tests::script_web;

struct Actors {
    session: MissionLoadSession,
    state: MissionScriptTickState,
    scene: SceneKey,
    agent: ActorReferenceId,
    leader: ActorReferenceId,
    _fixture: ScriptTestFixture,
}

// Open alone deliberately does not run GameInit. Give each synthetic human
// the same live banks the action controller reads after human initialization.
pub(super) fn make_live(world: &mut ActorWorld, actor: ActorReferenceId) {
    world.state_mut_inner(actor).unwrap().set_alive(true);
    let human = world.human_mut(actor).unwrap();
    human.set_alive(true);
    human.set_wingman(-1, 0);
    human.runtime.car_action_time = -1;
    for (property, value) in [
        (HUMAN_PROPERTY_SPEED, 1.0f32),
        (HUMAN_PROPERTY_ENERGY, 100.0),
    ] {
        human
            .properties
            .set_component_bits(property, value.to_bits());
        human
            .current_properties
            .set_component_bits(property, value.to_bits());
    }
}

fn synthetic_firearm(power: f32) -> GameDefinitionTables {
    let mut bytes = vec![0u8; ITEM_DEFINITION_STRIDE * 12];
    let record = &mut bytes[ITEM_DEFINITION_STRIDE * 8..ITEM_DEFINITION_STRIDE * 9];
    record[0x24..0x2b].copy_from_slice(b"gun.4ds");
    for (offset, word) in [
        (0x20, 0x20u32),
        (0x5c, 1),
        (0x60, 2),
        (0x64, 12),
        (0x70, 4.0f32.to_bits()),
        (0x74, 12.0f32.to_bits()),
        (0x78, power.to_bits()),
        (0x8c, 0),
        (0x90, 100),
        (0x94, 1),
        (0x98, 150),
        (0x9c, 3),
    ] {
        record[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }
    let shotgun = ITEM_DEFINITION_STRIDE * 11;
    bytes.copy_within(
        ITEM_DEFINITION_STRIDE * 8..ITEM_DEFINITION_STRIDE * 9,
        shotgun,
    );
    bytes[shotgun + 0x5c..shotgun + 0x60].copy_from_slice(&2u32.to_le_bytes());
    GameDefinitionTables::with_item_table_for_test(bytes, 12)
}

impl Actors {
    fn open(tag: &str, commands: &str) -> Self {
        Self::open_with_setup(tag, commands, |_| {})
    }

    fn open_with_setup(tag: &str, commands: &str, setup: impl FnOnce(&ScriptTestFixture)) -> Self {
        Self::open_with_orders(tag, commands, b"commandblock 1\ncommandblock 0", setup)
    }

    fn open_with_orders(
        tag: &str,
        commands: &str,
        leader: &[u8],
        setup: impl FnOnce(&ScriptTestFixture),
    ) -> Self {
        let fixture = ScriptTestFixture::new(tag);
        let source = format!(
            "commandblock 1\ndim_act 3\nfindactor 0,\"leader\"\nfindactor 1,\"agent\"\n{commands}"
        );
        let mut body = entity_actor_chunks(b"agent", b"orders", source.as_bytes());
        body.extend(entity_actor_chunks(b"leader", b"other", leader));
        let frames = four_ds(&[dummy_frame_at(b"destination", [13.0, 0.0, 9.0])]);
        fixture.write_mission("mise07", &frames, &scene2(&body));
        setup(&fixture);
        if tag == "npc-vehicle-cover" {
            fixture.write("Models/cover.4ds", &scene_actors::cover_mesh());
        }
        if commands.contains("_talk ") {
            let silence =
                crate::session_vehicle_audio_bridge::tests::make_pcm16_wav(8000, &[0; 800]);
            fixture.write("sounds/00001234.wav", &silence);
        }
        let (mut session, scene) = open_test_mission(&fixture, "mise07");
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let ids: Vec<_> = world
            .owned_actor_references()
            .filter(|&id| world.entity(id).is_ok())
            .collect();
        let [agent, leader] = <[_; 2]>::try_from(ids).unwrap();
        for actor in [agent, leader] {
            make_live(world, actor);
            world
                .store_entity_process_state(
                    actor,
                    &EntityProcessState {
                        process_flags: 0x10,
                        visibility_bits: 0x41,
                        shut_up: 0,
                    },
                )
                .unwrap();
        }
        let mut actors = Self {
            session,
            scene,
            state: MissionScriptTickState::new(),
            agent,
            leader,
            _fixture: fixture,
        };
        actors.place(agent, [0.0; 3]);
        actors.place(leader, [6.0, 0.0, 0.0]);
        actors
    }

    fn world(&self) -> &ActorWorld {
        &self.session.loader.as_ref().unwrap().content.actors.world
    }

    fn world_mut(&mut self) -> &mut ActorWorld {
        &mut self.session.loader.as_mut().unwrap().content.actors.world
    }

    fn frame(&self, actor: ActorReferenceId) -> FrameKey {
        FrameKey(
            self.world()
                .state(actor)
                .unwrap()
                .frame_id()
                .unwrap()
                .identity(),
        )
    }

    fn place(&mut self, actor: ActorReferenceId, pos: [f32; 3]) {
        let frame = self.frame(actor);
        self.session.arena.set_frame_position(frame, pos).unwrap();
        self.session.arena.update_frame(frame).unwrap();
    }

    fn position(&mut self) -> [f32; 3] {
        let frame = self.frame(self.agent);
        self.session.arena.frame_world_position(frame).unwrap()
    }

    fn entity(&self) -> &EntityState {
        self.world().entity(self.agent).unwrap()
    }

    fn human(&self) -> &HumanState {
        self.world().human(self.agent).unwrap()
    }

    fn fields(&self) -> &RuntimeFields {
        &self.entity().program().unwrap().runtime().unwrap().fields
    }

    fn energy(&self, actor: ActorReferenceId) -> f32 {
        self.world()
            .human_property(actor, HUMAN_PROPERTY_ENERGY)
            .unwrap()
            .unwrap()
            .current
    }

    fn ammo(&self) -> (i32, i32) {
        let item = self.human().inventory().right_hand();
        (item.ammo_loaded(), item.ammo_spare())
    }

    fn tick(&mut self) -> MissionScriptTickReport {
        tick_mission_scripts_in_gameplay(&mut self.session, &mut self.state, 50).unwrap()
    }

    fn advance(&mut self, ticks: usize) {
        for _ in 0..ticks {
            let report = self.tick();
            assert_eq!(
                report.total_isolated_actors, 0,
                "{:?}",
                self.state.frontiers
            );
        }
    }

    fn release(&mut self) {
        release_mission_script_tick_state(&mut self.session, &mut self.state);
        assert!(self.session.ai_manager.follow.groups().is_empty());
        let init = self.entity().game_init_state();
        assert!(init.action_manager.is_empty());
        assert_eq!(init.script_speech, None);
        assert_eq!(init.script_passenger, None);
        assert_eq!(self.human().velocity(), [0.0; 3]);
    }

    fn finish(mut self) {
        self.release();
        self.session.definition_tables.unload().unwrap();
        self.session.discard_terminal().unwrap();
        assert_eq!(
            self.session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

#[test]
fn actor_angle_reads_live_world_direction_and_preserves_a_missing_targets_result() {
    let mut a = Actors::open(
        "npc-angle",
        "dim_flt 4\nlet flt[3] = 71\ngetangleactortoactor 1,2,3\n\
        getangleactortoactor -1,0,3\ngetangleactortoactor 1,0,0\ncommandblock 0\n\
        commandblock 1\ngetangleactortoactor 1,0,1\ncommandblock 0\n\
        commandblock 1\ngetangleactortoactor 1,0,2\ncommandblock 0",
    );
    let (agent, leader) = (a.agent, a.leader);
    let frame = a.frame(agent);
    a.session.arena.set_frame_direction(frame, [0.0, 0.0, 1.0], 0.0).unwrap();
    a.session.arena.update_frame(frame).unwrap();
    a.place(leader, [0., 0., 5.]);
    a.advance(1);
    a.place(leader, [0., 5., 0.]);
    a.advance(1);
    a.place(leader, [0., 0., -5.]);
    a.advance(1);
    let values = a.fields().floats.as_deref().unwrap();
    for (&actual, expected) in values.iter().zip([0.0, 90.0, 180.0, 71.0]) {
        assert!((actual - expected).abs() < 0.001, "{values:?}");
    }
    a.finish();
}

#[test]
fn live_entity_button_follows_the_frame_and_sends_use_ab_instead_of_the_caption_id() {
    let mut a = Actors::open(
        "npc-button",
        "dim_flt 1\nhuman_createab 1\ncommandblock 0\n\
        label idle\nwait 30000\ngoto idle\n\
        event use_AB, 2014\ncommandblock 1\nhuman_eraseab 1\nlet flt[0] = 9\ncommandblock 0\nreturn",
    );
    let player = scene_actors::add_player(&mut a.session, a.scene, [0.0; 3]);
    a.world_mut().state_mut_inner(player).unwrap().set_alive(true);
    a.world_mut().human_mut(player).unwrap().set_alive(true);
    let agent = a.agent;
    a.place(agent, [5.0, 0.0, 0.8]);
    let tick = |a: &mut Actors, press| {
        let result = a.session.tick_gameplay(16, &GameplayInputState {
            enter_exit_car_pressed: press, ..Default::default()
        }).unwrap();
        assert_eq!(result.mission_scripts.total_isolated_actors, 0, "{:?}", a.session.gameplay_tick.mission_scripts.frontiers);
    };
    tick(&mut a, false);
    tick(&mut a, true);
    assert_eq!(a.session.gameplay_tick.detector_action_id(), None);
    assert_eq!(a.fields().floats.as_deref().unwrap(), &[0.0]);
    a.place(agent, [0.0, 0.0, 0.8]);
    tick(&mut a, false);
    assert_eq!(a.session.gameplay_tick.detector_action_id(), Some(2014));
    tick(&mut a, true);
    tick(&mut a, false);
    tick(&mut a, false);
    assert_eq!(a.fields().floats.as_deref().unwrap(), &[9.0]);
    assert_eq!(a.session.gameplay_tick.detector_action_id(), None);
    a.session.release_gameplay_tick_host().unwrap();
    a.finish();
}

#[test]
fn live_follow_reuses_one_job_tracks_the_leader_and_resumes_after_arrival() {
    let mut a = Actors::open(
        "npc-follow",
        "dim_frm 1\nfindframe 0,\"destination\"\n\
        setaipriority 25\nhuman_returnfrompanic 0,1\n\
        enemy_action_follow 0,2,target,0,nonext\nentity_stop",
    );
    let agent = a.agent;
    scene_actors::assert_no_spare_hostile(&mut a.session);
    a.advance(1);
    scene_actors::assert_no_spare_hostile(&mut a.session);
    assert_eq!(a.fields().ai_priority(), 0.75);
    assert_eq!(a.world().entity(a.leader).unwrap().ai_flags(), 0x40);
    assert_eq!(a.fields().program_counter(), 8);
    assert_eq!(a.position(), [0.25, 0.0, 0.0]);
    assert_eq!(a.human().velocity(), [5.0, 0.0, 0.0]);
    assert_eq!(a.world().state(agent).unwrap().pos(), [0.25, 0.0, 0.0]);
    assert_eq!(a.human().runtime.pos, [0.25, 0.0, 0.0]);
    assert_eq!(a.entity().script_flags() & 0x1814, 0x1804);
    let groups = a.session.ai_manager.follow.groups();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].leader, Some(a.leader));
    assert_eq!(groups[0].followers, [agent]);
    assert_eq!(groups[0].destination(), Some([13.0, 0.0, 9.0]));
    a.world_mut()
        .set_human_property(agent, HUMAN_PROPERTY_SPEED, 0.5)
        .unwrap();
    a.advance(1);
    assert_eq!(a.position(), [0.375, 0.0, 0.0]);
    a.world_mut()
        .set_human_property(agent, HUMAN_PROPERTY_SPEED, 1.0)
        .unwrap();
    a.advance(50);
    assert!((a.position()[0] - 4.0).abs() < 0.002);
    assert_eq!(a.human().velocity(), [0.0; 3]);
    assert_ne!(a.entity().script_flags() & 0x10, 0);
    a.place(a.leader, [4.0, 0.0, 9.0]);
    a.advance(1);
    assert!(a.position()[2] > 0.24);
    assert!(a.human().dir()[2] > 0.99);
    assert_eq!(a.entity().script_flags() & 0x10, 0);
    assert_eq!(a.fields().program_counter(), 8);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.finish();
}

#[test]
fn follow_return_releases_membership_and_does_not_restart_when_the_leader_walks_away() {
    for flags in ["return", "return,nolink"] {
        let mut a = Actors::open(
            "npc-follow-return",
            &format!(
                "dim_flt 1\nentity_action_follow 0,2,{flags}\nentity_wait\n\
                 let flt[0] = 9\ncommandblock 0\nwait 5000"
            ),
        );
        a.advance(1);
        assert_eq!(a.session.ai_manager.follow.groups()[0].followers, [a.agent]);
        assert_eq!(a.fields().program_counter(), 6);
        a.advance(42);
        let arrived = a.position();
        assert!((arrived[0] - 4.).abs() < 0.002, "{arrived:?}");
        assert!(a.entity().game_init_state().action_manager.is_empty());
        assert!(a.session.ai_manager.follow.groups().is_empty());
        assert_eq!(a.fields().floats.as_deref().unwrap(), [9.]);
        a.place(a.leader, [4., 0., 10.]);
        a.advance(4);
        assert_eq!(a.position(), arrived);
        assert_eq!(a.human().velocity(), [0.; 3]);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
        a.finish();
    }
}

#[test]
fn follow_return_in_range_finishes_before_a_linked_car_approach() {
    let mut a = Actors::open(
        "npc-follow-return-near",
        "entity_action_follow 0,2,return\nentity_wait\nentity_stop",
    );
    let leader = a.leader;
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0., 0., 1.]);
    a.place(leader, [0., 0., 1.]);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .claim_seat(0, leader)
        .unwrap();
    assert!(a
        .world_mut()
        .human_mut(leader)
        .unwrap()
        .apply_intern_use_car(car, 0, 3));
    a.advance(1);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert!(a.session.ai_manager.follow.groups().is_empty());
    assert_eq!(a.position(), [0.; 3]);
    assert_eq!(a.human().car(), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(0), Some(leader));
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 6);
    a.world_mut().car_mut(car).unwrap().release_seat(leader);
    assert!(a
        .world_mut()
        .human_mut(leader)
        .unwrap()
        .apply_intern_from_car(true, true));
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn follow_ends_cleanly_when_the_leader_dies_before_or_during_the_order() {
    for already_dead in [false, true] {
        let mut a = Actors::open(
            "npc-follow-death",
            "dim_flt 1\nenemy_action_follow 0,1,crouch\nenemy_wait\n\
             let flt[0] = 9\ncommandblock 0\nwait 5000",
        );
        let leader = a.leader;
        if already_dead {
            a.world_mut().set_actor_dead(leader, true).unwrap();
        } else {
            a.advance(1);
            assert!(a.human().crouching());
            assert_eq!(a.session.ai_manager.follow.groups()[0].leader, Some(leader));
            // GetAlive goes false before the terminal dead latch.
            a.world_mut()
                .state_mut_inner(leader)
                .unwrap()
                .set_alive(false);
            a.world_mut().human_mut(leader).unwrap().set_alive(false);
        }
        let last = a.position();
        a.advance(5);
        assert_eq!(a.position(), last);
        assert_eq!(a.human().velocity(), [0.; 3]);
        assert!(!a.human().crouching());
        assert!(a.session.ai_manager.follow.groups().is_empty());
        assert!(a.entity().game_init_state().action_manager.is_empty());
        assert_eq!(a.fields().floats.as_deref().unwrap(), [9.]);
        a.finish();
    }
}

#[test]
fn inactive_actor_pauses_and_resumes_the_same_job() {
    use crate::actor_world::{ACTSTATE_ACTIVE, ACTSTATE_INACTIVE};
    let mut a = Actors::open("npc-pause", "enemy_action_follow 0,1,nonext");
    let agent = a.agent;
    a.advance(1);
    let mut changed = false;
    assert!(a
        .world_mut()
        .set_actor_act_state(agent, ACTSTATE_INACTIVE, Some(&mut changed))
        .unwrap());
    a.advance(3);
    assert_eq!(a.position(), [0.25, 0.0, 0.0]);
    assert_eq!(a.human().velocity(), [0.0; 3]);
    assert_eq!(a.entity().game_init_state().script_walking, 0);
    assert!(a
        .world_mut()
        .set_actor_act_state(agent, ACTSTATE_ACTIVE, Some(&mut changed))
        .unwrap());
    a.advance(1);
    assert_eq!(a.position(), [0.5, 0.0, 0.0]);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.finish();
}

#[test]
fn live_blocked_wait_then_stop_and_clear_retire_motion_and_restore_crouch() {
    let mut a = Actors::open(
        "npc-stop",
        "entity_action_follow 0,1,crouch,nolink\n\
        enemy_wait\nenemy_stop\nentity_action_runaway 0,9\nentity_actionsclear",
    );
    let agent = a.agent;
    a.world_mut()
        .set_human_property(agent, HUMAN_PROPERTY_SPEED, 0.0)
        .unwrap();
    a.advance(4);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.position(), [0.0; 3]);
    assert_eq!(a.entity().game_init_state().walk_retry_time, 200);
    assert!(a.human().crouching());
    assert_eq!(a.entity().script_flags() & 0x10, 0);
    a.world_mut()
        .set_human_property(agent, HUMAN_PROPERTY_SPEED, 1.0)
        .unwrap();
    a.advance(1);
    assert!((a.position()[0] - 0.085).abs() < 0.0001);
    assert_eq!(a.entity().game_init_state().walk_retry_time, 0);
    a.place(a.leader, [1.0, 0.0, 0.0]);
    a.advance(3);
    assert_eq!(a.fields().program_counter(), 7);
    assert!(!a.human().crouching());
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert!(a.session.ai_manager.follow.groups().is_empty());
    a.advance(1);
    assert_eq!(a.entity().game_init_state().flee_from, Some(a.leader));
    assert!(a.human().velocity()[0] < -4.9);
    a.advance(1);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
    assert_eq!(a.entity().game_init_state().flee_from, None);
    assert_eq!(a.human().velocity(), [0.0; 3]);
    a.finish();
}

#[test]
fn live_follow_waits_for_a_reachable_floor_then_moves_both_collision_spheres() {
    use crate::game_collision::DynamicCollisionGrid;
    use crate::human_actor::{create_dyn_colls, erase_dyn_colls};
    let mut a = Actors::open(
        "npc-floor",
        "entity_action_follow 0,1\nenemy_wait\nentity_stop",
    );
    let agent = a.agent;
    let frame = a.frame(agent);
    let reference = a.session.arena.lookup_reference(frame);
    a.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -1.0,
            min_z: -1.0,
            cell_size_x: 0.2,
            cell_size_z: 1.0,
            width: 40,
            height: 4,
        });
    let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
    assert!(create_dyn_colls(
        world.human_mut(agent).unwrap(),
        agent,
        frame,
        Some(reference),
        Some(frame),
        &mut a.session.collision,
        |_| [0.0; 3],
    )
    .unwrap());
    a.place(a.leader, [0.0, 5.0, 0.0]);
    a.advance(4);
    assert_eq!(a.position(), [0.0; 3]);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.entity().script_flags() & 0x10, 0);
    assert_eq!(a.entity().game_init_state().walk_retry_time, 200);
    a.place(a.leader, [6.0, 0.0, 0.0]);
    a.advance(1);
    assert_eq!(a.position(), [0.25, 0.0, 0.0]);
    assert_eq!(a.session.collision.dynamic_entry_count(), 2);
    for (slot, y) in a.human().runtime.coll_objects.iter().zip([0.8, -0.3]) {
        let object = slot.as_ref().unwrap();
        assert_eq!(object.sphere_pos, [0.25, y, 0.0]);
        let cell = a.session.collision.dynamic_cell(object).unwrap();
        assert_eq!((cell.x, cell.y), (6, 1));
        assert!(cell.objects.contains(&object.key()));
    }
    // The actor is already within follow distance after an external pose
    // change. Turning in place still has to publish the new sphere positions.
    a.place(agent, [0.75, 0.0, 0.0]);
    a.place(a.leader, [0.75, 0.0, 0.5]);
    a.advance(1);
    assert_eq!(a.position(), [0.75, 0.0, 0.0]);
    assert_eq!(a.human().velocity(), [0.0; 3]);
    for (slot, y) in a.human().runtime.coll_objects.iter().zip([0.8, -0.3]) {
        let object = slot.as_ref().unwrap();
        assert_eq!(object.sphere_pos, [0.75, y, 0.0]);
        let cell = a.session.collision.dynamic_cell(object).unwrap();
        assert_eq!((cell.x, cell.y), (8, 1));
        assert!(cell.objects.contains(&object.key()));
    }
    let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
    assert_eq!(
        erase_dyn_colls(world.human_mut(agent).unwrap(), &mut a.session.collision).unwrap(),
        2
    );
    assert_eq!(a.session.collision.dynamic_entry_count(), 0);
    a.session.collision = Default::default();
    a.finish();
}

#[test]
fn runaway_uses_live_source_and_ends_at_requested_distance_without_overshoot() {
    let mut a = Actors::open(
        "npc-flee",
        "enemy_action_runaway 0,3.1,return\nenemy_wait\nentity_stop",
    );
    a.place(a.leader, [1.0, 0.0, 0.0]);
    a.advance(2);
    assert_eq!(a.position(), [-0.5, 0.0, 0.0]);
    a.place(a.leader, [-1.0, 0.0, 0.0]);
    a.advance(12);
    assert!((a.position()[0] - 2.1).abs() < 0.002);
    assert_eq!(a.human().velocity(), [0.0; 3]);
    assert_eq!(a.entity().game_init_state().flee_from, None);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert!(a.fields().program_counter() >= 6);
    a.finish();
}

#[test]
fn invalid_and_stale_targets_isolate_only_the_issuing_actor() {
    for command in ["entity_action_fire 2", "entity_action_follow 1,2"] {
        let mut a = Actors::open("npc-invalid", command);
        let report = a.tick();
        assert_eq!(report.newly_isolated_actors, 1, "{command}");
        assert_eq!(report.entity_programs_ticked, 1);
        assert_eq!(a.state.frontiers[0].actor, a.agent);
        assert_eq!(a.state.frontiers[0].program_counter, 4);
        assert!(a.entity().game_init_state().action_manager.is_empty());
        assert_eq!(a.tick().newly_isolated_actors, 0);
        a.finish();
    }
    let mut a = Actors::open("npc-stale", "enemy_action_follow 0,1,nonext");
    a.advance(1);
    let leader = a.leader;
    let live = a.world().state(leader).unwrap().frame_id().unwrap();
    *a.world_mut().actor_frame_mut(leader).unwrap() =
        Some(FrameReferenceId::from_existing(live.identity()));
    let before = a.position();
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.position(), before);
    assert_eq!(a.state.frontiers[0].opcode, Some(0x1012));
    assert!(a.state.frontiers[0]
        .reason
        .contains("stale script action frame"));
    assert!(a.session.ai_manager.follow.groups().is_empty());
    *a.world_mut().actor_frame_mut(leader).unwrap() = Some(live);
    a.finish();
}

#[test]
fn live_look_targets_the_actor_and_wait_observes_installed_speech_duration() {
    let mut a = Actors::open(
        "npc-talk",
        "dim_frm 1\nfindframe 0,\"destination\"\n\
        enemy_look 0\nentity_talk 0,1234,4\nenemy_wait\nentity_stop",
    );
    a.advance(1);
    assert_eq!(a.human().dir(), [1.0, 0.0, 0.0]);
    assert_eq!(a.entity().game_init_state().look_pos, [6.0, 1.5, 0.0]);
    assert_eq!(a.state.staged_speech_ids, [(Some(a.leader), 1234)]);
    assert_eq!(a.fields().program_counter(), 8);
    assert_eq!(
        a.entity().game_init_state().script_speech,
        Some((a.leader, 50))
    );
    assert_ne!(a.entity().script_flags() & 0x20, 0);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 8);
    assert_eq!(a.entity().script_flags() & 0x20, 0);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 9);
    a.finish();
}

#[test]
fn live_fire_reloads_once_per_magazine_closes_to_best_range_and_kills() {
    let mut a = Actors::open(
        "npc-fire",
        "human_addweapon 1,8,0,4\ncommandblock 0\n\
        label repeat\nentity_action_fire 0\ngoto repeat",
    );
    a.session.definition_tables = synthetic_firearm(40.0);
    a.advance(3);
    assert!(a.human().reloading());
    assert_eq!(a.ammo(), (0, 4));
    assert_eq!(a.human().inventory().right_hand().item_id(), 8);
    assert!(a
        .human()
        .inventory()
        .items()
        .iter()
        .all(|i| i.item_id() != 8));
    assert!(a
        .human()
        .inventory()
        .pockets()
        .iter()
        .all(|i| i.item_id() != 8));
    assert_eq!(a.position(), [0.25, 0.0, 0.0]);
    assert_eq!(a.entity().game_init_state().fight_target, Some(a.leader));
    a.advance(2);
    assert_eq!(a.ammo(), (0, 4));
    a.advance(1);
    assert_eq!(a.ammo(), (2, 2));
    assert!(!a.human().reloading());
    a.advance(4);
    assert_eq!(a.position(), [2.0, 0.0, 0.0]);
    assert_eq!(a.energy(a.leader), 100.0);
    a.advance(1);
    assert_eq!(a.ammo(), (1, 2));
    assert_eq!(a.energy(a.leader), 60.0);
    assert!(a.human().aimed() && a.human().fire_held());
    assert_eq!(
        a.human().fire_target(),
        a.world().state(a.leader).unwrap().frame_id()
    );
    let traces = &a.session.gameplay_tick.ballistics_fx.tracers;
    assert_eq!(traces.len(), 1);
    assert!(traces[0].is_enemy);
    assert_eq!(traces[0].world_start, Some([2.0, 1.35, 0.0]));
    assert_eq!(traces[0].world_end, Some([6.0, 1.35, 0.0]));
    a.advance(1);
    assert!(!a.human().fire_held());
    assert_eq!(a.energy(a.leader), 60.0);
    a.advance(1);
    assert_eq!(a.energy(a.leader), 20.0);
    assert_eq!(a.ammo(), (0, 2));
    a.advance(6);
    assert_eq!(a.energy(a.leader), 0.0);
    assert!(a.world().actor_dead(a.leader).unwrap());
    assert!(!a.world().actor_alive(a.leader).unwrap());
    assert!(a.world().human(a.leader).unwrap().killed_by_shot());
    assert_eq!(a.ammo(), (1, 0));
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.entity().game_init_state().fight_target, None);
    assert!(!a.human().aimed() && !a.human().fire_held());
    assert_eq!(a.human().fire_target(), None);
    assert_eq!(a.tick().entity_programs_ticked, 1);
    // The looping program can issue FIRE again after its victim has died.
    // The order must retire without aiming, spending another round or
    // isolating the shooter on a subsequent visit.
    a.advance(5);
    assert_eq!(a.ammo(), (1, 0));
    assert_eq!(a.energy(a.leader), 0.0);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert!(!a.human().aimed() && !a.human().fire_held());
    a.finish();
}

#[test]
fn live_static_wall_stops_fire_and_motion_until_the_way_is_clear() {
    let mut a = Actors::open(
        "npc-wall",
        "human_addweapon 1,8,2,0\nenemy_action_fire 0,10\ncommandblock 0",
    );
    a.session.definition_tables = synthetic_firearm(55.0);
    a.session.collision = wall_at_five();
    a.place(a.leader, [0.0, 0.0, 8.0]);
    a.advance(6);
    assert_eq!(a.ammo(), (2, 0));
    assert!(a.session.gameplay_tick.ballistics_fx.tracers.is_empty());
    assert_eq!(a.energy(a.leader), 100.0);
    a.place(a.leader, [0.0, 0.0, 3.0]);
    a.advance(1);
    assert_eq!(a.energy(a.leader), 45.0);
    assert_eq!(a.ammo(), (1, 0));
    a.session.collision = Default::default();
    a.finish();

    let mut a = Actors::open(
        "npc-wall-walk",
        "enemy_action_follow 0,1\nenemy_wait\nenemy_stop",
    );
    a.session.collision = wall_at_five();
    a.place(a.leader, [0.0, 0.0, 8.0]);
    a.advance(40);
    let z = a.position()[2];
    assert!(z > 4.0 && z < 5.0, "wall stop z={z}");
    assert_eq!(a.fields().program_counter(), 5);
    assert_ne!(a.entity().game_init_state().walk_retry_time, 0);
    a.session.collision = Default::default();
    a.advance(40);
    assert!((a.position()[2] - 7.0).abs() < 0.002);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn seated_fire_uses_the_weapon_range_and_cover_instead_of_the_follow_distance() {
    let mut a = Actors::open(
        "npc-seated-range",
        "human_addweapon 1,8,1,0\nentity_action_fire 0,2\nentity_wait\nentity_stop",
    );
    a.session.definition_tables = synthetic_firearm(40.0);
    a.session.collision = wall_at_five();
    let (agent, leader) = (a.agent, a.leader);
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0.; 3]);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .claim_seat(1, agent)
        .unwrap();
    assert!(a
        .world_mut()
        .human_mut(agent)
        .unwrap()
        .apply_intern_use_car(car, 1, 3));

    // Outside the 12 m weapon range, then within it but behind cover.
    for pos in [[13., 0., 0.], [0., 0., 8.]] {
        a.place(leader, pos);
        a.advance(2);
        assert_eq!(a.ammo(), (1, 0));
        assert_eq!(a.energy(leader), 100.);
        assert_eq!(a.fields().program_counter(), 6);
    }
    a.place(leader, [5., 0., 0.]);
    a.advance(1);
    assert_eq!(a.ammo(), (0, 0));
    assert_eq!(a.energy(leader), 60.);
    assert_eq!(a.position(), [0.; 3]);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(agent));
    assert_eq!(a.human().action_state(), HUMAN_ACTION_CAR);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 7);
    a.world_mut().car_mut(car).unwrap().release_seat(agent);
    assert!(a
        .world_mut()
        .human_mut(agent)
        .unwrap()
        .apply_intern_from_car(true, true));
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn live_vehicle_cover_holds_fire_and_wait_until_the_ray_clears() {
    let mut a = Actors::open(
        "npc-vehicle-cover",
        "human_addweapon 1,8,1,0\nentity_action_fire 0,10\nentity_wait\nentity_stop",
    );
    a.session.definition_tables = synthetic_firearm(40.0);
    let cover = scene_actors::add_cover(&mut a.session, a.scene);
    a.advance(4);
    assert_eq!(a.ammo(), (1, 0));
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.energy(a.leader), 100.0);
    a.session
        .arena
        .set_frame_position(cover, [3.0, 0.0, 9.0])
        .unwrap();
    a.session.arena.update_frame(cover).unwrap();
    a.advance(1);
    assert_eq!(a.ammo(), (0, 0));
    assert_eq!(a.energy(a.leader), 60.0);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 7);
    a.finish();
}

#[test]
fn changing_firearms_restarts_reload_without_transferring_the_previous_rounds() {
    let mut a = Actors::open(
        "npc-change-weapon",
        "human_addweapon 1,8,0,4\nentity_action_fire 0,10\nentity_wait\nentity_stop",
    );
    a.session.definition_tables = synthetic_firearm(40.0);
    a.advance(3);
    assert!(a.human().reloading());
    assert_eq!(a.ammo(), (0, 4));
    let agent = a.agent;
    let inventory = a.world_mut().human_mut(agent).unwrap().inventory_mut();
    let pistol = *inventory.right_hand();
    inventory.set_right_hand(crate::human_actor::HumanInventoryItem::from_weapon_parts(
        11, 0, 3,
    ));
    *inventory.pocket_mut(0).unwrap() = pistol;
    a.advance(3);
    assert!(a.human().reloading());
    assert_eq!(a.ammo(), (0, 3));
    a.advance(1);
    assert_eq!(a.ammo(), (1, 2));
    assert!(!a.human().reloading());
    a.advance(1);
    assert_eq!(a.energy(a.leader), 60.0);
    assert_eq!(a.ammo(), (0, 2));
    assert_eq!(a.human().inventory().pockets()[0], pistol);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
    a.finish();
}

#[test]
fn live_fire_needs_an_actual_weapon_and_stops_when_its_owner_dies() {
    let mut a = Actors::open("npc-unarmed", "enemy_action_fire 0,10\nsetaipriority 100");
    a.session.definition_tables = synthetic_firearm(10.0);
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].opcode, Some(0x1014));
    assert!(a.state.frontiers[0].reason.contains("firearm"));
    assert_eq!(a.fields().program_counter(), 4);
    assert_eq!(a.fields().ai_priority(), 0.5);
    assert_eq!(a.energy(a.leader), 100.0);
    a.finish();

    let mut a = Actors::open(
        "npc-dies-reloading",
        "human_addweapon 1,8,0,2\nenemy_action_fire 0,10\ncommandblock 0",
    );
    a.session.definition_tables = synthetic_firearm(10.0);
    a.advance(1);
    assert!(a.human().reloading());
    let agent = a.agent;
    a.world_mut().set_actor_dead(agent, true).unwrap();
    a.advance(5);
    assert_eq!(a.ammo(), (0, 2));
    assert_eq!(a.energy(a.leader), 100.0);
    assert!(!a.human().reloading());
    assert_eq!(a.human().fire_target(), None);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    a.finish();
}

#[test]
fn live_fire_respects_candie_and_updates_both_player_energy_and_combat_health() {
    let mut a = Actors::open(
        "npc-player-hit",
        "getactiveplayer 2\nhuman_addweapon 1,8,2,2\n\
        enemy_action_fire 2,10\ncommandblock 0",
    );
    let player = scene_actors::add_player(&mut a.session, a.scene, [3.0, 0.0, 0.0]);
    make_live(a.world_mut(), player);
    a.session.definition_tables = synthetic_firearm(60.0);
    a.state.human_can_die.push((Some(player), false));
    a.advance(1);
    assert_eq!(a.energy(player), 40.0);
    assert_eq!(a.session.gameplay_tick.combat.player_health, 40);
    assert!(a.session.gameplay_tick.combat.damage_flash_ms > 0);
    a.advance(2);
    assert_eq!(a.energy(player), 1.0);
    assert_eq!(a.session.gameplay_tick.combat.player_health, 1);
    assert!(!a.session.gameplay_tick.combat.game_over);
    assert!(!a.world().actor_dead(player).unwrap());
    a.state.human_can_die.clear();
    a.advance(6);
    assert_eq!(a.energy(player), 0.0);
    assert_eq!(a.session.gameplay_tick.combat.player_health, 0);
    assert!(a.session.gameplay_tick.combat.game_over);
    assert!(a.world().actor_dead(player).unwrap());
    a.finish();
}

#[test]
fn invulnerable_player_still_costs_a_round_without_taking_damage() {
    let mut a = Actors::open(
        "npc-player-protected",
        "getactiveplayer 2\nhuman_addweapon 1,8,1,0\nentity_action_fire 2,10\ncommandblock 0",
    );
    let player = scene_actors::add_player(&mut a.session, a.scene, [3.0, 0.0, 0.0]);
    make_live(a.world_mut(), player);
    a.session.definition_tables = synthetic_firearm(100.0);
    a.session
        .game_inline
        .set_cheats(crate::human_actor::GAMEF_INVULNERABLE);
    a.advance(1);
    assert_eq!(a.energy(player), 100.0);
    assert_eq!(a.session.gameplay_tick.combat.player_health, 100);
    assert_eq!(a.session.gameplay_tick.combat.damage_flash_ms, 0);
    assert_eq!(a.ammo(), (0, 0));
    assert_eq!(a.session.gameplay_tick.ballistics_fx.tracers.len(), 1);
    a.finish();
}

#[test]
fn live_usecar_after_approach_waits_for_speed_and_proximity_then_releases_the_seat() {
    let mut a = Actors::open(
        "npc-car",
        "findactor 2,\"sedan\"\n\
        enemy_move_to_car 2,1,run\nentity_usecar 2,1\ncompareownerwith 2,7,9\n\
        label 9\nenemy_kickdriver 0\nlabel 7\nenemy_usecar\n\
        compareownerwith 2,9,10\nlabel 10\nentity_stop",
    );
    let agent = a.agent;
    let frame = a.frame(agent);
    let original_parent = a.session.arena.links(frame).unwrap().parent;
    let (car, car_frame) = scene_actors::add_car(&mut a.session, a.scene, [0.0, 0.0, 6.0]);
    a.world_mut().set_car_speed(car, -0.2).unwrap();
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 6);
    assert!(a.position()[2] > 0.2);
    assert_eq!(a.human().car(), None);
    a.advance(28);
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.human().car(), None);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
    a.world_mut().set_car_speed(car, 0.1).unwrap();
    // A named script seat remains valid while the car is locked for manual use.
    a.world_mut().car_mut(car).unwrap().lock_car(true).unwrap();
    a.advance(1);
    assert_eq!(a.human().car(), Some(car));
    a.world_mut().car_mut(car).unwrap().lock_car(false).unwrap();
    assert_eq!(a.human().seat(), 1);
    assert_eq!(a.human().action_state(), HUMAN_ACTION_CAR);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(agent));
    assert_eq!(
        a.session.arena.links(frame).unwrap().parent,
        Some(car_frame)
    );
    assert_eq!(
        a.session.arena.frame_local_position(frame).unwrap(),
        scene_actors::SEATS[1]
    );
    assert_eq!(a.fields().program_counter(), 6);
    a.advance(2);
    assert_eq!(a.fields().program_counter(), 10);
    a.world_mut().set_car_speed(car, 0.5).unwrap();
    a.advance(3);
    assert_eq!(a.fields().program_counter(), 11);
    assert_eq!(a.human().car(), Some(car));
    a.world_mut().set_car_speed(car, 0.49).unwrap();
    a.advance(1);
    assert_eq!(a.human().car(), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    assert_eq!(
        a.session.arena.links(frame).unwrap().parent,
        original_parent
    );
    assert!(a.position()[0] > 1.0);
    a.advance(2);
    assert_eq!(a.fields().program_counter(), 13);
    assert!(a.state.forced_car_seats.is_empty());
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn losing_the_car_frame_restores_the_original_link_without_moving_another_frame() {
    let mut a = Actors::open(
        "npc-car-generation",
        "findactor 2,\"sedan\"\nentity_usecar 2,1\ncommandblock 0",
    );
    let rider = a.frame(a.agent);
    let parent = a.session.arena.links(rider).unwrap().parent;
    let (car, root) = scene_actors::add_car(&mut a.session, a.scene, [0.0, 0.0, 2.0]);
    a.advance(3);
    assert_eq!(a.human().car(), Some(car));
    assert_eq!(a.session.arena.links(rider).unwrap().parent, Some(root));
    let car_frame = a.session.arena.lookup_reference(root);
    *a.world_mut().actor_frame_mut(car).unwrap() =
        Some(FrameReferenceId::from_existing(car_frame.identity()));
    a.advance(1);
    assert_eq!(a.human().car(), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    assert_eq!(a.session.arena.links(rider).unwrap().parent, parent);
    assert_eq!(a.entity().game_init_state().script_passenger, None);
    *a.world_mut().actor_frame_mut(car).unwrap() = Some(car_frame);
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn completed_usecar_survives_a_later_unhandled_command_until_release() {
    let mut a = Actors::open(
        "npc-car-prefix",
        "findactor 2,\"sedan\"\nentity_usecar 2,1\nenemy_kickdriver 0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0.0, 0.0, 2.0]);
    a.advance(2);
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.human().car(), Some(car));
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].opcode, Some(0x1029));
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
    assert_eq!(a.human().car(), Some(car));
    a.release();
    assert_eq!(a.human().car(), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn nolink_follows_a_seated_leader_on_foot_without_claiming_a_seat() {
    let mut a = Actors::open("npc-nolink", "entity_action_follow 0,1,nolink,nonext");
    let leader = a.leader;
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0.0, 0.0, 2.0]);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .claim_seat(0, leader)
        .unwrap();
    assert!(a
        .world_mut()
        .human_mut(leader)
        .unwrap()
        .apply_intern_use_car(car, 0, 3));
    a.advance(1);
    assert_eq!(a.human().car(), None);
    assert_eq!(a.position(), [0.25, 0.0, 0.0]);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(2), None);
    assert_eq!(a.session.ai_manager.follow.groups()[0].followers, [a.agent]);
    a.world_mut().car_mut(car).unwrap().release_seat(leader);
    assert!(a
        .world_mut()
        .human_mut(leader)
        .unwrap()
        .apply_intern_from_car(true, true));
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn linked_follow_boards_an_enabled_passenger_seat_and_returns_to_foot() {
    let mut a = Actors::open("npc-linked", "entity_action_follow 0,1,nonext");
    let leader = a.leader;
    let agent = a.agent;
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [0.0, 0.0, 2.0]);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .enable_seat(1, false)
        .unwrap();
    for _ in 0..2 {
        a.world_mut()
            .car_mut(car)
            .unwrap()
            .claim_seat(0, leader)
            .unwrap();
        assert!(a
            .world_mut()
            .human_mut(leader)
            .unwrap()
            .apply_intern_use_car(car, 0, 3));
        a.advance(1);
        assert_eq!(a.human().car(), Some(car));
        assert_eq!(a.world().car(car).unwrap().seat_owner(0), Some(leader));
        assert_eq!(a.world().car(car).unwrap().seat_owner(2), Some(agent));
        a.world_mut().car_mut(car).unwrap().release_seat(leader);
        assert!(a
            .world_mut()
            .human_mut(leader)
            .unwrap()
            .apply_intern_from_car(true, true));
        if a.state.tick_count == 1 {
            a.advance(1);
            assert_eq!(a.human().car(), None);
            assert!(a
                .entity()
                .game_init_state()
                .action_manager
                .script_job
                .is_some());
        }
    }
    a.release();
    assert_eq!(a.human().car(), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(2), None);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}
