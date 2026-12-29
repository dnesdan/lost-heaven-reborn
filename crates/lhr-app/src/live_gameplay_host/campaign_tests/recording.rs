//! Original-data regression. The detector starts and ends playback. The loop
//! has only a test timeout, never a skip, manual load, or host-written result.
#![forbid(unsafe_code)]

use super::*;
use lhr_engine::cutscene_recorder::CUTSCENE_END_FOV;
use lhr_engine::game_housekeeping::StagedSubtitle;

#[test]
#[ignore = "requires LHR_GAME_ROOT, plays the complete recorded ending and credits"]
fn installed_campaign_vm_plays_the_ending_to_completion() -> Result<(), String> {
    play_ending(boot("fmv konec", None)?)
}

/// Accept the session returned by `follow(gallery, "fmv konec")` as well as a
/// direct menu selection. Either route owns a fresh Scene and closes it here.
pub(super) fn play_ending(mut session: MissionLoadSession) -> Result<(), String> {
    let result = run(&mut session);
    let cleanup = close(session);
    match (result, cleanup) {
        (Err(error), Err(cleanup)) => Err(format!("{error}, disposal: {cleanup}")),
        (run, cleanup) => run.and(cleanup),
    }
}

fn run(session: &mut MissionLoadSession) -> Result<(), String> {
    let data = lhr_assets::Installation::open(installation()).map_err(|error| error.to_string())?;
    let db = load_localized_text_db(&data).ok_or("ending text database missing")?;
    let scene = CutsceneTimelineState::for_scene("fmv konec");
    assert!(session.script_owns_presentation(&scene.scene_name));
    assert!(!session.gameplay_tick_state().cutscene_host.is_playing());
    let mut audio = playback::Playback::default();
    audio.attach_presentation(session, &data, &scene.scene_name);
    audio.bridge.set_volume_levels(1.0, 1.0);
    assert!(audio.chapter_voice_tracks.is_empty());
    assert!(!audio.bridge.has_music() && !audio.bridge.has_voice());
    let mut started_lines = 0;
    let mut audible_streams = std::collections::BTreeSet::new();
    let mut passed_first_window = false;
    let mut first_camera = None;
    let mut moved = false;
    let mut last_program = -1;
    let mut applied_camera_range = false;
    let mut last_dubbing = 0;
    let mut first_credit = None;
    let mut credits_complete = false;
    let mut localized_credits = false;
    let mut film_ids = Vec::new();
    let mut voices = Vec::new();
    let mut expected_voices = Vec::new();
    let mut captions = Vec::new();
    let mut end_time = None;

    // Sample at the engine's maximum frame step. This also exercises batches
    // of several due program calls in one update, including MusicPlay.
    const STEP: u32 = 83;
    const MUSIC: [&[u8]; 4] = [
        br"sounds\music\city_music_12.ogg",
        br"sounds\music\05 - Calm.ogg",
        br"sounds\music\03 - Fate.ogg",
        br"sounds\music\Lake of Fire.ogg",
    ];
    for _ in 0..9_000 {
        session.tick_cutscene_scene_frame(STEP)?;
        let state = session.gameplay_tick_state();
        let host = &state.cutscene_host;
        let rec = &host.recorder;
        if host.is_playing() {
            assert_eq!(host.active_rep_name.as_deref(), Some("record20x"));
            if end_time.is_none() {
                assert!((1..=STEP as i32).contains(&rec.cur_time));
                assert!(!rec.actors.is_empty());
                assert_eq!(rec.programs.items.len(), 36);
                let end = rec.camera.keys.last().ok_or("missing ending camera")?;
                assert_eq!(end.fov, CUTSCENE_END_FOV);
                assert_eq!(end.time, 265_229);
                end_time = Some(end.time);
                for line in &rec.dabing.items {
                    if !(2..0xffff_fffd).contains(&line.speech) {
                        continue;
                    }
                    let name = format!("sounds/{:08}.wav", line.speech);
                    if let Some(bytes) = data.read_optional(&name).map_err(|e| e.to_string())? {
                        assert!(bytes.starts_with(b"RIFF"), "invalid voice {name}");
                        expected_voices.push(name);
                    } else {
                        eprintln!("record20x: voice {name} missing at {} ms", line.time);
                    }
                }
            }
            if let Some(pose) = host.active_camera_pose {
                let initial = first_camera.get_or_insert(pose.eye);
                moved |= *initial != pose.eye;
            }
            if !applied_camera_range && rec.cur_time > 131_109 {
                assert_eq!(rec.programs.items[14].name_str(), "camera 850");
                assert!(rec.programs.last >= 14);
                let scene = session
                    .scene()
                    .map_err(|e| format!("{e:?}"))?
                    .ok_or("ending scene")?;
                let camera = session
                    .arena()
                    .scene_active_camera(scene)
                    .map_err(|e| format!("{e:?}"))?
                    .ok_or("active ending camera")?;
                assert_eq!(
                    session.arena().camera_clip_range(camera).unwrap(),
                    Some([0.1, 750.])
                );
                applied_camera_range = true;
            }
            last_program = last_program.max(rec.programs.last);
            if rec.dabing.next > last_dubbing {
                for line in &rec.dabing.items[last_dubbing as usize..rec.dabing.next as usize] {
                    if (2..0xffff_fffd).contains(&line.speech) {
                        let path = format!("sounds/{:08}.wav", line.speech);
                        if host.pending_voice_paths.back() == Some(&path) {
                            voices.push(path);
                        }
                    }
                }
                last_dubbing = rec.dabing.next;
            }
            for &id in &session.game_lists().film_music_streams {
                if !film_ids.contains(&id) {
                    let stream = session
                        .game_state()
                        .stream_shows()
                        .find(id)
                        .ok_or("missing film stream")?;
                    assert!(stream.playing && stream.name.is_some());
                    assert_eq!(stream.name.as_deref(), Some(MUSIC[film_ids.len()]));
                    film_ids.push(id);
                }
            }
        }

        let hud = build_cutscene_hud_telemetry_with_host(session, Some(&db), &scene, None);
        if let Some(credits) = &hud.credits_screen {
            let time = (rec.cur_time, session.game_state().get_game_time());
            assert_eq!(*first_credit.get_or_insert(time), time);
            localized_credits |= credits.lines.iter().any(|entry| !entry.title.is_empty());
            credits_complete |= credits.scroll_y + 3.0 >= credits.total_height;
        }
        if let Some(&StagedSubtitle::Simple(id @ (7210 | 7211))) =
            session.game_state().subtitles().last()
        {
            assert!(host.active_rep_name.is_none() && hud.credits_screen.is_none());
            assert!(session.game_state().diff_programs().is_empty());
            assert!(session.game_lists().film_music_streams.is_empty());
            assert!(film_ids.iter().all(|&id| session
                .game_state()
                .stream_shows()
                .find(id)
                .is_none()));
            let text = db
                .lookup_hud_text(id)
                .ok_or_else(|| format!("missing subtitle {id}"))?;
            assert_eq!(hud.subtitle_text.as_deref(), Some(text.as_str()));
            if captions.last().map(|&(last, _)| last) != Some(id) {
                captions.push((id, session.game_state().get_game_time()));
            }
        }
        if session.campaign_finished() {
            break;
        }
        if session.play_pending_speech(&mut audio.bridge) {
            assert!(audio.bridge.has_voice());
            started_lines += 1;
        }
        let speech = audio.bridge.has_voice();
        let samples = audio.mix_tick(session, STEP, &mut None)?;
        assert!(samples.iter().all(|sample| sample.is_finite()));
        let audible = !speech && samples.iter().any(|sample| sample.abs() > 0.00001);
        for stream in &session.game_state().stream_shows().shows {
            if stream.playing && stream.device_volume() > 0. && audible && stream.position_ms != 0 {
                audible_streams.insert(stream.id);
                passed_first_window |= stream.position_ms > 45_000;
            }
        }
        assert!(audio.bridge.music_track().is_none());
    }

    assert!(
        session.campaign_finished(),
        "ending did not reach ENDOFMISSION"
    );
    assert_eq!(
        session
            .gameplay_tick_state()
            .mission_scripts
            .mission_end_status,
        Some((1, 0))
    );
    assert!(session
        .gameplay_tick_state()
        .mission_scripts
        .frontiers
        .is_empty());
    assert!(end_time.is_some() && moved && applied_camera_range);
    // The final event shares the end camera's timestamp. The camera stops
    // before programs are visited and their comparison is strictly '<'.
    assert_eq!(last_program, 34);
    assert_eq!(last_dubbing, 77);
    assert!(!expected_voices.is_empty());
    assert_eq!(
        started_lines,
        expected_voices.len(),
        "the live speech bridge must start every available recording"
    );
    let mut queued = voices.iter();
    for path in expected_voices {
        assert!(
            queued.any(|item| item == &path),
            "missing recorded voice {path}"
        );
    }
    assert!(started_lines > 0);
    assert_eq!(film_ids.len(), 4);
    assert!(
        film_ids.iter().all(|id| audible_streams.contains(id)),
        "{audible_streams:?}"
    );
    assert!(passed_first_window);
    assert!(localized_credits && credits_complete);
    assert_eq!(
        captions.iter().map(|&(id, _)| id).collect::<Vec<_>>(),
        [7210, 7211]
    );
    assert!(captions[1].1 - captions[0].1 >= 4_000);
    assert!(session.game_state().get_game_time() - captions[1].1 >= 4_000);
    eprintln!(
        "record20x complete: {} timed programs, {started_lines} voice starts, {} audible film streams, credits and captions {captions:?}, ENDOFMISSION 1,0",
        last_program + 1,
        film_ids.len(),
    );
    Ok(())
}
