use super::*;
use crate::campaign_missions::{script_owns_chapter, CAMPAIGN_CHAPTERS};
use crate::session_hud_overlay::{telemetry_from_session, telemetry_from_session_with_text, HudTextLookup};

struct Text;

impl HudTextLookup for Text {
    fn lookup_hud_text(&self, id: u32) -> Option<String> {
        (id == 987).then(|| "The car was abandoned.".to_owned())
    }
}

fn open(fixture: &ScriptTestFixture, status: i32) -> (MissionLoadSession, MissionScriptTickState) {
    let source = format!(
        "commandblock 1\nendofmission {status},987\nchange_mission \"wrong\",\"\",0\ncommandblock 0",
    );
    let body = detector_actor_chunk(b"result", b"failure", source.as_bytes());
    open_body(fixture, &body)
}

fn open_body(
    fixture: &ScriptTestFixture,
    body: &[u8],
) -> (MissionLoadSession, MissionScriptTickState) {
    fixture.write_mission("mise01", &four_ds(&[dummy_frame(b"result")]), &scene2(body));
    let (mut session, _) = open_test_mission(fixture, "mise01");
    session.enable_mise01_mission("MISE01", [0.0; 3], 0.);
    (session, MissionScriptTickState::new())
}

fn step(session: &mut MissionLoadSession, state: &mut MissionScriptTickState) {
    let report = tick_mission_scripts_in_gameplay(session, state, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", state.frontiers);
}

fn close(mut session: MissionLoadSession, mut state: MissionScriptTickState) {
    release_mission_script_tick_state(&mut session, &mut state);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), MissionOwnedCounts::default());
}

const CHANGE_THEN_END: &[u8] = b"commandblock 1\ntimeron 9,0,0,1\nsetmissionnumber 14\n\
    change_mission \"mise07\",\"entry_a\",12.5\nendofmission 1,987\ncommandblock 0";

#[test]
fn completed_exit_precedes_the_hud_and_a_queued_change_in_both_program_owners() {
    for global in [false, true] {
        let fixture = ScriptTestFixture::new("result-queued-change");
        let body = if global {
            chunk(0xae50, &program_record(b"GameInitStart", CHANGE_THEN_END))
        } else {
            detector_actor_chunk(b"result", b"exit", CHANGE_THEN_END)
        };
        let (mut session, mut state) = open_body(&fixture, &body);
        session.indicators.as_mut().unwrap().fade_in_out(true, 0, 0);
        step(&mut session, &mut state);
        assert_eq!(state.global_init_frontier, None);
        let result = if global {
            session.gameplay_tick.mission_scripts.mission_end_status
        } else {
            state.mission_end_status
        };
        assert_eq!(result, Some((1, 987)));
        assert_eq!(session.mission_counters.get_mission_number(), 14);
        assert_eq!(session.indicators().unwrap().timer_interval_ms(), 1000);
        assert_eq!(session.game_state().mission_end(), 1);
        assert!(session.game_state().mission_passed());
        assert!(session.campaign_finished());
        assert!(session.pending_mission_change().is_none());
        assert!(session.next_campaign_transition_target().is_none());
        assert!(session.capture_mission_change().unwrap().is_none());
        close(session, state);
    }
}

#[test]
fn starting_the_end_fade_leaves_the_change_and_hud_live() {
    let fixture = ScriptTestFixture::new("result-change-fading");
    let body = detector_actor_chunk(b"result", b"exit", CHANGE_THEN_END);
    let (mut session, mut state) = open_body(&fixture, &body);
    step(&mut session, &mut state);
    assert_eq!(state.mission_end_status, None);
    assert!(!session.indicators().unwrap().fade_in_out_get_state());
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 984);
    assert!(!session.campaign_finished());
    let change = session.pending_mission_change().unwrap();
    assert_eq!(change.target(), "mise07");
    assert_eq!(change.entry(), Some("entry_a"));
    assert_eq!(change.speed_kmh(), 12.5);
    assert_eq!(change.mission_number(), 14);
    assert_eq!(session.next_campaign_transition_target(), Some("mise07"));
    assert!(session.capture_mission_change().unwrap().is_some());
    close(session, state);
}

#[test]
fn failure_waits_for_the_fade_then_blocks_the_current_command_and_pending_change() {
    for retry in [true, false] {
        let fixture = ScriptTestFixture::new("result-failure");
        let (mut session, mut state) = open(&fixture, 0);
        assert!(!session.choose_failure_action(retry));
        step(&mut session, &mut state);
        assert!(session.indicators().unwrap().fade_in_out_is_dark());
        assert!(!session.indicators().unwrap().fade_in_out_get_state());
        assert_eq!(session.mission_failure(), None);
        // The script pass ends in a single indicator tick: 62 × 16 ms
        // leaves 8 ms, so the 63rd pass must still observe a running fade.
        for _ in 1..62 {
            step(&mut session, &mut state);
        }
        assert!(!session.indicators().unwrap().fade_in_out_get_state());
        step(&mut session, &mut state);
        assert_eq!(state.mission_end_status, None);
        assert!(session.next_campaign_transition_target().is_none());
        assert!(session.indicators().unwrap().fade_in_out_get_state());
        step(&mut session, &mut state);
        assert_eq!(session.mission_failure(), Some(987));
        assert_eq!(state.mission_end_status, Some((0, 987)));
        assert_eq!(session.game_state().mission_end(), 0);
        assert!(!session.game_state().mission_passed());
        assert!(session.campaign_failed() && session.requires_scene_retry());
        assert!(!session.gameplay_tick_state().combat.game_over);
        let hud = telemetry_from_session_with_text(
            &session, Some(&Text), false, 0., 0, 0., [0.; 3], 0., "MISE01", "FOLLOW", 1,
        );
        assert!(hud.game_over && hud.campaign_failed);
        assert_eq!(hud.mission_failure_text.as_deref(), Some("The car was abandoned."));
        assert_eq!(hud.cutscene_fade_alpha, 1.);
        let ticks = state.tick_count;
        step(&mut session, &mut state);
        assert_eq!(state.tick_count, ticks);
        assert!(session.next_campaign_transition_target().is_none());
        assert!(session.choose_failure_action(retry));
        assert!(!session.choose_failure_action(!retry));
        assert_eq!(session.game_state().mission_end(), if retry { 2 } else { 1 });
        assert!(!session.indicators().unwrap().fade_in_out_is_dark());
        assert!(session.next_campaign_transition_target().is_none());
        close(session, state);
    }
}

#[test]
fn end_waits_for_an_unrelated_fade_before_starting_its_own() {
    let fixture = ScriptTestFixture::new("result-wait");
    let (mut session, mut state) = open(&fixture, 1);
    let hud = session.indicators.as_mut().unwrap();
    hud.fade_in_out(false, 600, 0);
    step(&mut session, &mut state);
    session.indicators.as_mut().unwrap().tick_fade(600);
    assert!(!session.indicators().unwrap().fade_in_out_is_dark());
    step(&mut session, &mut state);
    session.indicators.as_mut().unwrap().tick_fade(1000);
    step(&mut session, &mut state);
    assert_eq!(state.mission_end_status, Some((1, 987)));
    assert_eq!(session.game_state().mission_end(), 1);
    assert!(session.game_state().mission_passed());
    assert_eq!(session.mission_failure(), None);
    assert!(!session.indicators().unwrap().fade_in_out_is_dark());
    // The delayed terminal command ended the program's run-through.
    // No CHANGE_MISSION was issued on the frame that returned to the shell.
    assert!(session.next_campaign_transition_target().is_none());
    assert!(session.campaign_finished());
    close(session, state);
}

#[test]
fn every_script_chapter_waits_for_the_vm_without_host_targets_or_shortcuts() {
    let fixture = ScriptTestFixture::new("result-vm");
    let mut tested = 0;
    for scene in CAMPAIGN_CHAPTERS
        .iter()
        .map(|d| d.scene_id)
        .filter(|s| script_owns_chapter(s))
    {
        tested += 1;
        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session.enable_mise01_mission(scene, [0.; 3], 0.);
        session.finish_incoming_transition().unwrap();
        if session.gameplay_tick_state().autodrom_race.active {
            session
                .gameplay_tick
                .script_race
                .configure(5, 12, 0, 44)
                .unwrap();
        }
        session.defer_race_to_script().unwrap();
        let gt = session.gameplay_tick_state_mut();
        assert_eq!(
            gt.story_race(),
            scene.eq_ignore_ascii_case("mise06-autodrom")
        );
        assert!(!gt.autodrom_race.active, "{scene}");
        assert!(!gt.campaign_chapter.active, "{scene}");
        assert_eq!(
            gt.campaign_chapter.apply_player_attack([0.; 3], 500., 200.),
            0
        );
        assert!(gt.hostile_ai.shooters().is_empty(), "{scene}");
        let hud =
            telemetry_from_session(&session, false, 0., 0, 0., [0.; 3], 0., scene, "FOLLOW", 1);
        assert!(
            hud.medkit_blip.is_none() && hud.hostile_blips.is_empty(),
            "{scene}"
        );
        assert!(
            hud.objective_text.is_none() && hud.chapter_banner.is_none(),
            "{scene}"
        );
        assert!(
            !hud.interaction_prompt
                .as_deref()
                .is_some_and(|p| p.contains("[Enter]")),
            "{scene}"
        );
        assert!(session.manual_campaign_transition_target().is_none());
        assert!(session.next_campaign_transition_target().is_none());
        session.gameplay_tick_state_mut().combat.game_over = true;
        assert!(session.requires_scene_retry(), "{scene}");
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
    assert_eq!(tested, 65);
}

#[test]
fn direct_fairplay_offers_enter_only_after_a_win() {
    use crate::campaign_missions::{AUTODROM_CHECKPOINTS_PER_LAP, AUTODROM_TOTAL_LAPS};

    let fixture = ScriptTestFixture::new("result-direct-race");
    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    let scene = "mise06-autodrom";
    session.enable_mise01_mission(scene, [0.; 3], 0.);
    assert!(!session.gameplay_tick_state().story_race());
    assert!(session.manual_campaign_transition_target().is_none());
    let race = &mut session.gameplay_tick_state_mut().autodrom_race;
    for _ in 0..AUTODROM_TOTAL_LAPS as usize * AUTODROM_CHECKPOINTS_PER_LAP {
        let [x, z] = race.next_checkpoint_xz().unwrap();
        race.tick(200, [x, 0., z], 135.);
    }
    assert!(race.finished && race.won);
    assert_eq!(
        session.manual_campaign_transition_target(),
        Some("mise06-oslava")
    );
    let hud = telemetry_from_session(&session, false, 0., 0, 0., [0.; 3], 0., scene, "FOLLOW", 1);
    assert!(hud
        .interaction_prompt
        .as_deref()
        .is_some_and(|p| p.contains("[Enter]")));
    session.gameplay_tick_state_mut().combat.game_over = true;
    assert!(session.next_campaign_transition_target().is_none());
    assert!(!session.requires_scene_retry());
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}
