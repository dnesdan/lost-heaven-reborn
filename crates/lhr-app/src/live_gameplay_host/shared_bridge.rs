//! Shared UI overlays, window display synchronization, and live gameplay
//! `WindowEvent`/`DeviceEvent` forwarding used by both `MainShellApp` and
//! `InteractiveGameplayApp`.
#![forbid(unsafe_code)]

use super::{key_code_to_token, LiveGameplaySessionController, PauseMenuAction};
use crate::loading_surface::LoadingSwapchain;
use lhr_engine::{
    game_options::{
        display_key_token, BindableAction, DisplayMode, GameOptions,
        OPTIONS_MENU_EXTENDED_ITEM_COUNT, OPTIONS_ROW_BACK, OPTIONS_ROW_CONTROLS_SUBMENU,
    },
    menu_gpu_widgets::{
        build_controls_gpu_batch, build_options_gpu_batch, MenuConflictPromptView,
        MenuControlsView, MenuLoadGameSlotView, MenuOptionsView, MenuRebindPromptView,
        RetailMenuCatalog,
    },
    save_profile::SaveSlotMetadata,
    session_hud_overlay::PauseMenuOverlay,
};
use lhr_render::{HudSpriteBatch, HudSpriteRun};
use std::sync::Arc;
use winit::{
    dpi::PhysicalSize,
    event::{DeviceEvent, ElementState, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
    window::Window,
};

/// Controls sub-screen row index for `"Obnovit výchozí klávesy"`.
pub const CONTROLS_ROW_RESET_DEFAULTS: usize = BindableAction::ALL.len();
/// Controls sub-screen row index for `"Zpět"`.
pub const CONTROLS_ROW_BACK: usize = BindableAction::ALL.len() + 1;
/// Total selectable row count on the Controls sub-screen (`19` actions + Reset + Back = `21`).
pub const CONTROLS_ROW_COUNT: usize = BindableAction::ALL.len() + 2;

/// Pending key/mouse binding conflict awaiting swap confirmation (`Ano` / `Ne`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingRebindConflict {
    pub action: BindableAction,
    pub new_token: String,
    pub conflicting_action: BindableAction,
    pub conflicting_actions: Vec<BindableAction>,
    pub confirm_yes: bool,
}

impl PendingRebindConflict {
    /// Localized Czech summary listing every conflicting action (joined with `" + "`).
    #[must_use]
    pub fn conflicting_actions_label(&self) -> String {
        if self.conflicting_actions.is_empty() {
            self.conflicting_action.czech_label().to_string()
        } else {
            self.conflicting_actions
                .iter()
                .map(|action| action.czech_label())
                .collect::<Vec<_>>()
                .join(" + ")
        }
    }
}

/// Shared modal state for the Czech `"NASTAVENÍ"` options screen and its
/// interactive `"NASTAVENÍ KLÁVES"` rebinding sub-screen across `MainShellApp`
/// and `LiveGameplaySessionController`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionsModalState {
    pub open: bool,
    pub selected_index: usize,
    pub controls_open: bool,
    pub controls_selected_index: usize,
    pub awaiting_rebind: Option<BindableAction>,
    pub pending_conflict: Option<PendingRebindConflict>,
    pub status_message: Option<String>,
}

impl OptionsModalState {
    /// Returns `true` while waiting for the player to press a new key or mouse button.
    #[must_use]
    pub const fn is_capturing(&self) -> bool {
        self.awaiting_rebind.is_some()
    }

    /// Open the root Options screen cleanly at row 0.
    pub fn open_root(&mut self) {
        self.open = true;
        self.selected_index = 0;
        self.controls_open = false;
        self.controls_selected_index = 0;
        self.awaiting_rebind = None;
        self.pending_conflict = None;
        self.status_message = None;
    }

    /// Close Options and reset all nested Controls / Rebind / Conflict sub-states.
    pub fn close(&mut self) {
        self.open = false;
        self.controls_open = false;
        self.awaiting_rebind = None;
        self.pending_conflict = None;
        self.status_message = None;
    }
}

/// Map a `winit::event::MouseButton` onto its deterministic `KeyBindings` token string.
#[must_use]
pub fn mouse_button_to_token(button: MouseButton) -> Option<&'static str> {
    match button {
        MouseButton::Left => Some("MouseLeft"),
        MouseButton::Right => Some("MouseRight"),
        MouseButton::Middle => Some("MouseMiddle"),
        MouseButton::Back => Some("MouseBack"),
        MouseButton::Forward => Some("MouseForward"),
        MouseButton::Other(_) => None,
    }
}

/// Returns `true` for reserved host UI keys that cannot be bound to gameplay actions.
#[must_use]
pub const fn is_reserved_rebind_key(code: KeyCode) -> bool {
    matches!(code, KeyCode::F12 | KeyCode::Pause | KeyCode::PrintScreen)
}

fn reserved_key_label(code: KeyCode) -> &'static str {
    match code {
        KeyCode::F12 => "F12",
        KeyCode::Pause => "Pause",
        KeyCode::PrintScreen => "PrintScreen",
        _ => "vyhrazená klávesa",
    }
}

/// Build the unified Czech `"NASTAVENÍ"` / `"NASTAVENÍ KLÁVES"` software
/// fallback overlay shown when GPU widget compositing is inactive.
#[must_use]
pub fn build_options_menu_overlay(
    options: &GameOptions,
    state: &OptionsModalState,
) -> PauseMenuOverlay {
    if let Some(conflict) = &state.pending_conflict {
        let key_display = display_key_token(&conflict.new_token);
        let conflicts_label = conflict.conflicting_actions_label();
        return PauseMenuOverlay {
            title: "KONFLIKT KLÁVESY".to_string(),
            items: vec![
                format!("Klávesa [{key_display}] je přiřazena: {conflicts_label}"),
                format!("Ano — prohodit s '{}'", conflict.action.czech_label()),
                "Ne — zrušit".to_string(),
            ],
            selected_index: if conflict.confirm_yes { 1 } else { 2 },
            footer_hint: "Šipky: Ano / Ne  |  Enter / Y: Potvrdit  |  Esc / N: Zrušit".to_string(),
        };
    }
    if let Some(action) = state.awaiting_rebind {
        let current = display_key_token(options.key_bindings.key_for(action));
        let footer_hint = match &state.status_message {
            Some(msg) => format!("{msg}  |  [Esc] Zrušit"),
            None => "[Esc] Zrušit přiřazení".to_string(),
        };
        return PauseMenuOverlay {
            title: "PŘIŘAZENÍ KLÁVESY".to_string(),
            items: vec![
                format!("Akce: {}", action.czech_label()),
                format!("Aktuální: {current}"),
                "Stiskněte novou klávesu nebo tlačítko myši...".to_string(),
            ],
            selected_index: 2,
            footer_hint,
        };
    }
    if state.controls_open {
        let mut items: Vec<String> = BindableAction::ALL
            .iter()
            .map(|&action| {
                format!(
                    "{}: {}",
                    action.czech_label(),
                    display_key_token(options.key_bindings.key_for(action))
                )
            })
            .collect();
        items.push("Obnovit výchozí klávesy".to_string());
        items.push("Zpět".to_string());
        let base_hint = "Šipky: Výběr  |  Enter: Změnit klávesu  |  R: Výchozí  |  Esc: Zpět";
        let footer_hint = match &state.status_message {
            Some(msg) => format!("{msg}  |  {base_hint}"),
            None => base_hint.to_string(),
        };
        return PauseMenuOverlay {
            title: format!("NASTAVENÍ KLÁVES — {}", options.key_bindings.preset_label()),
            selected_index: state
                .controls_selected_index
                .min(items.len().saturating_sub(1)),
            items,
            footer_hint,
        };
    }
    let items = options.menu_items_extended();
    let base_hint = "Šipky / WASD: Výběr / Změnit  |  Enter: Potvrdit  |  Esc: Zpět";
    let footer_hint = match &state.status_message {
        Some(msg) => format!("{msg}  |  {base_hint}"),
        None => base_hint.to_string(),
    };
    PauseMenuOverlay {
        title: "NASTAVENÍ".to_string(),
        selected_index: state.selected_index.min(items.len().saturating_sub(1)),
        items,
        footer_hint,
    }
}

/// Convert [`OptionsModalState`] + [`GameOptions`] into a GPU [`MenuControlsView`].
#[must_use]
pub fn build_menu_controls_view(
    options: &GameOptions,
    state: &OptionsModalState,
) -> MenuControlsView {
    let action_count = BindableAction::ALL.len();
    let row_index = state
        .controls_selected_index
        .min(action_count.saturating_sub(1));
    let mut view = MenuControlsView::from_key_bindings(&options.key_bindings, row_index);
    view.selected_footer_button = if state.controls_selected_index == CONTROLS_ROW_RESET_DEFAULTS {
        Some(0)
    } else if state.controls_selected_index >= CONTROLS_ROW_BACK {
        Some(1)
    } else {
        None
    };
    if let Some(msg) = &state.status_message {
        if !msg.trim().is_empty() {
            view.footer_hint = format!("{msg}  |  {}", view.footer_hint);
        }
    }
    view
}

/// Convert [`OptionsModalState`] + [`GameOptions`] into an optional GPU
/// [`MenuRebindPromptView`] (`waitforvid.mnu`).
#[must_use]
pub fn build_menu_rebind_prompt_view(
    options: &GameOptions,
    state: &OptionsModalState,
) -> Option<MenuRebindPromptView> {
    let action = state.awaiting_rebind?;
    let mut view = MenuRebindPromptView::for_action(action, options.key_bindings.key_for(action));
    if let Some(msg) = &state.status_message {
        if !msg.trim().is_empty() {
            view.cancel_hint = format!("{msg}  |  [Esc] Zrušit");
        }
    }
    Some(view)
}

/// Convert [`OptionsModalState`] into an optional GPU
/// [`MenuConflictPromptView`] (`setcontroltovid.mnu`).
#[must_use]
pub fn build_menu_conflict_prompt_view(
    state: &OptionsModalState,
) -> Option<MenuConflictPromptView> {
    let conflict = state.pending_conflict.as_ref()?;
    let mut view = MenuConflictPromptView::for_conflict(
        conflict.action,
        conflict.conflicting_action,
        &conflict.new_token,
        conflict.confirm_yes,
    );
    if conflict.conflicting_actions.len() > 1 {
        view.conflicting_action_label = conflict.conflicting_actions_label();
    }
    Some(view)
}

/// Convert [`OptionsModalState`] + [`GameOptions`] into a unified GPU
/// [`MenuOptionsView`] including optional nested Controls, Rebind, and Conflict modals.
#[must_use]
pub fn build_menu_options_view(
    options: &GameOptions,
    state: &OptionsModalState,
) -> MenuOptionsView {
    let mut view = MenuOptionsView::from_game_options(options, state.selected_index, true);
    if let Some(msg) = &state.status_message {
        if !msg.trim().is_empty() {
            view.footer_hint = format!("{msg}  |  {}", view.footer_hint);
        }
    }
    if state.controls_open {
        view.controls_submenu = Some(build_menu_controls_view(options, state));
    }
    view.rebind_prompt = build_menu_rebind_prompt_view(options, state);
    view.conflict_prompt = build_menu_conflict_prompt_view(state);
    view
}

/// Build the authentic retail `.mnu` GPU [`HudSpriteBatch`] for the active
/// Options or Controls/Rebind/Conflict state.
#[must_use]
pub fn build_options_or_controls_gpu_batch(
    catalog: &RetailMenuCatalog,
    options: &GameOptions,
    state: &OptionsModalState,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    if state.controls_open {
        let controls = build_menu_controls_view(options, state);
        let rebind = build_menu_rebind_prompt_view(options, state);
        let conflict = build_menu_conflict_prompt_view(state);
        build_controls_gpu_batch(
            catalog,
            &controls,
            rebind.as_ref(),
            conflict.as_ref(),
            viewport,
        )
    } else {
        let view = build_menu_options_view(options, state);
        build_options_gpu_batch(catalog, &view, viewport)
    }
}

/// Convert a [`SaveSlotMetadata`] record into a GPU [`MenuLoadGameSlotView`].
#[must_use]
pub fn save_slot_metadata_to_gpu_view(meta: &SaveSlotMetadata) -> MenuLoadGameSlotView {
    let health_pct = if meta.occupied && meta.health.is_finite() {
        Some(meta.health.round().clamp(0.0, 100.0) as u32)
    } else {
        None
    };
    let cash_usd = meta.occupied.then_some(meta.cash_usd);
    let timestamp_label = if meta.occupied && meta.modified_unix_secs > 0 {
        format!("Pozice #{}", meta.slot_index)
    } else {
        String::new()
    };
    let play_time_label = if meta.occupied {
        if meta.is_autosave {
            "Automatická pozice".to_string()
        } else {
            format!("Ruční slot {}", meta.slot_index)
        }
    } else {
        String::new()
    };
    MenuLoadGameSlotView {
        label: meta.display_label.clone(),
        mission_name: meta.mission_name.clone(),
        occupied: meta.occupied,
        health_pct,
        cash_usd,
        timestamp_label,
        play_time_label,
    }
}

/// Append all vertices, shifted indices, and sprite runs from `src` onto `dst`,
/// coalescing the boundary run when `(texture, filter)` matches.
pub fn append_hud_sprite_batch(dst: &mut HudSpriteBatch, src: HudSpriteBatch) {
    if src.indices.is_empty() || src.runs.is_empty() {
        return;
    }
    let Ok(vertex_base) = u32::try_from(dst.vertices.len()) else {
        return;
    };
    let Ok(index_base) = u32::try_from(dst.indices.len()) else {
        return;
    };
    let Ok(src_verts) = u32::try_from(src.vertices.len()) else {
        return;
    };
    let Ok(src_indices) = u32::try_from(src.indices.len()) else {
        return;
    };
    if vertex_base.checked_add(src_verts).is_none() || index_base.checked_add(src_indices).is_none()
    {
        return;
    }
    dst.vertices.extend(src.vertices);
    dst.indices
        .extend(src.indices.into_iter().map(|i| i + vertex_base));
    for run in src.runs {
        if run.index_range.is_empty() {
            continue;
        }
        let shifted = (run.index_range.start + index_base)..(run.index_range.end + index_base);
        let can_coalesce = dst.runs.last().is_some_and(|last| {
            last.index_range.end == shifted.start
                && last.filter == run.filter
                && match (&last.texture, &run.texture) {
                    (None, None) => true,
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    _ => false,
                }
        });
        if can_coalesce {
            if let Some(last) = dst.runs.last_mut() {
                last.index_range.end = shifted.end;
            }
        } else {
            dst.runs.push(HudSpriteRun {
                texture: run.texture,
                filter: run.filter,
                index_range: shifted,
            });
        }
    }
}

/// Outcome of feeding a key press or mouse click into the Options modal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptionsMenuKeyOutcome {
    /// Input was not handled by the options modal.
    Ignored,
    /// Options/Controls overlay opened, closed, navigated, or modified a setting.
    RefreshOverlay { save: bool },
}

fn apply_rebind_token(
    state: &mut OptionsModalState,
    options: &mut GameOptions,
    action: BindableAction,
    token: &str,
) -> OptionsMenuKeyOutcome {
    let conflicts = options.key_bindings.find_all_conflicts(action, token);
    if let Some(&first_conflict) = conflicts.first() {
        state.awaiting_rebind = None;
        state.pending_conflict = Some(PendingRebindConflict {
            action,
            new_token: token.to_string(),
            conflicting_action: first_conflict,
            conflicting_actions: conflicts,
            confirm_yes: true,
        });
        state.status_message = None;
        return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
    }
    state.awaiting_rebind = None;
    if options.key_bindings.rebind(action, token) {
        state.status_message = Some(format!(
            "{}: {}",
            action.czech_label(),
            display_key_token(token)
        ));
        OptionsMenuKeyOutcome::RefreshOverlay { save: true }
    } else {
        state.status_message = Some("Neplatná klávesa nebo tlačítko myši".to_string());
        OptionsMenuKeyOutcome::RefreshOverlay { save: false }
    }
}

fn confirm_pending_rebind_conflict(
    state: &mut OptionsModalState,
    options: &mut GameOptions,
    conflict: PendingRebindConflict,
) -> OptionsMenuKeyOutcome {
    let swapped = options
        .key_bindings
        .rebind_with_swap_all(conflict.action, &conflict.new_token);
    let swapped_label = if swapped.is_empty() {
        conflict.conflicting_actions_label()
    } else {
        swapped
            .iter()
            .map(|action| action.czech_label())
            .collect::<Vec<_>>()
            .join(" + ")
    };
    state.status_message = Some(format!(
        "{}: {} (prohozeno s '{}')",
        conflict.action.czech_label(),
        display_key_token(&conflict.new_token),
        swapped_label
    ));
    OptionsMenuKeyOutcome::RefreshOverlay { save: true }
}

fn handle_options_modal_key_inner(
    state: &mut OptionsModalState,
    options: &mut GameOptions,
    code: KeyCode,
    repeat: bool,
    allow_digit6_close: bool,
) -> OptionsMenuKeyOutcome {
    if !state.open {
        return OptionsMenuKeyOutcome::Ignored;
    }

    // 1. Conflict confirmation dialog (`setcontroltovid.mnu`).
    if state.pending_conflict.is_some() {
        if repeat {
            return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
        }
        match code {
            KeyCode::ArrowLeft
            | KeyCode::ArrowRight
            | KeyCode::ArrowUp
            | KeyCode::ArrowDown
            | KeyCode::KeyA
            | KeyCode::KeyD
            | KeyCode::KeyW
            | KeyCode::KeyS => {
                if let Some(conflict) = state.pending_conflict.as_mut() {
                    conflict.confirm_yes = !conflict.confirm_yes;
                }
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            }
            KeyCode::KeyY => {
                if let Some(conflict) = state.pending_conflict.take() {
                    return confirm_pending_rebind_conflict(state, options, conflict);
                }
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(conflict) = state.pending_conflict.take() {
                    if conflict.confirm_yes {
                        return confirm_pending_rebind_conflict(state, options, conflict);
                    }
                    state.status_message = Some("Změna klávesy zrušena".to_string());
                }
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            }
            KeyCode::Escape | KeyCode::KeyN => {
                state.pending_conflict = None;
                state.status_message = Some("Změna klávesy zrušena".to_string());
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            }
            _ => return OptionsMenuKeyOutcome::RefreshOverlay { save: false },
        }
    }

    // 2. Awaiting key / mouse button capture (`waitforvid.mnu`).
    if let Some(action) = state.awaiting_rebind {
        if repeat {
            return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
        }
        if code == KeyCode::Escape {
            state.awaiting_rebind = None;
            state.status_message = Some("Změna klávesy zrušena".to_string());
            return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
        }
        if is_reserved_rebind_key(code) {
            state.status_message = Some(format!(
                "Klávesa {} je vyhrazena systémem — zvolte jinou",
                reserved_key_label(code)
            ));
            return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
        }
        let Some(token) = key_code_to_token(code) else {
            state.status_message = Some("Nepodporovaná klávesa — zvolte jinou".to_string());
            return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
        };
        return apply_rebind_token(state, options, action, token);
    }

    // 3. Controls sub-screen (`optionsc1.mnu`, 21 rows: 0..19 actions, 19 Reset, 20 Back).
    if state.controls_open {
        match code {
            KeyCode::ArrowUp | KeyCode::KeyW => {
                state.controls_selected_index =
                    (state.controls_selected_index + CONTROLS_ROW_COUNT - 1) % CONTROLS_ROW_COUNT;
                state.status_message = None;
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                state.controls_selected_index =
                    (state.controls_selected_index + 1) % CONTROLS_ROW_COUNT;
                state.status_message = None;
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            }
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                if let Some(&action) = BindableAction::ALL.get(state.controls_selected_index) {
                    state.awaiting_rebind = Some(action);
                    state.status_message = None;
                    return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
                }
                if state.controls_selected_index == CONTROLS_ROW_RESET_DEFAULTS {
                    options.key_bindings.reset_defaults();
                    state.status_message = Some("Výchozí klávesy obnoveny".to_string());
                    return OptionsMenuKeyOutcome::RefreshOverlay { save: true };
                }
                state.controls_open = false;
                state.status_message = None;
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            }
            KeyCode::KeyR if !repeat => {
                options.key_bindings.reset_defaults();
                state.status_message = Some("Výchozí klávesy obnoveny".to_string());
                return OptionsMenuKeyOutcome::RefreshOverlay { save: true };
            }
            KeyCode::Escape if !repeat => {
                state.controls_open = false;
                state.status_message = None;
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            }
            _ => return OptionsMenuKeyOutcome::RefreshOverlay { save: false },
        }
    }

    // 4. Root Options screen (19 rows via `options.menu_items_extended()`).
    let item_count = OPTIONS_MENU_EXTENDED_ITEM_COUNT;
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            state.selected_index = (state.selected_index + item_count - 1) % item_count;
            state.status_message = None;
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            state.selected_index = (state.selected_index + 1) % item_count;
            state.status_message = None;
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        }
        KeyCode::ArrowLeft | KeyCode::KeyA => {
            if state.selected_index < OPTIONS_ROW_CONTROLS_SUBMENU {
                let _ = options.adjust_item(state.selected_index, -1);
                OptionsMenuKeyOutcome::RefreshOverlay { save: true }
            } else {
                OptionsMenuKeyOutcome::RefreshOverlay { save: false }
            }
        }
        KeyCode::ArrowRight | KeyCode::KeyD => {
            if state.selected_index < OPTIONS_ROW_CONTROLS_SUBMENU {
                let _ = options.adjust_item(state.selected_index, 1);
                OptionsMenuKeyOutcome::RefreshOverlay { save: true }
            } else {
                OptionsMenuKeyOutcome::RefreshOverlay { save: false }
            }
        }
        KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
            if state.selected_index == OPTIONS_ROW_CONTROLS_SUBMENU {
                state.controls_open = true;
                state.controls_selected_index = 0;
                state.awaiting_rebind = None;
                state.pending_conflict = None;
                state.status_message = None;
                OptionsMenuKeyOutcome::RefreshOverlay { save: false }
            } else if state.selected_index == OPTIONS_ROW_BACK {
                state.close();
                OptionsMenuKeyOutcome::RefreshOverlay { save: true }
            } else {
                let _ = options.adjust_item(state.selected_index, 0);
                OptionsMenuKeyOutcome::RefreshOverlay { save: true }
            }
        }
        KeyCode::Escape | KeyCode::KeyO if !repeat => {
            state.close();
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        KeyCode::Digit6 if allow_digit6_close && !repeat => {
            state.close();
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        _ => OptionsMenuKeyOutcome::RefreshOverlay { save: false },
    }
}

/// Shared key navigation, option adjustment, Controls sub-screen, and
/// interactive key/conflict capture when the Options modal is already open.
pub fn handle_options_modal_key(
    state: &mut OptionsModalState,
    options: &mut GameOptions,
    code: KeyCode,
    repeat: bool,
) -> OptionsMenuKeyOutcome {
    handle_options_modal_key_inner(state, options, code, repeat, false)
}

/// Handle a pressed mouse button while the Options modal is open.
/// Captures mouse bindings (`MouseLeft`, `MouseRight`, `MouseMiddle`,
/// `MouseBack`, `MouseForward`) during rebind and prevents clicks from leaking
/// to the underlying menu or gameplay.
pub fn handle_options_modal_mouse(
    state: &mut OptionsModalState,
    options: &mut GameOptions,
    button: MouseButton,
) -> OptionsMenuKeyOutcome {
    if !state.open {
        return OptionsMenuKeyOutcome::Ignored;
    }
    if let Some(action) = state.awaiting_rebind {
        if let Some(token) = mouse_button_to_token(button) {
            return apply_rebind_token(state, options, action, token);
        }
        state.status_message = Some("Nepodporované tlačítko myši — zvolte jiné".to_string());
        return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
    }
    OptionsMenuKeyOutcome::RefreshOverlay { save: false }
}

/// Handle a key press for the Main Menu Options modal (`O` / `6` / Nastavení).
pub fn handle_options_menu_key(
    state: &mut OptionsModalState,
    options: &mut GameOptions,
    code: KeyCode,
    repeat: bool,
) -> OptionsMenuKeyOutcome {
    if !state.open {
        if !repeat && matches!(code, KeyCode::KeyO | KeyCode::Digit6) {
            state.open_root();
            return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
        }
        return OptionsMenuKeyOutcome::Ignored;
    }
    handle_options_modal_key_inner(state, options, code, repeat, true)
}

/// Shared display-mode / resolution / VSync synchronization helper used across
/// `MainShellApp` and `InteractiveGameplayApp`.
pub struct WindowDisplaySync;

impl WindowDisplaySync {
    /// Map the persisted `vsync` preference onto a safe `wgpu::PresentMode`.
    #[must_use]
    pub fn present_mode_for_vsync(vsync: bool) -> wgpu::PresentMode {
        if vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        }
    }

    /// Apply `DisplayMode` and `ResolutionPreset` from `options` to an active `Window`.
    pub fn apply_window_display_options(window: &Window, options: &GameOptions) {
        match options.display_mode {
            DisplayMode::Windowed => {
                window.set_fullscreen(None);
                let [w, h] = options.resolution_preset.dimensions();
                let _ = window.request_inner_size(PhysicalSize::new(w, h));
            }
            DisplayMode::Borderless => {
                window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            }
            DisplayMode::Fullscreen => {
                let [target_w, target_h] = options.resolution_preset.dimensions();
                let monitor = window.current_monitor();
                let matching_mode = monitor.as_ref().and_then(|m| {
                    m.video_modes()
                        .filter(|mode| {
                            let size = mode.size();
                            size.width == target_w && size.height == target_h
                        })
                        .max_by_key(|mode| (mode.bit_depth(), mode.refresh_rate_millihertz()))
                });
                let fullscreen = match matching_mode {
                    Some(mode) => winit::window::Fullscreen::Exclusive(mode),
                    None => winit::window::Fullscreen::Borderless(monitor),
                };
                window.set_fullscreen(Some(fullscreen));
            }
        }
    }

    /// Re-apply controller display options to `window`, `swapchain`, and the
    /// host's cached `SurfaceConfiguration` (keeping `present_mode` in sync).
    pub fn sync_display_options(
        controller: &mut LiveGameplaySessionController,
        window: &Window,
        swapchain: &LoadingSwapchain<'static>,
        surface_config: Option<&mut wgpu::SurfaceConfiguration>,
    ) -> Result<(), String> {
        controller.sync_display_options(window, swapchain)?;
        if let Some(surface) = surface_config {
            surface.present_mode = Self::present_mode_for_vsync(controller.options().vsync);
        }
        Ok(())
    }
}

/// Map the persisted `vsync` preference onto a safe `wgpu::PresentMode`.
#[must_use]
pub(crate) fn present_mode_for_vsync(vsync: bool) -> wgpu::PresentMode {
    WindowDisplaySync::present_mode_for_vsync(vsync)
}

/// Apply `DisplayMode` and `ResolutionPreset` from `options` to an active `Window`.
pub(crate) fn apply_window_display_options(window: &Window, options: &GameOptions) {
    WindowDisplaySync::apply_window_display_options(window, options);
}

/// Result of forwarding a single `WindowEvent` to an active
/// [`LiveGameplaySessionController`] through [`LiveControllerEventBridge`].
#[derive(Debug)]
pub enum BridgedWindowEventOutcome {
    /// Event was handled and requires no host lifecycle transition.
    Handled,
    /// Event was not a live-gameplay input/lifecycle event.
    Unhandled,
    /// Host window close was requested.
    CloseRequested,
    /// A key event produced a pending [`PauseMenuAction`].
    PauseAction(PauseMenuAction),
    /// A rendered frame queued a mission transition to the named scene.
    MissionChange(String),
    /// A rendered frame reached campaign completion.
    CampaignFinished,
}

/// Unified window focus, raw-mouse guard, and `WindowEvent`/`DeviceEvent`
/// forwarder shared by `MainShellApp` and `InteractiveGameplayApp`.
///
/// Guarantees that `CursorMoved` is suppressed once relative raw mouse motion
/// (`DeviceEvent::MouseMotion`) has been observed, preventing double-counted
/// mouse-look deltas in both host runners.
#[derive(Clone, Copy, Debug)]
pub struct LiveControllerEventBridge {
    window_focused: bool,
    raw_mouse_motion_seen: bool,
}

impl Default for LiveControllerEventBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveControllerEventBridge {
    #[must_use]
    pub fn new() -> Self {
        Self {
            window_focused: true,
            raw_mouse_motion_seen: false,
        }
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.window_focused = focused;
    }

    #[must_use]
    pub fn should_forward_cursor_moved(&self) -> bool {
        self.window_focused && !self.raw_mouse_motion_seen
    }

    /// Record relative raw mouse motion and forward it to the active controller
    /// when the host window is focused.
    pub fn forward_device_event(
        &mut self,
        controller: Option<&mut LiveGameplaySessionController>,
        event: DeviceEvent,
    ) {
        if !self.window_focused {
            return;
        }
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            self.raw_mouse_motion_seen = true;
            if let Some(controller) = controller {
                controller.handle_raw_mouse_motion(dx, dy);
            }
        }
    }

    /// Forward one physical keyboard event, synchronize any changed display
    /// options, and return any emitted [`PauseMenuAction`].
    #[allow(clippy::too_many_arguments)]
    pub fn forward_key_event(
        &mut self,
        controller: &mut LiveGameplaySessionController,
        window: Option<&Window>,
        swapchain: Option<&LoadingSwapchain<'static>>,
        surface_config: Option<&mut wgpu::SurfaceConfiguration>,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> Result<Option<PauseMenuAction>, String> {
        let _ = controller.handle_key(code, state, repeat, is_synthetic);
        if let (Some(window), Some(swapchain)) = (window, swapchain) {
            WindowDisplaySync::sync_display_options(controller, window, swapchain, surface_config)?;
        }
        Ok(controller.take_pause_action())
    }

    /// Forward one `WindowEvent` to an active [`LiveGameplaySessionController`],
    /// handling focus, mouse buttons/wheel, raw-guarded cursor motion, keyboard
    /// input + display sync + pause action polling, resize, and frame redraw.
    pub fn forward_window_event(
        &mut self,
        controller: &mut LiveGameplaySessionController,
        window: &Window,
        swapchain: &LoadingSwapchain<'static>,
        surface_config: Option<&mut wgpu::SurfaceConfiguration>,
        event: WindowEvent,
    ) -> Result<BridgedWindowEventOutcome, String> {
        match event {
            WindowEvent::CloseRequested => Ok(BridgedWindowEventOutcome::CloseRequested),
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                if !focused {
                    controller.on_focus_lost();
                }
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                controller.handle_mouse_button(button, state);
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::MouseWheel { delta, .. } => {
                controller.handle_mouse_wheel(delta);
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.should_forward_cursor_moved() {
                    controller.handle_cursor_moved(position.x, position.y);
                }
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return Ok(BridgedWindowEventOutcome::Handled);
                };
                match self.forward_key_event(
                    controller,
                    Some(window),
                    Some(swapchain),
                    surface_config,
                    code,
                    event.state,
                    event.repeat,
                    is_synthetic,
                )? {
                    Some(action) => Ok(BridgedWindowEventOutcome::PauseAction(action)),
                    None => Ok(BridgedWindowEventOutcome::Handled),
                }
            }
            WindowEvent::Resized(size) => {
                controller.on_resized(swapchain, size.width, size.height)?;
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::RedrawRequested => {
                controller.step_and_render(window, swapchain)?;
                if let Some(change) = controller.pending_mission_change() {
                    return Ok(BridgedWindowEventOutcome::MissionChange(
                        change.target().to_owned(),
                    ));
                }
                if controller.campaign_finished() {
                    return Ok(BridgedWindowEventOutcome::CampaignFinished);
                }
                Ok(BridgedWindowEventOutcome::Handled)
            }
            _ => Ok(BridgedWindowEventOutcome::Unhandled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_bridge_guards_cursor_moved_once_raw_mouse_motion_seen() {
        let mut bridge = LiveControllerEventBridge::new();
        assert!(bridge.should_forward_cursor_moved());

        bridge.set_focused(false);
        assert!(!bridge.should_forward_cursor_moved());

        // Raw motion while unfocused must not latch the raw-mouse guard.
        bridge.forward_device_event(None, DeviceEvent::MouseMotion { delta: (5.0, -2.0) });
        bridge.set_focused(true);
        assert!(bridge.should_forward_cursor_moved());

        // Raw motion while focused suppresses subsequent CursorMoved forwarding.
        bridge.forward_device_event(None, DeviceEvent::MouseMotion { delta: (3.0, 1.0) });
        assert!(!bridge.should_forward_cursor_moved());
    }

    #[test]
    fn shared_options_overlay_has_czech_title_and_clamps_index() {
        let options = GameOptions::default();
        let state = OptionsModalState {
            open: true,
            selected_index: 999,
            ..OptionsModalState::default()
        };
        let overlay = build_options_menu_overlay(&options, &state);
        assert_eq!(overlay.title, "NASTAVENÍ");
        assert_eq!(overlay.items.len(), OPTIONS_MENU_EXTENDED_ITEM_COUNT);
        assert_eq!(
            overlay.items[OPTIONS_ROW_CONTROLS_SUBMENU],
            "Nastavení kláves..."
        );
        assert_eq!(overlay.items[OPTIONS_ROW_BACK], "Zpět");
        assert_eq!(overlay.selected_index, overlay.items.len() - 1);
    }

    #[test]
    fn mouse_button_to_token_maps_all_standard_buttons() {
        assert_eq!(mouse_button_to_token(MouseButton::Left), Some("MouseLeft"));
        assert_eq!(
            mouse_button_to_token(MouseButton::Right),
            Some("MouseRight")
        );
        assert_eq!(
            mouse_button_to_token(MouseButton::Middle),
            Some("MouseMiddle")
        );
        assert_eq!(mouse_button_to_token(MouseButton::Back), Some("MouseBack"));
        assert_eq!(
            mouse_button_to_token(MouseButton::Forward),
            Some("MouseForward")
        );
        assert_eq!(mouse_button_to_token(MouseButton::Other(9)), None);
    }

    #[test]
    fn interactive_rebind_state_machine_handles_keys_mouse_conflicts_cancel_and_reset() {
        let mut options = GameOptions::default();
        let mut state = OptionsModalState::default();
        state.open_root();
        assert!(state.open);
        assert!(!state.controls_open);

        // Navigate to row 17 ("Nastavení kláves...") and open Controls sub-screen.
        state.selected_index = OPTIONS_ROW_CONTROLS_SUBMENU;
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(state.controls_open);
        assert_eq!(state.controls_selected_index, 0);

        // Enter on row 0 (MoveForward) enters awaiting_rebind capture mode.
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(state.is_capturing());
        assert_eq!(state.awaiting_rebind, Some(BindableAction::MoveForward));

        // Reserved UI keys are rejected without leaving capture mode.
        for reserved in [KeyCode::F12, KeyCode::Pause, KeyCode::PrintScreen] {
            assert_eq!(
                handle_options_modal_key(&mut state, &mut options, reserved, false),
                OptionsMenuKeyOutcome::RefreshOverlay { save: false }
            );
            assert_eq!(state.awaiting_rebind, Some(BindableAction::MoveForward));
            assert!(state.status_message.is_some());
        }

        // Escape cancels capture WITHOUT closing Controls or Options!
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Escape, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(!state.is_capturing());
        assert!(state.controls_open);
        assert!(state.open);
        assert_eq!(
            state.status_message.as_deref(),
            Some("Změna klávesy zrušena")
        );

        // Rebind MoveForward to KeyQ (unoccupied) -> saves cleanly.
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::KeyQ, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!state.is_capturing());
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MoveForward),
            "KeyQ"
        );

        // Rebind Reload (index 7) to MouseMiddle -> saves cleanly.
        state.controls_selected_index = BindableAction::ALL
            .iter()
            .position(|&a| a == BindableAction::Reload)
            .expect("Reload action index");
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(
            handle_options_modal_mouse(&mut state, &mut options, MouseButton::Middle),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!state.is_capturing());
        assert_eq!(
            options.key_bindings.key_for(BindableAction::Reload),
            "MouseMiddle"
        );

        // Rebind Interact (index 6) to KeyO during capture -> binds KeyO instead of closing!
        state.controls_selected_index = BindableAction::ALL
            .iter()
            .position(|&a| a == BindableAction::Interact)
            .expect("Interact action index");
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::KeyO, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(state.open && state.controls_open && !state.is_capturing());
        assert_eq!(
            options.key_bindings.key_for(BindableAction::Interact),
            "KeyO"
        );

        // Pressing a conflicting key (KeyS = MoveBackward) opens conflict confirmation.
        state.controls_selected_index = 0; // MoveForward (currently KeyQ)
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::KeyS, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        let conflict = state
            .pending_conflict
            .as_ref()
            .expect("conflict dialog must open");
        assert_eq!(conflict.action, BindableAction::MoveForward);
        assert_eq!(conflict.conflicting_action, BindableAction::MoveBackward);
        assert_eq!(conflict.new_token, "KeyS");
        assert!(conflict.confirm_yes);

        // Toggle to Ne and press Enter -> cancels without mutating bindings.
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::ArrowLeft, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(
            !state
                .pending_conflict
                .as_ref()
                .expect("conflict")
                .confirm_yes
        );
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(state.pending_conflict.is_none());
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MoveForward),
            "KeyQ"
        );
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MoveBackward),
            "KeyS"
        );

        // Trigger conflict again and confirm with Ano (Enter) -> swaps KeyS <-> KeyQ cleanly!
        handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false);
        handle_options_modal_key(&mut state, &mut options, KeyCode::KeyS, false);
        assert!(
            state
                .pending_conflict
                .as_ref()
                .expect("conflict")
                .confirm_yes
        );
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(state.pending_conflict.is_none());
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MoveForward),
            "KeyS"
        );
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MoveBackward),
            "KeyQ"
        );

        // Row 19 ("Obnovit výchozí klávesy") resets defaults and saves.
        state.controls_selected_index = CONTROLS_ROW_RESET_DEFAULTS;
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MoveForward),
            "KeyW"
        );
        assert_eq!(options.key_bindings.key_for(BindableAction::Reload), "KeyR");

        // Row 20 ("Zpět") returns to root Options without closing Options.
        state.controls_selected_index = CONTROLS_ROW_BACK;
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert!(!state.controls_open);
        assert!(state.open);

        // GPU batch helper produces valid non-empty quads for both Options and Controls.
        let catalog = RetailMenuCatalog::fallback();
        let root_batch =
            build_options_or_controls_gpu_batch(&catalog, &options, &state, [1280, 720]);
        assert!(!root_batch.is_empty());
        state.controls_open = true;
        let controls_batch =
            build_options_or_controls_gpu_batch(&catalog, &options, &state, [1280, 720]);
        assert!(!controls_batch.is_empty());
    }

    #[test]
    fn append_hud_sprite_batch_shifts_indices_and_coalesces_adjacent_runs() {
        let mut a = HudSpriteBatch::new();
        a.push_colored_quad(0.0, 0.0, 10.0, 10.0, [1.0, 0.0, 0.0, 1.0]);
        let mut b = HudSpriteBatch::new();
        b.push_colored_quad(20.0, 20.0, 10.0, 10.0, [0.0, 1.0, 0.0, 1.0]);

        append_hud_sprite_batch(&mut a, b);
        assert_eq!(a.quad_count(), 2);
        assert_eq!(a.vertices.len(), 8);
        assert_eq!(a.indices, vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]);
        assert_eq!(a.runs.len(), 1);
        assert_eq!(a.runs[0].index_range, 0..12);
    }

    #[test]
    fn multi_conflict_shared_rebind_displays_all_actions_and_swaps_all_on_confirm() {
        let mut options = GameOptions::default();
        let mut state = OptionsModalState::default();
        state.open_root();
        state.controls_open = true;
        state.controls_selected_index = BindableAction::ALL
            .iter()
            .position(|&a| a == BindableAction::Interact)
            .expect("Interact action index");

        // Enter rebind capture on Interact (Shared, default KeyE) and press KeyB
        // (bound to both MeleeBlock [OnFoot] and RadioPrev [Vehicle]).
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::KeyB, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );

        let conflict = state
            .pending_conflict
            .as_ref()
            .expect("multi-conflict prompt must open");
        assert_eq!(conflict.action, BindableAction::Interact);
        assert_eq!(conflict.new_token, "KeyB");
        assert_eq!(conflict.conflicting_actions.len(), 2);
        assert!(conflict
            .conflicting_actions
            .contains(&BindableAction::MeleeBlock));
        assert!(conflict
            .conflicting_actions
            .contains(&BindableAction::RadioPrev));

        let overlay = build_options_menu_overlay(&options, &state);
        assert!(overlay.items[0].contains(BindableAction::MeleeBlock.czech_label()));
        assert!(overlay.items[0].contains(BindableAction::RadioPrev.czech_label()));

        let gpu_view = build_menu_conflict_prompt_view(&state).expect("GPU conflict view");
        assert!(gpu_view
            .conflicting_action_label
            .contains(BindableAction::MeleeBlock.czech_label()));
        assert!(gpu_view
            .conflicting_action_label
            .contains(BindableAction::RadioPrev.czech_label()));

        // Confirm "Ano" -> swaps BOTH MeleeBlock and RadioPrev to KeyE and binds Interact to KeyB.
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(state.pending_conflict.is_none());
        assert_eq!(
            options.key_bindings.key_for(BindableAction::Interact),
            "KeyB"
        );
        assert_eq!(
            options.key_bindings.key_for(BindableAction::MeleeBlock),
            "KeyE"
        );
        assert_eq!(
            options.key_bindings.key_for(BindableAction::RadioPrev),
            "KeyE"
        );
        let status = state
            .status_message
            .as_deref()
            .expect("swap confirmation status");
        assert!(status.contains(BindableAction::MeleeBlock.czech_label()));
        assert!(status.contains(BindableAction::RadioPrev.czech_label()));
    }

    #[test]
    fn window_display_sync_maps_vsync_present_modes() {
        assert_eq!(
            WindowDisplaySync::present_mode_for_vsync(true),
            wgpu::PresentMode::AutoVsync
        );
        assert_eq!(
            WindowDisplaySync::present_mode_for_vsync(false),
            wgpu::PresentMode::AutoNoVsync
        );
    }
}
