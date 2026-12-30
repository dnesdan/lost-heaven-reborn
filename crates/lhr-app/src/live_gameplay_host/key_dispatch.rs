//! Modal keyboard dispatch, pause/options/map/city-service key handling, and
//! renderer graphics option application for [`LiveGameplaySessionController`].
#![forbid(unsafe_code)]

use super::{
    matches_key_binding, shared_bridge, CarcyclopediaKeyOutcome, FmvSkipInput, GameplayKeyOutcome,
    InWindowFmvPlayer, InteractiveInputTracker, LiveGameplaySessionController,
};
use lhr_engine::{
    city_services::{
        is_near_salieri_garage, is_near_yellow_pete, SalieriGarageEntryKind,
        GARAGE_REPAIR_COST_USD, SALIERI_GARAGE_ANCHOR, YELLOW_PETE_ANCHOR,
    },
    game_options::{BindableAction, GameOptions, KeyBindings},
    mission_load_session::MissionLoadSession,
};
use lhr_render::{PlanarReflectionConfig, Renderer, ShadowMapConfig};
use std::time::Instant;
use winit::{event::ElementState, keyboard::KeyCode};

/// Action selected from the in-game 1930s Mafia pause menu (`Esc`) or an
/// interactive session exit / chapter-progression transition (`Enter` on completion).
#[derive(Clone, Debug, PartialEq)]
pub enum PauseMenuAction {
    Resume,
    RestartMission,
    ReturnToMainMenu,
    QuitApp,
    NextMission(String),
    LoadSavedMission {
        mission_name: String,
        snapshot: Box<lhr_engine::binary_savegame::BinarySaveSnapshot>,
    },
}

// Both interactive windows service the same failure menu. Held keys,
// releases and synthetic focus events cannot dismiss it.
pub(super) fn failure_key(
    session: &mut MissionLoadSession,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> Option<PauseMenuAction> {
    if !session.campaign_failed() || state != ElementState::Pressed || repeat || is_synthetic {
        return None;
    }
    let retry = match code {
        KeyCode::KeyR => true,
        KeyCode::Escape => false,
        _ => return None,
    };
    if !session.choose_failure_action(retry) {
        return None;
    }
    Some(if retry {
        PauseMenuAction::RestartMission
    } else {
        PauseMenuAction::ReturnToMainMenu
    })
}

/// Alias for [`PauseMenuAction`] representing live interactive gameplay exit / transition reasons.
#[allow(dead_code)]
pub type InteractiveExitReason = PauseMenuAction;

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_next_chapter_enter_key(
    next_campaign_target: Option<&str>,
    options_menu_open: bool,
    full_map_open: bool,
    pause_menu_open: bool,
    pending_pause_action: &mut Option<PauseMenuAction>,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> bool {
    if options_menu_open
        || full_map_open
        || pause_menu_open
        || state != ElementState::Pressed
        || repeat
        || is_synthetic
        || !matches!(code, KeyCode::Enter | KeyCode::NumpadEnter)
    {
        return false;
    }
    let Some(next_scene) = next_campaign_target else {
        return false;
    };
    *pending_pause_action = Some(InteractiveExitReason::NextMission(next_scene.to_string()));
    true
}

pub(super) const PAUSE_MENU_ITEM_COUNT: usize = 7;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PauseMenuCommand {
    None,
    OpenSavePicker,
    OpenLoadPicker,
    OpenOptions,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SaveSlotPickerMode {
    Save,
    Load,
}

fn is_planar_reflection_mission(mission: &str) -> bool {
    let lower = mission.trim().to_ascii_lowercase();
    lower.starts_with("freeride")
        || lower == "mise01"
        || lower.starts_with("mise14")
        || lower.starts_with("freekrajina")
}

pub(super) fn resolve_planar_reflection_config(
    options: &GameOptions,
    detected_water_plane_y: Option<f32>,
    mission: &str,
) -> PlanarReflectionConfig {
    if !options.planar_reflections {
        return PlanarReflectionConfig::default();
    }
    if let Some(plane_y) = detected_water_plane_y {
        PlanarReflectionConfig {
            enabled: true,
            plane_y,
            ripple_strength: 0.012,
            scale_divisor: 2,
            ..PlanarReflectionConfig::default()
        }
    } else if is_planar_reflection_mission(mission) {
        PlanarReflectionConfig {
            enabled: true,
            plane_y: -4.8,
            ripple_strength: 0.012,
            scale_divisor: 2,
            ..PlanarReflectionConfig::default()
        }
    } else {
        PlanarReflectionConfig::default()
    }
}

pub(super) fn apply_renderer_graphics_options(
    renderer: &mut Renderer,
    options: &GameOptions,
    mission: &str,
) {
    if let Err(err) = renderer.set_msaa_samples(options.msaa_samples) {
        eprintln!(
            "Note: MSAA {}x unavailable on active adapter ({err})",
            options.msaa_samples
        );
    }
    renderer.set_anisotropy_clamp(options.anisotropy);
    renderer.set_planar_reflection(resolve_planar_reflection_config(options, None, mission));
    if !options.sun_shadows {
        renderer.set_shadow_map(ShadowMapConfig::default());
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CityServiceKind {
    SalieriGarage,
    YellowPeteGunshop,
}

pub(super) fn resolve_city_service_hotkey(
    bindings: &KeyBindings,
    code: KeyCode,
) -> Option<CityServiceKind> {
    if matches_key_binding(bindings, BindableAction::Garage, code) {
        Some(CityServiceKind::SalieriGarage)
    } else if matches_key_binding(bindings, BindableAction::Gunshop, code) {
        Some(CityServiceKind::YellowPeteGunshop)
    } else {
        None
    }
}

fn is_city_service_map(mission: &str) -> bool {
    let lower = mission.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.contains("krajina") {
        return false;
    }
    if matches!(
        lower.as_str(),
        "freeride"
            | "freeridenoc"
            | "freeitaly"
            | "freehoboken"
            | "extreme"
            | "mesto"
            | "city"
            | "mise01"
            | "mise02"
            | "mise03"
            | "mise04"
            | "mise05"
            | "mise07"
            | "mise08"
            | "mise09"
            | "mise10"
            | "mise11"
            | "mise12"
            | "mise13"
            | "mise15"
            | "mise17"
            | "mise18"
            | "mise19"
            | "mise20"
    ) {
        return true;
    }
    lower.starts_with("free")
        || lower.ends_with("-mesto")
        || lower.ends_with("-mesto2")
        || lower.contains("freeride")
}

fn czech_compass_direction(dx: f32, dz: f32) -> &'static str {
    if !dx.is_finite() || !dz.is_finite() || (dx == 0.0 && dz == 0.0) {
        return "S";
    }
    // Lost Heaven map orientation: +Z = North (S), +X = East (V).
    let angle = dx.atan2(dz).rem_euclid(std::f32::consts::TAU);
    let sector = ((angle / std::f32::consts::FRAC_PI_4).round() as usize) % 8;
    const DIRS: [&str; 8] = ["S", "SV", "V", "JV", "J", "JZ", "Z", "SZ"];
    DIRS[sector]
}

pub(super) fn check_city_service_access(
    mission: &str,
    player_pos: [f32; 3],
    service: CityServiceKind,
) -> Result<(), String> {
    let lower = mission.trim().to_ascii_lowercase();
    match service {
        CityServiceKind::SalieriGarage => {
            if is_near_salieri_garage(player_pos) || lower.contains("saliery") {
                return Ok(());
            }
            if is_city_service_map(mission) {
                let dx = SALIERI_GARAGE_ANCHOR[0] - player_pos[0];
                let dz = SALIERI_GARAGE_ANCHOR[2] - player_pos[2];
                let dist = dx.hypot(dz);
                if dist.is_finite() {
                    let dir = czech_compass_direction(dx, dz);
                    return Err(format!(
                        "Salieriho garáž (Little Italy) je {:.0} m směrem {dir} — přibliž se.",
                        dist.round()
                    ));
                }
            }
            Err("Salieriho garáž je dostupná pouze u Salieriho baru v Little Italy.".to_string())
        }
        CityServiceKind::YellowPeteGunshop => {
            if is_near_yellow_pete(player_pos) {
                return Ok(());
            }
            if is_city_service_map(mission) {
                let dx = YELLOW_PETE_ANCHOR[0] - player_pos[0];
                let dz = YELLOW_PETE_ANCHOR[2] - player_pos[2];
                let dist = dx.hypot(dz);
                if dist.is_finite() {
                    let dir = czech_compass_direction(dx, dz);
                    return Err(format!(
                        "Zbrojnice Yellow Pete (Hoboken) je {:.0} m směrem {dir} — přibliž se.",
                        dist.round()
                    ));
                }
            }
            Err("Zbrojnice Yellow Pete je dostupná pouze u kina v Hobokenu.".to_string())
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct OptionsMenuKeyResult {
    pub(super) consumed: bool,
    pub(super) changed_or_closed: bool,
}

fn is_token_bound_to_any_action(bindings: &KeyBindings, token: &str) -> bool {
    BindableAction::ALL
        .iter()
        .any(|&action| bindings.matches_token(action, token))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_options_menu_key(
    options_state: &mut shared_bridge::OptionsModalState,
    options: &mut GameOptions,
    input: &mut InteractiveInputTracker,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> OptionsMenuKeyResult {
    if state == ElementState::Released {
        if options_state.open {
            let _ = input.on_key_with_bindings(
                code,
                state,
                repeat,
                is_synthetic,
                &options.key_bindings,
            );
            return OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: false,
            };
        }
        return OptionsMenuKeyResult::default();
    }
    if is_synthetic {
        return OptionsMenuKeyResult {
            consumed: options_state.open,
            changed_or_closed: false,
        };
    }
    if code == KeyCode::KeyO
        && !repeat
        && !options_state.controls_open
        && options_state.awaiting_rebind.is_none()
        && options_state.pending_conflict.is_none()
    {
        if options_state.open {
            options_state.close();
            return OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: true,
            };
        }
        if !is_token_bound_to_any_action(&options.key_bindings, "KeyO") {
            options_state.open_root();
            input.on_focus_lost();
            return OptionsMenuKeyResult {
                consumed: true,
                changed_or_closed: false,
            };
        }
    }
    if !options_state.open {
        return OptionsMenuKeyResult::default();
    }
    match shared_bridge::handle_options_modal_key(options_state, options, code, repeat) {
        shared_bridge::OptionsMenuKeyOutcome::RefreshOverlay { save } => OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: save,
        },
        shared_bridge::OptionsMenuKeyOutcome::Ignored => OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: false,
        },
    }
}

pub(super) fn handle_full_map_key_with_bindings(
    full_map_open: &mut bool,
    pause_menu_open: bool,
    bindings: &KeyBindings,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> bool {
    if pause_menu_open || state != ElementState::Pressed || repeat || is_synthetic {
        return false;
    }
    match code {
        KeyCode::Tab | KeyCode::KeyM => {
            if !*full_map_open {
                let token = if code == KeyCode::Tab { "Tab" } else { "KeyM" };
                if is_token_bound_to_any_action(bindings, token) {
                    return false;
                }
            }
            *full_map_open = !*full_map_open;
            true
        }
        KeyCode::Escape if *full_map_open => {
            *full_map_open = false;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
pub(super) fn handle_full_map_key(
    full_map_open: &mut bool,
    pause_menu_open: bool,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> bool {
    handle_full_map_key_with_bindings(
        full_map_open,
        pause_menu_open,
        &KeyBindings::default(),
        code,
        state,
        repeat,
        is_synthetic,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_pause_menu_key(
    pause_menu_open: &mut bool,
    pause_selected: &mut usize,
    pending_pause_action: &mut Option<PauseMenuAction>,
    pause_command: &mut PauseMenuCommand,
    input: &mut InteractiveInputTracker,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> bool {
    if state == ElementState::Released {
        if *pause_menu_open {
            let _ = input.on_key(code, state, repeat, is_synthetic);
            return true;
        }
        return false;
    }
    if is_synthetic {
        return *pause_menu_open;
    }
    if code == KeyCode::Escape && !repeat {
        if *pause_menu_open {
            *pause_menu_open = false;
            *pending_pause_action = Some(PauseMenuAction::Resume);
        } else {
            *pause_menu_open = true;
            *pause_selected = 0;
            input.on_focus_lost();
        }
        return true;
    }
    if !*pause_menu_open {
        return false;
    }
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            *pause_selected = (*pause_selected + PAUSE_MENU_ITEM_COUNT - 1) % PAUSE_MENU_ITEM_COUNT;
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            *pause_selected = (*pause_selected + 1) % PAUSE_MENU_ITEM_COUNT;
        }
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if !repeat => {
            match *pause_selected {
                0 => {
                    *pause_menu_open = false;
                    *pending_pause_action = Some(PauseMenuAction::Resume);
                }
                1 => *pause_command = PauseMenuCommand::OpenSavePicker,
                2 => *pause_command = PauseMenuCommand::OpenLoadPicker,
                3 => {
                    *pause_menu_open = false;
                    *pause_command = PauseMenuCommand::OpenOptions;
                }
                4 => *pending_pause_action = Some(PauseMenuAction::RestartMission),
                5 => *pending_pause_action = Some(PauseMenuAction::ReturnToMainMenu),
                _ => *pending_pause_action = Some(PauseMenuAction::QuitApp),
            }
        }
        _ => {}
    }
    true
}

impl LiveGameplaySessionController {
    fn reset_redraw_clock(&mut self) {
        self.last_redraw = Some(Instant::now());
        self.accumulated_ms = 0;
    }

    /// Forward one keyboard event to the live gameplay options/map/pause menu or input tracker.
    pub fn handle_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> GameplayKeyOutcome {
        if self.fmv.is_active() {
            self.handle_fmv_key(code, state, repeat, is_synthetic);
            return GameplayKeyOutcome::Continue;
        }
        if self.script_menu_error.is_some() {
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_failure_key(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        if self.script_menu.is_open() {
            self.handle_script_menu_key(code, state, repeat, is_synthetic);
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_options_key(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_carcyclopedia_key(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_city_service_keys(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_map_key(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_cutscene_skip_key(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_slot_picker_key(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_pause_key(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        if self.handle_championship_key(code, state, repeat, is_synthetic) {
            return GameplayKeyOutcome::Continue;
        }
        self.handle_gameplay_key(code, state, repeat, is_synthetic);
        GameplayKeyOutcome::Continue
    }

    fn handle_fmv_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) {
        if state != ElementState::Pressed || repeat || is_synthetic {
            return;
        }
        let _ = self
            .fmv
            .handle_skip_input(FmvSkipInput::Key(code), InWindowFmvPlayer::stop);
        if !self.fmv.is_active() {
            self.reset_redraw_clock();
        }
    }

    fn handle_failure_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        if !self.session.campaign_failed() || self.pause_menu_open || self.options_state.open {
            return false;
        }
        if let Some(action) = failure_key(&mut self.session, code, state, repeat, is_synthetic) {
            self.pending_pause_action = Some(action);
        } else if code == KeyCode::F12 {
            let _ = self.input.on_key(code, state, repeat, is_synthetic);
        }
        true
    }

    fn handle_script_menu_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) {
        if let Err(error) =
            self.script_menu
                .handle_key(&mut self.session, code, state, repeat, is_synthetic)
        {
            // A failed return may already have changed the script owner.
            // Report it on redraw and never replay the selection.
            self.script_menu_error = Some(error);
        }
        if !self.script_menu.is_open() {
            self.input.on_focus_lost();
            self.reset_redraw_clock();
        }
    }

    fn handle_options_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        let was_options_open = self.options_state.open;
        let options_result = handle_options_menu_key(
            &mut self.options_state,
            &mut self.options,
            &mut self.input,
            code,
            state,
            repeat,
            is_synthetic,
        );
        if !options_result.consumed {
            return false;
        }
        if !was_options_open && self.options_state.open {
            let tick_state = self.session.gameplay_tick_state_mut();
            tick_state.salieri_garage.close();
            tick_state.yellow_pete_gunshop.close();
        }
        if options_result.changed_or_closed {
            self.apply_and_save_options();
        }
        if was_options_open && !self.options_state.open && !self.pause_menu_open {
            self.reset_redraw_clock();
        }
        true
    }

    fn handle_carcyclopedia_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        let Some(cc) = self.carcyclopedia.as_mut() else {
            return false;
        };
        if state != ElementState::Pressed || is_synthetic {
            return true;
        }
        let allow_repeat = matches!(
            code,
            KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::KeyA
                | KeyCode::KeyD
                | KeyCode::ArrowUp
                | KeyCode::ArrowDown
        );
        if !repeat || allow_repeat {
            if let Some(outcome) = cc.handle_key(code) {
                if outcome == CarcyclopediaKeyOutcome::ExitToMainMenu {
                    self.pending_pause_action = Some(PauseMenuAction::ReturnToMainMenu);
                } else if let Some(card) = cc.selected_card() {
                    self.session
                        .sync_carcyclopedia_car_model(&card.model_id, 0, cc.turntable_yaw);
                }
                return true;
            }
        }
        if code == KeyCode::F12 && !repeat {
            let _ = self.input.on_key(code, state, repeat, is_synthetic);
        }
        true
    }

    fn handle_city_service_keys(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        let championship_modal_open = self.session.gameplay_tick_state().championship_modal_open();
        if self.pause_menu_open || self.options_state.open || championship_modal_open {
            return false;
        }
        if self.handle_city_service_hotkey(code, state, repeat, is_synthetic) {
            return true;
        }
        if self.session.gameplay_tick_state().salieri_garage.modal_open {
            self.handle_salieri_garage_key(code, state, repeat, is_synthetic);
            return true;
        }
        if self
            .session
            .gameplay_tick_state()
            .yellow_pete_gunshop
            .modal_open
        {
            self.handle_yellow_pete_key(code, state, repeat, is_synthetic);
            return true;
        }
        false
    }

    fn handle_city_service_hotkey(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        let cutscene_playing = self
            .session
            .gameplay_tick_state()
            .cutscene_host
            .is_playing();
        if cutscene_playing || state != ElementState::Pressed || repeat || is_synthetic {
            return false;
        }
        let Some(service) = resolve_city_service_hotkey(&self.options.key_bindings, code) else {
            return false;
        };
        let already_open = match service {
            CityServiceKind::SalieriGarage => {
                self.session.gameplay_tick_state().salieri_garage.modal_open
            }
            CityServiceKind::YellowPeteGunshop => {
                self.session
                    .gameplay_tick_state()
                    .yellow_pete_gunshop
                    .modal_open
            }
        };
        if already_open {
            let tick_state = self.session.gameplay_tick_state_mut();
            match service {
                CityServiceKind::SalieriGarage => tick_state.salieri_garage.close(),
                CityServiceKind::YellowPeteGunshop => tick_state.yellow_pete_gunshop.close(),
            }
            self.reset_redraw_clock();
            return true;
        }
        match check_city_service_access(&self.config.mission, self.summary.player_pos, service) {
            Ok(()) => {
                let tick_state = self.session.gameplay_tick_state_mut();
                match service {
                    CityServiceKind::SalieriGarage => {
                        tick_state.yellow_pete_gunshop.close();
                        tick_state.salieri_garage.open();
                    }
                    CityServiceKind::YellowPeteGunshop => {
                        tick_state.salieri_garage.close();
                        tick_state.yellow_pete_gunshop.open();
                    }
                }
                self.full_map_open = false;
                self.input.on_focus_lost();
            }
            Err(toast) => {
                self.session
                    .gameplay_tick_state_mut()
                    .combat
                    .set_toast(toast, 3000);
            }
        }
        true
    }

    fn handle_salieri_garage_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) {
        if state == ElementState::Released {
            let _ = self.input.on_key(code, state, repeat, is_synthetic);
            return;
        }
        if is_synthetic {
            return;
        }
        let tick_state = self.session.gameplay_tick_state_mut();
        let entries = tick_state
            .salieri_garage
            .menu_entries(tick_state.campaign_chapter.extreme.completed_mask);
        match code {
            KeyCode::Escape if !repeat => {
                tick_state.salieri_garage.close();
                self.reset_redraw_clock();
            }
            KeyCode::ArrowUp | KeyCode::KeyW => {
                tick_state.salieri_garage.move_selection(-1, entries.len());
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                tick_state.salieri_garage.move_selection(1, entries.len());
            }
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                let selected = tick_state.salieri_garage.selected_index;
                if let Some(entry) = entries.get(selected) {
                    self.confirm_salieri_garage_entry(&entry.kind);
                }
            }
            _ => {}
        }
    }

    fn confirm_salieri_garage_entry(&mut self, kind: &SalieriGarageEntryKind) {
        match kind {
            SalieriGarageEntryKind::ParkCurrentCar => self.park_active_car_in_salieri_garage(),
            SalieriGarageEntryKind::RepairCurrentCar => self.repair_active_car_in_salieri_garage(),
            SalieriGarageEntryKind::SpawnCar {
                model_id,
                display_name,
                ..
            } => {
                let spawned = self.session.spawn_garage_vehicle(model_id).unwrap_or(false);
                let toast = if spawned {
                    format!("Přistaven vůz z garáže: {display_name}")
                } else {
                    format!("Vůz {display_name} vybrán (model není v datech)")
                };
                let tick_state = self.session.gameplay_tick_state_mut();
                tick_state.combat.set_toast(toast, 2600);
                tick_state.salieri_garage.close();
                self.reset_redraw_clock();
            }
            SalieriGarageEntryKind::Close => {
                self.session
                    .gameplay_tick_state_mut()
                    .salieri_garage
                    .close();
                self.reset_redraw_clock();
            }
        }
    }

    fn park_active_car_in_salieri_garage(&mut self) {
        if self.session.gameplay_tick_state().in_car.is_none() {
            self.session
                .gameplay_tick_state_mut()
                .combat
                .set_toast("Pro zaparkování musíš sedět ve vozidle.", 2400);
            return;
        }
        let active_name = self.session.active_car_model_name();
        let tick_state = self.session.gameplay_tick_state_mut();
        let car_id = active_name.unwrap_or_else(|| {
            let mut n = tick_state.salieri_garage.stored_cars.len() + 1;
            loop {
                let candidate = format!("vozu_{n}");
                let exists = tick_state
                    .salieri_garage
                    .stored_cars
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&candidate));
                if !exists {
                    break candidate;
                }
                n += 1;
            }
        });
        let toast = if tick_state.salieri_garage.park_car(&car_id) {
            format!("Vůz zaparkován v garáži ({car_id}).")
        } else {
            "Salieriho garáž je plná nebo vůz již stojí uvnitř.".to_string()
        };
        tick_state.combat.set_toast(toast, 2600);
    }

    fn repair_active_car_in_salieri_garage(&mut self) {
        if self.session.gameplay_tick_state().in_car.is_none() {
            self.session
                .gameplay_tick_state_mut()
                .combat
                .set_toast("Pro opravu musíš sedět ve vozidle.", 2400);
            return;
        }
        if !self.session.active_car_needs_repair() {
            self.session
                .gameplay_tick_state_mut()
                .combat
                .set_toast("Vůz je již v perfektním stavu.", 2400);
            return;
        }
        let tick_state = self.session.gameplay_tick_state_mut();
        let charge = tick_state.freeride_economy.active;
        if charge && tick_state.freeride_economy.cash_usd < GARAGE_REPAIR_COST_USD {
            tick_state.combat.set_toast(
                format!("Nedostatek peněz na opravu (${GARAGE_REPAIR_COST_USD})."),
                2600,
            );
            return;
        }
        if charge {
            tick_state.freeride_economy.cash_usd = tick_state
                .freeride_economy
                .cash_usd
                .saturating_sub(GARAGE_REPAIR_COST_USD);
        }
        self.session.repair_active_car();
        let msg = if charge {
            format!("Vůz opraven v Salieriho garáži (-${GARAGE_REPAIR_COST_USD}).")
        } else {
            "Vůz opraven v Salieriho garáži.".to_string()
        };
        self.session
            .gameplay_tick_state_mut()
            .combat
            .set_toast(msg, 2600);
    }

    fn handle_yellow_pete_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) {
        if state == ElementState::Released {
            let _ = self.input.on_key(code, state, repeat, is_synthetic);
            return;
        }
        if is_synthetic {
            return;
        }
        let tick_state = self.session.gameplay_tick_state_mut();
        match code {
            KeyCode::Escape if !repeat => {
                tick_state.yellow_pete_gunshop.close();
                self.reset_redraw_clock();
            }
            KeyCode::ArrowUp | KeyCode::KeyW => {
                tick_state.yellow_pete_gunshop.move_selection(-1);
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                tick_state.yellow_pete_gunshop.move_selection(1);
            }
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                let idx = tick_state.yellow_pete_gunshop.selected_index;
                let mut loadout = tick_state.weapons.to_weapon_loadout();
                let outcome = tick_state.yellow_pete_gunshop.try_purchase(
                    idx,
                    &mut tick_state.freeride_economy.cash_usd,
                    tick_state.freeride_economy.active,
                    &mut loadout,
                );
                if outcome.bought {
                    tick_state.weapons.sync_from_weapon_loadout(&loadout);
                    if !tick_state.weapons.active_has_scope() {
                        tick_state.sniper_scope_active = false;
                    }
                    tick_state.combat.set_toast(outcome.toast, 2800);
                    let _ = self
                        .session
                        .sync_gunshop_purchase_to_inventory(outcome.item_id);
                } else {
                    tick_state.combat.set_toast(outcome.toast, 2800);
                }
            }
            _ => {}
        }
    }

    fn handle_map_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        if self.session.gameplay_tick_state().championship_modal_open() {
            self.full_map_open = false;
            return false;
        }
        handle_full_map_key_with_bindings(
            &mut self.full_map_open,
            self.pause_menu_open,
            &self.options.key_bindings,
            code,
            state,
            repeat,
            is_synthetic,
        )
    }

    fn handle_cutscene_skip_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        let can_skip = code == KeyCode::Escape
            && state == ElementState::Pressed
            && !repeat
            && !is_synthetic
            && !self.pause_menu_open
            && !self.options_state.open
            && !self.full_map_open
            && self
                .session
                .gameplay_tick_state()
                .cutscene_host
                .is_playing();
        if !can_skip {
            return false;
        }
        self.session.skip_active_cutscene();
        self.audio.bridge.discard_stopped_speech();
        true
    }

    fn handle_slot_picker_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        let Some(mode) = self.save_slot_picker else {
            return false;
        };
        if state == ElementState::Released {
            let _ = self.input.on_key(code, state, repeat, is_synthetic);
            return true;
        }
        if is_synthetic {
            return true;
        }
        let total_items = self.save_slot_entries.len() + 1;
        match code {
            KeyCode::Escape if !repeat => {
                self.save_slot_picker = None;
            }
            KeyCode::ArrowUp | KeyCode::KeyW => {
                self.save_slot_picker_selected =
                    (self.save_slot_picker_selected + total_items - 1) % total_items;
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                self.save_slot_picker_selected = (self.save_slot_picker_selected + 1) % total_items;
            }
            KeyCode::Delete | KeyCode::Backspace if !repeat => {
                if let Some(meta) = self.save_slot_entries.get(self.save_slot_picker_selected) {
                    self.delete_save_slot(mode, meta.slot_index);
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if !repeat => {
                self.confirm_slot_picker_selection(mode);
            }
            _ => {}
        }
        true
    }

    fn confirm_slot_picker_selection(&mut self, mode: SaveSlotPickerMode) {
        let Some(meta) = self.save_slot_entries.get(self.save_slot_picker_selected) else {
            self.save_slot_picker = None;
            return;
        };
        let slot_index = meta.slot_index;
        let close_pause = match mode {
            SaveSlotPickerMode::Save => {
                self.save_active_session_to_slot(slot_index);
                true
            }
            SaveSlotPickerMode::Load => self.load_active_session_from_slot(slot_index),
        };
        if close_pause {
            self.save_slot_picker = None;
            self.pause_menu_open = false;
            self.reset_redraw_clock();
        }
    }

    fn handle_pause_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        let was_paused = self.pause_menu_open;
        let mut pause_command = PauseMenuCommand::None;
        let consumed = handle_pause_menu_key(
            &mut self.pause_menu_open,
            &mut self.pause_selected,
            &mut self.pending_pause_action,
            &mut pause_command,
            &mut self.input,
            code,
            state,
            repeat,
            is_synthetic,
        );
        if !consumed {
            return false;
        }
        match pause_command {
            PauseMenuCommand::None => {}
            PauseMenuCommand::OpenSavePicker => {
                self.save_slot_picker = Some(SaveSlotPickerMode::Save);
                self.save_slot_picker_selected = 0;
                self.refresh_save_slot_entries(SaveSlotPickerMode::Save);
            }
            PauseMenuCommand::OpenLoadPicker => {
                self.save_slot_picker = Some(SaveSlotPickerMode::Load);
                self.save_slot_picker_selected = 0;
                self.refresh_save_slot_entries(SaveSlotPickerMode::Load);
                if let Some(first_occupied) = self
                    .save_slot_entries
                    .iter()
                    .position(|entry| entry.occupied)
                {
                    self.save_slot_picker_selected = first_occupied;
                }
            }
            PauseMenuCommand::OpenOptions => {
                self.save_slot_picker = None;
                self.options_state.open_root();
                self.input.on_focus_lost();
            }
        }
        if was_paused && !self.pause_menu_open && !self.options_state.open {
            self.save_slot_picker = None;
            self.reset_redraw_clock();
        }
        true
    }

    fn handle_championship_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> bool {
        let open = self.session.gameplay_tick_state().championship_modal_open();
        if !open || self.pause_menu_open || self.options_state.open {
            return false;
        }
        if state != ElementState::Pressed || repeat || is_synthetic {
            return true;
        }
        let action = match code {
            KeyCode::ArrowLeft | KeyCode::KeyA => self.session.championship_cycle_car(-1),
            KeyCode::ArrowRight | KeyCode::KeyD => self.session.championship_cycle_car(1),
            KeyCode::ArrowUp | KeyCode::KeyW => {
                self.session.championship_cycle_difficulty(-1);
                Ok(())
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                self.session.championship_cycle_difficulty(1);
                Ok(())
            }
            KeyCode::Enter | KeyCode::NumpadEnter => self.session.championship_confirm_or_advance(),
            KeyCode::F12 => {
                let _ = self.input.on_key(code, state, repeat, is_synthetic);
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(error) = action {
            eprintln!("race setup failed: {error}");
            self.pending_pause_action = Some(PauseMenuAction::ReturnToMainMenu);
        }
        true
    }

    fn handle_gameplay_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) {
        // A story retry replaces the session even when the map is open.
        // Never leak that R into the per-tick restart for standalone races.
        let retry_key = code == KeyCode::KeyR
            || matches_key_binding(&self.options.key_bindings, BindableAction::Reload, code);
        if retry_key
            && state == ElementState::Pressed
            && !repeat
            && !is_synthetic
            && !self.pause_menu_open
            && !self.options_state.open
            && self.session.requires_scene_retry()
        {
            self.full_map_open = false;
            self.pending_pause_action = Some(PauseMenuAction::RestartMission);
            return;
        }
        if handle_next_chapter_enter_key(
            self.session.manual_campaign_transition_target(),
            self.options_state.open,
            self.full_map_open,
            self.pause_menu_open,
            &mut self.pending_pause_action,
            code,
            state,
            repeat,
            is_synthetic,
        ) {
            return;
        }
        let _ = self.input.on_key_with_bindings(
            code,
            state,
            repeat,
            is_synthetic,
            &self.options.key_bindings,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_o_routes_to_gameplay_when_bound_to_interact_and_opens_options_under_defaults() {
        let mut options_state = shared_bridge::OptionsModalState::default();
        let mut options = GameOptions::default();
        let mut input = InteractiveInputTracker::default();

        // Under default bindings, KeyO opens the Options menu.
        let default_res = handle_options_menu_key(
            &mut options_state,
            &mut options,
            &mut input,
            KeyCode::KeyO,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(default_res.consumed);
        assert!(options_state.open);

        options_state.close();

        // When Interact is bound to KeyO, pressing KeyO in live gameplay must NOT open Options.
        assert!(options
            .key_bindings
            .rebind(BindableAction::Interact, "KeyO"));
        let rebound_res = handle_options_menu_key(
            &mut options_state,
            &mut options,
            &mut input,
            KeyCode::KeyO,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(!rebound_res.consumed);
        assert!(!options_state.open);

        // Forwarding the unconsumed KeyO to gameplay input triggers Interact.
        let _ = input.on_key_with_bindings(
            KeyCode::KeyO,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        );
        let tick_input = input.take_tick_input_with_options(&options);
        assert!(tick_input.enter_exit_car_pressed);
    }

    #[test]
    fn key_m_and_tab_skip_full_map_shortcut_when_bound_to_gameplay_action() {
        let mut full_map_open = false;
        let mut bindings = KeyBindings::default();

        // Default bindings allow both KeyM and Tab to toggle the map.
        assert!(handle_full_map_key_with_bindings(
            &mut full_map_open,
            false,
            &bindings,
            KeyCode::KeyM,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(full_map_open);
        assert!(handle_full_map_key_with_bindings(
            &mut full_map_open,
            false,
            &bindings,
            KeyCode::Tab,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(!full_map_open);

        // Rebinding Interact to KeyM stops KeyM from hijacking gameplay while Tab still opens map.
        assert!(bindings.rebind(BindableAction::Interact, "KeyM"));
        assert!(!handle_full_map_key_with_bindings(
            &mut full_map_open,
            false,
            &bindings,
            KeyCode::KeyM,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(!full_map_open);
        assert!(handle_full_map_key_with_bindings(
            &mut full_map_open,
            false,
            &bindings,
            KeyCode::Tab,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(full_map_open);
        full_map_open = false;

        // Rebinding Reload to Tab stops Tab from opening the map as well.
        assert!(bindings.rebind(BindableAction::Reload, "Tab"));
        assert!(!handle_full_map_key_with_bindings(
            &mut full_map_open,
            false,
            &bindings,
            KeyCode::Tab,
            ElementState::Pressed,
            false,
            false,
        ));
        assert!(!full_map_open);
    }
}
