use super::*;
use crate::cutscene_recorder::{PROGRAM_EVENT_SIZE, SOUND_EVENT_SIZE};
use crate::game_housekeeping::{StagedSubtitle, CT_DIFF, CT_DIFF_PROGRAMS};
use crate::indicators::{INDF_CUTSCENE, INDF_PLAYER, INDF_WIDESCREEN};
use crate::load_save_ui::{CREDIT_ENTRY_BYTES, CREDIT_NAME};
use crate::session_cutscene_host::tests::build_synthetic_rep;

fn open(
    fixture: &ScriptTestFixture,
    detector: &[u8],
    globals: &[(&[u8], &[u8])],
) -> MissionLoadSession {
    let mut body = Vec::new();
    if !globals.is_empty() {
        let mut records = Vec::new();
        for &(name, source) in globals {
            records.extend(program_record(name, source));
        }
        body.extend(chunk(0xae50, &records));
    }
    if !detector.is_empty() {
        body.extend(detector_actor_chunk(b"trigger", b"scene_owner", detector));
    }
    fixture.write_mission(
        "intro",
        &four_ds(&[dummy_frame(b"trigger"), dummy_frame(b"prop")]),
        &scene2(&body),
    );
    let (mut session, _) = open_test_mission(fixture, "intro");
    session.enable_mise01_mission("intro", [0.; 3], 0.);
    session
}

fn close(mut session: MissionLoadSession) {
    let mut scripts = std::mem::take(&mut session.gameplay_tick.mission_scripts);
    release_mission_script_tick_state(&mut session, &mut scripts);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn lists(rep: &[u8]) -> (usize, usize) {
    let section = |start| u32::from_le_bytes(rep[start..start + 4].try_into().unwrap()) as usize;
    let end = rep.len() - section(0x20);
    (end - section(0x1c), end)
}

fn recording(events: &[(u32, &[u8])]) -> Vec<u8> {
    let mut rep = build_synthetic_rep(
        "prop",
        None,
        [10., 4., 1.],
        [1., 3., 1.],
        [1., 3., 11.],
        0,
        0,
        7200,
    );
    let (start, end) = lists(&rep);
    let mut extra = Vec::new();
    for &(time, name) in events {
        let mut row = [0; PROGRAM_EVENT_SIZE];
        row[..4].copy_from_slice(&time.to_le_bytes());
        row[4..4 + name.len()].copy_from_slice(name);
        extra.extend(row);
    }
    rep[start + 8..start + 12].copy_from_slice(&(extra.len() as u32).to_le_bytes());
    rep[start + 12..start + 16].copy_from_slice(&(SOUND_EVENT_SIZE as u32).to_le_bytes());
    let mut sound = [0; SOUND_EVENT_SIZE];
    sound[8..12].copy_from_slice(b"prop");
    extra.extend(sound);
    rep[0x1c..0x20].copy_from_slice(&((end - start + extra.len()) as u32).to_le_bytes());
    rep.splice(end..end, extra);
    rep
}

#[test]
fn missing_recording_stops_the_actual_instruction_and_cannot_pass_recwaitforend() {
    for command in ["RECLOAD", "RECLOADFULL"] {
        let fixture = ScriptTestFixture::new("missing-record");
        fixture.write("records/intro.rep", &recording(&[]));
        fixture.write("records/absent", &recording(&[]));
        let source = format!("commandblock 1\n{command} \"absent\"\nrecwaitforend\nsetmissionnumber 19\ncommandblock 0");
        let mut session = open(&fixture, source.as_bytes(), &[]);
        assert!(session.script_owns_presentation("intro"));
        session.start_unowned_recording("intro").unwrap();
        assert!(!session.gameplay_tick.cutscene_host.is_playing());
        let error = session.tick_cutscene_scene_frame(16).unwrap_err();
        for part in ["scene_owner", command, "pc=1", "records/absent.rep"] {
            assert!(error.contains(part), "{part}: {error}");
        }
        assert_eq!(session.tick_cutscene_scene_frame(16).unwrap_err(), error);
        assert!(!session.gameplay_tick.cutscene_host.is_playing());
        assert_eq!(session.mission_counters.next_mission_number(), 0);
        assert!(!session.campaign_finished());
        close(session);
    }
}

#[test]
fn unnamed_cutscene_program_reports_its_actor_frame_at_the_interruption() {
    let fixture = ScriptTestFixture::new("anonymous-actor");
    let detector = detector_actor_chunk(
        b"scene starter",
        b"",
        b"commandblock 1\nloaddifferences \"missing.chg\"\ncommandblock 0",
    );
    fixture.write_mission(
        "intro",
        &four_ds(&[dummy_frame(b"scene starter")]),
        &scene2(&detector),
    );
    let (mut session, _) = open_test_mission(&fixture, "intro");
    session.enable_mise01_mission("intro", [0.; 3], 0.);
    let error = session.tick_cutscene_scene_frame(16).unwrap_err();
    for part in ["scene starter", "LOADDIFFERENCES", "pc=1", "missing.chg"] {
        assert!(error.contains(part), "{part}: {error}");
    }
    close(session);
}

#[test]
fn broken_game_init_recording_blocks_the_first_actor_pass() {
    let fixture = ScriptTestFixture::new("init-missing-record");
    let mut session = open(
        &fixture,
        b"commandblock 1\nsetmissionnumber 12\ncommandblock 0",
        &[(
            b"GameInitStart",
            b"commandblock 1\nrecloadfull \"absent\"\ncommandblock 0",
        )],
    );
    let error = session.tick_cutscene_scene_frame(16).unwrap_err();
    for part in ["GameInitStart", "RECLOADFULL", "pc=1", "records/absent.rep"] {
        assert!(error.contains(part), "{part}: {error}");
    }
    assert_eq!(session.mission_counters.next_mission_number(), 0);
    assert_eq!(session.tick_cutscene_scene_frame(16).unwrap_err(), error);
    close(session);
}

#[test]
fn partial_recording_uses_the_named_actor_binding_without_taking_over_the_camera() {
    let fixture = ScriptTestFixture::new("partial-record");
    fixture.write("records/partial.rep", &recording(&[]));
    let mut session = open(
        &fixture,
        b"commandblock 1\ndim_act 1\nfindactor 0,\"trigger\"\nrecclear\n\
          recaddactor 0,\"act0\"\nrecload \"partial\"\nrecwaitforend\n\
          commandblock 1\nrecunload\nsetmissionnumber 7\ncommandblock 0",
        &[],
    );
    session.indicators.as_mut().unwrap().set_flags(INDF_PLAYER);
    session.tick_cutscene_scene_frame(16).unwrap();
    let host = &session.gameplay_tick.cutscene_host;
    assert!(host.is_playing());
    assert_eq!(host.active_rep_name.as_deref(), Some("partial"));
    assert_eq!(host.recorder.actors.len(), 1);
    assert!(host.recorder.recording.rec_actors.is_empty());
    assert!(host.active_camera_pose.is_none());
    assert_eq!(
        session.indicators.as_ref().unwrap().show_flags(),
        INDF_PLAYER
    );
    assert_eq!(session.mission_counters.next_mission_number(), 0);
    session.skip_active_cutscene();
    for _ in 0..3 {
        session.tick_cutscene_scene_frame(16).unwrap();
    }
    assert_eq!(session.mission_counters.next_mission_number(), 7);
    assert!(session
        .gameplay_tick
        .cutscene_host
        .active_rep_name
        .is_none());
    close(session);
}

#[test]
fn partial_load_extends_the_live_recording_without_rewinding_or_releasing_the_scene() {
    use crate::cutscene_recorder::FILE_HEADER_SIZE;
    for (name, count) in [("act0", 1), ("act1", 2)] {
        let fixture = ScriptTestFixture::new("extend-record");
        fixture.write("records/show.rep", &recording(&[]));
        let mut extra = recording(&[]);
        let names = u32::from_le_bytes(extra[4..8].try_into().unwrap()) as usize;
        let slot = FILE_HEADER_SIZE + names + 0x24;
        extra[slot..slot + name.len()].copy_from_slice(name.as_bytes());
        fixture.write("records/extra.rep", &extra);
        let source = format!(
            "commandblock 1\ndim_act 1\nfindactor 0,\"trigger\"\nrecloadfull \"show\"\n\
             commandblock 0\nwait 32\ncommandblock 1\nrecclear\nrecaddactor 0,\"{name}\"\n\
             recload \"extra\"\nsetmissionnumber 28\ncommandblock 0\nrecwaitforend"
        );
        let mut session = open(&fixture, source.as_bytes(), &[]);
        session.tick_cutscene_scene_frame(16).unwrap();
        let original = &session.gameplay_tick.cutscene_host;
        assert!(original.holds_entities());
        let first = original.recorder.recording.actors[0].actor.unwrap();
        let mut elapsed = 16;
        for _ in 0..10 {
            session.tick_cutscene_scene_frame(16).unwrap();
            elapsed += 16;
            if session.mission_counters.next_mission_number() == 28 {
                break;
            }
        }
        assert_eq!(session.mission_counters.next_mission_number(), 28);
        let host = &session.gameplay_tick.cutscene_host;
        assert!(host.is_playing() && host.holds_entities());
        assert_eq!(host.active_rep_name.as_deref(), Some("show"));
        assert!(host.active_camera_pose.is_some());
        assert_eq!(host.recorder.cur_time, elapsed);
        assert_eq!(host.recorder.actors.len(), count);
        let recording = &host.recorder.recording;
        assert_eq!(recording.actors[0].actor, Some(first));
        let row = &recording.actors[recording.find_actor_index(name).unwrap()];
        assert!(!row.in_data && row.records.is_some());
        assert!(recording.rec_actors.is_empty());
        close(session);
    }
}

#[test]
fn malformed_rep_lists_and_unbound_partial_load_cannot_report_playing() {
    for command in ["RECLOADFULL", "RECLOAD"] {
        let fixture = ScriptTestFixture::new("bad-record");
        let mut bytes = recording(&[(0, b"Skipped")]);
        if command == "RECLOADFULL" {
            let (start, _) = lists(&bytes);
            bytes[start + 8..start + 12].copy_from_slice(&39_u32.to_le_bytes());
        }
        fixture.write("records/broken.rep", &bytes);
        let source = format!(
            "commandblock 1\n{command} \"broken.rep\"\nsetmissionnumber 19\ncommandblock 0"
        );
        let mut session = open(&fixture, source.as_bytes(), &[]);
        let error = session.tick_cutscene_scene_frame(16).unwrap_err();
        assert!(
            error.contains(command) && error.contains("broken.rep") && error.contains("pc=1"),
            "{error}"
        );
        assert!(!session.gameplay_tick.cutscene_host.is_playing());
        assert_eq!(session.mission_counters.next_mission_number(), 0);
        close(session);
    }
}

#[test]
fn a_bound_actor_with_no_first_key_is_an_invalid_recording() {
    use crate::cutscene_recorder::{FILE_HEADER_SIZE, RECORDS_BLOCK_HEADER};

    for command in ["RECLOAD", "RECLOADFULL"] {
        let fixture = ScriptTestFixture::new("empty-record");
        let mut bytes = recording(&[]);
        let names = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let size = FILE_HEADER_SIZE + names + 0x64;
        bytes[size..size + 4].copy_from_slice(&(RECORDS_BLOCK_HEADER as u32).to_le_bytes());
        fixture.write("records/empty.rep", &bytes);
        let source = format!(
            "commandblock 1\ndim_act 1\nfindactor 0,\"trigger\"\nrecclear\n\
             recaddactor 0,\"act0\"\n{command} \"empty\"\nrecwaitforend\n\
             setmissionnumber 12\ncommandblock 0"
        );
        let mut session = open(&fixture, source.as_bytes(), &[]);
        let error = session.tick_cutscene_scene_frame(16).unwrap_err();
        for part in ["scene_owner", command, "pc=5", "empty"] {
            assert!(error.contains(part), "{part}: {error}");
        }
        assert!(!session.gameplay_tick.cutscene_host.is_playing());
        assert_eq!(session.mission_counters.next_mission_number(), 0);
        close(session);
    }
}

#[test]
fn explicit_host_search_only_applies_to_a_scene_without_a_program() {
    let fixture = ScriptTestFixture::new("unowned-record");
    fixture.write("records/intro.rep", &recording(&[]));
    let mut session = open(&fixture, b"", &[]);
    assert!(!session.script_owns_presentation("intro"));
    session.start_unowned_recording("intro").unwrap();
    assert!(session.gameplay_tick.cutscene_host.is_playing());
    session.drain_and_tick_cutscene_host(16).unwrap();
    assert!(session
        .gameplay_tick
        .cutscene_host
        .active_camera_pose
        .is_some());
    close(session);
}

#[test]
fn failed_queued_recording_is_visible_and_play_avi_intro_stages_video() {
    let fixture = ScriptTestFixture::new("play-logo");
    let mut session = open(
        &fixture,
        b"commandblock 1\nplay_avi_intro\nsetmissionnumber 19\ncommandblock 0",
        &[],
    );
    session.tick_cutscene_scene_frame(16).unwrap();
    assert_eq!(
        session
            .gameplay_tick
            .mission_scripts
            .take_pending_play_video()
            .as_deref(),
        Some("intro")
    );
    assert_eq!(session.mission_counters.next_mission_number(), 19);
    close(session);
    let fixture = ScriptTestFixture::new("queued-record");
    let mut session = open(&fixture, b"", &[]);
    session
        .gameplay_tick
        .mission_scripts
        .pending_cutscene_commands
        .push_back(CutsceneScriptCommand::LoadFull {
            name: "absent".into(),
        });
    let error = session.drain_and_tick_cutscene_host(16).unwrap_err();
    assert!(
        error.contains("RECLOADFULL") && error.contains("records/absent.rep"),
        "{error}"
    );
    assert_eq!(session.drain_and_tick_cutscene_host(16).unwrap_err(), error);
    close(session);
}

#[test]
fn timed_program_failure_keeps_the_reached_cursor_and_blocks_later_tracks() {
    let fixture = ScriptTestFixture::new("program-error");
    fixture.write(
        "records/show.rep",
        &recording(&[(0, b"Fail"), (0, b"Later")]),
    );
    let mut session = open(
        &fixture,
        b"commandblock 1\nrecloadfull \"show\"\nrecwaitforend\ncommandblock 0",
        &[
            (
                b"Fail",
                b"commandblock 1\nloaddifferences \"missing_diff\"\ncommandblock 0",
            ),
            (
                b"Later",
                b"commandblock 1\nsetmissionnumber 25\ncommandblock 0",
            ),
        ],
    );
    let error = session.tick_cutscene_scene_frame(16).unwrap_err();
    assert!(
        error.contains("Fail") && error.contains("LOADDIFFERENCES") && error.contains("pc=1"),
        "{error}"
    );
    assert_eq!(session.mission_counters.next_mission_number(), 0);
    let recorder = &session.gameplay_tick.cutscene_host.recorder;
    assert_eq!(recorder.programs.last, 0);
    assert_eq!(recorder.sounds.last, -1);
    assert_eq!(recorder.dabing.next, 0);
    assert_eq!(session.tick_cutscene_scene_frame(16).unwrap_err(), error);
    close(session);
}

#[test]
fn timed_global_replaces_recording_without_running_old_suffix() {
    let fixture = ScriptTestFixture::new("record-replace");
    fixture.write(
        "records/show.rep",
        &recording(&[(0, b"Replace"), (0, b"Stale")]),
    );
    fixture.write("records/new.rep", &recording(&[(0, b"NewCue")]));
    let mut session = open(
        &fixture,
        b"commandblock 1\nrecloadfull \"show\"\nrecwaitforend\ncommandblock 0",
        &[
            (
                b"Replace",
                b"commandblock 1\nrecunload\nrecloadfull \"new\"\ncommandblock 0",
            ),
            (
                b"Stale",
                b"commandblock 1\nsetmissionnumber 99\ncommandblock 0",
            ),
            (
                b"NewCue",
                b"commandblock 1\nsetmissionnumber 44\ncommandblock 0",
            ),
        ],
    );
    session.tick_cutscene_scene_frame(16).unwrap();
    let host = &session.gameplay_tick.cutscene_host;
    assert!(host.is_playing());
    assert_eq!(host.active_rep_name.as_deref(), Some("new"));
    assert_eq!(host.recorder.cur_time, 0);
    assert_eq!(host.recorder.programs.last, -1);
    assert_eq!(host.recorder.sounds.last, -1);
    assert_eq!(host.recorder.dabing.next, 0);
    assert_eq!(session.mission_counters.next_mission_number(), 0);
    session.tick_cutscene_scene_frame(16).unwrap();
    let host = &session.gameplay_tick.cutscene_host;
    assert_eq!(host.recorder.cur_time, 16);
    assert_eq!(host.recorder.programs.last, 0);
    assert_eq!(session.mission_counters.next_mission_number(), 44);
    close(session);
}

#[test]
fn recording_calls_diff_then_mission_and_cleans_up_before_the_next_instruction() {
    let fixture = ScriptTestFixture::new("program-order");
    fixture.write(
        "records/show.rep",
        &recording(&[(0, b"Cue"), (16, b"Tail")]),
    );
    let cue = program_record(
        b"Cue",
        b"commandblock 1\ndim_flt 2\nstream_create 0,\"sounds\\sample.ogg\"\n\
          stream_play 0\nsetfilmmusic 0\nsetfilmmusic 0\nlet flt[1] = 123\n\
          stream_setpos 0,1\ncamera_setrange 0.6,731.0\nsetmissionnumber 12\ncommandblock 0",
    );
    fixture.write(
        "diff/start.chg",
        &chunk(CT_DIFF, &chunk(CT_DIFF_PROGRAMS, &cue[6..])),
    );
    let mut session = open(
        &fixture,
        b"commandblock 1\nloaddifferences \"start.chg\"\nrecloadfull \"show\"\n\
          recwaitforend\ncommandblock 1\nrecunload\ncleardifferences\n\
          subtitle_add 7210\ncommandblock 0\nendofmission 1,0",
        &[
            (
                b"Cue",
                b"commandblock 1\nsetmissionnumber 99\ncommandblock 0",
            ),
            (
                b"Tail",
                b"commandblock 1\ndim_flt 3\ngetfilmmusic 1,0\nstream_getpos 1,2\n\
                  stream_setpos 1,2\nstream_pause 1\nsetmissionnumber 23\ncommandblock 0",
            ),
        ],
    );
    session.indicators.as_mut().unwrap().set_flags(INDF_PLAYER);
    session.game_inline.mission_subtitle_add(9);
    session.sound_arena.stage(3, 1, 123);
    let unrelated = session.game_inline.create_ishow(0, false, 1.);
    session.tick_cutscene_scene_frame(16).unwrap();
    let host = &session.gameplay_tick.cutscene_host;
    assert!(host.is_playing());
    assert_eq!(host.recorder.programs.last, 0);
    assert_eq!(host.recorder.sounds.last, 0);
    assert_eq!(host.active_subtitle_id, Some(7200));
    assert!(session.game_state().subtitles().is_empty());
    assert_eq!(
        session.indicators.as_ref().unwrap().show_flags(),
        INDF_CUTSCENE | INDF_WIDESCREEN
    );
    assert!(session.skip_frames_for_tick() >= 1);
    assert!(!session.sound_arena.is_cleared());
    assert_eq!(session.mission_counters.next_mission_number(), 12);
    let scene = session.scene().unwrap().unwrap();
    let camera = session.arena.scene_active_camera(scene).unwrap().unwrap();
    assert_eq!(
        session.arena.camera_clip_range(camera).unwrap(),
        Some([0.6, 731.])
    );
    assert_eq!(session.game_lists.film_music_streams.len(), 1);
    let id = session.game_lists.film_music_streams[0];
    assert_ne!(id, unrelated);
    assert_eq!(
        session
            .game_state()
            .stream_shows()
            .find(id)
            .unwrap()
            .position_ms,
        123
    );
    session.tick_cutscene_scene_frame(16).unwrap();
    assert_eq!(session.mission_counters.next_mission_number(), 23);
    let stream = session.game_state().stream_shows().find(id).unwrap();
    assert!(stream.paused && !stream.playing);
    assert_eq!(stream.position_ms, 123);
    for _ in 0..200 {
        session.tick_cutscene_scene_frame(16).unwrap();
        if session.campaign_finished() {
            break;
        }
    }
    assert!(session.campaign_finished());
    assert!(session.game_state().diff_programs().is_empty());
    let hud = session.indicators.as_ref().unwrap();
    assert_eq!(
        hud.show_flags() & (INDF_PLAYER | INDF_CUTSCENE),
        INDF_PLAYER
    );
    assert!(session.skip_frames_for_tick() >= 2);
    assert!(session.sound_arena.is_cleared());
    assert_eq!(
        session.game_state().subtitles().last(),
        Some(&StagedSubtitle::Simple(7210))
    );
    assert!(session.game_lists.film_music_streams.is_empty());
    assert!(session
        .game_state()
        .stream_shows()
        .find(unrelated)
        .is_some());
    assert!(session.game_state().stream_shows().find(id).is_none());
    assert!(session
        .gameplay_tick
        .cutscene_host
        .active_rep_name
        .is_none());
    close(session);
}

#[test]
fn unusable_credits_keep_the_call_site_and_stop_the_frame() {
    for data in [None, Some(&[0_u8; 3][..])] {
        let fixture = ScriptTestFixture::new("bad-credits");
        if let Some(bytes) = data {
            fixture.write("tables/credits.def", bytes);
        }
        let mut session = open(
            &fixture,
            b"commandblock 1\nsetmissionnumber 13\ncommandblock 0",
            &[(
                b"GameInitStart",
                b"commandblock 1\nsubtitle\ncommandblock 0",
            )],
        );
        let error = session.tick_cutscene_scene_frame(16).unwrap_err();
        for part in ["GameInitStart", "SUBTITLE", "pc=1", "tables/credits.def"] {
            assert!(error.contains(part), "{part}: {error}");
        }
        assert_eq!(session.mission_counters.next_mission_number(), 0);
        assert!(session
            .gameplay_tick
            .cutscene_host
            .credits_overlay()
            .is_none());
        assert_eq!(session.tick_cutscene_scene_frame(16).unwrap_err(), error);
        close(session);
    }
}

#[test]
fn a_blank_credit_title_is_a_spacer_but_an_absent_title_is_an_error() {
    use crate::load_save_ui::CREDIT_TITLE;
    for present in [true, false] {
        let fixture = ScriptTestFixture::new("credits-spacer");
        let mut row = [0; CREDIT_ENTRY_BYTES];
        row[..4].copy_from_slice(&CREDIT_TITLE.to_le_bytes());
        row[8..12].copy_from_slice(&43_u32.to_le_bytes());
        fixture.write("tables/credits.def", &row);
        let id = if present { 43_u32 } else { 42_u32 };
        let mut db = Vec::new();
        for word in [1_u32, 0, id, 16] {
            db.extend(word.to_le_bytes());
        }
        db.push(0);
        fixture.write("tables/textdb_cz.def", &db);
        let mut session = open(&fixture, b"subtitle", &[]);
        let first = session.tick_cutscene_scene_frame(16);
        if present {
            first.unwrap();
            let credits = session
                .gameplay_tick
                .cutscene_host
                .credits_overlay()
                .unwrap();
            assert_eq!(credits.lines.len(), 1);
            assert!(credits.lines[0].title.is_empty());
            assert_eq!(credits.lines[0].y, 600.);
            assert_eq!(credits.total_height, 700.);
        } else {
            let error = first.unwrap_err();
            assert!(
                error.contains("missing localized credit title 43"),
                "{error}"
            );
        }
        close(session);
    }
}

#[test]
fn credits_use_the_file_and_suspend_remaining_tracks_until_skip() {
    let fixture = ScriptTestFixture::new("record-credits");
    fixture.write(
        "records/show.rep",
        &recording(&[(0, b"Roll"), (0, b"Tail")]),
    );
    let mut credit = [0u8; CREDIT_ENTRY_BYTES];
    credit[..4].copy_from_slice(&CREDIT_NAME.to_le_bytes());
    credit[12..17].copy_from_slice(b"\x8aimon");
    fixture.write("tables/credits.def", &credit);
    let mut session = open(
        &fixture,
        b"commandblock 1\nrecloadfull \"show\"\nrecwaitforend\ncommandblock 0",
        &[
            (b"Roll", b"subtitle"),
            (
                b"Tail",
                b"commandblock 1\nsetmissionnumber 11\ncommandblock 0",
            ),
        ],
    );
    let id = session.game_inline.create_ishow(0, false, 1.);
    assert!(session.game_inline.ishow_fade(id, 0., 1., 64, 1.));
    session.tick_cutscene_scene_frame(16).unwrap();
    let host = &session.gameplay_tick.cutscene_host;
    let overlay = host.credits_overlay().unwrap();
    assert_eq!(session.game_state().stream_shows().fades[0].time, 16);
    assert_eq!(overlay.lines[0].text, "Šimon");
    assert_eq!(host.recorder.programs.last, 0);
    assert_eq!(host.recorder.sounds.last, -1);
    let clock = session.game_state().get_game_time();
    session.tick_cutscene_scene_frame(16).unwrap();
    let host = &session.gameplay_tick.cutscene_host;
    assert_eq!(host.recorder.cur_time, 16);
    assert_eq!(host.recorder.dabing.next, 0);
    assert!(host.credits_overlay().unwrap().scroll_y > overlay.scroll_y);
    assert_eq!(session.game_state().get_game_time(), clock);
    session.skip_active_cutscene();
    session.tick_cutscene_scene_frame(16).unwrap();
    let host = &session.gameplay_tick.cutscene_host;
    assert!(host.is_playing() && host.credits_overlay().is_none());
    assert_eq!(host.recorder.cur_time, 16);
    assert_eq!(host.recorder.programs.last, 1);
    assert_eq!(host.recorder.sounds.last, 0);
    assert_eq!(host.recorder.dabing.next, 1);
    assert_eq!(session.mission_counters.next_mission_number(), 11);
    // Finishing the suspended tick on a skip must not age the fade twice.
    assert_eq!(session.game_state().stream_shows().fades[0].time, 16);
    session.tick_cutscene_scene_frame(16).unwrap();
    assert_eq!(session.game_state().stream_shows().fades[0].time, 32);
    close(session);
}
