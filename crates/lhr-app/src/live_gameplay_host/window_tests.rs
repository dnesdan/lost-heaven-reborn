//! Opt-in Windows smoke test for the real presentation and disposal path.
//! Only the input events are supplied by the harness. Run this test in
//! isolation so winit owns a single event loop in its process.
#![forbid(unsafe_code)]

use super::*;
use winit::platform::windows::EventLoopBuilderExtWindows;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    Intro,
    Taxi,
    Map,
    Abandoned,
    Failure,
    Restarted,
    RetryCapture,
    Complete,
}

struct WindowSmoke {
    app: InteractiveGameplayApp,
    stage: Stage,
    started: Instant,
    saw_intro: bool,
    taxi_tick: Option<u64>,
}

impl WindowSmoke {
    fn press(&mut self, events: &ActiveEventLoop, key: KeyCode) {
        self.app
            .dispatch_key(events, key, ElementState::Pressed, false, false);
        if !self.app.exit_requested {
            self.app
                .dispatch_key(events, key, ElementState::Released, false, false);
        }
    }

    fn verify_capture(&self, tick: u64) -> Result<(), String> {
        let path = self
            .app
            .config
            .screenshot_dir
            .join(format!("screenshot_{tick}.png"));
        let png = std::fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.len() <= 24 {
            return Err(format!("invalid capture '{}'", path.display()));
        }
        let size = self
            .app
            .window
            .as_ref()
            .ok_or("missing window")?
            .inner_size();
        if png[16..20] != size.width.to_be_bytes() || png[20..24] != size.height.to_be_bytes() {
            return Err("F12 did not capture the presented extent".into());
        }
        Ok(())
    }

    fn presented(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        let game = self
            .app
            .controller
            .as_ref()
            .ok_or("window has no session")?;
        let state = game.session.gameplay_tick_state();
        let scripts = &state.mission_scripts;
        if scripts.global_init_frontier.is_some() || !scripts.frontiers.is_empty() {
            return Err(format!(
                "script stopped {:?} {:?}",
                scripts.global_init_frontier, scripts.frontiers
            ));
        }
        // Suppressed frames and transient surface loss keep F12 pending.
        // Never accept an earlier capture when the new frame was skipped.
        if game.input.pending_screenshot {
            return Ok(());
        }
        let tick = game.summary.tick_count;
        match self.stage {
            Stage::Intro => {
                if state.cutscene_host.is_playing() {
                    self.saw_intro = true;
                    self.press(events, KeyCode::Escape);
                } else if self.saw_intro
                    && state.in_car.is_some()
                    && !game.session.player_controls_locked()?
                {
                    let seated = *self.taxi_tick.get_or_insert(tick);
                    if tick.saturating_sub(seated) >= 24 {
                        self.press(events, KeyCode::F12);
                        self.stage = Stage::Taxi;
                    }
                }
            }
            Stage::Taxi => {
                self.verify_capture(tick)?;
                if state.in_car.is_none() {
                    return Err("the player left the taxi before E".into());
                }
                self.press(events, KeyCode::Tab);
                self.stage = Stage::Map;
            }
            Stage::Map => {
                if !game.full_map_open {
                    return Err("Tab did not open the map".into());
                }
                self.press(events, KeyCode::Tab);
                self.press(events, KeyCode::KeyE);
                self.stage = Stage::Abandoned;
            }
            Stage::Abandoned if game.session.campaign_failed() => {
                if state.in_car.is_some() || game.session.mission_failure() != Some(1_980_002) {
                    return Err(format!(
                        "unexpected failure after E: {:?}",
                        game.session.mission_failure()
                    ));
                }
                self.press(events, KeyCode::F12);
                self.stage = Stage::Failure;
            }
            Stage::Failure => {
                self.verify_capture(tick)?;
                if game.full_map_open || !game.session.requires_scene_retry() {
                    return Err("mission failure did not leave the restart available".into());
                }
                self.app.config.screenshot_dir.push("retry");
                self.press(events, KeyCode::KeyR);
                self.stage = Stage::Restarted;
            }
            Stage::Restarted if game.has_ticked => {
                if game.session.campaign_failed() || game.full_map_open || game.is_paused() {
                    return Err("failure or menu state survived R".into());
                }
                // Let the opening fade progress beyond the first dark frame.
                if state.cutscene_host.is_playing() && state.cutscene_host.recorder.cur_time >= 2000
                {
                    self.press(events, KeyCode::F12);
                    self.stage = Stage::RetryCapture;
                }
            }
            Stage::RetryCapture => {
                self.verify_capture(tick)?;
                if !state.cutscene_host.is_playing() || game.session.campaign_failed() {
                    return Err("retry did not present the opening recording".into());
                }
                self.stage = Stage::Complete;
                events.exit();
            }
            _ => {}
        }
        Ok(())
    }
}

impl ApplicationHandler for WindowSmoke {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.app.resumed(events);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let redraw = matches!(event, WindowEvent::RedrawRequested);
        self.app.window_event(events, id, event);
        if redraw && !self.app.exit_requested {
            if let Err(why) = self.presented(events) {
                self.app
                    .fail(events, format!("window smoke {:?}: {why}", self.stage));
            }
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.started.elapsed() > Duration::from_secs(240) {
            self.app.fail(
                events,
                format!("window smoke timed out at {:?}", self.stage),
            );
        }
        self.app.about_to_wait(events);
    }
}

#[test]
#[ignore = "opens a Windows GPU window, requires LHR_GAME_ROOT and an optimized build"]
fn installed_window_taxi_failure_and_retry() -> Result<(), String> {
    // Isolate both menu settings and original-format profile files. Set the
    // environment only on the child, never on a concurrent Rust test runner.
    let marker = "LHR_WINDOW_TEST_CHILD";
    if std::env::var_os(marker).is_none() {
        let output = std::env::var_os("LHR_WINDOW_TEST_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("window-smoke-{}", std::process::id()));
        std::fs::create_dir_all(&output).map_err(|why| why.to_string())?;
        let status =
            std::process::Command::new(std::env::current_exe().map_err(|why| why.to_string())?)
                .env(marker, &output)
                .env("LOCALAPPDATA", output.join("profile"))
                .args([
                    "--ignored",
                    "--nocapture",
                    "--test-threads=1",
                    "window_tests::installed_window_taxi_failure_and_retry",
                ])
                .status()
                .map_err(|why| why.to_string())?;
        return if status.success() {
            Ok(())
        } else {
            Err(format!("window smoke child failed with {status}"))
        };
    }

    let output = PathBuf::from(std::env::var_os(marker).unwrap());
    if !save_profile::default_save_dir().starts_with(output.join("profile")) {
        return Err("the smoke session needs an isolated profile directory".into());
    }
    let root = PathBuf::from(std::env::var_os("LHR_GAME_ROOT").ok_or("set LHR_GAME_ROOT")?);
    let mut config = InteractiveGameplayConfig::new(root, "MISE01");
    config.screenshot_dir = output;
    config.validate()?;
    let events = EventLoop::builder()
        .with_any_thread(true)
        .build()
        .map_err(|why| why.to_string())?;
    let mut smoke = WindowSmoke {
        app: InteractiveGameplayApp::new(config),
        stage: Stage::Intro,
        started: Instant::now(),
        saw_intro: false,
        taxi_tick: None,
    };
    let run = events.run_app(&mut smoke).map_err(|why| why.to_string());
    if let Some(controller) = smoke.app.controller.take() {
        let report = controller.shutdown()?;
        if !report.zero_leaks || report.owned_counts_after_disposal != MissionOwnedCounts::default()
        {
            return Err(format!(
                "remaining owners {:?}",
                report.owned_counts_after_disposal
            ));
        }
    }
    run?;
    if let Some(why) = smoke.app.error {
        return Err(why);
    }
    if smoke.stage != Stage::Complete {
        return Err(format!("window closed during {:?}", smoke.stage));
    }
    Ok(())
}
