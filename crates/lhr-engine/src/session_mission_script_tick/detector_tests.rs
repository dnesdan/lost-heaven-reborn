use super::*;
use crate::actor_world::{ActorSource, ACTSTATE_INACTIVE};
use crate::ai_manager::AiPoliceAction;
use crate::entity_actor::game_init::AiCharacterLog;
use crate::frame_transform::FrameKey;
use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
use crate::mission_load_session::game_tick::tests::spawn_dummy_actor;
use crate::original_program::RuntimeFields;
use crate::session_hud_overlay::{telemetry_from_session_with_text, HudTextLookup};
use crate::using_object::{UsingObjectId, UsingObjects};

struct TestMission {
    session: MissionLoadSession,
    scene: SceneKey,
    detector: ActorReferenceId,
    frame: FrameKey,
    player: ActorReferenceId,
    player_frame: FrameKey,
    _fixture: ScriptTestFixture,
}

impl TestMission {
    fn open(tag: &str, commands: &[u8]) -> Self {
        Self::open_with_second(tag, commands, None)
    }

    fn open_with_second(tag: &str, commands: &[u8], second: Option<[f32; 3]>) -> Self {
        Self::open_in(ScriptTestFixture::new(tag), commands, second)
    }

    fn open_in(fixture: ScriptTestFixture, commands: &[u8], second: Option<[f32; 3]>) -> Self {
        let mut frames = vec![dummy_frame(b"device")];
        let mut body = detector_actor_chunk(b"device", b"actions", commands);
        if let Some(pos) = second {
            frames.push(dummy_frame_at(b"second", pos));
            body.extend(detector_actor_chunk(
                b"second",
                b"second_action",
                b"commandblock 1\ndim_flt 1\ndetector_waitforuse 2003,1\nlet flt[0] = 23",
            ));
        }
        fixture.write_mission("detector_lab", &four_ds(&frames), &scene2(&body));
        let (session, scene) = open_test_mission(&fixture, "detector_lab");
        Self::from_loaded(fixture, session, scene)
    }

    fn from_loaded(
        fixture: ScriptTestFixture,
        mut session: MissionLoadSession,
        scene: SceneKey,
    ) -> Self {
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, [0.0; 3], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        world.human_mut(player).unwrap().human_type_mask = 1;
        world.human_mut(player).unwrap().set_alive(true);
        world.state_mut_inner(player).unwrap().set_alive(true);
        let mut actors: Vec<_> = world
            .owned_actor_references()
            .filter(|&id| world.detector(id).is_ok())
            .collect();
        let detector = actors[0];
        let frame = FrameKey(world.state(detector).unwrap().frame.unwrap().identity());
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        for &actor in &actors {
            let key = FrameKey(world.state(actor).unwrap().frame.unwrap().identity());
            session.arena.link_frame(key, Some(primary), 0).unwrap();
            session.arena.update_frame(key).unwrap();
        }
        // Open without GameInit. Populate the actual game list as its init
        // step does. The mission's kept-active vector must remain empty.
        assert!(world.source(ActorSource::Active).is_empty());
        actors.push(player);
        session.actor_lists.rebuild_from_mission_actors(&actors);
        Self {
            session,
            scene,
            detector,
            frame,
            player,
            player_frame,
            _fixture: fixture,
        }
    }

    fn world(&self) -> &ActorWorld {
        &self.session.loader().unwrap().content.actors.world
    }

    fn world_mut(&mut self) -> &mut ActorWorld {
        &mut self.session.loader.as_mut().unwrap().content.actors.world
    }

    fn fields(&self) -> &RuntimeFields {
        self.fields_for(self.detector)
    }

    fn fields_for(&self, actor: ActorReferenceId) -> &RuntimeFields {
        &self
            .world()
            .detector(actor)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap()
            .fields
    }

    fn check(&self, pc: u32, values: &[f32]) {
        assert_eq!(self.fields().program_counter(), pc);
        assert_eq!(self.fields().floats.as_deref().unwrap(), values);
    }

    fn tick(&mut self, pressed: bool) {
        let input = GameplayInputState {
            enter_exit_car_pressed: pressed,
            ..Default::default()
        };
        let report = self.session.tick_gameplay(16, &input).unwrap();
        assert_eq!(
            report.mission_scripts.total_isolated_actors, 0,
            "{:?}",
            self.session.gameplay_tick.mission_scripts.frontiers
        );
    }

    fn script_tick(&mut self) {
        let mut scripts = std::mem::take(&mut self.session.gameplay_tick.mission_scripts);
        let report = tick_mission_scripts_in_gameplay(&mut self.session, &mut scripts, 1).unwrap();
        assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
        self.session.gameplay_tick.mission_scripts = scripts;
    }

    fn finish(mut self) {
        self.session.release_gameplay_tick_host().unwrap();
        assert!(!self
            .session
            .using_object
            .objects()
            .iter()
            .any(|entry| matches!(entry.object, UsingObjectId::Detector(_))));
        self.session.discard_terminal().unwrap();
        assert_eq!(
            self.session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

#[test]
fn terminal_close_retires_armed_detector_after_program_disposal() {
    let mut m = TestMission::open("detector-close", b"detector_waitforuse 2002,0");
    m.tick(false);
    assert_eq!(m.session.gameplay_tick.mission_scripts.waiting_for_use.len(), 1);
    assert!(m.session.using_object.objects().iter().any(|entry|
        entry.object == UsingObjectId::Detector(m.detector)));
    // Exactly the windowed teardown path, without an earlier gameplay release.
    m.session.discard_terminal_after_interrupted_init_host().unwrap();
    assert_eq!(m.session.owned_counts().unwrap(), MissionOwnedCounts::default());
}

#[test]
fn live_e_uses_one_armed_detector_and_resumes_after_the_wake_frame() {
    let mut m = TestMission::open(
        "detector-e",
        b"commandblock 1\ndim_flt 2\ndetector_inrange 0,2\ndetector_waitforuse 2002,0\n\
          let flt[1] = 17\ndetector_waitforuse 0,1\ndetector_setsignal -1,1",
    );
    // A press before the instruction cannot be banked. The new prompt is
    // visible in this very frame, after the VM's first pass.
    m.tick(true);
    m.check(3, &[1.0, 0.0]);
    let det = m.detector;
    assert_eq!(m.world().state(det).unwrap().act_state(), ACTSTATE_INACTIVE);
    assert!(m.session.actor_lists.inactive_actors().contains(&det));
    let saved = m.world().detector(det).unwrap().save_record();
    assert!(saved.wait_for_use);
    assert_eq!(saved.action, 2002);
    assert_eq!(
        m.session.gameplay_tick.interaction_prompt(),
        Some("[E] Použít")
    );
    struct Text;
    impl HudTextLookup for Text {
        fn lookup_hud_text(&self, id: u32) -> Option<String> {
            (id == 2002).then(|| "Use switch".to_owned())
        }
    }
    let hud = telemetry_from_session_with_text(
        &m.session,
        Some(&Text),
        false,
        0.0,
        0,
        0.0,
        [0.0; 3],
        0.0,
        "test",
        "chase",
        1,
    );
    assert_eq!(hud.interaction_prompt.as_deref(), Some("[E] Use switch"));
    m.tick(false);
    m.check(3, &[1.0, 0.0]);
    m.tick(true);
    m.check(4, &[1.0, 0.0]);
    assert_eq!((m.fields().last_pc, m.fields().command_time), (3, 0));
    assert!(!m.world().detector(det).unwrap().wait_for_use);
    assert!(m.session.actor_lists.active_actors().contains(&det));
    assert!(m.session.gameplay_tick.interaction_prompt().is_none());
    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .waiting_for_use
        .is_empty());
    m.tick(false);
    m.check(5, &[1.0, 17.0]);
    // Even a new press before the next WAIT cannot skip that command.
    m.tick(true);
    m.check(5, &[1.0, 17.0]);
    assert!(m.world().detector(det).unwrap().wait_for_use);
    assert_eq!(
        m.session.gameplay_tick.interaction_prompt(),
        Some("[E] Použít")
    );
    m.tick(true);
    m.check(6, &[1.0, 17.0]);
    assert!(!m.world().detector(det).unwrap().signal);
    m.tick(false);
    m.check(7, &[1.0, 17.0]);
    assert!(m.world().detector(det).unwrap().signal);
    m.finish();
}

#[test]
fn live_e_selects_one_eligible_detector_and_game_done_retires_the_other() {
    for (first_x, second_x, selected, expected) in [
        (0.0, 0.75, 2002, 22.0),
        (0.75, 0.0, 2003, 23.0),
        (0.0, 0.0, 2002, 22.0),
    ] {
        let mut m = TestMission::open_with_second(
            "detector-choice",
            b"commandblock 1\ndim_flt 1\ndetector_waitforuse 2002,1\nlet flt[0] = 22",
            Some([second_x, 0.0, 0.0]),
        );
        m.session
            .arena
            .set_frame_position(m.frame, [first_x, 0.0, 0.0])
            .unwrap();
        m.session.arena.update_frame(m.frame).unwrap();
        // Both in range. The closer one wins, then the last registration
        // wins a tie. The active list visits the second detector first.
        // Invalid action ids are excluded from both E and HUD.
        m.session.using_object = UsingObjects::with_entries(vec![], vec![selected]);
        m.tick(false);
        let waiting = &m.session.gameplay_tick.mission_scripts.waiting_for_use;
        assert_eq!(waiting.len(), 2);
        assert_eq!((waiting[0].action, waiting[1].action), (2003, 2002));
        let target = waiting
            .iter()
            .find(|e| e.action == selected as i32)
            .unwrap()
            .actor;
        let other = *waiting.iter().find(|e| e.actor != target).unwrap();
        assert_eq!(
            m.session.gameplay_tick.detector_action_id(),
            Some(other.action as u32)
        );
        m.session.using_object.clear_invalid_items();
        m.tick(false);
        assert_eq!(m.session.gameplay_tick.detector_action_id(), Some(selected));
        m.tick(true);
        assert_eq!(m.fields_for(target).program_counter(), 3);
        assert_eq!(m.fields_for(other.actor).program_counter(), 2);
        assert_eq!(
            m.session.gameplay_tick.detector_action_id(),
            Some(other.action as u32)
        );
        m.tick(false);
        let result = m.fields_for(target);
        assert_eq!(result.program_counter(), 4);
        assert_eq!(result.floats.as_deref().unwrap(), &[expected]);
        assert_eq!(m.fields_for(other.actor).program_counter(), 2);
        m.session
            .gameplay_tick
            .mission_scripts
            .trigger_detector_use(other.actor);
        m.session
            .detector_game_done_in_session(other.actor)
            .unwrap();
        let scripts = &m.session.gameplay_tick.mission_scripts;
        assert!(scripts.waiting_for_use.is_empty());
        assert!(scripts.pending_detector_uses.is_empty());
        assert!(m.session.gameplay_tick.interaction_prompt().is_none());
        assert!(!m
            .session
            .using_object
            .objects()
            .iter()
            .any(|entry| entry.object == UsingObjectId::Detector(other.actor)));
        m.finish();
    }
}

#[test]
fn detector_probe_obeys_captured_position_player_lock_and_sector() {
    let mut m = TestMission::open(
        "detector-probe",
        b"commandblock 1\ndim_flt 1\ndetector_waitforuse 2002,1\nlet flt[0] = 9",
    );
    let backdrop = m
        .session
        .arena
        .scene_backdrop_sector(m.scene)
        .unwrap()
        .frame();
    m.session
        .arena
        .link_frame(m.frame, Some(backdrop), 0)
        .unwrap();
    m.session
        .arena
        .set_frame_position(m.frame, [0.0, 0.9, 3.0])
        .unwrap();
    m.session.arena.update_frame(m.frame).unwrap();
    m.tick(false);
    m.check(2, &[0.0]);
    assert!(m.session.gameplay_tick.interaction_prompt().is_none());
    // Moving the source frame after CreateUO leaves the action in place.
    m.session
        .arena
        .set_frame_position(m.frame, [0.0; 3])
        .unwrap();
    m.session.arena.update_frame(m.frame).unwrap();
    m.tick(true);
    m.check(2, &[0.0]);
    let player = m.player;
    assert!(m.session.apply_saved_player_pose([0.0, 0.0, 1.2], 0.0));
    m.world_mut()
        .player_mut(player)
        .unwrap()
        .set_controls_locked(true);
    m.tick(true);
    m.check(2, &[0.0]);
    m.world_mut()
        .player_mut(player)
        .unwrap()
        .set_controls_locked(false);
    m.world_mut()
        .human_mut(player)
        .unwrap()
        .set_carrying_dead_body(true);
    m.tick(true);
    m.check(2, &[0.0]);
    m.world_mut()
        .human_mut(player)
        .unwrap()
        .set_carrying_dead_body(false);
    m.tick(false);
    // 1.8 m from the player, 1.0 m from the forward action probe.
    assert_eq!(
        m.session.gameplay_tick.interaction_prompt(),
        Some("[E] Použít")
    );
    m.tick(true);
    m.check(3, &[0.0]);
    m.tick(false);
    m.check(4, &[9.0]);
    m.finish();

    let mut m = TestMission::open(
        "detector-sector",
        b"commandblock 1\ndim_flt 1\ndetector_waitforuse 2002,0\nlet flt[0] = 9",
    );
    let backdrop = m
        .session
        .arena
        .scene_backdrop_sector(m.scene)
        .unwrap()
        .frame();
    m.session
        .arena
        .link_frame(m.frame, Some(backdrop), 0)
        .unwrap();
    m.tick(false);
    m.tick(true);
    m.check(2, &[0.0]);
    assert!(m.session.gameplay_tick.interaction_prompt().is_none());
    assert!(m.world().detector(m.detector).unwrap().wait_for_use);
    m.finish();
}

#[test]
fn inrange_reads_game_membership_mask_and_world_height_at_each_instruction() {
    let mut m = TestMission::open(
        "detector-scan",
        b"commandblock 1\ndim_flt 4\ndetector_inrange 0,2\ncommandblock 0\n\
          detector_inrange 1,2\ndetector_inrange 2,2\ndetector_inrange 3,2\ndetector_setsignal -1,1",
    );
    let player = m.player;
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 2.0, 0.0])
        .unwrap();
    m.script_tick();
    m.check(4, &[1.0, 0.0, 0.0, 0.0]);
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 2.1, 0.0])
        .unwrap();
    m.script_tick();
    m.check(5, &[1.0, 0.0, 0.0, 0.0]);
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0; 3])
        .unwrap();
    m.world_mut().human_mut(player).unwrap().human_type_mask = 2;
    m.script_tick();
    m.check(6, &[1.0, 0.0, 0.0, 0.0]);
    m.world_mut().human_mut(player).unwrap().human_type_mask = 1;
    m.session
        .actor_lists
        .active_actors
        .retain(|&id| id != player);
    m.session.actor_lists.inactive_actors.push(player);
    m.script_tick();
    m.check(7, &[1.0, 0.0, 0.0, 0.0]);
    m.script_tick();
    m.check(8, &[1.0, 0.0, 0.0, 0.0]);
    assert!(m.world().detector(m.detector).unwrap().signal);
    m.finish();
}

#[test]
fn ifplayerstealcar_compares_the_live_theft_and_preserves_unguarded_destinations() {
    use crate::human_actor::ACTOR_CAR;

    let mut m = TestMission::open(
        "car-theft-detector",
        b"commandblock 1\ndim_act 4\ndim_flt 6\n\
          findactor 0,\"sedan\"\nfindactor 1,\"van\"\nfindactor 2,\"device\"\n\
          let flt[0] = 8\nlet flt[1] = 8\nlet flt[2] = 8\nlet flt[3] = 8\n\
          ifplayerstealcar 0,0\nifplayerstealcar 1,1\nifplayerstealcar 2,2\n\
          ifplayerstealcar 3,3\nifplayerstealcar -1,3\nifplayerstealcar 4,3\n\
          ifplayerstealcar 0,-1\nifplayerstealcar 0,6\ncommandblock 0\n\
          commandblock 1\nlet flt[4] = 8\nifplayerstealcar 0,4\ncommandblock 0\n\
          commandblock 1\nlet flt[5] = 8\nifplayerstealcar 0,5\ncommandblock 0",
    );
    let mut spawn = |name: &[u8]| {
        let (car, frame) = spawn_dummy_actor(
            &mut m.session,
            m.scene,
            ACTOR_CAR,
            [4., 0., 1.],
            [0., 0., 1.],
        );
        m.session.arena.set_frame_name(frame, Some(name)).unwrap();
        car
    };
    let sedan = spawn(b"sedan");
    let _van = spawn(b"van");
    let player = m.player;
    m.world_mut().human_mut(player).unwrap().begin_car_theft(sedan, 6000);
    m.script_tick();
    assert_eq!(m.fields().floats.as_deref().unwrap()[..4], [1., 0., 8., 8.]);
    m.world_mut().human_mut(player).unwrap().end_car_theft(sedan);
    m.script_tick();
    assert_eq!(m.fields().floats.as_deref().unwrap()[4], 0.);
    m.session.game_inline.set_player(None);
    m.script_tick();
    assert_eq!(m.fields().floats.as_deref().unwrap()[5], 8.);
    m.finish();
}

#[test]
fn player_police_queries_observe_wrapping_seen_time_and_live_pursuers() {
    let mut m = TestMission::open(
        "detector-police",
        b"commandblock 1\ndim_flt 6\nvlvp 0\npoliceitchforplayer 1\nvlvp -1\n\
          policeitchforplayer 6\ncommandblock 0\nvlvp 2\npoliceitchforplayer 3\n\
          policeitchforplayer 4\npoliceitchforplayer 5\ndetector_setsignal -1,1",
    );
    let (officer, _) = spawn_dummy_actor(
        &mut m.session,
        m.scene,
        ACTOR_ENTITY,
        [4.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let player = m.player;
    let log = AiCharacterLog {
        character: Some(player),
        seen_time: 1u32.wrapping_sub(1_999),
        ..Default::default()
    };
    m.world_mut()
        .entity_mut(officer)
        .unwrap()
        .game_init_state_mut()
        .logs
        .logs
        .push(log);
    m.session.ai_manager.police.stage(
        vec![],
        vec![AiPoliceAction {
            suspect: Some(player),
            members: vec![officer],
        }],
        None,
    );
    m.session.game_inline.set_game_time(0);
    m.script_tick();
    m.check(7, &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
    // Exactly 2,000 ms is outside VLVP's window.
    m.script_tick();
    m.check(8, &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
    let police = &mut m.session.police_init;
    police.apply_set_active(true, 0, false);
    assert!(police.add_person(player.identity(), None));
    let record = police.pursuit_record_mut_for_test(player.identity());
    record.pursuers.push(officer);
    record.nevi = true;
    m.script_tick();
    m.check(9, &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
    m.session.ai_manager.police.zacatek_smeny();
    m.session
        .police_init
        .pursuit_record_mut_for_test(player.identity())
        .nevi = false;
    m.script_tick();
    m.check(10, &[1.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
    m.world_mut()
        .state_mut_inner(officer)
        .unwrap()
        .set_dead(true);
    m.script_tick();
    m.check(11, &[1.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
    m.script_tick();
    m.check(12, &[1.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
    assert!(m.world().detector(m.detector).unwrap().signal);
    m.finish();
}

#[test]
fn stale_police_member_isolates_the_query_without_advancing_or_writing() {
    let mut m = TestMission::open(
        "detector-stale-police",
        b"commandblock 1\ndim_flt 1\nlet flt[0] = 7\nvlvp 0\ndetector_setsignal -1,1",
    );
    m.session.ai_manager.police.stage(
        vec![],
        vec![AiPoliceAction {
            suspect: Some(m.player),
            members: vec![ActorReferenceId::from_existing(u32::MAX)],
        }],
        None,
    );
    let mut scripts = MissionScriptTickState::new();
    for expected_new in [1, 0] {
        let report = tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 1).unwrap();
        assert_eq!(report.newly_isolated_actors, expected_new);
        assert_eq!(report.total_isolated_actors, 1);
        let frontier = &scripts.frontiers[0];
        assert_eq!(frontier.actor, m.detector);
        assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(frontier.program_counter, 3);
        assert_eq!(frontier.opcode, Some(296));
        assert!(frontier.reason.contains("police query actor"));
        m.check(3, &[7.0]);
        assert!(!m.world().detector(m.detector).unwrap().signal);
    }
    m.session.gameplay_tick.mission_scripts = scripts;
    m.finish();
}

#[test]
fn player_police_queries_clear_the_destination_without_a_selected_player() {
    let mut m = TestMission::open(
        "detector-no-player",
        b"commandblock 1\ndim_flt 2\nlet flt[0] = 7\nlet flt[1] = 8\n\
          vlvp 0\npoliceitchforplayer 1\ncommandblock 0\ndetector_setsignal -1,1",
    );
    m.session.game_inline.set_player(None);
    m.session.ai_manager.police.stage(vec![], vec![], None);
    m.script_tick();
    m.check(7, &[0.0, 0.0]);
    m.script_tick();
    m.check(8, &[0.0, 0.0]);
    assert!(m.world().detector(m.detector).unwrap().signal);
    m.finish();
}
