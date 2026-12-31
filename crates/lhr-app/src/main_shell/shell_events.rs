//! Unified window event loops (`App` and `MainShellApp`), Czech Main Menu
//! state machine, and `LiveControllerEventBridge`-backed live gameplay bridge.

use crate::loading_surface::LoadingSwapchain;
use crate::{
    advance_lab_frame, application_key, build_options_menu_overlay, build_scene_selector_overlay,
    cycle_freeride_preset, discover_native_profiles, driving_view, engine_lab, handle_credits_key,
    handle_load_game_browser_key, handle_options_menu_key, handle_profile_select_key_input,
    handle_scene_selector_key, hit_menu_design_rect, lab_camera, live_gameplay_host, menu,
    menu_camera_target_for_selection, menu_navigation, refresh_owned_material_draws, upload_bound,
    App, AppMode, AuthoredMenuCameraPose, CreditsKeyOutcome, CreditsScreenState,
    LoadGameBrowserKeyOutcome, LoadGameBrowserState, MenuCameraSpring, MenuCameraTargets,
    MenuMusicPlayer, OptionsMenuKeyOutcome, ProfileSelectKeyOutcome, ProfileSelectState,
    SceneSelectorKeyOutcome, APP_NEXT_FRAME_AT, INITIAL_CAR_VIEWPORT, RACING_SINGLE_RACE_ID,
};
use glam::{Quat, Vec3};
use lhr_render::Renderer;
use std::{path::PathBuf, sync::Arc};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, KeyEvent, MouseButton, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const MENU_WINDOW_TITLE: &str = "Lost Heaven Reborn — original menu / static scene inspection";

/// Verified real Mafia (2002) scenes selectable from the Czech Main Menu (`3` / `S`) —
/// all 79/79 original PC scenes from `a1.dta` + `a8.dta` verified in DX12 with `zero_leaks=true`.
pub const VERIFIED_SCENES: &[(&str, &str)] = &[
    ("MISE01", "Mise 01 — Nabídka, která se neodmítá"),
    ("00menu", "00menu — 3D Hlavní menu"),
    ("TUTORIAL", "Výuka — Sklad (Tutorial)"),
    ("EXTREME", "Volná jízda — Extrémní"),
    ("autosalon", "Autosalon (Encyklopedie aut)"),
    ("intro", "Intro — Lost Heaven"),
    ("02NORMANCELA", "Prolog — Kavárna (Detektiv Norman)"),
    ("intermezzo02", "Intermezzo 02"),
    ("intermezzo03", "Intermezzo 03"),
    ("intermezzo4", "Intermezzo 04"),
    ("fmv intermezzo05", "Intermezzo 05"),
    ("fmv konec", "Konec hry (FMV)"),
    ("mise02-ulicka", "Mise 02 — Uprchlík (Ulička)"),
    ("mise02a-taxi", "Mise 02a — Uprchlík (Taxikář)"),
    ("MISE02-SALIERY", "Mise 02 — Salieriho bar"),
    ("MISE03-SALIERY", "Mise 03 — Molotov Party (Salieriho bar)"),
    ("mise03-morello", "Mise 03 — Molotov Party (Morellův dvůr)"),
    ("MISE03-SALIERYKONEC", "Mise 03 — Molotov Party (Návrat)"),
    ("MISE04-SALIERY", "Mise 04 — Běžná rutina (Salieriho bar)"),
    ("mise04-mesto", "Mise 04 — Běžná rutina (Město)"),
    ("mise04-krajina", "Mise 04 — Běžná rutina (Venkov)"),
    (
        "MISE04-MOTOREST",
        "Mise 04 — Běžná rutina (Clarkův motorest)",
    ),
    ("MISE05-SALIERY", "Mise 05 — Fairplay (Salieriho bar)"),
    ("mise05-mesto", "Mise 05 — Fairplay (Město)"),
    ("MISE06-SALIERY", "Mise 06 — Fairplay (Závod — Bar)"),
    ("mise06-autodrom", "Mise 06 — Fairplay (Autodrom)"),
    ("mise06-mesto", "Mise 06 — Fairplay (Závod — Město)"),
    ("mise06-oslava", "Mise 06 — Oslava"),
    ("MISE07-SALIERY", "Mise 07 — Sára (Salieriho bar)"),
    ("MISE07-SARA", "Mise 07 — Sára (Noční doprovod)"),
    ("MISE07B-SALIERY", "Mise 07b — Radši si zvykej (Bar)"),
    (
        "MISE07B-CHULIGANI",
        "Mise 07b — Radši si zvykej (Chuligáni)",
    ),
    ("mise08-mesto", "Mise 08 — Kněz (Město)"),
    ("mise08-hotel", "Mise 08 — Kněz (Hotel Corleone)"),
    ("mise08-kostel", "Mise 08 — Kněz (Kostel)"),
    ("MISE09-SALIERY", "Mise 09 — Výlet do přírody (Bar)"),
    ("MISE09-MESTO", "Mise 09 — Výlet do přírody (Město)"),
    ("mise09-krajina", "Mise 09 — Výlet do přírody (Farma)"),
    ("MISE09-PREJIMKA", "Mise 09 — Výlet do přírody (Přejímka)"),
    ("MISE10-SALIERY", "Mise 10 — Omerta (Salieriho bar)"),
    ("MISE10-MESTO", "Mise 10 — Omerta (Město)"),
    ("MISE10-LETISTE", "Mise 10 — Omerta (Letiště)"),
    ("MISE11-SALIERY", "Mise 11 — Návštěva lepších lidí (Bar)"),
    ("mise11-mesto", "Mise 11 — Návštěva lepších lidí (Město)"),
    ("MISE11-VILA", "Mise 11 — Návštěva lepších lidí (Vila)"),
    ("MISE12-SALIERY", "Mise 12 — Skvělý obchod (Salieriho bar)"),
    ("MISE12-MESTO", "Mise 12 — Skvělý obchod (Město)"),
    ("mise12-garage", "Mise 12 — Skvělý obchod (Garáž)"),
    ("mise13-mesto", "Mise 13 — Bon Appétit (Město)"),
    (
        "MISE13-RESTAURACE",
        "Mise 13 — Bon Appétit (Pepeho restaurace)",
    ),
    ("MISE13-MESTO2", "Mise 13 — Bon Appétit (Útok)"),
    ("MISE13-ZRADCE", "Mise 13 — Bon Appétit (Zrádce Carlo)"),
    ("MISE14-SALIERY", "Mise 14 — Všechno nejlepší (Bar)"),
    ("mise14-mesto", "Mise 14 — Všechno nejlepší (Město)"),
    ("mise14-parnik", "Mise 14 — Všechno nejlepší (Parník)"),
    ("mise15-saliery", "Mise 15 — Bastard se štěstím (Bar)"),
    ("mise15-mesto", "Mise 15 — Bastard se štěstím (Město)"),
    ("MISE15-PRISTAV", "Mise 15 — Bastard se štěstím (Přístav)"),
    ("MISE16-SALIERY", "Mise 16 — Smetánka (Salieriho bar)"),
    ("mise16-mesto", "Mise 16 — Smetánka (Město)"),
    ("mise16-krajina", "Mise 16 — Smetánka (Venkov)"),
    ("MISE16-LETISTE", "Mise 16 — Smetánka (Letiště)"),
    ("mise17-saliery", "Mise 17 — Volební kampaň (Bar)"),
    ("mise17-mesto", "Mise 17 — Volební kampaň (Město)"),
    ("mise17-vezeni", "Mise 17 — Volební kampaň (Stará věznice)"),
    ("MISE18-SALIERY", "Mise 18 — Jen tak pro radost (Bar)"),
    ("mise18-mesto", "Mise 18 — Jen tak pro radost (Město)"),
    ("mise18-pristav", "Mise 18 — Jen tak pro radost (Přístav)"),
    ("MISE19-PAULI", "Mise 19 — Melouch (Paulieho byt)"),
    ("mise19-mesto", "Mise 19 — Melouch (Město)"),
    ("mise19-banka", "Mise 19 — Melouch (Banka)"),
    ("MISE20-PAULI", "Mise 20 — Smrt umění (Paulieho byt)"),
    ("MISE20-MESTO", "Mise 20 — Smrt umění (Město)"),
    ("MISE20-GALERY", "Mise 20 — Smrt umění (Galerie)"),
    ("freeride", "Volná jízda — Město (Den)"),
    ("freeridenoc", "Volná jízda — Město (Noc)"),
    ("freeitaly", "Volná jízda — Malá Itálie"),
    ("freekrajina", "Volná jízda — Venkov (Den)"),
    ("freekrajinanoc", "Volná jízda — Venkov (Noc)"),
    ("championship", "Závodní šampionát — Velká cena Lost Heaven"),
];

/// Freeride location/time-of-day presets cycled via `4` / `N` in the Czech Main Menu.
pub const FREERIDE_PRESETS: &[(&str, &str)] = &[
    ("freeride", "Město — Den"),
    ("freeridenoc", "Město — Noc"),
    ("freeitaly", "Malá Itálie"),
    ("freekrajina", "Venkov — Den"),
    ("freekrajinanoc", "Venkov — Noc"),
];

const FREERIDE_CARS: &[(u32, &str)] = &[
    (1, "Bolt Ace"),
    (2, "Schubert Six"),
    (3, "Lassiter V16"),
    (4, "Bolt Model B"),
    (5, "Celeste Marque"),
    (6, "Silver Fletcher"),
];

const FREERIDE_LOCATIONS: &[(u32, &str)] = &[
    (1, "Malá Itálie"),
    (2, "Centrum"),
    (3, "Hoboken"),
    (4, "New Ark"),
    (5, "Works Quarter"),
    (6, "Chinatown"),
];

const FREERIDE_SETUP_ROW_COUNT: usize = 8;
const FREERIDE_SETUP_ROW_LAUNCH: usize = 6;
const FREERIDE_SETUP_ROW_BACK: usize = 7;

/// Interactive modal state for the Czech Freeride Setup dialog
/// (`GM_FreeRide` / `freeride.mnu`) in the Main Menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FreerideSetupModalState {
    pub(crate) open: bool,
    pub(crate) selected_index: usize,
    pub(crate) map_index: usize,
    pub(crate) car_index: usize,
    pub(crate) location_index: usize,
    pub(crate) traffic_pct: u8,
    pub(crate) pedestrians_pct: u8,
    pub(crate) police_pct: u8,
}

impl Default for FreerideSetupModalState {
    fn default() -> Self {
        Self {
            open: false,
            selected_index: 0,
            map_index: 0,
            car_index: 0,
            location_index: 0,
            traffic_pct: 100,
            pedestrians_pct: 100,
            police_pct: 100,
        }
    }
}

impl FreerideSetupModalState {
    fn open_with_preset(&mut self, preset_index: usize) {
        self.open = true;
        self.selected_index = 0;
        self.map_index = preset_index % FREERIDE_PRESETS.len();
    }

    fn close(&mut self) {
        self.open = false;
    }

    fn adjust_row(&mut self, row: usize, delta: i32) {
        let cycle = |idx: &mut usize, len: usize, d: i32| {
            if len == 0 {
                return;
            }
            if d < 0 {
                *idx = (*idx + len - 1) % len;
            } else {
                *idx = (*idx + 1) % len;
            }
        };
        let adjust_pct = |pct: &mut u8, d: i32| {
            if d < 0 {
                *pct = pct.saturating_sub(10);
            } else if d > 0 {
                *pct = (*pct).saturating_add(10).min(100);
            } else if *pct >= 100 {
                *pct = 0;
            } else {
                *pct = (*pct).saturating_add(10).min(100);
            }
        };
        match row {
            0 => cycle(&mut self.map_index, FREERIDE_PRESETS.len(), delta),
            1 => cycle(&mut self.car_index, FREERIDE_CARS.len(), delta),
            2 => cycle(&mut self.location_index, FREERIDE_LOCATIONS.len(), delta),
            3 => adjust_pct(&mut self.traffic_pct, delta),
            4 => adjust_pct(&mut self.pedestrians_pct, delta),
            5 => adjust_pct(&mut self.police_pct, delta),
            _ => {}
        }
    }

    fn to_freeride_state(self) -> lhr_engine::game_loadsave_lifecycle::FreerideState {
        let car_id = FREERIDE_CARS[self.car_index % FREERIDE_CARS.len()].0;
        let location_id = FREERIDE_LOCATIONS[self.location_index % FREERIDE_LOCATIONS.len()].0;
        let mut state = lhr_engine::game_loadsave_lifecycle::FreerideState::default();
        state.store_a(
            car_id,
            0,
            f32::from(self.traffic_pct.min(100)) / 100.0,
            f32::from(self.pedestrians_pct.min(100)) / 100.0,
            f32::from(self.police_pct.min(100)) / 100.0,
        );
        state.store_b(location_id);
        state
    }

    fn to_gpu_view(self) -> lhr_engine::menu_gpu_widgets::MenuFreerideSetupView<'static> {
        lhr_engine::menu_gpu_widgets::MenuFreerideSetupView {
            map_label: FREERIDE_PRESETS[self.map_index % FREERIDE_PRESETS.len()].1,
            car_label: FREERIDE_CARS[self.car_index % FREERIDE_CARS.len()].1,
            location_label: FREERIDE_LOCATIONS[self.location_index % FREERIDE_LOCATIONS.len()].1,
            traffic_pct: self.traffic_pct.min(100),
            pedestrians_pct: self.pedestrians_pct.min(100),
            police_pct: self.police_pct.min(100),
            selected_index: self.selected_index.min(FREERIDE_SETUP_ROW_COUNT - 1),
        }
    }
}

/// Live gameplay mission target launched directly from the Czech Main Menu.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MenuGameplayLaunch {
    NewGameMise01,
    FreeRide,
    RacingChampionship,
    CustomMission(String),
}

impl MenuGameplayLaunch {
    pub(crate) fn mission_name(&self) -> &str {
        match self {
            Self::NewGameMise01 => "MISE01",
            Self::FreeRide => lhr_engine::mission_load_session::FREERIDE_MISSION,
            Self::RacingChampionship => "mise06-autodrom",
            Self::CustomMission(name) if name.eq_ignore_ascii_case("championship") => {
                "mise06-autodrom"
            }
            Self::CustomMission(name) => name.as_str(),
        }
    }

    pub(crate) fn is_racing_championship(&self) -> bool {
        matches!(self, Self::RacingChampionship)
            || matches!(
                self,
                Self::CustomMission(name) if name.eq_ignore_ascii_case("championship")
            )
    }

    pub(crate) fn resolved_with_freeride_preset(self, preset_index: usize) -> Self {
        match self {
            Self::FreeRide => {
                let idx = preset_index % FREERIDE_PRESETS.len();
                let preset_mission = FREERIDE_PRESETS[idx].0;
                if preset_mission
                    .eq_ignore_ascii_case(lhr_engine::mission_load_session::FREERIDE_MISSION)
                {
                    Self::FreeRide
                } else {
                    Self::CustomMission(preset_mission.to_string())
                }
            }
            other => other,
        }
    }

    pub(crate) fn build_config(
        &self,
        root: PathBuf,
        viewport: [u32; 2],
        linear_filtering: bool,
    ) -> live_gameplay_host::InteractiveGameplayConfig {
        let mut config =
            live_gameplay_host::InteractiveGameplayConfig::new(root, self.mission_name());
        config.viewport = viewport;
        config.linear_filtering = linear_filtering;
        config.championship_mode = self.is_racing_championship();
        if matches!(self, Self::FreeRide)
            || self
                .mission_name()
                .eq_ignore_ascii_case(lhr_engine::mission_load_session::FREERIDE_MISSION)
        {
            config.freeride_selection = Some(live_gameplay_host::default_freeride_selection());
        }
        config
    }
}

/// Top-level phase of the single-window Czech Main Menu <-> Live Gameplay loop.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MenuShellPhase {
    MainMenu,
    PlayingFmv { video: String },
    Credits,
    ProfileSelect,
    LoadGameBrowser,
    LiveGameplay { mission: String },
}

/// Discrete menu/gameplay transition triggers handled by [`resolve_menu_shell_transition`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MenuShellInput {
    ActivateAction(menu::Action),
    ClickFreeRideButton,
    ClickLoadGameButton,
    ClickOptionsButton,
    ClickCreditsButton,
    ClickProfileButton,
    #[allow(dead_code)]
    FmvMouseClick,
    ShortcutKey(KeyCode),
    GameplayEscape,
}

/// Pure transition decision for the Czech Main Menu <-> Live Gameplay shell.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MenuShellTransition {
    NoOp,
    ExitApp,
    EnterLiveGameplay(MenuGameplayLaunch),
    LoadSavedGame,
    OpenOptions,
    OpenCredits,
    OpenProfileSelect,
    ReturnToMainMenu,
}

pub(crate) fn resolve_menu_shell_transition(
    phase: &MenuShellPhase,
    input: MenuShellInput,
) -> MenuShellTransition {
    match (phase, input) {
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::NewGame))
        | (MenuShellPhase::MainMenu, MenuShellInput::ShortcutKey(KeyCode::Digit1)) => {
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::NewGameMise01)
        }
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::FreeRide))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickFreeRideButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyF | KeyCode::Digit2),
        ) => MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::FreeRide),
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Tutorial))
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyT | KeyCode::Digit7),
        ) => MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
            "TUTORIAL".to_string(),
        )),
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Extreme))
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyX | KeyCode::Digit8),
        ) => MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
            "EXTREME".to_string(),
        )),
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Racing))
        | (MenuShellPhase::MainMenu, MenuShellInput::ShortcutKey(KeyCode::KeyG)) => {
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::RacingChampionship)
        }
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Intro)) => {
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "intro".to_string(),
            ))
        }
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Carcyclopedia)) => {
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::CustomMission(
                "autosalon".to_string(),
            ))
        }
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::LoadGame))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickLoadGameButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyL | KeyCode::Digit5),
        ) => MenuShellTransition::LoadSavedGame,
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Options))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickOptionsButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyO | KeyCode::Digit6),
        ) => MenuShellTransition::OpenOptions,
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Credits))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickCreditsButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyC | KeyCode::Digit9),
        ) => MenuShellTransition::OpenCredits,
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Profile))
        | (MenuShellPhase::MainMenu, MenuShellInput::ClickProfileButton)
        | (
            MenuShellPhase::MainMenu,
            MenuShellInput::ShortcutKey(KeyCode::KeyP | KeyCode::Digit0),
        ) => MenuShellTransition::OpenProfileSelect,
        (MenuShellPhase::MainMenu, MenuShellInput::ActivateAction(menu::Action::Quit))
        | (MenuShellPhase::MainMenu, MenuShellInput::ShortcutKey(KeyCode::Escape)) => {
            MenuShellTransition::ExitApp
        }
        (
            MenuShellPhase::PlayingFmv { .. },
            MenuShellInput::ShortcutKey(
                KeyCode::Escape | KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter,
            )
            | MenuShellInput::FmvMouseClick,
        )
        | (
            MenuShellPhase::Credits,
            MenuShellInput::ShortcutKey(KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter),
        )
        | (MenuShellPhase::ProfileSelect, MenuShellInput::ShortcutKey(KeyCode::Escape))
        | (MenuShellPhase::LoadGameBrowser, MenuShellInput::ShortcutKey(KeyCode::Escape))
        | (MenuShellPhase::LiveGameplay { .. }, MenuShellInput::GameplayEscape) => {
            MenuShellTransition::ReturnToMainMenu
        }
        _ => MenuShellTransition::NoOp,
    }
}

/// Generic owner for the Main Menu <-> Live Gameplay session lifecycle.
///
/// Guarantees that at most one live session exists at a time, failed launches
/// leave the shell safely on the Main Menu, and every teardown asserts zero
/// leaked session owners before restoring [`MenuShellPhase::MainMenu`].
pub(crate) struct MenuGameplayStateMachine<S> {
    active: Option<(String, S)>,
}

impl<S> Default for MenuGameplayStateMachine<S> {
    fn default() -> Self {
        Self { active: None }
    }
}

impl<S> MenuGameplayStateMachine<S> {
    pub(crate) fn phase(&self) -> MenuShellPhase {
        match &self.active {
            Some((mission, _)) => MenuShellPhase::LiveGameplay {
                mission: mission.clone(),
            },
            None => MenuShellPhase::MainMenu,
        }
    }

    pub(crate) fn active(&self) -> Option<&S> {
        self.active.as_ref().map(|(_, session)| session)
    }

    pub(crate) fn active_mut(&mut self) -> Option<&mut S> {
        self.active.as_mut().map(|(_, session)| session)
    }

    pub(crate) fn launch(
        &mut self,
        launch: MenuGameplayLaunch,
        start: impl FnOnce(&MenuGameplayLaunch) -> Result<S, String>,
    ) -> Result<(), String> {
        if let Some((current, _)) = &self.active {
            return Err(format!(
                "Cannot launch '{}' while live gameplay '{}' is active",
                launch.mission_name(),
                current
            ));
        }
        let mission_name = launch.mission_name().to_string();
        let session = start(&launch)?;
        self.active = Some((mission_name, session));
        Ok(())
    }

    pub(crate) fn teardown_to_menu(
        &mut self,
        shutdown: impl FnOnce(S) -> Result<live_gameplay_host::LiveGameplayShutdownReport, String>,
    ) -> Result<Option<live_gameplay_host::LiveGameplayShutdownReport>, String> {
        let Some((mission, session)) = self.active.take() else {
            return Ok(None);
        };
        let report = shutdown(session)?;
        if !report.zero_leaks
            || report.owned_counts_after_disposal
                != lhr_engine::mission_load_session::MissionOwnedCounts::default()
        {
            return Err(format!(
                "Live gameplay '{mission}' leaked session owners after Esc teardown: {:?}",
                report.owned_counts_after_disposal
            ));
        }
        Ok(Some(report))
    }

    #[cfg(test)]
    pub(crate) fn transition_to_next_mission(
        &mut self,
        next_scene: String,
        shutdown: impl FnOnce(S) -> Result<live_gameplay_host::LiveGameplayShutdownReport, String>,
        start: impl FnOnce(&MenuGameplayLaunch) -> Result<S, String>,
    ) -> Result<Option<live_gameplay_host::LiveGameplayShutdownReport>, String> {
        let report = self.teardown_to_menu(shutdown)?;
        self.launch(MenuGameplayLaunch::CustomMission(next_scene), start)?;
        Ok(report)
    }
}

/// Tracks mission teardown leak status across live gameplay restarts, chapter
/// transitions, menu returns, and application exit so `!report.zero_leaks` is
/// never silently ignored.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct TeardownLeakTracker {
    pub(crate) last_teardown_leaked: bool,
    pub(crate) teardown_leak_count: usize,
}

impl TeardownLeakTracker {
    pub(crate) fn record_report(
        &mut self,
        context: &str,
        report: &live_gameplay_host::LiveGameplayShutdownReport,
    ) -> bool {
        if !report.zero_leaks {
            self.last_teardown_leaked = true;
            self.teardown_leak_count = self.teardown_leak_count.saturating_add(1);
            eprintln!(
                "WARNING [LEAK]: live gameplay teardown ({context}) for '{}' leaked mission owners (ticks={}, leak_events={}, owned_counts={:?})",
                report.mission,
                report.ticks_executed,
                self.teardown_leak_count,
                report.owned_counts_after_disposal,
            );
            true
        } else {
            self.last_teardown_leaked = false;
            false
        }
    }

    pub(crate) fn record_error(&mut self, context: &str, error: &str) {
        self.last_teardown_leaked = true;
        self.teardown_leak_count = self.teardown_leak_count.saturating_add(1);
        eprintln!(
            "WARNING [LEAK/TEARDOWN]: live gameplay teardown ({context}) failed (leak_events={}): {error}",
            self.teardown_leak_count,
        );
    }
}

/// Single-`EventLoop` host shell that seamlessly switches the active window
/// between the Czech Main Menu (`App`) and full live playable gameplay
/// (`LiveGameplaySessionController`) without process restarts or nested loops.
pub(crate) struct MainShellApp {
    pub(crate) app: App,
    cached_installation: Option<Arc<lhr_assets::Installation>>,
    state: MenuGameplayStateMachine<live_gameplay_host::LiveGameplaySessionController>,
    menu_freeride_rect: Option<[f32; 4]>,
    menu_loadgame_rect: Option<[f32; 4]>,
    menu_options_rect: Option<[f32; 4]>,
    menu_credits_rect: Option<[f32; 4]>,
    menu_profile_rect: Option<[f32; 4]>,
    hud_assets: Option<lhr_engine::mafia_hud_assets::MafiaHudAssets>,
    retail_menus: lhr_engine::menu_gpu_widgets::RetailMenuCatalog,
    menu_music: Option<MenuMusicPlayer>,
    menu_pointer_physical: Option<[f32; 2]>,
    scene_selector_open: bool,
    scene_selector_index: usize,
    options: lhr_engine::game_options::GameOptions,
    options_state: live_gameplay_host::shared_bridge::OptionsModalState,
    freeride_setup_modal: FreerideSetupModalState,
    credits_screen: Option<CreditsScreenState>,
    profile_select: Option<ProfileSelectState>,
    load_game_browser: Option<LoadGameBrowserState>,
    active_profile_number: u32,
    active_profile_name: String,
    freeride_preset_index: usize,
    active_launch: Option<MenuGameplayLaunch>,
    event_bridge: live_gameplay_host::LiveControllerEventBridge,
    menu_camera_base_eye: [f32; 3],
    menu_camera_base_dir: [f32; 3],
    menu_camera_focus_dist: f32,
    menu_camera_current_eye: [f32; 3],
    menu_camera_current_dir: [f32; 3],
    menu_camera_targets: MenuCameraTargets,
    menu_camera_spring: MenuCameraSpring,
    menu_camera_started_at: std::time::Instant,
    menu_camera_last_tick: Option<std::time::Instant>,
    fmv: live_gameplay_host::InWindowFmvStateMachine<live_gameplay_host::InWindowFmvPlayer>,
    fmv_next_frame_at: std::time::Instant,
    pending_intro_logos: bool,
    leak_tracker: TeardownLeakTracker,
}

impl MainShellApp {
    pub(crate) fn new(
        app: App,
        cached_installation: Option<Arc<lhr_assets::Installation>>,
        menu_freeride_rect: Option<[f32; 4]>,
        menu_loadgame_rect: Option<[f32; 4]>,
        menu_options_rect: Option<[f32; 4]>,
        menu_credits_rect: Option<[f32; 4]>,
        menu_profile_rect: Option<[f32; 4]>,
        hud_assets: Option<lhr_engine::mafia_hud_assets::MafiaHudAssets>,
    ) -> Self {
        let save_dir = lhr_engine::save_profile::default_save_dir();
        let options = lhr_engine::game_options::GameOptions::load_from_dir(&save_dir);
        let initial_profiles = discover_native_profiles(&save_dir);
        let (active_profile_number, active_profile_name) =
            live_gameplay_host::load_active_profile(&save_dir)
                .or_else(|| {
                    initial_profiles.first().and_then(|p| {
                        let name = p.name_str();
                        (!name.trim().is_empty()).then_some((p.number, name))
                    })
                })
                .unwrap_or_else(|| (0, "Tommy".to_string()));
        let mut menu_music = if app.mode == AppMode::Menu
            && !app.options.headless
            && app.options.frames == 0
            && app.lab.is_none()
            && app.ui.is_some()
        {
            cached_installation
                .as_deref()
                .and_then(MenuMusicPlayer::load_from_installation)
        } else {
            None
        };
        if let Some(music) = menu_music.as_mut() {
            let (music_vol, sfx_vol) = options.effective_volume_levels();
            music.bridge.set_volume_levels(music_vol, sfx_vol);
        }
        let freeride_preset_index = options.freeride_preset_index % FREERIDE_PRESETS.len();
        let menu_camera_base_eye =
            app.camera
                .eye
                .to_array()
                .map(|v| if v.is_finite() { v } else { 0.0 });
        let raw_focus = app.camera.target - app.camera.eye;
        let menu_camera_focus_dist = if raw_focus.is_finite() && raw_focus.length() > 0.05 {
            raw_focus.length()
        } else {
            5.0
        };
        let menu_camera_base_dir = if raw_focus.is_finite() && raw_focus.length_squared() > 1e-8 {
            raw_focus.normalize().to_array()
        } else {
            [0.0, 0.0, 1.0]
        };
        let menu_camera_targets = if app.mode == AppMode::Menu && !app.options.synthetic {
            cached_installation
                .as_deref()
                .map(MenuCameraTargets::load_from_installation)
                .unwrap_or_default()
        } else {
            MenuCameraTargets::default()
        };
        let menu_camera_spring = MenuCameraSpring::new(menu_camera_base_eye, menu_camera_base_dir);
        let retail_menus = match cached_installation.as_deref() {
            Some(installation) => {
                lhr_engine::menu_gpu_widgets::RetailMenuCatalog::load_with_assets(
                    installation,
                    hud_assets.as_ref(),
                )
            }
            None => {
                lhr_engine::menu_gpu_widgets::RetailMenuCatalog::from_assets(hud_assets.as_ref())
            }
        };
        let pending_intro_logos = app.options.play_intro_logos
            && app.mode == AppMode::Menu
            && !app.options.headless
            && app.options.frames == 0
            && app.lab.is_none()
            && app.ui.is_some();
        Self {
            app,
            cached_installation,
            state: MenuGameplayStateMachine::default(),
            menu_freeride_rect,
            menu_loadgame_rect,
            menu_options_rect,
            menu_credits_rect,
            menu_profile_rect,
            hud_assets,
            retail_menus,
            menu_music,
            menu_pointer_physical: None,
            scene_selector_open: false,
            scene_selector_index: 0,
            options,
            options_state: live_gameplay_host::shared_bridge::OptionsModalState::default(),
            freeride_setup_modal: FreerideSetupModalState::default(),
            credits_screen: None,
            profile_select: None,
            load_game_browser: None,
            active_profile_number,
            active_profile_name,
            freeride_preset_index,
            active_launch: None,
            event_bridge: live_gameplay_host::LiveControllerEventBridge::new(),
            menu_camera_base_eye,
            menu_camera_base_dir,
            menu_camera_focus_dist,
            menu_camera_current_eye: menu_camera_base_eye,
            menu_camera_current_dir: menu_camera_base_dir,
            menu_camera_targets,
            menu_camera_spring,
            menu_camera_started_at: std::time::Instant::now(),
            menu_camera_last_tick: None,
            fmv: live_gameplay_host::InWindowFmvStateMachine::new(),
            fmv_next_frame_at: std::time::Instant::now(),
            pending_intro_logos,
            leak_tracker: TeardownLeakTracker::default(),
        }
    }

    fn record_teardown_report(
        &mut self,
        context: &str,
        report: &live_gameplay_host::LiveGameplayShutdownReport,
    ) {
        let _ = self.leak_tracker.record_report(context, report);
    }

    fn record_teardown_error(&mut self, context: &str, error: &str) {
        self.leak_tracker.record_error(context, error);
    }

    #[allow(dead_code)]
    pub(crate) fn options_open(&self) -> bool {
        self.options_state.open
    }

    #[allow(dead_code)]
    pub(crate) fn options_state(&self) -> &live_gameplay_host::shared_bridge::OptionsModalState {
        &self.options_state
    }

    fn menu_camera_selection_index(&self) -> usize {
        if self.load_game_browser.is_some() {
            return 1;
        }
        if self.freeride_setup_modal.open {
            return 2;
        }
        if self.scene_selector_open {
            return 4;
        }
        if self.options_state.open {
            return 5;
        }
        if self.credits_screen.is_some() || self.profile_select.is_some() {
            return 6;
        }
        match self.app.ui.as_ref().map(|ui| ui.activate()) {
            Some(menu::Action::NewGame | menu::Action::Intro) | None => 0,
            Some(menu::Action::LoadGame | menu::Action::Tutorial) => 1,
            Some(menu::Action::FreeRide | menu::Action::Extreme) => 2,
            Some(
                menu::Action::Racing | menu::Action::Carcyclopedia | menu::Action::Multiplayer,
            ) => 3,
            Some(menu::Action::Options) => 5,
            Some(menu::Action::Credits | menu::Action::Profile) => 6,
            Some(menu::Action::Quit) => 7,
            Some(menu::Action::Unsupported(id)) => (id as usize) % 8,
        }
    }

    fn menu_camera_target_item_id(&self) -> u32 {
        use lhr_engine::main_menu;
        if self.load_game_browser.is_some() {
            return main_menu::MAINMENU_ITEM_LOAD_GAME;
        }
        if self.freeride_setup_modal.open {
            return main_menu::MAINMENU_ITEM_FREE_RIDE;
        }
        if self.scene_selector_open {
            return RACING_SINGLE_RACE_ID;
        }
        if self.options_state.open {
            return main_menu::MAINMENU_ITEM_OPTIONS;
        }
        if self.credits_screen.is_some() {
            return main_menu::MAINMENU_ITEM_CREDITS;
        }
        if self.profile_select.is_some() {
            return main_menu::MAINMENU_ITEM_CHANGE_PROFILE;
        }
        self.app
            .ui
            .as_ref()
            .map(menu::MenuUi::focus_id)
            .unwrap_or(main_menu::MAINMENU_ITEM_NEW_GAME)
    }

    fn resolve_authored_menu_camera_pose(&self) -> Option<AuthoredMenuCameraPose> {
        if self.menu_camera_targets.is_empty() {
            return None;
        }
        let item_id = self.menu_camera_target_item_id();
        self.menu_camera_targets
            .pose_for_item_id(item_id)
            .or_else(|| {
                if self.scene_selector_open {
                    self.menu_camera_targets.pose_for_name("free_ride_pos")
                } else {
                    None
                }
            })
            .or_else(|| self.menu_camera_targets.pose_for_name("new_game_pos"))
            .or_else(|| self.menu_camera_targets.pose_for_name("camera_start"))
            .or_else(|| self.menu_camera_targets.pose_for_name("intro_pos"))
    }

    fn update_animated_menu_camera(&mut self) {
        if !self.interactive_menu_active()
            || self.app.options.headless
            || self.app.options.frames > 0
        {
            return;
        }
        let now = std::time::Instant::now();
        let dt = self
            .menu_camera_last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.0, 0.1);
        self.menu_camera_last_tick = Some(now);

        if let Some(authored) = self.resolve_authored_menu_camera_pose() {
            self.menu_camera_spring
                .set_target(authored.eye, authored.dir);
            let (next_eye, next_dir) = self.menu_camera_spring.tick(dt);
            self.menu_camera_current_eye = next_eye;
            self.menu_camera_current_dir = next_dir;
            let eye_vec = Vec3::from_array(next_eye);
            let dir_vec = Vec3::from_array(next_dir);
            if eye_vec.is_finite() && dir_vec.is_finite() && dir_vec.length_squared() > 1e-8 {
                let unit_dir = dir_vec.normalize();
                self.app.camera.eye = eye_vec;
                self.app.camera.target = eye_vec + unit_dir * self.menu_camera_focus_dist;
                let up_target = Vec3::from_array(authored.up);
                if up_target.is_finite() && up_target.length_squared() > 1e-8 {
                    let up_alpha = (1.0 - (-dt * 4.5).exp()).clamp(0.0, 1.0);
                    let blended_up = self.app.camera.up.lerp(up_target.normalize(), up_alpha);
                    if let Some(unit_up) = blended_up.try_normalize() {
                        self.app.camera.up = unit_up;
                    }
                }
            }
            return;
        }

        let elapsed_sec = now
            .saturating_duration_since(self.menu_camera_started_at)
            .as_secs_f32();
        let selected_index = self.menu_camera_selection_index();
        let (target_eye, target_dir) = menu_camera_target_for_selection(
            self.menu_camera_base_eye,
            self.menu_camera_base_dir,
            selected_index,
            elapsed_sec,
        );
        self.menu_camera_spring.set_target(target_eye, target_dir);
        let (next_eye, next_dir) = self.menu_camera_spring.tick(dt);
        self.menu_camera_current_eye = next_eye;
        self.menu_camera_current_dir = next_dir;
        let eye_vec = Vec3::from_array(next_eye);
        let dir_vec = Vec3::from_array(next_dir);
        if eye_vec.is_finite() && dir_vec.is_finite() && dir_vec.length_squared() > 1e-8 {
            let unit_dir = dir_vec.normalize();
            self.app.camera.eye = eye_vec;
            self.app.camera.target = eye_vec + unit_dir * self.menu_camera_focus_dist;
        }
    }

    fn current_shell_phase(&self) -> MenuShellPhase {
        if let Some(mission_phase) = match self.state.phase() {
            MenuShellPhase::LiveGameplay { mission } => {
                Some(MenuShellPhase::LiveGameplay { mission })
            }
            _ => None,
        } {
            return mission_phase;
        }
        if let live_gameplay_host::InWindowFmvPhase::Playing { name } = self.fmv.phase() {
            return MenuShellPhase::PlayingFmv { video: name };
        }
        if self.credits_screen.is_some() {
            MenuShellPhase::Credits
        } else if self.profile_select.is_some() {
            MenuShellPhase::ProfileSelect
        } else if self.load_game_browser.is_some() {
            MenuShellPhase::LoadGameBrowser
        } else {
            MenuShellPhase::MainMenu
        }
    }

    fn uses_gpu_modal_overlay(&self) -> bool {
        !self.app.options.headless
            && (self.credits_screen.is_some()
                || self.profile_select.is_some()
                || self.load_game_browser.is_some()
                || self.options_state.open
                || self.freeride_setup_modal.open)
    }

    fn build_active_gpu_modal_batch(
        &self,
        viewport: [u32; 2],
    ) -> Option<lhr_render::HudSpriteBatch> {
        use lhr_engine::menu_gpu_widgets::{
            build_credits_gpu_batch, build_load_game_gpu_batch, build_profile_select_gpu_batch,
            MenuCreditsLineView, MenuCreditsView, MenuLoadGameView, MenuProfileModalView,
            MenuProfileSelectView,
        };

        if let Some(credits) = self.credits_screen.as_ref() {
            let view = MenuCreditsView {
                header: "AUTOŘI — MAFIA".to_string(),
                lines: credits
                    .lines
                    .iter()
                    .map(|l| MenuCreditsLineView {
                        credit_type: l.credit_type,
                        y: l.y,
                        title: l.title.clone(),
                        text: l.text.clone(),
                        text2: l.text2.clone(),
                    })
                    .collect(),
                scroll_y: credits.scroll_y,
                total_height: credits.total_height,
                footer_hint: "[Šipky] Posun   [Esc / Enter] Zpět".to_string(),
            };
            return Some(build_credits_gpu_batch(&self.retail_menus, &view, viewport));
        }

        if let Some(ps) = self.profile_select.as_ref() {
            let modal = if let Some(edit) = ps.name_edit.as_ref() {
                let caret_visible =
                    (self.menu_camera_started_at.elapsed().as_millis() % 1000) < 500;
                let (title, confirm_label) = match edit.kind {
                    crate::profile_select::ProfileNameEditKind::Create => {
                        ("NOVÝ PROFIL".to_string(), "Vytvořit".to_string())
                    }
                    crate::profile_select::ProfileNameEditKind::Rename { .. } => {
                        ("PŘEJMENOVAT PROFIL".to_string(), "Uložit".to_string())
                    }
                };
                Some(MenuProfileModalView::CreateOrRename {
                    title,
                    input_buffer: edit.buffer.clone(),
                    caret_visible,
                    confirm_label,
                    cancel_label: "Zrušit".to_string(),
                    selected_button: 0,
                })
            } else if let Some(del_idx) = ps.confirm_delete {
                let target_profile_name = ps
                    .profiles
                    .get(del_idx)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_default();
                Some(MenuProfileModalView::ConfirmDelete {
                    title: "SMAZAT PROFIL".to_string(),
                    target_profile_name,
                    prompt_text: "Opravdu chcete smazat tento profil?".to_string(),
                    confirm_selected: true,
                })
            } else {
                None
            };
            let active_profile_index = ps
                .profiles
                .iter()
                .position(|(num, _)| *num == ps.active_profile_number);
            let view = MenuProfileSelectView {
                title: "VÝBĚR PROFILU".to_string(),
                profiles: ps.profiles.iter().map(|(_, name)| name.clone()).collect(),
                active_profile_index,
                selected_index: ps.selected_index,
                include_create_row: true,
                modal,
                status_message: ps.status_message.clone(),
                footer_hint:
                    "Šipky: Výběr  |  Enter: Aktivovat  |  N: Nový  |  F2: Přejmenovat  |  Del: Smazat  |  Esc: Zpět"
                        .to_string(),
            };
            return Some(build_profile_select_gpu_batch(
                &self.retail_menus,
                &view,
                viewport,
            ));
        }

        if let Some(browser) = self.load_game_browser.as_ref() {
            let view = MenuLoadGameView {
                title: format!("NAHRÁT HRU — {}", browser.profile_name),
                profile_name: browser.profile_name.clone(),
                slots: browser
                    .slots
                    .iter()
                    .map(live_gameplay_host::shared_bridge::save_slot_metadata_to_gpu_view)
                    .collect(),
                include_back_row: true,
                selected_index: browser.selected_index,
                status_message: browser.status_message.clone(),
                footer_hint: "Šipky / WASD: Výběr  |  Enter: Načíst  |  Del: Smazat  |  Esc: Zpět"
                    .to_string(),
            };
            return Some(build_load_game_gpu_batch(
                &self.retail_menus,
                &view,
                viewport,
            ));
        }

        if self.options_state.open {
            return Some(
                live_gameplay_host::shared_bridge::build_options_or_controls_gpu_batch(
                    &self.retail_menus,
                    &self.options,
                    &self.options_state,
                    viewport,
                ),
            );
        }

        if self.freeride_setup_modal.open {
            let view = self.freeride_setup_modal.to_gpu_view();
            return Some(
                lhr_engine::menu_gpu_widgets::build_freeride_setup_gpu_batch(
                    &self.retail_menus,
                    &view,
                    viewport,
                ),
            );
        }

        None
    }

    fn refresh_menu_overlay(&self) -> Result<(), String> {
        if self.uses_gpu_modal_overlay()
            || (!self.scene_selector_open
                && !self.options_state.open
                && !self.freeride_setup_modal.open
                && self.credits_screen.is_none()
                && self.profile_select.is_none()
                && self.load_game_browser.is_none())
        {
            return self.app.refresh_menu();
        }
        if let (Some(mut pixels), Some(renderer)) =
            (self.app.render_menu_texture(), &self.app.renderer)
        {
            let telemetry = lhr_engine::session_hud_overlay::LiveHudTelemetry {
                credits_screen: self
                    .credits_screen
                    .as_ref()
                    .map(CreditsScreenState::to_overlay),
                options_menu: if self.credits_screen.is_none() {
                    self.profile_select
                        .as_ref()
                        .map(ProfileSelectState::to_overlay)
                        .or_else(|| {
                            self.load_game_browser
                                .as_ref()
                                .map(LoadGameBrowserState::to_overlay)
                        })
                        .or_else(|| {
                            self.options_state.open.then(|| {
                                build_options_menu_overlay(&self.options, &self.options_state)
                            })
                        })
                } else {
                    None
                },
                scene_selector: (self.credits_screen.is_none()
                    && self.profile_select.is_none()
                    && self.load_game_browser.is_none()
                    && !self.options_state.open
                    && self.scene_selector_open)
                    .then(|| build_scene_selector_overlay(self.scene_selector_index)),
                ..lhr_engine::session_hud_overlay::LiveHudTelemetry::default()
            };
            lhr_engine::session_hud_overlay::composite_hud_rgba8_with_assets(
                &mut pixels.rgba,
                pixels.width,
                pixels.height,
                &telemetry,
                self.hud_assets.as_ref(),
            );
            if let Some(last_mesh) = self.app.scene.meshes.len().checked_sub(1) {
                renderer.update_texture(last_mesh, &pixels)?;
            }
        }
        Ok(())
    }

    fn interactive_menu_active(&self) -> bool {
        !self.fmv.is_active()
            && self.state.active().is_none()
            && self.app.mode == AppMode::Menu
            && self.app.lab.is_none()
            && self.app.ui.is_some()
    }

    fn resume_menu_after_fmv(&mut self, event_loop: &ActiveEventLoop) {
        self.app.keys.clear();
        self.app.menu_shift = false;
        self.app.pointer.leave();
        self.menu_pointer_physical = None;
        self.menu_camera_last_tick = None;
        self.app
            .runtime_engine
            .reset_clock(&mut self.app.clock_backend);
        if let Err(error) = self.refresh_menu_overlay() {
            self.app.fail(event_loop, &error);
            return;
        }
        let next_frame_at = std::time::Instant::now() + std::time::Duration::from_millis(16);
        APP_NEXT_FRAME_AT.with(|slot| slot.set(Some(next_frame_at)));
        event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next_frame_at));
        if let Some(music) = self.menu_music.as_mut() {
            let (music_vol, sfx_vol) = self.options.effective_volume_levels();
            music.bridge.set_volume_levels(music_vol, sfx_vol);
            music.start_output();
        }
        if let Some(window) = self.app.window.as_ref() {
            window.set_title(MENU_WINDOW_TITLE);
            window.request_redraw();
        }
    }

    fn reconfigure_menu_swapchain(&mut self) -> Result<(), String> {
        let size = self
            .app
            .window
            .as_ref()
            .ok_or("Menu window absent")?
            .inner_size();
        let config = self
            .app
            .config
            .as_mut()
            .ok_or("Menu surface configuration absent")?;
        config.width = size.width.max(1);
        config.height = size.height.max(1);
        config.present_mode = live_gameplay_host::present_mode_for_vsync(self.options.vsync);
        let renderer = self.app.renderer.as_ref().ok_or("Menu renderer absent")?;
        let swapchain = self.app.swapchain.as_mut().ok_or("Menu swapchain absent")?;
        swapchain.configure_for_device(&renderer.device, config)
    }

    fn dispatch_menu_transition(
        &mut self,
        event_loop: &ActiveEventLoop,
        transition: MenuShellTransition,
    ) {
        match transition {
            MenuShellTransition::NoOp => {}
            MenuShellTransition::ExitApp => event_loop.exit(),
            MenuShellTransition::EnterLiveGameplay(MenuGameplayLaunch::FreeRide) => {
                self.open_freeride_setup_modal(event_loop);
            }
            MenuShellTransition::EnterLiveGameplay(launch) => {
                self.start_live_gameplay(event_loop, launch);
            }
            MenuShellTransition::LoadSavedGame => {
                self.open_load_game_browser(event_loop);
            }
            MenuShellTransition::OpenOptions => {
                self.scene_selector_open = false;
                self.freeride_setup_modal.close();
                self.credits_screen = None;
                self.profile_select = None;
                self.load_game_browser = None;
                self.options_state.open_root();
                if let Err(error) = self.refresh_menu_overlay() {
                    self.app.fail(event_loop, &error);
                }
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            }
            MenuShellTransition::OpenCredits => {
                self.scene_selector_open = false;
                self.freeride_setup_modal.close();
                self.options_state.close();
                self.profile_select = None;
                self.load_game_browser = None;
                let cached_inst = self
                    .cached_installation
                    .clone()
                    .or_else(|| self.app.cached_installation().ok().flatten());
                let credits = CreditsScreenState::load_from_installation(cached_inst.as_deref());
                println!(
                    "Opening Credits screen ({} authentic entries from tables/credits.def)",
                    credits.lines.len()
                );
                self.credits_screen = Some(credits);
                if let Err(error) = self.refresh_menu_overlay() {
                    self.app.fail(event_loop, &error);
                }
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            }
            MenuShellTransition::OpenProfileSelect => {
                self.scene_selector_open = false;
                self.freeride_setup_modal.close();
                self.options_state.close();
                self.credits_screen = None;
                self.load_game_browser = None;
                let save_dir = lhr_engine::save_profile::default_save_dir();
                let mut selector =
                    ProfileSelectState::open(&save_dir, self.app.options.root.as_deref());
                if let Some(idx) = selector
                    .profiles
                    .iter()
                    .position(|(num, name)| {
                        *num == self.active_profile_number
                            && name.eq_ignore_ascii_case(&self.active_profile_name)
                    })
                    .or_else(|| {
                        selector.profiles.iter().position(|(_, name)| {
                            name.eq_ignore_ascii_case(&self.active_profile_name)
                        })
                    })
                {
                    selector.selected_index = idx;
                    selector.active_profile_number = selector.profiles[idx].0;
                    selector.active_profile_name = selector.profiles[idx].1.clone();
                }
                println!(
                    "Opening Profile Selector (active='{}', {} profiles)",
                    selector.active_profile_name,
                    selector.profiles.len()
                );
                self.profile_select = Some(selector);
                if let Err(error) = self.refresh_menu_overlay() {
                    self.app.fail(event_loop, &error);
                }
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            }
            MenuShellTransition::ReturnToMainMenu => {
                if self.state.active().is_some() {
                    self.return_to_main_menu(event_loop);
                } else {
                    self.credits_screen = None;
                    self.profile_select = None;
                    self.load_game_browser = None;
                    self.options_state.close();
                    self.freeride_setup_modal.close();
                    self.scene_selector_open = false;
                    if let Err(error) = self.refresh_menu_overlay() {
                        self.app.fail(event_loop, &error);
                    }
                    if let Some(window) = self.app.window.as_ref() {
                        window.request_redraw();
                    }
                }
            }
        }
    }

    fn open_freeride_setup_modal(&mut self, event_loop: &ActiveEventLoop) {
        self.scene_selector_open = false;
        self.options_state.close();
        self.credits_screen = None;
        self.profile_select = None;
        self.load_game_browser = None;
        self.freeride_setup_modal
            .open_with_preset(self.freeride_preset_index);
        self.refresh_menu_and_redraw(event_loop);
    }

    fn open_load_game_browser(&mut self, event_loop: &ActiveEventLoop) {
        self.scene_selector_open = false;
        self.freeride_setup_modal.close();
        self.options_state.close();
        self.credits_screen = None;
        self.profile_select = None;
        let save_dir = lhr_engine::save_profile::default_save_dir();
        let browser = LoadGameBrowserState::open(
            &save_dir,
            self.active_profile_number,
            self.active_profile_name.clone(),
        );
        let occupied_count = browser.slots.iter().filter(|s| s.occupied).count();
        println!(
            "Opening Load Game Slot Browser for '{}' ({occupied_count}/{} slots occupied)",
            browser.profile_name,
            browser.slots.len()
        );
        self.load_game_browser = Some(browser);
        if let Err(error) = self.refresh_menu_overlay() {
            self.app.fail(event_loop, &error);
        }
        if let Some(window) = self.app.window.as_ref() {
            window.request_redraw();
        }
    }

    fn start_live_gameplay(&mut self, event_loop: &ActiveEventLoop, launch: MenuGameplayLaunch) {
        self.start_live_gameplay_with_state(event_loop, launch, None, None, None);
    }

    fn start_live_gameplay_with_state(
        &mut self,
        event_loop: &ActiveEventLoop,
        launch: MenuGameplayLaunch,
        pending_binary_save: Option<lhr_engine::binary_savegame::BinarySaveSnapshot>,
        incoming_change: Option<live_gameplay_host::CampaignArrival>,
        freeride_selection_override: Option<lhr_engine::game_loadsave_lifecycle::FreerideState>,
    ) {
        let launch = launch.resolved_with_freeride_preset(self.freeride_preset_index);
        let Some(root) = self.app.options.root.clone() else {
            eprintln!("Cannot start live gameplay without --root installation directory");
            return;
        };
        if let Some(window) = self.app.window.as_ref() {
            if self.options.display_mode == lhr_engine::game_options::DisplayMode::Windowed {
                let current = window.inner_size();
                let [target_w, target_h] = self.options.resolution_preset.dimensions();
                if current.width < target_w && current.height < target_h {
                    live_gameplay_host::apply_window_display_options(window, &self.options);
                }
            } else {
                live_gameplay_host::apply_window_display_options(window, &self.options);
            }
        }
        let Some(menu_renderer) = &self.app.renderer else {
            self.app
                .fail(event_loop, "Menu graphics device unavailable");
            return;
        };
        menu_renderer.device.poll(wgpu::Maintain::Wait);
        let gpu = menu_renderer.render_device();
        let Some(window) = self.app.window.as_ref() else {
            self.app.fail(event_loop, "Menu window unavailable");
            return;
        };
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);
        let Some(mut surface_config) = self.app.config.clone() else {
            self.app
                .fail(event_loop, "Menu presentation configuration unavailable");
            return;
        };
        surface_config.width = width;
        surface_config.height = height;
        surface_config.present_mode =
            live_gameplay_host::present_mode_for_vsync(self.options.vsync);
        let mut gameplay_config =
            launch.build_config(root, [width, height], self.app.options.linear);
        if let Some(freeride_selection) = freeride_selection_override {
            gameplay_config.freeride_selection = Some(freeride_selection);
        }
        gameplay_config.active_profile_number = self.active_profile_number;
        gameplay_config.active_profile_name = self.active_profile_name.clone();
        gameplay_config.pending_binary_save = pending_binary_save;
        gameplay_config.incoming_change = incoming_change;
        let Some(adapter) = self.app.adapter.as_ref() else {
            self.app.fail(event_loop, "Graphics adapter unavailable");
            return;
        };
        let Some(swapchain) = self.app.swapchain.as_mut() else {
            self.app
                .fail(event_loop, "Presentation swapchain unavailable");
            return;
        };

        let launch_mission_label = launch.mission_name().to_string();
        if let Some(music) = self.menu_music.as_mut() {
            music.stop_output();
        }
        println!("Czech Main Menu -> launching live playable '{launch_mission_label}'...");
        let launch_result = self.state.launch(launch.clone(), |_| {
            live_gameplay_host::LiveGameplaySessionController::start_on_swapchain(
                gameplay_config,
                adapter,
                gpu,
                swapchain,
                surface_config,
            )
        });
        match launch_result {
            Ok(()) => {
                self.active_launch = Some(launch);
                self.scene_selector_open = false;
                self.options_state.close();
                self.freeride_setup_modal.close();
                self.load_game_browser = None;
                self.app.keys.clear();
                self.app.menu_shift = false;
                self.app.pointer.leave();
                self.menu_pointer_physical = None;
                if let (Some(window), Some(controller)) =
                    (self.app.window.as_ref(), self.state.active_mut())
                {
                    window.set_title(&controller.window_title());
                    controller.sync_cursor_capture(window);
                    window.request_redraw();
                }
            }
            Err(error) => {
                eprintln!(
                    "Cannot start live gameplay '{launch_mission_label}': {error}; staying on Czech Main Menu",
                );
                if let Err(reconfig_err) = self.reconfigure_menu_swapchain() {
                    self.app.fail(
                        event_loop,
                        &format!("{error}; menu swapchain recovery failed: {reconfig_err}"),
                    );
                } else {
                    if let Some(music) = self.menu_music.as_mut() {
                        music.start_output();
                    }
                    if let Some(window) = self.app.window.as_ref() {
                        window.set_title(MENU_WINDOW_TITLE);
                        window.request_redraw();
                    }
                }
            }
        }
    }

    fn restart_live_gameplay(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(window) = self.app.window.as_ref() {
            live_gameplay_host::shared_bridge::apply_window_cursor_capture(window, false);
        }
        let incoming = self
            .state
            .active()
            .and_then(|session| session.initial_mission_change());
        let Some(relaunch) = self.active_launch.clone() else {
            self.return_to_main_menu(event_loop);
            return;
        };
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("restart", &report);
                println!(
                    "Restarting live gameplay '{}': previous ticks={} zero_leaks={} owned_counts={:?}",
                    report.mission,
                    report.ticks_executed,
                    report.zero_leaks,
                    report.owned_counts_after_disposal,
                );
            }
            Ok(None) => return,
            Err(error) => {
                self.record_teardown_error("restart", &error);
                self.app.fail(event_loop, &error);
                return;
            }
        }
        self.active_launch = None;
        self.start_live_gameplay_with_state(event_loop, relaunch, None, incoming, None);
    }

    fn transition_to_next_mission(&mut self, event_loop: &ActiveEventLoop, next_scene: String) {
        if let Some(window) = self.app.window.as_ref() {
            live_gameplay_host::shared_bridge::apply_window_cursor_capture(window, false);
        }
        let incoming = match self
            .state
            .active()
            .map(|session| session.campaign_arrival())
            .transpose()
        {
            Ok(arrival) => arrival,
            Err(error) => {
                self.app.fail(event_loop, &error);
                return;
            }
        };
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("next_mission", &report);
                println!(
                    "Campaign chapter complete ('{}', ticks={}, zero_leaks={}, owned_counts={:?}) -> transitioning directly to '{}'",
                    report.mission,
                    report.ticks_executed,
                    report.zero_leaks,
                    report.owned_counts_after_disposal,
                    next_scene,
                );
            }
            Ok(None) => return,
            Err(error) => {
                self.record_teardown_error("next_mission", &error);
                self.app.fail(event_loop, &error);
                return;
            }
        }
        self.active_launch = None;
        self.start_live_gameplay_with_state(
            event_loop,
            MenuGameplayLaunch::CustomMission(next_scene),
            None,
            incoming,
            None,
        );
    }

    fn transition_to_saved_mission(
        &mut self,
        event_loop: &ActiveEventLoop,
        mission_name: String,
        snapshot: lhr_engine::binary_savegame::BinarySaveSnapshot,
    ) {
        if let Some(window) = self.app.window.as_ref() {
            live_gameplay_host::shared_bridge::apply_window_cursor_capture(window, false);
        }
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("load_saved_mission", &report);
                println!(
                    "Cross-mission save load from '{}' (ticks={}, zero_leaks={}, owned_counts={:?}) -> reloading '{}'",
                    report.mission,
                    report.ticks_executed,
                    report.zero_leaks,
                    report.owned_counts_after_disposal,
                    mission_name,
                );
            }
            Ok(None) => {}
            Err(error) => {
                self.record_teardown_error("load_saved_mission", &error);
                self.app.fail(event_loop, &error);
                return;
            }
        }
        self.active_launch = None;
        let launch = if snapshot.restores_championship() {
            MenuGameplayLaunch::RacingChampionship
        } else {
            MenuGameplayLaunch::CustomMission(mission_name)
        };
        self.start_live_gameplay_with_state(event_loop, launch, Some(snapshot), None, None);
    }

    fn return_to_main_menu(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(window) = self.app.window.as_ref() {
            live_gameplay_host::shared_bridge::apply_window_cursor_capture(window, false);
        }
        self.active_launch = None;
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("return_to_main_menu", &report);
                println!(
                    "Returned to Czech Main Menu from '{}': ticks={} zero_leaks={} owned_counts={:?}",
                    report.mission,
                    report.ticks_executed,
                    report.zero_leaks,
                    report.owned_counts_after_disposal,
                );
            }
            Ok(None) => return,
            Err(error) => {
                self.record_teardown_error("return_to_main_menu", &error);
                self.app.fail(event_loop, &error);
                return;
            }
        }
        self.options = lhr_engine::game_options::GameOptions::load_from_dir(
            &lhr_engine::save_profile::default_save_dir(),
        );
        if let Err(error) = self.reconfigure_menu_swapchain() {
            self.app.fail(event_loop, &error);
            return;
        }
        self.app.keys.clear();
        self.app.menu_shift = false;
        self.app.pointer.leave();
        self.menu_pointer_physical = None;
        self.menu_camera_last_tick = None;
        self.app
            .runtime_engine
            .reset_clock(&mut self.app.clock_backend);
        if let Err(error) = self.app.refresh_menu() {
            self.app.fail(event_loop, &error);
            return;
        }
        let next_frame_at = std::time::Instant::now() + std::time::Duration::from_millis(16);
        APP_NEXT_FRAME_AT.with(|slot| slot.set(Some(next_frame_at)));
        event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next_frame_at));
        if let Some(music) = self.menu_music.as_mut() {
            let (music_vol, sfx_vol) = self.options.effective_volume_levels();
            music.bridge.set_volume_levels(music_vol, sfx_vol);
            music.start_output();
        }
        if let Some(window) = self.app.window.as_ref() {
            window.set_title(MENU_WINDOW_TITLE);
            window.request_redraw();
        }
    }

    pub(crate) fn teardown_live_gameplay_for_exit(&mut self) {
        if let Some(window) = self.app.window.as_ref() {
            live_gameplay_host::shared_bridge::apply_window_cursor_capture(window, false);
        }
        self.fmv
            .shutdown(live_gameplay_host::InWindowFmvPlayer::stop);
        if let Some(music) = self.menu_music.as_mut() {
            music.stop_output();
        }
        match self
            .state
            .teardown_to_menu(live_gameplay_host::LiveGameplaySessionController::shutdown)
        {
            Ok(Some(report)) => {
                self.record_teardown_report("exit", &report);
                if !report.zero_leaks && self.app.error.is_none() {
                    self.app.error = Some(format!(
                        "Live gameplay '{}' leaked session owners on exit: {:?}",
                        report.mission, report.owned_counts_after_disposal
                    ));
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.record_teardown_error("exit", &error);
                if self.app.error.is_none() {
                    self.app.error = Some(error);
                }
            }
        }
    }
}

fn render_app_scene_encoder(
    renderer: &Renderer,
    view: &wgpu::TextureView,
    config: &wgpu::SurfaceConfiguration,
    scene_frame: Option<&lhr_render::SceneRenderFrame>,
    mode: AppMode,
    camera: &lhr_render::Camera,
) -> Result<wgpu::CommandEncoder, String> {
    if let Some(scene_frame) = scene_frame {
        if mode == AppMode::Menu {
            renderer.render_scene_frame_with_overlay(
                view,
                config.width,
                config.height,
                scene_frame,
                menu::DESIGN,
            )
        } else {
            renderer.render_scene_frame(view, config.width, config.height, scene_frame)
        }
    } else if mode == AppMode::Menu {
        Ok(renderer.render_with_overlay(view, config.width, config.height, camera, menu::DESIGN))
    } else {
        Ok(renderer.render(view, config.width, config.height, camera))
    }
}

impl App {
    fn create_inspection_window(&mut self, event_loop: &ActiveEventLoop) -> Option<Arc<Window>> {
        let title = if self.options.car_driving {
            "Lost Heaven Reborn — original-data driving"
        } else if self.options.car_inspection {
            "Lost Heaven Reborn — car inspection / wheel steering preview"
        } else if self.lab.is_some() {
            "Lost Heaven Reborn — Engine Lab"
        } else {
            "Lost Heaven Reborn — original menu / static scene inspection"
        };
        let (width, height) = if self.lab.is_some() {
            (1280, 800)
        } else if self.mode == AppMode::Menu {
            (640, 480)
        } else {
            (960, 640)
        };
        let Ok(window) = event_loop.create_window(
            Window::default_attributes()
                .with_title(title)
                .with_inner_size(winit::dpi::LogicalSize::new(width, height)),
        ) else {
            self.fail(event_loop, "Cannot create inspection window");
            return None;
        };
        Some(Arc::new(window))
    }

    fn observe_window_pointer_and_modifiers(&mut self, event: &WindowEvent) {
        // Always track the real location, including motion captured by the
        // Lab. Only admitted events below may change menu hover or activate it.
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer.observe([position.x as f32, position.y as f32]);
            }
            WindowEvent::CursorLeft { .. } => self.pointer.leave(),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.menu_shift = modifiers.state().shift_key();
            }
            _ => {}
        }
    }

    fn dispatch_native_lab_event(&mut self, event: &WindowEvent) -> bool {
        let consumed = match (&mut self.native_lab, &self.window, &self.lab) {
            (Some(native), Some(window), Some(lab)) => {
                native.on_window_event(window, event, lab.visible)
            }
            _ => false,
        };
        if let Err(error) = self.lab_pointer_event(event, consumed) {
            self.lab_status(format!("Camera motion rejected: {error}"));
        }
        consumed
    }

    fn pre_filter_lab_keyboard(&mut self, event: &WindowEvent) -> bool {
        // Releases must reach the gameplay key set even while a numeric UI
        // field owns keyboard focus; otherwise W/A/D can stay latched.
        let WindowEvent::KeyboardInput { event, .. } = event else {
            return false;
        };
        let PhysicalKey::Code(code) = event.physical_key else {
            return false;
        };
        if event.state == ElementState::Released {
            self.keys.remove(&code);
        }
        self.lab.is_some() && matches!(code, KeyCode::F1 | KeyCode::F2 | KeyCode::F3 | KeyCode::F4)
    }

    fn suppress_lab_consumed_event(&mut self, consumed: bool, event: &WindowEvent) -> bool {
        if !consumed {
            return false;
        }
        let is_ui_input = matches!(
            event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::CursorMoved { .. }
        );
        if !is_ui_input {
            return false;
        }
        if matches!(
            event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    ..
                }
        ) {
            self.keys.clear();
        }
        true
    }

    fn handle_app_keyboard_input(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: KeyEvent,
        is_synthetic: bool,
    ) {
        let Some(code) = application_key(
            self.lab.is_some() || self.options.car_driving,
            event.physical_key,
            event.state,
            is_synthetic,
        ) else {
            return;
        };
        if event.state == ElementState::Pressed {
            self.handle_app_key_pressed(event_loop, code, event.repeat);
        }
        if self.mode == AppMode::Menu {
            return;
        }
        if self.options.car_inspection
            && matches!(code, KeyCode::KeyA | KeyCode::KeyD)
            && event.state == ElementState::Pressed
        {
            self.steering_preview_active = true;
        }
        if event.state == ElementState::Pressed {
            self.keys.press(code, event.repeat);
        } else {
            self.keys.remove(&code);
        }
    }

    fn handle_app_key_pressed(
        &mut self,
        event_loop: &ActiveEventLoop,
        code: KeyCode,
        repeat: bool,
    ) {
        if self.mode == AppMode::Menu {
            self.handle_app_menu_key_press(event_loop, code, repeat);
            return;
        }
        if code == KeyCode::KeyR
            && !repeat
            && (self.options.car_inspection || self.options.car_driving)
        {
            self.handle_app_reload_car(event_loop);
            return;
        }
        if self.walk_mode() && !repeat {
            self.handle_app_walk_key(code);
            return;
        }
        if code == KeyCode::Escape && !repeat {
            self.handle_app_escape_key(event_loop);
        }
    }

    fn handle_app_menu_key_press(
        &mut self,
        event_loop: &ActiveEventLoop,
        code: KeyCode,
        repeat: bool,
    ) {
        if let Some(navigation) = menu_navigation(code, self.menu_shift) {
            let navigated_focus = self
                .ui
                .as_mut()
                .and_then(|ui| ui.navigate(navigation).then(|| ui.focus_id().to_string()));
            if let Some(focus_id) = navigated_focus {
                println!("Menu focus: {focus_id}");
                if let Err(error) = self.refresh_menu() {
                    self.fail(event_loop, &error);
                }
            }
            return;
        }
        if repeat {
            return;
        }
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter => self.activate(event_loop),
            KeyCode::Escape => event_loop.exit(),
            _ => {}
        }
    }

    fn handle_app_reload_car(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.reload_car() {
            if self.lab.is_some() && self.error.is_none() {
                self.lab_status(format!("Reload failed: {error}"));
            } else {
                self.fail(event_loop, &error);
            }
        }
    }

    fn handle_app_walk_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::KeyC => self.handle_walk_cutscene_toggle(),
            KeyCode::Enter | KeyCode::NumpadEnter => self.handle_walk_skip_intro(),
            KeyCode::KeyE => self.handle_walk_board_taxi(),
            _ => {}
        }
    }

    fn handle_walk_cutscene_toggle(&mut self) {
        if self.recorder.recorder_is_playing() {
            self.recorder.stage_play_ticks(0);
            self.recorder.recorder_set_state(
                lhr_engine::cutscene_owner::CUTSCENE_STATE_0,
                &mut [],
                &mut [],
            );
            self.recorder_close_dabing();
            self.cutscene_show.set_show_start(0);
            self.cutscene = lhr_engine::mission_play::CutscenePlayback::idle();
            println!("Cutscene stopped");
            return;
        }
        if self.mise01.stage() != lhr_engine::mission_play::Mise01Stage::WatchIntro {
            println!("No cutscene staged at this objective");
            return;
        }
        self.cutscene.start(8000);
        // Real recorder binding: the native state machine and show-start global
        // stage the playback; the recorded-actor Tick and the play-ticks
        // decrement point stay deferred, so the host counts the staged word
        // down. Dubbing runs the real DabingTick on a staged subtitle channel;
        // vfunc_49 calls DabingTick(time) the same way.
        self.recorder.recorder_set_state(
            lhr_engine::cutscene_owner::CUTSCENE_STATE_1,
            &mut [],
            &mut [],
        );
        self.recorder.stage_play_ticks(8000);
        self.cutscene_show.set_show_start(1);
        self.dabing.dabing_init();
        if self.dabing.begin_subtitle_only(0, 48).is_err() {
            println!("Cutscene subtitle channel unavailable");
        }
        println!("Intro cutscene playing (8 s host stand-in)");
    }

    fn handle_walk_skip_intro(&mut self) {
        self.recorder.stage_play_ticks(0);
        self.recorder.recorder_set_state(
            lhr_engine::cutscene_owner::CUTSCENE_STATE_0,
            &mut [],
            &mut [],
        );
        self.recorder_close_dabing();
        self.cutscene_show.set_show_start(0);
        self.cutscene = lhr_engine::mission_play::CutscenePlayback::idle();
        self.mise01.cutscene_done();
        println!("Intro skipped; {}", self.mise01.hud_line());
        self.show_objective();
    }

    fn handle_walk_board_taxi(&mut self) {
        if self.mise01.stage() != lhr_engine::mission_play::Mise01Stage::BoardTaxi {
            println!("No taxi to board here; {}", self.mise01.hud_line());
            return;
        }
        if self.car.is_some() {
            self.mise01.boarded_taxi();
            self.driving_taxi = true;
            self.taxi_odometer_m = 0.0;
            println!("Boarded the taxi; {}", self.mise01.hud_line());
            self.show_objective();
        } else {
            println!("Taxi failed to stage; walking still works");
        }
    }

    fn handle_app_escape_key(&mut self, event_loop: &ActiveEventLoop) {
        let next = if self.mode == AppMode::IntroScene {
            AppMode::FirstMissionScene
        } else {
            AppMode::Menu
        };
        if self.ui.is_some() {
            if let Err(error) = self.transition(next) {
                self.fail(event_loop, &error);
            }
        } else {
            event_loop.exit();
        }
    }

    fn handle_app_menu_cursor_moved(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(window), Some(ui)) = (&self.window, &mut self.ui) else {
            return;
        };
        let size = window.inner_size();
        if self.pointer.hover(ui, [size.width, size.height]) {
            println!("Menu pointer focus: {}", ui.focus_id());
            if let Err(error) = self.refresh_menu() {
                self.fail(event_loop, &error);
            }
        }
    }

    fn handle_app_menu_left_click(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(window), Some(ui)) = (&self.window, &mut self.ui) else {
            return;
        };
        let size = window.inner_size();
        if self.pointer.select_for_click(ui, [size.width, size.height]) {
            self.activate(event_loop);
        }
    }

    fn handle_app_resized(
        &mut self,
        event_loop: &ActiveEventLoop,
        size: winit::dpi::PhysicalSize<u32>,
    ) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        if let (Some(config), Some(swapchain)) = (&mut self.config, &self.swapchain) {
            config.width = size.width;
            config.height = size.height;
            if let Err(error) = swapchain.configure(config) {
                self.fail(event_loop, &error);
            }
        }
    }

    /// Returns `None` to abort the current redraw early (failure or recreated device),
    /// or `Some(lab_frame)` to continue presenting.
    fn step_lab_ui_frame(
        &mut self,
        event_loop: &ActiveEventLoop,
    ) -> Option<Option<engine_lab::UiFrame>> {
        if self.lab.is_none() {
            return Some(None);
        }
        let diagnostics = match self.lab_diagnostics() {
            Ok(diagnostics) => diagnostics,
            Err(error) => {
                self.fail(event_loop, &error);
                return None;
            }
        };
        let (commands, frame) = match (&mut self.native_lab, &self.window, &self.lab) {
            (Some(native), Some(window), Some(lab)) => native.run(window, lab, &diagnostics),
            _ => return None,
        };
        let (was_paused, paused) = {
            let lab = self.lab.as_mut()?;
            let was_paused = lab.playback.paused();
            if let Err(error) = lab.apply(&commands) {
                self.fail(event_loop, &error);
                return None;
            }
            (was_paused, lab.playback.paused())
        };
        if (paused && !was_paused) || commands.step {
            if let Err(error) = self.clear_lab_audio_queue() {
                self.fail(event_loop, &error);
                return None;
            }
        }
        if was_paused != paused {
            self.keys.clear();
            println!(
                "Engine Lab: paused={paused}; driver_time_ms={}; driving_ticks={}",
                self.runtime_engine.driver_time(),
                self.driving_clock.ticks
            );
        }
        match self.apply_lab_actions(&commands) {
            // The new device has a new egui context/font atlas.
            // Never submit old-device jobs after publication.
            Ok(true) => return None,
            Ok(false) => {}
            Err(error) if self.error.is_some() => {
                self.fail(event_loop, &error);
                return None;
            }
            Err(error) => self.lab_status(format!("Action failed: {error}")),
        }
        if let (Some(native), Some(lab)) = (&self.native_lab, &self.lab) {
            if native.wants_keyboard_input(lab.visible) {
                self.keys.clear();
            }
        }
        Some(Some(frame))
    }

    fn step_bound_runtime_and_modes(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let runtime_available = self.lab_runtime_available();
        let step = match advance_lab_frame(
            &mut self.runtime_engine,
            &mut self.runtime,
            &mut self.animation,
            &mut self.clock_backend,
            self.lab.as_mut().map(|lab| &mut lab.playback),
            runtime_available,
        ) {
            Ok(step) => step,
            Err(error) => {
                self.fail(event_loop, &format!("Bound runtime failed: {error:?}"));
                return false;
            }
        };
        if let Err(error) = self.advance_lab_preview(step.as_ref()) {
            self.lab_status(format!("Preview motion rejected: {error}"));
        }
        if let Some(step) = step {
            if self.count == 0 && self.car.is_none() {
                println!(
                    "Bound runtime: raw delta {}, modified {}, driver time {}, {} retained model ticks dispatched; authored actors/scripts remain unbound",
                    step.raw_delta,
                    step.modified_delta,
                    step.driver_time,
                    step.models_dispatched
                );
            }
            if let Err(error) = self.drive_car(step.raw_delta) {
                self.fail(event_loop, &error);
                return false;
            }
            if let Err(error) = self.preview_car_steering(step.modified_delta) {
                self.fail(event_loop, &error);
                return false;
            }
            self.walk_mission(step.raw_delta);
            if let Some(lab) = &mut self.lab {
                lab.completed_frames += 1;
                if lab.playback.paused() {
                    println!(
                        "Engine Lab: single step {} ms; driver_time_ms={}; driving_ticks={}",
                        step.raw_delta, step.driver_time, self.driving_clock.ticks
                    );
                }
            }
        }
        if let Some(renderer) = &self.renderer {
            if let Err(error) = upload_bound(&mut self.runtime, &mut self.animation, renderer) {
                self.fail(event_loop, &error);
                return false;
            }
        }
        true
    }

    fn update_camera_from_held_keys(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let offset = self.camera.eye - self.camera.target;
        let mut yaw = 0.0;
        let mut pitch = 0.0;
        let mut zoom = 1.0;
        let motion_scale = self.lab.as_ref().map_or(1., |lab| {
            self.lab_delta_seconds * 60. * lab.settings.camera_speed
        });
        let mut pan = [0.; 2];
        for key in self.keys.held_keys() {
            match key {
                KeyCode::ArrowLeft if !self.options.car_driving => yaw += 0.025 * motion_scale,
                KeyCode::ArrowRight if !self.options.car_driving => yaw -= 0.025 * motion_scale,
                KeyCode::ArrowUp if !self.options.car_driving => pitch += 0.025 * motion_scale,
                KeyCode::ArrowDown if !self.options.car_driving => pitch -= 0.025 * motion_scale,
                KeyCode::KeyW if !self.options.car_driving && !self.walk_mode() => {
                    zoom *= 0.98_f32.powf(motion_scale)
                }
                KeyCode::KeyS if !self.options.car_driving && !self.walk_mode() => {
                    zoom *= 1.02_f32.powf(motion_scale)
                }
                KeyCode::KeyR if self.walk_mode() => zoom *= 0.98_f32.powf(motion_scale),
                KeyCode::KeyF if self.walk_mode() => zoom *= 1.02_f32.powf(motion_scale),
                KeyCode::KeyJ if self.lab.is_some() && !self.options.car_driving => {
                    pan[0] -= 0.01 * motion_scale
                }
                KeyCode::KeyL if self.lab.is_some() && !self.options.car_driving => {
                    pan[0] += 0.01 * motion_scale
                }
                KeyCode::KeyI if self.lab.is_some() && !self.options.car_driving => {
                    pan[1] += 0.01 * motion_scale
                }
                KeyCode::KeyK if self.lab.is_some() && !self.options.car_driving => {
                    pan[1] -= 0.01 * motion_scale
                }
                _ => {}
            }
        }
        let rotated = Quat::from_rotation_y(yaw)
            * Quat::from_axis_angle(offset.cross(Vec3::Y).normalize_or_zero(), pitch)
            * offset
            * zoom;
        if self.lab.is_some() {
            if let Err(error) = lab_camera::orbit(&mut self.camera, yaw, pitch, zoom)
                .and_then(|_| lab_camera::pan(&mut self.camera, pan[0], pan[1]))
            {
                self.lab_status(format!("Camera motion rejected: {error}"));
            }
        } else if rotated.normalize().dot(Vec3::Y).abs() < 0.995
            && rotated.length() > self.camera.near * 2.0
            && rotated.length() < self.camera.far * 0.8
        {
            self.camera.eye = self.camera.target + rotated;
        }
        if let Err(error) = self.apply_lab_camera() {
            self.fail(event_loop, &error);
            return false;
        }
        true
    }

    fn sync_redraw_scene_state(&mut self, event_loop: &ActiveEventLoop) -> bool {
        if let Some(owner) = &mut self.canonical {
            let viewport = self
                .config
                .as_ref()
                .map_or(INITIAL_CAR_VIEWPORT, |c| [c.width, c.height]);
            let result = (|| -> Result<(), String> {
                owner
                    .arena
                    .set_material_driver_time(self.runtime_engine.driver_time() as i32)
                    .map_err(|error| error.to_string())?;
                owner.set_inspection_camera_pose(&self.camera)?;
                if self.lab.is_some() {
                    owner.set_inspection_camera_fov(&self.camera, viewport)?;
                }
                let snapshot = owner.snapshot(viewport, self.snapshots.next_number()?)?;
                let renderer = self
                    .renderer
                    .as_mut()
                    .ok_or("Canonical Scene renderer absent")?;
                let mut count = self
                    .scene
                    .meshes
                    .len()
                    .saturating_sub(usize::from(self.mode == AppMode::Menu));
                driving_view::refresh_car_draws(
                    renderer,
                    &mut self.scene,
                    &mut count,
                    snapshot.scene.meshes,
                )?;
                owner.upload_lighting(renderer)?;
                self.scene_frame = Some(snapshot.frame);
                Ok(())
            })();
            if let Err(error) = result {
                self.fail(event_loop, &error);
                return false;
            }
        }
        if let Err(error) = self.refresh_car_presentation() {
            self.fail(event_loop, &error);
            return false;
        }
        if let Some(renderer) = &mut self.renderer {
            if let Err(error) = refresh_owned_material_draws(
                &mut self.runtime,
                &mut self.scene,
                renderer,
                self.runtime_engine.driver_time(),
            ) {
                self.fail(event_loop, &error);
                return false;
            }
        }
        if let Err(error) = self.apply_lab_presentation() {
            self.fail(event_loop, &error);
            return false;
        }
        true
    }

    fn present_redraw_frame(
        &mut self,
        event_loop: &ActiveEventLoop,
        lab_frame: &Option<engine_lab::UiFrame>,
        render_hud_batch: bool,
    ) -> bool {
        if let (Some(native), Some(renderer), Some(ui)) =
            (&mut self.native_lab, &self.renderer, lab_frame)
        {
            native.prepare_textures(renderer, ui);
        }
        let (Some(window), Some(swapchain), Some(renderer), Some(config)) =
            (&self.window, &self.swapchain, &self.renderer, &self.config)
        else {
            return true;
        };
        let scene_frame = self.scene_frame.as_ref();
        let mode = self.mode;
        let camera = &self.camera;
        let native_lab = &mut self.native_lab;
        let result = swapchain.present_redraw(window, renderer, config, |texture| {
            let view = texture.create_view(&Default::default());
            let mut encoder =
                render_app_scene_encoder(renderer, &view, config, scene_frame, mode, camera)?;
            if render_hud_batch {
                renderer.render_hud_batch_over(
                    &mut encoder,
                    &view,
                    config.width,
                    config.height,
                    [config.width as f32, config.height as f32],
                )?;
            }
            let mut commands = match (native_lab.as_mut(), lab_frame) {
                (Some(native), Some(ui)) => native.paint(renderer, &mut encoder, &view, ui),
                _ => Vec::new(),
            };
            commands.push(encoder.finish());
            Ok(commands)
        });
        match result {
            Ok(true) => {
                if let (Some(native), Some(_)) = (&mut self.native_lab, lab_frame) {
                    native.frame_presented();
                }
                self.count += 1;
                true
            }
            Ok(false) => true,
            Err(error) => {
                self.fail(event_loop, &error);
                false
            }
        }
    }

    fn maybe_capture_and_exit_on_frame_limit(&mut self, event_loop: &ActiveEventLoop) {
        if self.options.frames == 0 || self.count < self.options.frames {
            return;
        }
        if let Some(path) = &self.options.capture {
            let (Some(renderer), Some(window)) = (&self.renderer, &self.window) else {
                self.fail(event_loop, "Capture renderer or window absent");
                return;
            };
            let size = window.inner_size();
            let result = if let Some(frame) = &self.scene_frame {
                if self.mode == AppMode::Menu {
                    renderer.capture_scene_frame_with_overlay(
                        size.width,
                        size.height,
                        frame,
                        menu::DESIGN,
                        path,
                    )
                } else {
                    renderer.capture_scene_frame(size.width, size.height, frame, path)
                }
            } else if self.mode == AppMode::Menu {
                renderer.capture_with_overlay(
                    size.width,
                    size.height,
                    &self.camera,
                    menu::DESIGN,
                    path,
                )
            } else {
                renderer.capture(size.width, size.height, &self.camera, path)
            };
            if result.is_err() {
                self.fail(event_loop, "Capture failed");
                return;
            }
        }
        event_loop.exit();
    }

    fn handle_app_redraw(&mut self, event_loop: &ActiveEventLoop) {
        self.handle_app_redraw_with_hud_batch(event_loop, false);
    }

    fn handle_app_redraw_with_hud_batch(
        &mut self,
        event_loop: &ActiveEventLoop,
        render_hud_batch: bool,
    ) {
        if self.window.as_ref().is_some_and(|w| {
            let size = w.inner_size();
            size.width == 0 || size.height == 0
        }) {
            return;
        }
        let Some(lab_frame) = self.step_lab_ui_frame(event_loop) else {
            return;
        };
        if !self.step_bound_runtime_and_modes(event_loop) {
            return;
        }
        if !self.update_camera_from_held_keys(event_loop) {
            return;
        }
        if !self.sync_redraw_scene_state(event_loop) {
            return;
        }
        if !self.present_redraw_frame(event_loop, &lab_frame, render_hud_batch) {
            return;
        }
        if let (Some(native), Some(renderer), Some(ui)) =
            (&mut self.native_lab, &self.renderer, lab_frame)
        {
            native.finish(renderer, ui);
        }
        self.maybe_capture_and_exit_on_frame_limit(event_loop);
        APP_NEXT_FRAME_AT.with(|slot| {
            slot.set(Some(
                std::time::Instant::now() + std::time::Duration::from_millis(16),
            ))
        });
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Some(window) = self.create_inspection_window(event_loop) else {
            return;
        };
        let instance = lhr_render::instance();
        let Ok(surface) = instance.create_surface(window.clone()) else {
            self.fail(event_loop, "Cannot create presentation surface");
            return;
        };
        let Some(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            }))
        else {
            self.fail(event_loop, "No presentation adapter");
            return;
        };
        let size = window.inner_size();
        let Some(mut config) =
            surface.get_default_config(&adapter, size.width.max(1), size.height.max(1))
        else {
            self.fail(event_loop, "No presentation configuration");
            return;
        };
        if self.canonical.is_some() || self.car.is_some() {
            let linear_format = config.format.remove_srgb_suffix();
            if !surface
                .get_capabilities(&adapter)
                .formats
                .contains(&linear_format)
            {
                self.fail(
                    event_loop,
                    "Canonical Scene requires an unorm presentation target",
                );
                return;
            }
            config.format = linear_format;
        }
        let mut renderer = match pollster::block_on(Renderer::with_adapter(
            &adapter,
            &self.scene,
            config.format,
            self.options.linear,
        )) {
            Ok(r) => r,
            Err(e) => {
                self.fail(event_loop, &e);
                return;
            }
        };
        if let Some(owner) = &self.canonical {
            if let Err(error) = owner.upload_lighting(&mut renderer) {
                self.fail(event_loop, &error);
                return;
            }
        }
        renderer
            .set_inspection_alpha_cutout(self.options.car_inspection || self.options.car_driving);
        let swapchain = LoadingSwapchain::new(surface, &renderer.device);
        if let Err(error) = swapchain.configure(&config) {
            self.fail(event_loop, &error);
            return;
        }
        self.native_lab = self
            .lab
            .as_ref()
            .map(|_| engine_lab::NativeLab::new(&window, &renderer, config.format));
        self.adapter = Some(adapter);
        self.window = Some(window);
        self.swapchain = Some(swapchain);
        self.renderer = Some(renderer);
        self.config = Some(config);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let Err(error) = self.lab_window_event(&event) {
            self.fail(event_loop, &error);
            return;
        }
        self.observe_window_pointer_and_modifiers(&event);
        let consumed = self.dispatch_native_lab_event(&event);
        if self.pre_filter_lab_keyboard(&event) {
            return;
        }
        if self.suppress_lab_consumed_event(consumed, &event) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.menu_shift = false;
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => self.handle_app_keyboard_input(event_loop, event, is_synthetic),
            WindowEvent::CursorMoved { .. } if self.mode == AppMode::Menu => {
                self.handle_app_menu_cursor_moved(event_loop);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.mode == AppMode::Menu => {
                self.handle_app_menu_left_click(event_loop);
            }
            WindowEvent::Resized(size) => self.handle_app_resized(event_loop, size),
            WindowEvent::RedrawRequested => self.handle_app_redraw(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.options.frames > 0 {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        let now = std::time::Instant::now();
        let target = APP_NEXT_FRAME_AT.with(|slot| slot.get()).unwrap_or(now);
        if now >= target {
            let next = now + std::time::Duration::from_millis(16);
            APP_NEXT_FRAME_AT.with(|slot| slot.set(Some(next)));
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next));
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        } else {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(target));
        }
    }
}

impl MainShellApp {
    fn refresh_menu_and_redraw(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.refresh_menu_overlay() {
            self.app.fail(event_loop, &error);
        }
        if let Some(window) = self.app.window.as_ref() {
            window.request_redraw();
        }
    }

    fn handle_live_gameplay_window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.app.window.as_ref() else {
            return;
        };
        if window.id() != window_id {
            return;
        }
        if matches!(event, WindowEvent::CloseRequested) {
            self.teardown_live_gameplay_for_exit();
            event_loop.exit();
            return;
        }
        let (Some(controller), Some(swapchain)) =
            (self.state.active_mut(), self.app.swapchain.as_ref())
        else {
            return;
        };
        let outcome = self.event_bridge.forward_window_event(
            controller,
            window,
            swapchain,
            self.app.config.as_mut(),
            event,
        );
        match outcome {
            Ok(live_gameplay_host::BridgedWindowEventOutcome::CloseRequested) => {
                self.teardown_live_gameplay_for_exit();
                event_loop.exit();
            }
            Ok(live_gameplay_host::BridgedWindowEventOutcome::PauseAction(action)) => {
                self.handle_live_pause_action(event_loop, action);
            }
            Ok(live_gameplay_host::BridgedWindowEventOutcome::MissionChange(target)) => {
                self.transition_to_next_mission(event_loop, target);
            }
            Ok(live_gameplay_host::BridgedWindowEventOutcome::CampaignFinished) => {
                self.return_to_main_menu(event_loop);
            }
            Ok(
                live_gameplay_host::BridgedWindowEventOutcome::Handled
                | live_gameplay_host::BridgedWindowEventOutcome::Unhandled,
            ) => {}
            Err(error) => {
                self.teardown_live_gameplay_for_exit();
                self.app.fail(event_loop, &error);
            }
        }
    }

    fn handle_live_pause_action(
        &mut self,
        event_loop: &ActiveEventLoop,
        action: live_gameplay_host::PauseMenuAction,
    ) {
        match action {
            live_gameplay_host::PauseMenuAction::RestartMission => {
                self.restart_live_gameplay(event_loop);
            }
            live_gameplay_host::PauseMenuAction::ReturnToMainMenu => {
                let phase = self.state.phase();
                if let MenuShellPhase::LiveGameplay { mission } = &phase {
                    println!("Returning from live gameplay '{mission}' to Czech Main Menu...");
                }
                let transition =
                    resolve_menu_shell_transition(&phase, MenuShellInput::GameplayEscape);
                self.dispatch_menu_transition(event_loop, transition);
            }
            live_gameplay_host::PauseMenuAction::QuitApp => {
                self.teardown_live_gameplay_for_exit();
                event_loop.exit();
            }
            live_gameplay_host::InteractiveExitReason::NextMission(next_scene) => {
                self.transition_to_next_mission(event_loop, next_scene);
            }
            live_gameplay_host::InteractiveExitReason::LoadSavedMission {
                mission_name,
                snapshot,
            } => {
                self.transition_to_saved_mission(event_loop, mission_name, *snapshot);
            }
            live_gameplay_host::PauseMenuAction::Resume => {}
        }
    }

    fn handle_fmv_window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if !self
            .app
            .window
            .as_ref()
            .is_some_and(|window| window.id() == window_id)
        {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.fmv
                    .shutdown(live_gameplay_host::InWindowFmvPlayer::stop);
                self.teardown_live_gameplay_for_exit();
                event_loop.exit();
            }
            WindowEvent::KeyboardInput {
                event: key_event,
                is_synthetic,
                ..
            } => self.handle_fmv_key_input(event_loop, &key_event, is_synthetic),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } => {
                let _ = self.fmv.handle_skip_input(
                    live_gameplay_host::FmvSkipInput::MouseClick,
                    live_gameplay_host::InWindowFmvPlayer::stop,
                );
                if !self.fmv.is_active() {
                    self.resume_menu_after_fmv(event_loop);
                }
            }
            WindowEvent::Resized(size) => self.handle_fmv_resized(event_loop, size),
            WindowEvent::RedrawRequested => self.handle_fmv_redraw(event_loop),
            _ => {}
        }
    }

    fn handle_fmv_key_input(
        &mut self,
        event_loop: &ActiveEventLoop,
        key_event: &KeyEvent,
        is_synthetic: bool,
    ) {
        if key_event.state != ElementState::Pressed || key_event.repeat || is_synthetic {
            return;
        }
        let PhysicalKey::Code(code) = key_event.physical_key else {
            return;
        };
        let _ = self.fmv.handle_skip_input(
            live_gameplay_host::FmvSkipInput::Key(code),
            live_gameplay_host::InWindowFmvPlayer::stop,
        );
        if !self.fmv.is_active() {
            self.resume_menu_after_fmv(event_loop);
        }
    }

    fn handle_fmv_resized(
        &mut self,
        event_loop: &ActiveEventLoop,
        size: winit::dpi::PhysicalSize<u32>,
    ) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        let (Some(swapchain), Some(config)) = (&self.app.swapchain, &mut self.app.config) else {
            return;
        };
        config.width = size.width;
        config.height = size.height;
        if let Err(error) = swapchain.configure(config) {
            self.fmv
                .shutdown(live_gameplay_host::InWindowFmvPlayer::stop);
            self.app.fail(event_loop, &error);
        }
    }

    fn handle_fmv_redraw(&mut self, event_loop: &ActiveEventLoop) {
        let step_result = match (
            self.fmv.active_mut(),
            self.app.window.as_ref(),
            self.app.swapchain.as_ref(),
            self.app.config.as_ref(),
        ) {
            (Some(player), Some(window), Some(swapchain), Some(config)) => {
                player.step_and_present(window, swapchain, config)
            }
            _ => Ok(false),
        };
        match step_result {
            Ok(true) => {
                let interval = self.fmv.active().map_or(
                    std::time::Duration::from_millis(16),
                    live_gameplay_host::InWindowFmvPlayer::frame_interval,
                );
                self.fmv_next_frame_at = std::time::Instant::now() + interval;
            }
            Ok(false) => self.advance_fmv_queue(event_loop),
            Err(error) => {
                self.fmv
                    .shutdown(live_gameplay_host::InWindowFmvPlayer::stop);
                self.app.fail(event_loop, &error);
            }
        }
    }

    fn advance_fmv_queue(&mut self, event_loop: &ActiveEventLoop) {
        let root = self.app.options.root.clone();
        let gpu = self.app.renderer.as_ref().map(|r| r.render_device());
        let format = self.app.config.as_ref().map(|c| c.format);
        let linear = self.app.options.linear;
        self.fmv
            .finish_current_and_advance(
                live_gameplay_host::InWindowFmvPlayer::stop,
                |entry| match (root.as_deref(), gpu.clone(), format) {
                    (Some(root), Some(gpu), Some(format)) => {
                        live_gameplay_host::InWindowFmvPlayer::try_open_typed(
                            root, entry, gpu, format, linear,
                        )
                    }
                    _ => live_gameplay_host::FmvOpenOutcome::Skipped,
                },
            );
        if !self.fmv.is_active() {
            self.resume_menu_after_fmv(event_loop);
            return;
        }
        self.fmv_next_frame_at = std::time::Instant::now();
        if let Some(window) = self.app.window.as_ref() {
            window.request_redraw();
        }
    }

    fn observe_menu_pointer_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &WindowEvent,
    ) -> bool {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.menu_pointer_physical = Some([position.x as f32, position.y as f32]);
            }
            WindowEvent::CursorLeft { .. } => {
                self.menu_pointer_physical = None;
                self.app.pointer.leave();
                if self.interactive_menu_active() {
                    if let Err(error) = self.refresh_menu_overlay() {
                        self.app.fail(event_loop, &error);
                        return false;
                    }
                }
            }
            _ => {}
        }
        true
    }

    /// Handle modal and main-menu events while `interactive_menu_active()` holds.
    /// Returns `true` when the event was fully consumed and must not fall through
    /// to `self.app.window_event`.
    fn handle_interactive_menu_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &WindowEvent,
    ) -> bool {
        if self.credits_screen.is_some() && self.handle_credits_event(event_loop, event) {
            return true;
        }
        if self.profile_select.is_some() && self.handle_profile_select_event(event_loop, event) {
            return true;
        }
        if self.load_game_browser.is_some()
            && self.handle_load_game_browser_event(event_loop, event)
        {
            return true;
        }
        if self.options_state.open && self.handle_options_modal_event(event_loop, event) {
            return true;
        }
        if self.freeride_setup_modal.open
            && self.handle_freeride_setup_modal_event(event_loop, event)
        {
            return true;
        }
        if self.scene_selector_open && self.handle_scene_selector_modal_event(event_loop, event) {
            return true;
        }
        match event {
            WindowEvent::KeyboardInput {
                event: key_event,
                is_synthetic,
                ..
            } if key_event.state == ElementState::Pressed
                && !key_event.repeat
                && !*is_synthetic =>
            {
                self.handle_main_menu_key_press(event_loop, key_event)
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.handle_main_menu_left_click(event_loop);
                true
            }
            WindowEvent::CursorMoved { .. } => {
                self.scene_selector_open
                    || self.options_state.open
                    || self.freeride_setup_modal.open
                    || self.load_game_browser.is_some()
                    || self.credits_screen.is_some()
                    || self.profile_select.is_some()
            }
            _ => false,
        }
    }

    fn handle_credits_event(&mut self, event_loop: &ActiveEventLoop, event: &WindowEvent) -> bool {
        if matches!(
            event,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            }
        ) {
            self.dispatch_menu_transition(event_loop, MenuShellTransition::ReturnToMainMenu);
            return true;
        }
        let WindowEvent::KeyboardInput {
            event: key_event,
            is_synthetic,
            ..
        } = event
        else {
            return false;
        };
        if key_event.state != ElementState::Pressed || *is_synthetic {
            return true;
        }
        let PhysicalKey::Code(code) = key_event.physical_key else {
            return true;
        };
        let allow_repeat = matches!(
            code,
            KeyCode::ArrowUp
                | KeyCode::ArrowDown
                | KeyCode::KeyW
                | KeyCode::KeyS
                | KeyCode::PageUp
                | KeyCode::PageDown
        );
        if key_event.repeat && !allow_repeat {
            return true;
        }
        let Some(credits) = self.credits_screen.as_mut() else {
            return true;
        };
        match handle_credits_key(credits, code) {
            CreditsKeyOutcome::Stay => self.refresh_menu_and_redraw(event_loop),
            CreditsKeyOutcome::CloseToMainMenu => {
                self.dispatch_menu_transition(event_loop, MenuShellTransition::ReturnToMainMenu);
            }
        }
        true
    }

    fn handle_profile_select_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &WindowEvent,
    ) -> bool {
        let viewport = self.menu_viewport();
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let pos = [position.x as f32, position.y as f32];
                let changed = if let Some(ps) = self.profile_select.as_mut() {
                    if !ps.is_editing_name() && ps.confirm_delete.is_none() {
                        if let Some(live_gameplay_host::shared_bridge::ProfileModalHit::Row(row)) =
                            live_gameplay_host::shared_bridge::hit_test_profile_select(
                                &self.retail_menus,
                                ps.profiles.len(),
                                true,
                                ps.selected_index,
                                false,
                                false,
                                pos,
                                viewport,
                            )
                        {
                            if ps.selected_index != row {
                                ps.selected_index = row;
                                ps.status_message = None;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };
                if changed {
                    self.refresh_menu_and_redraw(event_loop);
                }
                return true;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state != ElementState::Pressed {
                    return true;
                }
                let synth_key = match button {
                    MouseButton::Right => Some(KeyCode::Escape),
                    MouseButton::Left => {
                        let pos = self.menu_pointer_physical;
                        let ps = self.profile_select.as_mut();
                        match (pos, ps) {
                            (Some(pos), Some(ps)) => {
                                match live_gameplay_host::shared_bridge::hit_test_profile_select(
                                    &self.retail_menus,
                                    ps.profiles.len(),
                                    true,
                                    ps.selected_index,
                                    ps.is_editing_name(),
                                    ps.confirm_delete.is_some(),
                                    pos,
                                    viewport,
                                ) {
                                    Some(
                                        live_gameplay_host::shared_bridge::ProfileModalHit::Row(
                                            row,
                                        ),
                                    ) => {
                                        ps.selected_index = row;
                                        Some(KeyCode::Enter)
                                    }
                                    Some(
                                        live_gameplay_host::shared_bridge::ProfileModalHit::ConfirmButton,
                                    ) => Some(KeyCode::Enter),
                                    Some(
                                        live_gameplay_host::shared_bridge::ProfileModalHit::CancelButton,
                                    ) => Some(KeyCode::Escape),
                                    None => None,
                                }
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(code) = synth_key {
                    let save_dir = lhr_engine::save_profile::default_save_dir();
                    let outcome = self
                        .profile_select
                        .as_mut()
                        .map(|ps| handle_profile_select_key_input(ps, &save_dir, code, None));
                    if let Some(outcome) = outcome {
                        self.apply_profile_select_outcome(event_loop, outcome);
                    }
                }
                return true;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta_y = live_gameplay_host::shared_bridge::mouse_wheel_delta_y(*delta);
                if delta_y.is_finite() && delta_y != 0.0 {
                    let code = if delta_y > 0.0 {
                        KeyCode::ArrowUp
                    } else {
                        KeyCode::ArrowDown
                    };
                    let save_dir = lhr_engine::save_profile::default_save_dir();
                    let outcome = self.profile_select.as_mut().and_then(|ps| {
                        (!ps.is_editing_name() && ps.confirm_delete.is_none())
                            .then(|| handle_profile_select_key_input(ps, &save_dir, code, None))
                    });
                    if let Some(outcome) = outcome {
                        self.apply_profile_select_outcome(event_loop, outcome);
                    }
                }
                return true;
            }
            WindowEvent::KeyboardInput { .. } => {}
            _ => return false,
        }
        let WindowEvent::KeyboardInput {
            event: key_event,
            is_synthetic,
            ..
        } = event
        else {
            return false;
        };
        if key_event.state != ElementState::Pressed || *is_synthetic {
            return true;
        }
        let Some(profile_state) = self.profile_select.as_mut() else {
            return true;
        };
        let outcome = match key_event.physical_key {
            PhysicalKey::Code(code) => {
                let allow_repeat = if profile_state.is_editing_name() {
                    !matches!(
                        code,
                        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape
                    )
                } else if profile_state.confirm_delete.is_some() {
                    false
                } else {
                    matches!(
                        code,
                        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::KeyW | KeyCode::KeyS
                    )
                };
                if !key_event.repeat || allow_repeat {
                    let save_dir = lhr_engine::save_profile::default_save_dir();
                    Some(handle_profile_select_key_input(
                        profile_state,
                        &save_dir,
                        code,
                        key_event.text.as_deref(),
                    ))
                } else {
                    None
                }
            }
            _ if profile_state.is_editing_name() => key_event
                .text
                .as_deref()
                .filter(|text| profile_state.push_name_text(text))
                .map(|_| ProfileSelectKeyOutcome::RefreshOverlay),
            _ => None,
        };
        if let Some(outcome) = outcome {
            self.apply_profile_select_outcome(event_loop, outcome);
        }
        true
    }

    fn apply_profile_select_outcome(
        &mut self,
        event_loop: &ActiveEventLoop,
        outcome: ProfileSelectKeyOutcome,
    ) {
        match outcome {
            ProfileSelectKeyOutcome::RefreshOverlay => {
                if let Some(profile_state) = self.profile_select.as_ref() {
                    self.active_profile_number = profile_state.active_profile_number;
                    self.active_profile_name = profile_state.active_profile_name.clone();
                }
                self.refresh_menu_and_redraw(event_loop);
            }
            ProfileSelectKeyOutcome::Selected { number, name } => {
                println!(
                    "Active profile selected: '{}' (savegame/mafia{:03}.sav)",
                    name, number
                );
                self.active_profile_number = number;
                self.active_profile_name = name;
                self.dispatch_menu_transition(event_loop, MenuShellTransition::ReturnToMainMenu);
            }
            ProfileSelectKeyOutcome::CloseToMainMenu => {
                self.dispatch_menu_transition(event_loop, MenuShellTransition::ReturnToMainMenu);
            }
        }
    }

    fn handle_load_game_browser_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &WindowEvent,
    ) -> bool {
        let viewport = self.menu_viewport();
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let pos = [position.x as f32, position.y as f32];
                let changed = if let Some(browser) = self.load_game_browser.as_mut() {
                    if let Some(row) = live_gameplay_host::shared_bridge::hit_test_load_game_row(
                        &self.retail_menus,
                        browser.slots.len(),
                        true,
                        browser.selected_index,
                        pos,
                        viewport,
                    ) {
                        if browser.selected_index != row {
                            browser.selected_index = row;
                            browser.status_message = None;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };
                if changed {
                    self.refresh_menu_and_redraw(event_loop);
                }
                return true;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state != ElementState::Pressed {
                    return true;
                }
                let synth_key = match button {
                    MouseButton::Right => Some(KeyCode::Escape),
                    MouseButton::Left => {
                        match (self.menu_pointer_physical, self.load_game_browser.as_mut()) {
                            (Some(pos), Some(browser)) => {
                                live_gameplay_host::shared_bridge::hit_test_load_game_row(
                                    &self.retail_menus,
                                    browser.slots.len(),
                                    true,
                                    browser.selected_index,
                                    pos,
                                    viewport,
                                )
                                .map(|row| {
                                    browser.selected_index = row;
                                    KeyCode::Enter
                                })
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(code) = synth_key {
                    let save_dir = lhr_engine::save_profile::default_save_dir();
                    let outcome = self
                        .load_game_browser
                        .as_mut()
                        .map(|browser| handle_load_game_browser_key(browser, &save_dir, code));
                    if let Some(outcome) = outcome {
                        self.apply_load_game_browser_outcome(event_loop, outcome);
                    }
                }
                return true;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta_y = live_gameplay_host::shared_bridge::mouse_wheel_delta_y(*delta);
                if delta_y.is_finite() && delta_y != 0.0 {
                    let code = if delta_y > 0.0 {
                        KeyCode::ArrowUp
                    } else {
                        KeyCode::ArrowDown
                    };
                    let save_dir = lhr_engine::save_profile::default_save_dir();
                    let outcome = self
                        .load_game_browser
                        .as_mut()
                        .map(|browser| handle_load_game_browser_key(browser, &save_dir, code));
                    if let Some(outcome) = outcome {
                        self.apply_load_game_browser_outcome(event_loop, outcome);
                    }
                }
                return true;
            }
            WindowEvent::KeyboardInput { .. } => {}
            _ => return false,
        }
        let WindowEvent::KeyboardInput {
            event: key_event,
            is_synthetic,
            ..
        } = event
        else {
            return false;
        };
        if key_event.state != ElementState::Pressed || *is_synthetic {
            return true;
        }
        let PhysicalKey::Code(code) = key_event.physical_key else {
            return true;
        };
        let allow_repeat = matches!(
            code,
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::KeyW | KeyCode::KeyS
        );
        if key_event.repeat && !allow_repeat {
            return true;
        }
        let save_dir = lhr_engine::save_profile::default_save_dir();
        let Some(browser) = self.load_game_browser.as_mut() else {
            return true;
        };
        let outcome = handle_load_game_browser_key(browser, &save_dir, code);
        self.apply_load_game_browser_outcome(event_loop, outcome);
        true
    }

    fn apply_load_game_browser_outcome(
        &mut self,
        event_loop: &ActiveEventLoop,
        outcome: LoadGameBrowserKeyOutcome,
    ) {
        match outcome {
            LoadGameBrowserKeyOutcome::RefreshOverlay => self.refresh_menu_and_redraw(event_loop),
            LoadGameBrowserKeyOutcome::LoadSnapshot {
                slot_index,
                snapshot,
            } => {
                println!(
                    "Loaded binary savegame slot {} (profile {}): mission='{}' hp={}/{} cash=${} police_tier={}",
                    slot_index,
                    self.active_profile_number,
                    snapshot.mission_name,
                    snapshot.player.health,
                    snapshot.player.max_health,
                    snapshot.cash_usd,
                    snapshot.police_tier,
                );
                self.load_game_browser = None;
                let launch = if snapshot.restores_championship() {
                    MenuGameplayLaunch::RacingChampionship
                } else {
                    MenuGameplayLaunch::CustomMission(snapshot.mission_name.clone())
                };
                self.start_live_gameplay_with_state(
                    event_loop,
                    launch,
                    Some(*snapshot),
                    None,
                    None,
                );
            }
            LoadGameBrowserKeyOutcome::CloseToMainMenu => {
                self.dispatch_menu_transition(event_loop, MenuShellTransition::ReturnToMainMenu);
            }
        }
    }

    fn handle_options_modal_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &WindowEvent,
    ) -> bool {
        let viewport = self.menu_viewport();
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                if live_gameplay_host::shared_bridge::handle_options_modal_hover(
                    &mut self.options_state,
                    &self.retail_menus,
                    [position.x as f32, position.y as f32],
                    viewport,
                ) {
                    self.refresh_menu_and_redraw(event_loop);
                }
                true
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // Consume ALL mouse button events while Options/Controls/Rebind is open
                // so clicks never leak into the underlying Main Menu.
                if *state == ElementState::Pressed {
                    let prev_display_mode = self.options.display_mode;
                    let prev_resolution = self.options.resolution_preset;
                    let prev_vsync = self.options.vsync;
                    if let OptionsMenuKeyOutcome::RefreshOverlay { save } =
                        live_gameplay_host::shared_bridge::handle_options_modal_click(
                            &mut self.options_state,
                            &mut self.options,
                            &self.retail_menus,
                            *button,
                            self.menu_pointer_physical,
                            viewport,
                        )
                    {
                        if save {
                            self.apply_saved_menu_options(
                                prev_display_mode,
                                prev_resolution,
                                prev_vsync,
                            );
                        }
                        self.refresh_menu_and_redraw(event_loop);
                    }
                }
                true
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta_y = live_gameplay_host::shared_bridge::mouse_wheel_delta_y(*delta);
                if matches!(
                    live_gameplay_host::shared_bridge::handle_options_modal_wheel(
                        &mut self.options_state,
                        delta_y,
                    ),
                    OptionsMenuKeyOutcome::RefreshOverlay { .. }
                ) {
                    self.refresh_menu_and_redraw(event_loop);
                }
                true
            }
            WindowEvent::KeyboardInput {
                event: key_event,
                is_synthetic,
                ..
            } => {
                // Consume all keyboard input while Options modal is open so held
                // keys never fall through to the underlying Czech Main Menu.
                if key_event.state != ElementState::Pressed || *is_synthetic {
                    return true;
                }
                let PhysicalKey::Code(code) = key_event.physical_key else {
                    return true;
                };
                if key_event.repeat
                    && (self.options_state.is_capturing()
                        || self.options_state.pending_conflict.is_some())
                {
                    return true;
                }
                let allow_repeat = if self.options_state.controls_open {
                    matches!(
                        code,
                        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::KeyW | KeyCode::KeyS
                    )
                } else {
                    matches!(
                        code,
                        KeyCode::ArrowUp
                            | KeyCode::ArrowDown
                            | KeyCode::ArrowLeft
                            | KeyCode::ArrowRight
                            | KeyCode::KeyW
                            | KeyCode::KeyS
                            | KeyCode::KeyA
                            | KeyCode::KeyD
                    )
                };
                if key_event.repeat && !allow_repeat {
                    return true;
                }
                let prev_display_mode = self.options.display_mode;
                let prev_resolution = self.options.resolution_preset;
                let prev_vsync = self.options.vsync;
                if let OptionsMenuKeyOutcome::RefreshOverlay { save } = handle_options_menu_key(
                    &mut self.options_state,
                    &mut self.options,
                    code,
                    key_event.repeat,
                ) {
                    if save {
                        self.apply_saved_menu_options(
                            prev_display_mode,
                            prev_resolution,
                            prev_vsync,
                        );
                    }
                    self.refresh_menu_and_redraw(event_loop);
                }
                true
            }
            _ => false,
        }
    }

    fn menu_viewport(&self) -> [u32; 2] {
        self.app
            .config
            .as_ref()
            .map(|c| [c.width, c.height])
            .or_else(|| {
                self.app.window.as_ref().map(|w| {
                    let s = w.inner_size();
                    [s.width, s.height]
                })
            })
            .unwrap_or([640, 480])
    }

    fn handle_menu_redraw(&mut self, event_loop: &ActiveEventLoop) {
        let viewport = self.menu_viewport();
        let render_hud_batch = if self.uses_gpu_modal_overlay() {
            if let Some(batch) = self.build_active_gpu_modal_batch(viewport) {
                if let Some(renderer) = self.app.renderer.as_mut() {
                    if let Err(error) = renderer.upload_hud_batch(&batch) {
                        self.app.fail(event_loop, &error);
                        return;
                    }
                    true
                } else {
                    false
                }
            } else {
                if let Some(renderer) = self.app.renderer.as_mut() {
                    renderer.clear_hud_batch();
                }
                false
            }
        } else {
            if let Some(renderer) = self.app.renderer.as_mut() {
                renderer.clear_hud_batch();
            }
            false
        };
        self.app
            .handle_app_redraw_with_hud_batch(event_loop, render_hud_batch);
    }

    fn apply_saved_menu_options(
        &mut self,
        prev_display_mode: lhr_engine::game_options::DisplayMode,
        prev_resolution: lhr_engine::game_options::ResolutionPreset,
        prev_vsync: bool,
    ) {
        if let Some(music) = self.menu_music.as_mut() {
            let (music_vol, sfx_vol) = self.options.effective_volume_levels();
            music.bridge.set_volume_levels(music_vol, sfx_vol);
        }
        if self.options.display_mode != prev_display_mode
            || self.options.resolution_preset != prev_resolution
        {
            if let Some(window) = self.app.window.as_ref() {
                live_gameplay_host::WindowDisplaySync::apply_window_display_options(
                    window,
                    &self.options,
                );
            }
        }
        if self.options.vsync != prev_vsync {
            if let Err(error) = self.reconfigure_menu_swapchain() {
                eprintln!("Nepodařilo se aplikovat nastavení VSync: {error}");
            }
        }
        if let Err(error) = self
            .options
            .save_to_dir(&lhr_engine::save_profile::default_save_dir())
        {
            eprintln!("Nepodařilo se uložit nastavení: {error}");
        }
    }

    fn launch_freeride_from_setup_modal(&mut self, event_loop: &ActiveEventLoop) {
        self.freeride_preset_index = self.freeride_setup_modal.map_index % FREERIDE_PRESETS.len();
        let selection = self.freeride_setup_modal.to_freeride_state();
        self.freeride_setup_modal.close();
        self.start_live_gameplay_with_state(
            event_loop,
            MenuGameplayLaunch::FreeRide,
            None,
            None,
            Some(selection),
        );
    }

    fn handle_freeride_setup_modal_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &WindowEvent,
    ) -> bool {
        let viewport = self.menu_viewport();
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let pos = [position.x as f32, position.y as f32];
                if let Some(row) = live_gameplay_host::shared_bridge::hit_test_freeride_setup_row(
                    &self.retail_menus,
                    pos,
                    viewport,
                ) {
                    if self.freeride_setup_modal.selected_index != row {
                        self.freeride_setup_modal.selected_index = row;
                        self.refresh_menu_and_redraw(event_loop);
                    }
                }
                true
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state != ElementState::Pressed {
                    return true;
                }
                match button {
                    MouseButton::Right => {
                        self.freeride_setup_modal.close();
                        self.refresh_menu_and_redraw(event_loop);
                    }
                    MouseButton::Left => {
                        if let Some(pos) = self.menu_pointer_physical {
                            if let Some(row) =
                                live_gameplay_host::shared_bridge::hit_test_freeride_setup_row(
                                    &self.retail_menus,
                                    pos,
                                    viewport,
                                )
                            {
                                self.freeride_setup_modal.selected_index = row;
                                if row < FREERIDE_SETUP_ROW_LAUNCH {
                                    self.freeride_setup_modal.adjust_row(row, 0);
                                    self.refresh_menu_and_redraw(event_loop);
                                } else if row == FREERIDE_SETUP_ROW_LAUNCH {
                                    self.launch_freeride_from_setup_modal(event_loop);
                                } else {
                                    self.freeride_setup_modal.close();
                                    self.refresh_menu_and_redraw(event_loop);
                                }
                            }
                        }
                    }
                    _ => {}
                }
                true
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta_y = live_gameplay_host::shared_bridge::mouse_wheel_delta_y(*delta);
                if delta_y.is_finite() && delta_y != 0.0 {
                    if delta_y > 0.0 {
                        self.freeride_setup_modal.selected_index =
                            (self.freeride_setup_modal.selected_index + FREERIDE_SETUP_ROW_COUNT
                                - 1)
                                % FREERIDE_SETUP_ROW_COUNT;
                    } else {
                        self.freeride_setup_modal.selected_index =
                            (self.freeride_setup_modal.selected_index + 1)
                                % FREERIDE_SETUP_ROW_COUNT;
                    }
                    self.refresh_menu_and_redraw(event_loop);
                }
                true
            }
            WindowEvent::KeyboardInput {
                event: key_event,
                is_synthetic,
                ..
            } => {
                if key_event.state != ElementState::Pressed || *is_synthetic {
                    return true;
                }
                let PhysicalKey::Code(code) = key_event.physical_key else {
                    return true;
                };
                let allow_repeat = matches!(
                    code,
                    KeyCode::ArrowUp
                        | KeyCode::ArrowDown
                        | KeyCode::ArrowLeft
                        | KeyCode::ArrowRight
                        | KeyCode::KeyW
                        | KeyCode::KeyS
                        | KeyCode::KeyA
                        | KeyCode::KeyD
                );
                if key_event.repeat && !allow_repeat {
                    return true;
                }
                match code {
                    KeyCode::ArrowUp | KeyCode::KeyW => {
                        self.freeride_setup_modal.selected_index =
                            (self.freeride_setup_modal.selected_index + FREERIDE_SETUP_ROW_COUNT
                                - 1)
                                % FREERIDE_SETUP_ROW_COUNT;
                        self.refresh_menu_and_redraw(event_loop);
                    }
                    KeyCode::ArrowDown | KeyCode::KeyS => {
                        self.freeride_setup_modal.selected_index =
                            (self.freeride_setup_modal.selected_index + 1)
                                % FREERIDE_SETUP_ROW_COUNT;
                        self.refresh_menu_and_redraw(event_loop);
                    }
                    KeyCode::ArrowLeft | KeyCode::KeyA => {
                        let row = self.freeride_setup_modal.selected_index;
                        if row < FREERIDE_SETUP_ROW_LAUNCH {
                            self.freeride_setup_modal.adjust_row(row, -1);
                            self.refresh_menu_and_redraw(event_loop);
                        }
                    }
                    KeyCode::ArrowRight | KeyCode::KeyD => {
                        let row = self.freeride_setup_modal.selected_index;
                        if row < FREERIDE_SETUP_ROW_LAUNCH {
                            self.freeride_setup_modal.adjust_row(row, 1);
                            self.refresh_menu_and_redraw(event_loop);
                        }
                    }
                    KeyCode::Enter | KeyCode::NumpadEnter => {
                        let row = self.freeride_setup_modal.selected_index;
                        if row < FREERIDE_SETUP_ROW_LAUNCH {
                            self.freeride_setup_modal.adjust_row(row, 0);
                            self.refresh_menu_and_redraw(event_loop);
                        } else if row == FREERIDE_SETUP_ROW_LAUNCH {
                            self.launch_freeride_from_setup_modal(event_loop);
                        } else if row == FREERIDE_SETUP_ROW_BACK {
                            self.freeride_setup_modal.close();
                            self.refresh_menu_and_redraw(event_loop);
                        }
                    }
                    KeyCode::Escape => {
                        self.freeride_setup_modal.close();
                        self.refresh_menu_and_redraw(event_loop);
                    }
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }

    fn handle_scene_selector_modal_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &WindowEvent,
    ) -> bool {
        let viewport = self.menu_viewport();
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                if !viewport.contains(&0) {
                    let design_pos =
                        menu::design_position([position.x as f32, position.y as f32], viewport);
                    if let Some(row) =
                        live_gameplay_host::shared_bridge::hit_test_scene_selector_row(
                            VERIFIED_SCENES.len(),
                            self.scene_selector_index,
                            design_pos,
                        )
                    {
                        if self.scene_selector_index != row {
                            self.scene_selector_index = row;
                            self.refresh_menu_and_redraw(event_loop);
                        }
                    }
                }
                return true;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state != ElementState::Pressed {
                    return true;
                }
                let synth_key = match button {
                    MouseButton::Right => Some(KeyCode::Escape),
                    MouseButton::Left if !viewport.contains(&0) => self
                        .menu_pointer_physical
                        .and_then(|pos| {
                            let design_pos = menu::design_position(pos, viewport);
                            live_gameplay_host::shared_bridge::hit_test_scene_selector_row(
                                VERIFIED_SCENES.len(),
                                self.scene_selector_index,
                                design_pos,
                            )
                        })
                        .map(|row| {
                            self.scene_selector_index = row;
                            KeyCode::Enter
                        }),
                    _ => None,
                };
                if let Some(code) = synth_key {
                    self.apply_scene_selector_key(event_loop, code);
                }
                return true;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta_y = live_gameplay_host::shared_bridge::mouse_wheel_delta_y(*delta);
                if delta_y.is_finite() && delta_y != 0.0 {
                    let code = if delta_y > 0.0 {
                        KeyCode::ArrowUp
                    } else {
                        KeyCode::ArrowDown
                    };
                    self.apply_scene_selector_key(event_loop, code);
                }
                return true;
            }
            WindowEvent::KeyboardInput { .. } => {}
            _ => return false,
        }
        let WindowEvent::KeyboardInput {
            event: key_event,
            is_synthetic,
            ..
        } = event
        else {
            return false;
        };
        // Consume all keyboard input while Scene Selector modal is open so held
        // keys never fall through to the underlying Czech Main Menu.
        if key_event.state != ElementState::Pressed || *is_synthetic {
            return true;
        }
        let PhysicalKey::Code(code) = key_event.physical_key else {
            return true;
        };
        let allow_repeat = matches!(
            code,
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::KeyW | KeyCode::KeyS
        );
        if key_event.repeat && !allow_repeat {
            return true;
        }
        self.apply_scene_selector_key(event_loop, code);
        true
    }

    fn apply_scene_selector_key(&mut self, event_loop: &ActiveEventLoop, code: KeyCode) {
        match handle_scene_selector_key(
            &mut self.scene_selector_open,
            &mut self.scene_selector_index,
            code,
        ) {
            SceneSelectorKeyOutcome::RefreshOverlay => self.refresh_menu_and_redraw(event_loop),
            SceneSelectorKeyOutcome::Launch(launch) => {
                println!(
                    "Scene selector launching verified scene '{}'...",
                    launch.mission_name()
                );
                self.dispatch_menu_transition(
                    event_loop,
                    MenuShellTransition::EnterLiveGameplay(launch),
                );
            }
            SceneSelectorKeyOutcome::Ignored => {}
        }
    }

    fn handle_main_menu_key_press(
        &mut self,
        event_loop: &ActiveEventLoop,
        key_event: &KeyEvent,
    ) -> bool {
        let PhysicalKey::Code(code) = key_event.physical_key else {
            return false;
        };
        match handle_scene_selector_key(
            &mut self.scene_selector_open,
            &mut self.scene_selector_index,
            code,
        ) {
            SceneSelectorKeyOutcome::RefreshOverlay => {
                self.refresh_menu_and_redraw(event_loop);
                return true;
            }
            SceneSelectorKeyOutcome::Launch(launch) => {
                println!(
                    "Scene selector launching verified scene '{}'...",
                    launch.mission_name()
                );
                self.dispatch_menu_transition(
                    event_loop,
                    MenuShellTransition::EnterLiveGameplay(launch),
                );
                return true;
            }
            SceneSelectorKeyOutcome::Ignored => {}
        }
        if matches!(code, KeyCode::KeyN | KeyCode::Digit4) {
            let (preset_id, preset_label) = cycle_freeride_preset(&mut self.freeride_preset_index);
            println!(
                "Freeride preset [{}/{}]: {} ({})",
                self.freeride_preset_index + 1,
                FREERIDE_PRESETS.len(),
                preset_id,
                preset_label,
            );
            return true;
        }
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let Some(action) = self.app.ui.as_ref().map(menu::MenuUi::activate) else {
                    return true;
                };
                println!("Menu activate: {action:?}");
                let transition = resolve_menu_shell_transition(
                    &self.state.phase(),
                    MenuShellInput::ActivateAction(action),
                );
                if transition == MenuShellTransition::NoOp {
                    println!("Selected original menu action is not implemented; menu retained");
                } else {
                    self.dispatch_menu_transition(event_loop, transition);
                }
                true
            }
            KeyCode::Digit1
            | KeyCode::KeyF
            | KeyCode::Digit2
            | KeyCode::KeyG
            | KeyCode::KeyL
            | KeyCode::Digit5
            | KeyCode::KeyO
            | KeyCode::Digit6
            | KeyCode::KeyT
            | KeyCode::Digit7
            | KeyCode::KeyX
            | KeyCode::Digit8
            | KeyCode::KeyC
            | KeyCode::Digit9
            | KeyCode::KeyP
            | KeyCode::Digit0
            | KeyCode::Escape => {
                let transition = resolve_menu_shell_transition(
                    &self.current_shell_phase(),
                    MenuShellInput::ShortcutKey(code),
                );
                self.dispatch_menu_transition(event_loop, transition);
                true
            }
            _ => false,
        }
    }

    fn handle_main_menu_left_click(&mut self, event_loop: &ActiveEventLoop) {
        if self.scene_selector_open
            || self.options_state.open
            || self.freeride_setup_modal.open
            || self.load_game_browser.is_some()
            || self.credits_screen.is_some()
            || self.profile_select.is_some()
        {
            return;
        }
        let Some(window) = self.app.window.as_ref() else {
            return;
        };
        let size = window.inner_size();
        let viewport = [size.width, size.height];
        let clicked_action = self.app.ui.as_mut().and_then(|ui| {
            self.app
                .pointer
                .select_for_click(ui, viewport)
                .then(|| ui.activate())
        });
        if let Some(action) = clicked_action {
            println!("Menu activate: {action:?}");
            let transition = resolve_menu_shell_transition(
                &self.current_shell_phase(),
                MenuShellInput::ActivateAction(action),
            );
            if transition == MenuShellTransition::NoOp {
                println!("Selected original menu action is not implemented; menu retained");
            } else {
                self.dispatch_menu_transition(event_loop, transition);
            }
            return;
        }
        let button_hits = [
            (
                self.menu_freeride_rect,
                "Menu activate: FreeRide (Volná jízda)",
                MenuShellInput::ClickFreeRideButton,
            ),
            (
                self.menu_loadgame_rect,
                "Menu activate: LoadGame (Nahrát hru)",
                MenuShellInput::ClickLoadGameButton,
            ),
            (
                self.menu_options_rect,
                "Menu activate: Options (Nastavení)",
                MenuShellInput::ClickOptionsButton,
            ),
            (
                self.menu_credits_rect,
                "Menu activate: Credits (Autoři)",
                MenuShellInput::ClickCreditsButton,
            ),
            (
                self.menu_profile_rect,
                "Menu activate: Profile (Změna profilu)",
                MenuShellInput::ClickProfileButton,
            ),
        ];
        for (rect, label, input) in button_hits {
            if hit_menu_design_rect(rect, self.menu_pointer_physical, viewport) {
                println!("{label}");
                let transition = resolve_menu_shell_transition(&self.current_shell_phase(), input);
                self.dispatch_menu_transition(event_loop, transition);
                return;
            }
        }
    }
}

impl ApplicationHandler for MainShellApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.app.resumed(event_loop);
        if self.app.mode == AppMode::Menu
            && !self.app.options.headless
            && self.app.options.frames == 0
            && self.app.lab.is_none()
            && self.app.window.is_some()
        {
            if let Some(window) = self.app.window.as_ref() {
                live_gameplay_host::WindowDisplaySync::apply_window_display_options(
                    window,
                    &self.options,
                );
            }
            if let Err(error) = self.reconfigure_menu_swapchain() {
                self.app.fail(event_loop, &error);
                return;
            }
        }
        if std::mem::take(&mut self.pending_intro_logos) {
            for &(name, sx, sy) in &lhr_engine::video_player::STARTUP_LOGO_VIDEOS {
                self.fmv.enqueue(name, Some((sx, sy)));
            }
            let root = self.app.options.root.clone();
            let gpu = self.app.renderer.as_ref().map(|r| r.render_device());
            let format = self.app.config.as_ref().map(|c| c.format);
            let linear = self.app.options.linear;
            self.fmv
                .start_next_available(|entry| match (root.as_deref(), gpu.clone(), format) {
                    (Some(root), Some(gpu), Some(format)) => {
                        live_gameplay_host::InWindowFmvPlayer::try_open_typed(
                            root, entry, gpu, format, linear,
                        )
                    }
                    _ => live_gameplay_host::FmvOpenOutcome::Skipped,
                });
            if self.fmv.is_active() {
                self.fmv_next_frame_at = std::time::Instant::now();
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
                return;
            }
        }
        if self.interactive_menu_active() {
            if let Some(music) = self.menu_music.as_mut() {
                music.start_output();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if let WindowEvent::Focused(focused) = event {
            if self
                .app
                .window
                .as_ref()
                .is_some_and(|window| window.id() == window_id)
            {
                self.event_bridge.set_focused(focused);
            }
        }
        if self.state.active().is_some() {
            self.handle_live_gameplay_window_event(event_loop, window_id, event);
            return;
        }
        if self.fmv.is_active() {
            self.handle_fmv_window_event(event_loop, window_id, event);
            return;
        }
        if !self.observe_menu_pointer_event(event_loop, &event) {
            return;
        }
        if self.interactive_menu_active() {
            if matches!(event, WindowEvent::RedrawRequested) {
                self.handle_menu_redraw(event_loop);
                return;
            }
            if self.handle_interactive_menu_event(event_loop, &event) {
                return;
            }
        }
        self.app.window_event(event_loop, window_id, event);
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        self.event_bridge
            .forward_device_event(self.state.active_mut(), event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.fmv.is_active() {
            let next_frame_at = self.fmv_next_frame_at;
            if std::time::Instant::now() >= next_frame_at {
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            } else {
                event_loop
                    .set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next_frame_at));
            }
            return;
        }
        if let Some(controller) = self.state.active() {
            let next_frame_at = controller.next_frame_at();
            if std::time::Instant::now() >= next_frame_at {
                if let Some(window) = self.app.window.as_ref() {
                    window.request_redraw();
                }
            } else {
                event_loop
                    .set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next_frame_at));
            }
            return;
        }
        if self.interactive_menu_active() {
            self.update_animated_menu_camera();
            if let Some(music) = self.menu_music.as_mut() {
                music.pump();
            }
            if let Some(credits) = self.credits_screen.as_mut() {
                let now = std::time::Instant::now();
                let dt_s = credits
                    .last_tick
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                    .unwrap_or(0.0);
                if dt_s >= 0.016 {
                    credits.last_tick = Some(now);
                    credits.advance(dt_s);
                    self.refresh_menu_and_redraw(event_loop);
                }
            }
        }
        self.app.about_to_wait(event_loop);
    }
}
