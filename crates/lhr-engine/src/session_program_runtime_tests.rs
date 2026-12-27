//! Session-owned script execution uses actual game/actor/frame owners.
use super::*;
use crate::actor_world::{ActorSource, ActorWorld};
use crate::original_program::{RuntimeError, RuntimeView};
use crate::script_lookup::LookupError;
use crate::script_scheduler::ActorReferenceId;

struct Diagnostic;
impl MissionProgramDiagnostic for Diagnostic {
    fn message_beep(
        &mut self,
        _: &mut ActorWorld,
        _: &mut ModelArena,
        _: RuntimeView<'_>,
        _: &mut Option<ActorReferenceId>,
        _: &mut FrameReferenceId,
        _: i32,
    ) -> Result<(), LookupError> {
        Err(LookupError::Backend("unexpected missing actor".into()))
    }
}

fn fixture(source: &[u8]) -> Fixture {
    let input = scene2(
        &[
            chunk(0xae20, &actor_record(b"alpha", 1, b"")),
            chunk(0xae50, &program_record(b"main", source)),
        ]
        .concat(),
    );
    Fixture::new(Some(&world(&[dummy(0, b"alpha")])), Some(&input), None)
}
fn run(session: &mut MissionLoadSession) -> Result<(), MissionGlobalProgramError> {
    session.process_owned_program_in_world(
        0,
        16,
        &mut DispatchBudget::new(64).unwrap(),
        &mut Diagnostic,
        ProgramWorldLocales {
            game_default_c_locale: true,
            ls3df_default_c_locale: true,
        },
    )
}
fn finish(session: &mut MissionLoadSession) {
    session.discard_global_program_runtimes_host().unwrap();
    discard(session);
}

struct GamePrograms {
    result: Result<bool, String>,
    calls: usize,
}
impl<'a> GameGlobalProgramWorldRunner<SessionProgramEffects<'a>, Diagnostic> for GamePrograms {
    fn run_game_global(
        &mut self,
        _: &mut crate::mission_content_loading::MissionContentOwner,
        _: &[u8],
        _: &mut DispatchBudget,
        _: &mut MissionProgramWorldContext<'_, SessionProgramEffects<'a>, Diagnostic>,
    ) -> Result<bool, String> {
        self.calls += 1;
        self.result.clone()
    }
}

#[test]
fn named_owned_run_keeps_required_game_first_and_mission_fallback_order() {
    let fixture = fixture(b"commandblock 1\ngame_nightmission 1\ncommandblock 0");
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    let mut game = GamePrograms {
        result: Err("game owner unavailable".into()),
        calls: 0,
    };
    let named = |session: &mut MissionLoadSession, game: &mut GamePrograms| {
        session.run_owned_global_program_in_world(
            b"MAIN",
            game,
            &mut DispatchBudget::new(64).unwrap(),
            &mut Diagnostic,
            ProgramWorldLocales {
                game_default_c_locale: true,
                ls3df_default_c_locale: true,
            },
        )
    };
    assert!(matches!(
        named(&mut session, &mut game),
        Err(NamedGlobalProgramError::GameOwner(_))
    ));
    assert!(!session.game_state().night_mission());
    game.result = Ok(true);
    assert_eq!(
        named(&mut session, &mut game),
        Ok(NamedGlobalProgramOutcome::GameHandled)
    );
    assert!(!session.game_state().night_mission());
    game.result = Ok(false);
    assert_eq!(
        named(&mut session, &mut game),
        Ok(NamedGlobalProgramOutcome::MissionHandled { index: 0 })
    );
    assert!(session.game_state().night_mission());
    assert_eq!(game.calls, 3);
    finish(&mut session);
}

#[test]
fn game_done_start_releases_a_closed_failure_menu_and_never_replays_frame_effects() {
    let input = scene2(&chunk(
        0xae50,
        &program_record(
            b"GameDoneStart",
            b"dim_frm 1\nfindframe 0,\"alpha\"\nfrm_seton 0,0",
        ),
    ));
    let fixture = Fixture::new(Some(&world(&[dummy(0, b"alpha")])), Some(&input), None);
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.global_program_start_for_init().unwrap();
    let frame = session
        .arena
        .scene_find_frame(
            session.scene().unwrap().unwrap(),
            Some(b"alpha"),
            0xffff,
            crate::frame_lookup::MAX_LOOKUP_VISITS,
        )
        .unwrap()
        .unwrap();
    session.arena.set_frame_on(frame, 1).unwrap();
    session.run_mission_done_start().unwrap();
    assert!(!session.game_state().mission_end_flags().game_done);
    assert_eq!(session.arena.state(frame).unwrap().flags & 1, 1);
    session.mark_game_initialized_for_init().unwrap();
    session.script_menu.game_failed(12).unwrap();
    assert!(session
        .run_mission_done_start()
        .unwrap_err()
        .contains("menu"));
    assert!(!session.game_state().mission_end_flags().game_done);
    assert!(session.choose_failure_action(true));
    session.run_mission_done_start().unwrap();
    assert_eq!(session.game_state().mission_end(), 2);
    assert!(session.game_state().mission_end_flags().game_done);
    assert_eq!(session.arena.state(frame).unwrap().flags & 1, 0);
    assert_eq!(session.game_lists.frame_placements.len(), 1);
    let saved = &session.game_lists.frame_placements[0];
    assert_eq!(saved.frame(), session.arena.lookup_reference(frame));
    assert!(saved.on());
    session.arena.set_frame_on(frame, 1).unwrap();
    session.run_mission_done_start().unwrap();
    assert_eq!(session.arena.state(frame).unwrap().flags & 1, 1);
    finish(&mut session);
    assert!(session.run_mission_done_start().is_err());
}

#[test]
fn game_done_start_keeps_the_failed_prefix_and_returns_the_original_diagnostic() {
    let input = scene2(&chunk(
        0xae50,
        &program_record(
            b"GameDoneStart",
            b"dim_frm 1\nfindframe 0,\"alpha\"\nsetmissionnumber 7\nfrm_linkto 0,0\nsetmissionnumber 9",
        ),
    ));
    let fixture = Fixture::new(Some(&world(&[dummy(0, b"alpha")])), Some(&input), None);
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.global_program_start_for_init().unwrap();
    session.mark_game_initialized_for_init().unwrap();
    let reason = session.run_mission_done_start().unwrap_err();
    assert!(
        reason.contains("GameDoneStart") && reason.contains("FRM_LINKTO"),
        "{reason}"
    );
    assert_eq!(session.mission_counters.next_mission_number(), 7);
    session.mission_counters.set_mission_number(4);
    assert_eq!(session.run_mission_done_start(), Err(reason));
    assert_eq!(session.mission_counters.next_mission_number(), 4);
    finish(&mut session);
}

#[test]
fn owned_program_updates_live_game_flags_and_resolves_the_retained_actor() {
    let fixture = fixture(b"commandblock 1\ndim_act 1\nfindactor 0,\"alpha\"\ngame_nightmission 1\nnoanimpreload\ncommandblock 0");
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.game_inline.set_anim_preload(true);
    session.initialize_owned_global_programs().unwrap();
    assert!(!session.game_state().night_mission());
    assert!(session.game_state().anim_preload());
    let scene = session.scene_reference();
    run(&mut session).unwrap();
    assert!(session.game_state().night_mission());
    assert!(!session.game_state().anim_preload());
    assert_eq!(session.scene_reference(), scene);
    let content = &session.loader().unwrap().content;
    let actor = content.actors.world.source(ActorSource::Primary)[0].unwrap();
    assert_eq!(
        content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .actors
            .as_ref()
            .unwrap()[0]
            .reference(),
        Ok(Some(&actor))
    );
    assert_eq!(crate::native_precision::current_precision(), None);
    finish(&mut session);
}

#[test]
fn zatmyse_reaches_the_installed_indicators() {
    let source = b"commandblock 1\nzatmyse 1,0\ncommandblock 0";
    // Without mafiaIndicators the command stops at its effect.
    let owner = fixture(source);
    let mut session = owner.session();
    load(&mut session, &[]).unwrap();
    session.indicators = None;
    session.initialize_owned_global_programs().unwrap();
    let error = run(&mut session).unwrap_err();
    assert!(format!("{error:?}").contains("session mafiaIndicators unavailable"));
    let program = &session.loader().unwrap().content.programs()[0];
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 1);
    finish(&mut session);
    // The fixture's installed HUD fades to dark at once.
    let owner = fixture(source);
    let mut session = owner.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    assert!(!session.indicators.as_ref().unwrap().fade_in_out_is_dark());
    run(&mut session).unwrap();
    let hud = session.indicators.as_ref().unwrap();
    assert!(hud.fade_in_out_is_dark());
    assert_eq!(hud.fade_color(), 0xff00_0000);
    finish(&mut session);
}

#[test]
fn global_police_speed_factor_writes_the_current_ai_shift() {
    // Synthetic prefix puts the first fractional argument at byte 72,
    // matching the Freeride startup failure. The following assignments
    // exercise the other fractional literals seen at global initialization.
    let source = b"commandblock 1\ndim_flt 1\n// police speed at startup\n\
                   police_speed_factor 0.57\ncommandblock 0\n\
                   police_speed_factor 0.6\npolice_speed_factor 0.5\npolice_speed_factor 0.53\n\
                   police_speed_factor 1.25\npolice_speed_factor -0.5";
    assert!(source[72..].starts_with(b"0.57"));
    let fixture = fixture(source);
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    for expected in [0.57_f32, 0.6, 0.5, 0.53, 1.0, 0.0] {
        run(&mut session).unwrap();
        assert_eq!(
            session.ai_manager().police.speed_factor().to_bits(),
            expected.to_bits()
        );
    }
    finish(&mut session);
}

#[test]
fn police_factor_reads_the_live_float_bank_and_guards_out_of_range_indices() {
    let fixture = fixture(
        b"commandblock 1\ndim_flt 1\nlet flt[0] = .25\n\
        police_speed_factor flt[0]\ncommandblock 0\n\
        commandblock 1\nlet flt[0] = .875\npolice_speed_factor flt[0]\ncommandblock 0\n\
        police_speed_factor flt[1]\npolice_speed_factor .5\npolice_speed_factor flt[-2]",
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    for expected in [0.25, 0.875, 0.0, 0.5] {
        run(&mut session).unwrap();
        assert_eq!(session.ai_manager().police.speed_factor(), expected);
    }
    // The original lacks a lower-bound guard. Never turn a would-be
    // out-of-bounds read into a write to the board.
    let error = run(&mut session).unwrap_err();
    assert!(format!("{error:?}").contains("float register outside admitted bank"));
    assert_eq!(session.ai_manager().police.speed_factor(), 0.5);
    finish(&mut session);
}

#[test]
fn policemanager_add_follows_the_live_manager_activity() {
    // Inactive: `"nobody"` resolves to nothing and AddPerson returns at once
    // on an inactive manager; the script advances cleanly.
    let source =
        b"commandblock 1\npolicemanager_add \"nobody\"\ngame_nightmission 1\ncommandblock 0";
    let owner = fixture(source);
    let mut session = owner.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    assert!(!session.police_init().active());
    run(&mut session).unwrap();
    assert!(session.game_state().night_mission());
    assert_eq!(session.police_init().record_count(), 0);
    finish(&mut session);

    // Active + missing actor `"nobody"`: native scan finds no matching human
    // in `act_mission->GetActors()` and advances without adding any record.
    let owner = fixture(source);
    let mut session = owner.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    assert!(session.police_init.apply_set_active(true, 0, false));
    run(&mut session).unwrap();
    assert!(session.game_state().night_mission());
    assert_eq!(session.police_init().record_count(), 0);
    finish(&mut session);

    // Active + real ACTOR_ENTITY human: registers in `police_init`, responds
    // to `GET_PM_*` and `POLICEMANAGER_SETSPEED`, and removes via `POLICEMANAGER_DEL`.
    let entity_script = b"commandblock 1\ndim_act 1\ndim_flt 4\nfindactor 0,\"guard\"\npolicemanager_on 980001,0\npolicemanager_setspeed 72,108\npolicemanager_add \"guard\"\nget_pm_crashtime 0,0\nget_pm_firetime 0,1\nget_pm_state 0,2,0\nget_pm_humanstate 0,3\ncommandblock 0\ncommandblock 1\npolicemanager_del \"guard\"\ncommandblock 0";
    let entity_data = [
        vec![6u8],
        1u32.to_le_bytes().to_vec(),
        0u32.to_le_bytes().to_vec(),
        vec![0u8; 64],
        vec![0u8],
        program_record(b"guard_prog", b"")[6..].to_vec(),
    ]
    .concat();
    let input = scene2(
        &[
            chunk(0x4000, &object(9, b"guard", &[])),
            chunk(0xae20, &actor_record(b"guard", 27, &entity_data)),
            chunk(0xae50, &program_record(b"main", entity_script)),
        ]
        .concat(),
    );
    let owner = Fixture::new(Some(&world(&[])), Some(&input), None);
    let mut session = owner.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    assert!(session.police_init().active());
    assert_eq!(session.police_init().record_count(), 1);
    let guard_id = session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .source(ActorSource::Primary)[0]
        .unwrap()
        .identity();
    assert!(session.police_init().has_record_for_human(guard_id));
    assert!((session.police_init().speed_limit() - 20.0).abs() < 1e-4);
    assert!((session.police_init().speed_limit_arrest() - 30.0).abs() < 1e-4);
    let floats = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields
        .floats
        .as_deref()
        .unwrap();
    assert_eq!(floats, &[0.0, 0.0, 0.0, 0.0]);
    // Second tick runs `policemanager_del "guard"`.
    run(&mut session).unwrap();
    assert_eq!(session.police_init().record_count(), 0);
    assert!(!session.police_init().has_record_for_human(guard_id));
    finish(&mut session);
}

#[test]
fn missing_game_owners_stop_at_the_reached_effect_and_keep_the_prefix() {
    let (unsupported, detail) = ("freeride_scoreon 1", "session mafiaIndicators unavailable");
    let source = format!(
        "commandblock 1\ngame_nightmission 1\n{unsupported}\ngame_nightmission 0\ncommandblock 0"
    );
    let fixture = fixture(source.as_bytes());
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    let hud = session.indicators.take().unwrap();
    session.initialize_owned_global_programs().unwrap();
    let error = run(&mut session).unwrap_err();
    session.install_indicators(hud).unwrap();
    assert_eq!(
        error,
        MissionGlobalProgramError::Runtime(RuntimeError::Scheduler(format!(
            "Backend(Effect({detail:?}))"
        ),))
    );
    assert!(session.game_state().night_mission());
    assert_eq!(
        session.loader().unwrap().content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .program_counter(),
        2
    );
    finish(&mut session);
}

#[test]
fn stream_play_missing_show_advances_and_live_show_refuses() {
    // Empty IShow registry: the native null guard skips Play, SetVolume,
    // StoreVolume and CityMusicOff, so the arm advances with no audio
    // owner at all.
    let empty = fixture(b"commandblock 1\ndim_flt 1\nstream_play 0\ncommandblock 0");
    let mut session = empty.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    finish(&mut session);
    // A live show needs the stream-audio application, which stays
    // deferred: the world refuses loudly instead of faking playback.
    let live = fixture(b"commandblock 1\ndim_flt 1\nstream_play 0\ncommandblock 0");
    let mut session = live.session();
    load(&mut session, &[]).unwrap();
    assert!(session.game_inline.ishows.insert(0));
    session.initialize_owned_global_programs().unwrap();
    let error = run(&mut session).unwrap_err();
    assert_eq!(
        error,
        MissionGlobalProgramError::Runtime(RuntimeError::Scheduler(format!(
            "Backend(Effect({:?}))",
            "session stream audio owner unavailable"
        )))
    );
    finish(&mut session);
}

#[test]
fn timeron_stages_request_and_clears_no_waving_pedestrians() {
    use crate::game_housekeeping::StagedTimer;
    let source = fixture(b"commandblock 1\ntimeron 7,8,9,10\ncommandblock 0");
    let mut session = source.session();
    load(&mut session, &[]).unwrap();
    assert_eq!(session.game_state().timer_request(), None);
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    let hud = session.indicators().unwrap();
    assert!(hud.is_shown(crate::indicators::INDF_TIMER));
    assert_eq!(hud.timer_hms(), (7, 8, 9));
    assert_eq!(hud.timer_interval_ms(), 10_000);
    assert_eq!(
        session.game_state().timer_request(),
        Some(StagedTimer {
            hour: 7,
            minute: 8,
            second: 9,
            interval: 10,
        })
    );
    finish(&mut session);
}

#[test]
fn use_lightcache_collects_empty_prefix_on_a_sceneless_session() {
    // The fixture session selects no scene, so the collector has nothing to
    // walk yet the opcode itself is owned: it succeeds with an empty cache
    // instead of stopping at the reached effect.
    let fixture = fixture(b"commandblock 1\nuse_lightcache\ncommandblock 0");
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    let cache = session
        .game_state()
        .light_cache()
        .expect("light cache retained");
    assert!(cache.lights.is_empty());
    assert_eq!(cache.header.end_token, cache.header.begin_token);
    assert_eq!(session.game_state().light_cache_time(), -1);
    finish(&mut session);
}

#[test]
fn completed_and_stopped_sessions_do_not_share_game_or_program_state() {
    let fixture = fixture(b"commandblock 1\ngame_nightmission 1\ncommandblock 0");
    let mut previous_scene = None;
    for _ in 0..3 {
        let mut session = fixture.session();
        load(&mut session, &[]).unwrap();
        assert!(!session.game_state().night_mission());
        assert_ne!(session.scene_reference(), previous_scene);
        previous_scene = session.scene_reference();
        assert!(matches!(
            run(&mut session),
            Err(MissionGlobalProgramError::Runtime(RuntimeError::Domain(
                "uninitialized program"
            )))
        ));
        session.initialize_owned_global_programs().unwrap();
        run(&mut session).unwrap();
        assert!(session.game_state().night_mission());
        finish(&mut session);
        assert!(session.initialize_owned_global_programs().is_err());
        assert!(run(&mut session).is_err());
    }
}

#[test]
fn mission_objectives_stage_ids_and_help_calls_in_order() {
    let fixture = fixture(
        b"commandblock 1\nmission_objectivesclear\nmission_objectives 5\nmission_objectives 5\nmission_objectivesremove 7\nmission_objectives 3\ncommandblock 0",
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    assert_eq!(session.game_state().objectives(), &[5, 3]);
    use crate::game_loadsave_lifecycle::MissionHelpCall;
    let log = &session.game_state().mission_help_log().calls;
    // Clear, add 5 (display + time), duplicate 5 (nothing), remove 7
    // (nothing), add 3 (display + time): the native call order, recorded.
    assert!(log.contains(&MissionHelpCall::Clear));
    assert!(log.contains(&MissionHelpCall::Add(5)));
    assert!(log.contains(&MissionHelpCall::Add(3)));
    assert!(!log.contains(&MissionHelpCall::Add(7)));
    finish(&mut session);
}

#[test]
fn mission_subtitles_stage_ids_in_call_order() {
    let fixture =
        fixture(b"commandblock 1\nintro_subtitle_add 6,7\nsubtitle_add 9\ncommandblock 0");
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    use crate::game_housekeeping::StagedSubtitle;
    assert_eq!(
        session.game_state().subtitles(),
        &[StagedSubtitle::Intro(6, 7), StagedSubtitle::Simple(9)]
    );
    finish(&mut session);
}

#[test]
fn session_programs_read_the_retained_clock_without_advancing_it() {
    let fixture = fixture(b"commandblock 1\ndim_flt 4\ngetgametime 0\ngetgametime 1\ncommandblock 0\ncommandblock 1\ngetgametime 2\ngetgametime 3\ncommandblock 0");
    let mut session = fixture.session();
    assert!(session.advance_owned_game_time(7).is_err());
    load(&mut session, &[]).unwrap();
    assert_eq!(session.advance_owned_game_time(7).unwrap(), 7);
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    assert_eq!(session.game_state().get_game_time(), 7);
    assert_eq!(session.advance_owned_game_time(5).unwrap(), 12);
    run(&mut session).unwrap();
    assert_eq!(session.game_state().get_game_time(), 12);
    assert_eq!(
        session.loader().unwrap().content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap(),
        &[7.0, 7.0, 12.0, 12.0]
    );
    let clock = session.game_state().game_clock();
    finish(&mut session);
    assert!(session.advance_owned_game_time(1).is_err());
    drop(session);
    assert_eq!(clock.read(), None);
}

#[test]
fn owned_session_program_uses_shared_random_without_reseeding_at_init() {
    let fixture = fixture(b"commandblock 1\ndim_flt 1\nrnd 0,100\ncommandblock 0");
    let mut session = fixture.session();
    assert!(session.seed_owned_game_random(1).is_err());
    load(&mut session, &[]).unwrap();
    session.seed_owned_game_random(1).unwrap();
    assert_eq!(session.game_state().random_source().next_raw(), Some(41));
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    assert_eq!(
        session.loader().unwrap().content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_ref()
            .unwrap()[0],
        67.0
    );
    finish(&mut session);
    assert!(session.seed_owned_game_random(1).is_err());
}

#[test]
fn explicit_tick_step_counts_once_not_once_per_program_instruction() {
    let fixture =
        fixture(b"commandblock 1\ndim_flt 2\ngetgametime 0\ngetgametime 1\ncommandblock 0");
    let mut session = fixture.session();
    assert!(session.advance_owned_game_time(7).is_err());
    assert_eq!(session.game_state().game_frame_count(), 0);
    load(&mut session, &[]).unwrap();
    assert_eq!(session.advance_owned_game_time(7), Ok(7));
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    run(&mut session).unwrap();
    assert_eq!(session.game_state().get_game_time(), 7);
    assert_eq!(session.game_state().game_frame_count(), 1);
    assert_eq!(session.game_state().get_init_frames(), 1);
    assert_eq!(
        session.loader().unwrap().content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_ref()
            .unwrap()
            .as_ref(),
        &[7.0, 7.0]
    );
    assert_eq!(session.advance_owned_game_time(0), Ok(7));
    assert_eq!(session.game_state().game_frame_count(), 2);
    assert_eq!(session.game_state().get_init_frames(), 2);
    finish(&mut session);
    assert!(session.advance_owned_game_time(50).is_err());
    assert_eq!(session.game_state().get_game_time(), 7);
    assert_eq!(session.game_state().game_frame_count(), 2);
    assert_eq!(session.game_state().get_init_frames(), 2);
}

#[test]
fn autosavegame_stages_saves_honors_skip_save_and_disposes_cleanly() {
    let fixture = fixture(
        b"commandblock 1\nautosavegame 5001\nautosavegame 5002,0\nautosavegamefull 5003,1\ncommandblock 0",
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.game_inline.autosave_state.skip_save = true;
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    assert!(!session.game_state().autosave_state().skip_save);
    assert_eq!(session.game_state().autosave_state().mission_name_id, 5003);
    let log = session.game_state().autosave_log();
    assert_eq!(log.saves.len(), 2);
    assert_eq!(log.saves[0].head.number, 2);
    assert!(!log.saves[0].full);
    assert_eq!(log.saves[1].head.number, 3);
    assert!(log.saves[1].full);
    assert_eq!(log.profile_saves, 2);
    assert_eq!(
        log.console_messages,
        vec![(crate::game_loadsave_lifecycle::TEXT_GAME_SAVED, 0x00ff_ffff)]
    );
    finish(&mut session);
}

#[test]
fn stream_lifecycle_policemanager_on_timeroff_cleardifferences_and_citymusic_update_session() {
    let fixture = fixture(
        b"commandblock 1\ndim_flt 1\nstream_create 0,\"music\\theme.ogg\"\nstream_setloop 0,1\nstream_play 0\nstream_fadevol 0,1200,0.2,0.9\nstream_pause 0\nstream_stop 0\nstream_destroy 0\npolicemanager_on 980010,1\ntimeron 1,2,3,4\ntimeroff\ncleardifferences\ncitymusic_off\ncommandblock 0",
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session
        .indicators
        .as_mut()
        .unwrap()
        .add_flags(crate::indicators::INDF_TIMER);
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();

    // Stream created with id 0, played, faded, paused, stopped, and destroyed cleanly.
    let floats = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields
        .floats
        .as_deref()
        .unwrap();
    assert_eq!(floats, &[0.0]);
    assert!(session.game_state().stream_shows().shows.is_empty());
    assert_eq!(session.game_state().stream_shows().city_music_off_calls, 1);
    assert_eq!(session.game_state().stream_shows().fades.len(), 1);
    assert!(session.game_state().city_music_paused());

    // Police manager activated with the exact script arguments.
    assert!(session.police_init().active());

    // TimerOff cleared the staged timer and removed INDF_TIMER from HUD.
    assert_eq!(session.game_state().timer_request(), None);
    assert!(!session
        .indicators
        .as_ref()
        .unwrap()
        .is_shown(crate::indicators::INDF_TIMER));

    // ClearDifferences latched the game flag.
    assert!(session.game_state().clear_diff_data());

    finish(&mut session);
}

#[test]
fn compareownerwithex_branches_on_live_human_car_ownership() {
    let fixture = fixture(
        b"commandblock 1\ndim_act 2\ndim_flt 1\nfindactor 0,\"alpha\"\ncompareownerwithex 0,1,in_none,other\nlabel in_none\nlet flt[0] = 1\ngoto done\nlabel other\nlet flt[0] = 2\nlabel done\ncommandblock 0",
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    // "alpha" is a non-human actor (kind 1), so COMPAREOWNERWITHEX falls through
    // to the next instruction (`label in_none` -> sets flt[0] = 1.0).
    let floats = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields
        .floats
        .as_deref()
        .unwrap();
    assert_eq!(floats, &[1.0]);
    finish(&mut session);
}

#[test]
fn freeride_score_hud_timer_interval_and_save_meta_opcodes_update_session() {
    let fixture = fixture(
        b"commandblock 1\ndim_flt 4\nfreeride_scoreon 1\nfreeride_scoreset 1000\nfreeride_scoreadd 250\nfreeride_scoreget 0\nsetmissionnameid 5570\ngetlastsavenum 1\nenablemap 1\npm_showsymbol 3\npm_showprogress 1\nlet flt[3] = 0.75\npm_setprogress 3\nweather_preparebuffer 4\ntimeron 0,1,30,15\ntimer_getinterval 2\nlet flt[3] = 45\ntimer_setinterval 3\ncommandblock 0",
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.game_inline.autosave_state.savegame.number = 7;
    // TIMERON, not the test, supplies the interval read in the same block.
    assert!(!session
        .indicators()
        .unwrap()
        .is_shown(crate::indicators::INDF_TIMER));
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();

    assert!(session.game_state().score().is_score_on());
    assert_eq!(session.game_state().score().get_score(), 1250);
    assert_eq!(session.game_state().autosave_state().mission_name_id, 5570);
    assert_eq!(session.game_state().weather_buffer(), 4);
    let hud = session.indicators.as_ref().unwrap();
    assert_eq!(hud.bonus_count(), 1250);
    assert!(hud.map_enabled());
    assert!(hud.is_shown(crate::indicators::INDF_SYMBOL));
    assert_eq!(hud.symbol().0, 3);
    assert!(hud.is_shown(crate::indicators::INDF_PROGRESS));
    assert!((hud.progress() - 0.75).abs() < 1e-6);
    assert_eq!(hud.timer_get_interval(), 45);
    let floats = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields
        .floats
        .as_deref()
        .unwrap();
    assert_eq!(&floats[..3], &[1250.0, 7.0, 15.0]);
    finish(&mut session);
}

#[test]
fn global_load_differences_stops_at_the_request_without_a_detector_dispatcher() {
    let fixture = fixture(
        b"commandblock 1\nloaddifferences \"global.chg\"\ngame_nightmission 1\ncommandblock 0",
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    let error = run(&mut session).unwrap_err();
    let reason = format!("{error:?}");
    for expected in ["LOADDIFFERENCES", "global.chg", "live detector session"] {
        assert!(reason.contains(expected), "{reason}");
    }
    let runtime = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(runtime.fields.program_counter(), 1);
    assert!(!session.game_state().night_mission());
    finish(&mut session);
}

#[test]
fn global_frame_position_and_compass_reach_the_live_arena_hud_and_navigation() {
    use crate::frame_transform::FrameKey;
    use crate::indicators::INDF_COMPASS;
    let fixture = fixture(
        b"commandblock 1\ndim_frm 2\ndim_flt 3\nfindframe 0,\"alpha\"\n\
          let flt[0] = 12\nlet flt[1] = 3.5\nlet flt[2] = -9\nfrm_setpos 0,0\n\
          setcompass 0\ncommandblock 0\nsetcompass -1\nsetcompass 1",
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    let target = session.player_statics().navi_frame().unwrap();
    assert_eq!(
        session.gameplay_tick.mission_scripts.compass_target,
        Some(target)
    );
    assert_eq!(
        session
            .arena
            .frame_local_position(FrameKey(target.identity()))
            .unwrap(),
        [12., 3.5, -9.]
    );
    let hud = session.indicators().unwrap();
    assert!(hud.is_shown(INDF_COMPASS));
    assert!(hud.compass_destination_present());

    run(&mut session).unwrap();
    assert_eq!(session.player_statics().navi_frame(), None);
    assert_eq!(session.gameplay_tick.mission_scripts.compass_target, None);
    let hud = session.indicators().unwrap();
    assert!(!hud.is_shown(INDF_COMPASS));
    assert!(hud.compass_destination_present());

    // A valid but empty register sets a null destination and enables the flag.
    run(&mut session).unwrap();
    assert_eq!(session.player_statics().navi_frame(), None);
    let hud = session.indicators().unwrap();
    assert!(hud.is_shown(INDF_COMPASS));
    assert!(!hud.compass_destination_present());
    finish(&mut session);
}

#[test]
fn cp1250_findframe_and_human_set8slot_execute_cleanly_in_session() {
    let source = b"commandblock 1\ndim_frm 2\ndim_act 1\ndim_flt 4\nfindframe 0,\"alpha\"\nfindframe 1,\"ALPHA\"\nfindactor 0,\"alpha\"\nhuman_set8slot 0,1\nhuman_holster 0\ngetmissionnumber 0\nfrm_setpos 0,1\ncommandblock 0";
    let input = scene2(
        &[
            chunk(0xae20, &actor_record(b"alpha", 1, b"")),
            chunk(0xae50, &program_record(b"main", source)),
        ]
        .concat(),
    );
    let fixture = Fixture::new(
        Some(&world(&[dummy(0, b"M\xecsto_A"), dummy(0, b"alpha")])),
        Some(&input),
        None,
    );
    let mut session = fixture.session();
    load(&mut session, &[]).unwrap();
    session.initialize_owned_global_programs().unwrap();
    run(&mut session).unwrap();
    let frames = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields
        .frames
        .as_deref()
        .unwrap();
    assert!(matches!(
        frames[0],
        crate::original_program::RuntimeReferenceSlot::Reference(_)
    ));
    assert_eq!(frames[0], frames[1]);
    finish(&mut session);
}
