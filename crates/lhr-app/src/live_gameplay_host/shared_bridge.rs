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
        RetailMenuCatalog, MENU_DESIGN_HEIGHT, MENU_DESIGN_WIDTH, MENU_SCROLLBAR_WIDTH,
        MENU_WINDOW_TITLE_HEIGHT,
    },
    save_profile::SaveSlotMetadata,
    session_hud_overlay::PauseMenuOverlay,
};
use lhr_render::{HudSpriteBatch, HudSpriteRun};
use std::sync::Arc;
use winit::{
    dpi::PhysicalSize,
    event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window},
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

    // 4. Root Options screen (21 rows via `options.menu_items_extended()`).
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

// ============================================================================
// Modal Mouse Hit-Testing & Pointer Helpers (matching `menu_gpu_widgets.rs`)
// ============================================================================

#[derive(Clone, Copy, Debug)]
struct ModalDesignTransform {
    scale: f32,
    offset_x: f32,
    offset_y: f32,
}

impl ModalDesignTransform {
    fn new(viewport: [u32; 2]) -> Option<Self> {
        if viewport[0] == 0 || viewport[1] == 0 {
            return None;
        }
        let vp_w = viewport[0] as f32;
        let vp_h = viewport[1] as f32;
        let scale = (vp_w / MENU_DESIGN_WIDTH).min(vp_h / MENU_DESIGN_HEIGHT);
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        Some(Self {
            scale,
            offset_x: (vp_w - MENU_DESIGN_WIDTH * scale) * 0.5,
            offset_y: (vp_h - MENU_DESIGN_HEIGHT * scale) * 0.5,
        })
    }

    fn rect(&self, design: [f32; 4]) -> [f32; 4] {
        [
            self.offset_x + design[0] * self.scale,
            self.offset_y + design[1] * self.scale,
            design[2] * self.scale,
            design[3] * self.scale,
        ]
    }
}

fn point_in_rect(pos: [f32; 2], rect: [f32; 4]) -> bool {
    pos[0].is_finite()
        && pos[1].is_finite()
        && rect[2] > 0.0
        && rect[3] > 0.0
        && pos[0] >= rect[0]
        && pos[0] < rect[0] + rect[2]
        && pos[1] >= rect[1]
        && pos[1] < rect[1] + rect[3]
}

fn valid_window_rect(rect: [f32; 4]) -> bool {
    rect.iter().all(|v| v.is_finite())
        && rect[2] >= 40.0
        && rect[3] >= 40.0
        && rect[2] <= MENU_DESIGN_WIDTH
        && rect[3] <= MENU_DESIGN_HEIGHT
}

fn valid_child_rect(rect: [f32; 4]) -> bool {
    rect.iter().all(|v| v.is_finite())
        && rect[2] >= 0.0
        && rect[3] >= 0.0
        && rect[2] <= MENU_DESIGN_WIDTH
        && rect[3] <= MENU_DESIGN_HEIGHT
}

fn find_window_rect(
    def: Option<&lhr_assets::MenuDefinition>,
    target_id: Option<u32>,
    fallback: [f32; 4],
) -> [f32; 4] {
    let Some(def) = def else {
        return fallback;
    };
    if let Some(id) = target_id {
        if let Some(item) = def.items.iter().find(|it| {
            !it.is_upup() && it.kind == *b"dniw" && it.id == id && valid_window_rect(it.rect)
        }) {
            return item.rect;
        }
    }
    def.items
        .iter()
        .find(|it| !it.is_upup() && it.kind == *b"dniw" && valid_window_rect(it.rect))
        .map_or(fallback, |it| it.rect)
}

fn find_child_rect(
    def: Option<&lhr_assets::MenuDefinition>,
    id: u32,
    kind: [u8; 4],
    fallback: [f32; 4],
) -> [f32; 4] {
    let Some(def) = def else {
        return fallback;
    };
    def.items
        .iter()
        .find(|it| !it.is_upup() && it.id == id && it.kind == kind && valid_child_rect(it.rect))
        .map_or(fallback, |it| it.rect)
}

fn compute_scroll_window(selected: usize, total: usize, visible: usize) -> usize {
    if total <= visible || visible == 0 {
        return 0;
    }
    let half = visible / 2;
    selected
        .saturating_sub(half)
        .min(total.saturating_sub(visible))
}

fn modal_header_height(win_h: f32, scale: f32) -> f32 {
    (MENU_WINDOW_TITLE_HEIGHT * scale)
        .min(win_h * 0.32)
        .max(12.0)
}

/// Extract vertical scroll direction (`> 0` up, `< 0` down) from `MouseScrollDelta`.
#[must_use]
pub fn mouse_wheel_delta_y(delta: MouseScrollDelta) -> f32 {
    match delta {
        MouseScrollDelta::LineDelta(_, y) => y,
        MouseScrollDelta::PixelDelta(pos) => pos.y as f32,
    }
}

/// Hit-test result for the unified Options / Controls / Conflict modal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptionsModalHit {
    OptionsRow(usize),
    ControlsRow(usize),
    ConflictButton { confirm_yes: bool },
}

/// Hit-test result for the Profile Selector and its Create/Rename/Delete child modals.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileModalHit {
    Row(usize),
    ConfirmButton,
    CancelButton,
}

/// Hit-test a physical cursor coordinate against the GPU Pause Menu (`gamemenu.mnu`).
#[must_use]
pub fn hit_test_pause_menu_row(
    catalog: &RetailMenuCatalog,
    item_count: usize,
    cursor_pos: [f32; 2],
    viewport: [u32; 2],
) -> Option<usize> {
    if item_count == 0 {
        return None;
    }
    let xf = ModalDesignTransform::new(viewport)?;
    let retail_root = find_window_rect(
        catalog.gamemenu.as_ref(),
        Some(1),
        [55.0, 60.0, 217.0, 190.0],
    );
    let row_h_design = 28.0f32;
    let footer_h_design = 30.0f32;
    let pad_y_design = 14.0f32;
    let needed_h = MENU_WINDOW_TITLE_HEIGHT
        + pad_y_design * 2.0
        + (item_count.max(1) as f32) * row_h_design
        + footer_h_design;
    let win_w = retail_root[2].clamp(270.0, MENU_DESIGN_WIDTH - 40.0);
    let win_h = retail_root[3].max(needed_h).min(MENU_DESIGN_HEIGHT - 40.0);
    let win_x = retail_root[0].clamp(20.0, (MENU_DESIGN_WIDTH - win_w - 20.0).max(20.0));
    let win_y = retail_root[1].clamp(20.0, (MENU_DESIGN_HEIGHT - win_h - 20.0).max(20.0));

    let win = xf.rect([win_x, win_y, win_w, win_h]);
    let header_h = modal_header_height(win[3], xf.scale);
    let pad_x = 14.0 * xf.scale;
    let footer_h = (footer_h_design * xf.scale).min((win[3] - header_h) * 0.25);
    let footer_y = win[1] + win[3] - footer_h;
    let list_top = win[1] + header_h + 10.0 * xf.scale;
    let list_avail_h = (footer_y - list_top - 8.0 * xf.scale).max(12.0);
    let row_h = (row_h_design * xf.scale).min(list_avail_h / (item_count.max(1) as f32));
    let row_w = (win[2] - 2.0 * pad_x).max(8.0);

    for idx in 0..item_count {
        let ry = list_top + idx as f32 * row_h;
        if ry + row_h > footer_y + 1.0 {
            break;
        }
        if point_in_rect(cursor_pos, [win[0] + pad_x, ry, row_w, row_h]) {
            return Some(idx);
        }
    }
    None
}

/// Hit-test a physical cursor coordinate against the GPU Freeride Setup modal
/// (`freeride.mnu`, rows `0..=7`: Mapa, Auto, Lokace, Provoz, Chodci, Policie,
/// Spustit Volnou jízdu, Zpět).
#[must_use]
pub fn hit_test_freeride_setup_row(
    catalog: &RetailMenuCatalog,
    cursor_pos: [f32; 2],
    viewport: [u32; 2],
) -> Option<usize> {
    let xf = ModalDesignTransform::new(viewport)?;
    let retail_win = find_window_rect(
        catalog.freeride.as_ref(),
        Some(1),
        [170.0, 80.0, 460.0, 440.0],
    );
    let win_w = retail_win[2].clamp(460.0, MENU_DESIGN_WIDTH - 40.0);
    let win_h = retail_win[3].clamp(380.0, MENU_DESIGN_HEIGHT - 40.0);
    let win_x = ((MENU_DESIGN_WIDTH - win_w) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - win_w - 20.0);
    let win_y =
        ((MENU_DESIGN_HEIGHT - win_h) * 0.5).clamp(20.0, MENU_DESIGN_HEIGHT - win_h - 20.0);
    let win = xf.rect([win_x, win_y, win_w, win_h]);
    let header_h = modal_header_height(win[3], xf.scale);

    let pad_x = 18.0 * xf.scale;
    let footer_h = 34.0 * xf.scale;
    let footer_y = win[1] + win[3] - footer_h;
    let list_y = win[1] + header_h + 14.0 * xf.scale;
    let list_avail_h = (footer_y - list_y - 12.0 * xf.scale).max(24.0);
    let action_gap = 12.0 * xf.scale;
    let row_h = (34.0 * xf.scale).min(((list_avail_h - action_gap).max(16.0)) / 8.0);
    let row_x = win[0] + pad_x;
    let row_w = (win[2] - 2.0 * pad_x).max(24.0);

    for idx in 0..8 {
        let ry = list_y + (idx as f32) * row_h + if idx >= 6 { action_gap } else { 0.0 };
        if point_in_rect(cursor_pos, [row_x, ry, row_w, row_h]) {
            return Some(idx);
        }
    }
    None
}

/// Hit-test a physical cursor coordinate against the GPU Load/Save Game modal (`loadgame.mnu`).
#[must_use]
pub fn hit_test_load_game_row(
    catalog: &RetailMenuCatalog,
    slot_count: usize,
    include_back_row: bool,
    selected_index: usize,
    cursor_pos: [f32; 2],
    viewport: [u32; 2],
) -> Option<usize> {
    let total_rows = slot_count + usize::from(include_back_row);
    if total_rows == 0 {
        return None;
    }
    let xf = ModalDesignTransform::new(viewport)?;
    let main_design = find_window_rect(
        catalog.loadgame.as_ref(),
        Some(2),
        [307.0, 40.0, 450.0, 519.0],
    );
    let main_win = xf.rect(main_design);
    let main_hdr_h = modal_header_height(main_win[3], xf.scale);

    let list_rel = find_child_rect(
        catalog.loadgame.as_ref(),
        4,
        *b"sniw",
        [10.0, 17.0, 431.0, 422.0],
    );
    let client_x = main_win[0];
    let client_y = main_win[1] + main_hdr_h;
    let list_x = client_x + list_rel[0] * xf.scale;
    let list_y = client_y + list_rel[1] * xf.scale;
    let list_w = (list_rel[2] * xf.scale).min((main_win[2] - 20.0 * xf.scale).max(16.0));
    let footer_h = 34.0 * xf.scale;
    let max_list_h = (main_win[1] + main_win[3] - footer_h - list_y - 8.0 * xf.scale).max(20.0);
    let list_h = (list_rel[3] * xf.scale).min(max_list_h);

    let row_h = (28.0 * xf.scale).max(12.0);
    let visible_rows = ((list_h / row_h).floor() as usize).max(1);
    let selected = selected_index.min(total_rows.saturating_sub(1));
    let scroll_start = compute_scroll_window(selected, total_rows, visible_rows);
    let scrollable = total_rows > visible_rows;
    let sb_w = if scrollable {
        MENU_SCROLLBAR_WIDTH * xf.scale
    } else {
        0.0
    };
    let row_w = (list_w - sb_w - 4.0 * xf.scale).max(12.0);

    for vis_idx in 0..visible_rows {
        let row_idx = scroll_start + vis_idx;
        if row_idx >= total_rows {
            break;
        }
        let ry = list_y + vis_idx as f32 * row_h;
        if point_in_rect(cursor_pos, [list_x, ry, row_w, row_h]) {
            return Some(row_idx);
        }
    }
    None
}

/// Hit-test a physical cursor coordinate against the GPU Profile Selector and its
/// Create/Rename (`profilecreate.mnu`) or Confirm Delete (`profiledelete.mnu`) dialogs.
#[must_use]
pub fn hit_test_profile_select(
    catalog: &RetailMenuCatalog,
    profile_count: usize,
    include_create_row: bool,
    selected_index: usize,
    editing_name: bool,
    confirming_delete: bool,
    cursor_pos: [f32; 2],
    viewport: [u32; 2],
) -> Option<ProfileModalHit> {
    let xf = ModalDesignTransform::new(viewport)?;

    if editing_name {
        let modal_design = find_window_rect(
            catalog.profilecreate.as_ref(),
            Some(1),
            [260.0, 220.0, 280.0, 160.0],
        );
        let mw = modal_design[2].max(320.0);
        let mh = modal_design[3].max(176.0);
        let mx = ((MENU_DESIGN_WIDTH - mw) * 0.5).max(20.0);
        let my = ((MENU_DESIGN_HEIGHT - mh) * 0.5).max(20.0);
        let mwin = xf.rect([mx, my, mw, mh]);
        let mhdr = modal_header_height(mwin[3], xf.scale);

        let edit_rel = find_child_rect(
            catalog.profilecreate.as_ref(),
            11,
            *b"tide",
            [15.0, 15.0, 250.0, 35.0],
        );
        let edit_x = mwin[0] + 16.0 * xf.scale;
        let edit_y = mwin[1] + mhdr + 14.0 * xf.scale;
        let edit_w = (mwin[2] - 32.0 * xf.scale).max(24.0);
        let edit_h = (edit_rel[3] * xf.scale).clamp(20.0, 44.0);
        let btn_y = edit_y + edit_h + 16.0 * xf.scale;
        let btn_h = (26.0 * xf.scale).max(12.0);
        let half_w = (edit_w * 0.5 - 6.0 * xf.scale).max(12.0);

        if point_in_rect(cursor_pos, [edit_x, btn_y, half_w, btn_h]) {
            return Some(ProfileModalHit::ConfirmButton);
        }
        if point_in_rect(
            cursor_pos,
            [edit_x + half_w + 12.0 * xf.scale, btn_y, half_w, btn_h],
        ) {
            return Some(ProfileModalHit::CancelButton);
        }
        return None;
    }

    if confirming_delete {
        let modal_design = find_window_rect(
            catalog.profiledelete.as_ref(),
            Some(3),
            [285.0, 170.0, 230.0, 180.0],
        );
        let mw = modal_design[2].max(320.0);
        let mh = modal_design[3].max(185.0);
        let mx = ((MENU_DESIGN_WIDTH - mw) * 0.5).max(20.0);
        let my = ((MENU_DESIGN_HEIGHT - mh) * 0.5).max(20.0);
        let mwin = xf.rect([mx, my, mw, mh]);
        let mhdr = modal_header_height(mwin[3], xf.scale);
        let inner_x = mwin[0] + 16.0 * xf.scale;
        let inner_w = (mwin[2] - 32.0 * xf.scale).max(20.0);
        let name_box_y = mwin[1] + mhdr + 12.0 * xf.scale;
        let msg_y = name_box_y + 32.0 * xf.scale + 8.0 * xf.scale;
        let btn_y = msg_y + 28.0 * xf.scale;
        let btn_h = (26.0 * xf.scale).max(12.0);
        let half_w = (inner_w * 0.5 - 6.0 * xf.scale).max(12.0);

        if point_in_rect(cursor_pos, [inner_x, btn_y, half_w, btn_h]) {
            return Some(ProfileModalHit::ConfirmButton);
        }
        if point_in_rect(
            cursor_pos,
            [inner_x + half_w + 12.0 * xf.scale, btn_y, half_w, btn_h],
        ) {
            return Some(ProfileModalHit::CancelButton);
        }
        return None;
    }

    let total_rows = profile_count + usize::from(include_create_row);
    if total_rows == 0 {
        return None;
    }
    let retail_win = find_window_rect(
        catalog.profileselect.as_ref(),
        Some(3),
        [285.0, 170.0, 230.0, 180.0],
    );
    let win_w = retail_win[2].clamp(380.0, MENU_DESIGN_WIDTH - 40.0);
    let win_h = retail_win[3].clamp(340.0, MENU_DESIGN_HEIGHT - 40.0);
    let win_x = ((MENU_DESIGN_WIDTH - win_w) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - win_w - 20.0);
    let win_y = ((MENU_DESIGN_HEIGHT - win_h) * 0.5).clamp(20.0, MENU_DESIGN_HEIGHT - win_h - 20.0);
    let win = xf.rect([win_x, win_y, win_w, win_h]);
    let header_h = modal_header_height(win[3], xf.scale);

    let pad_x = 16.0 * xf.scale;
    let inner_w = (win[2] - 2.0 * pad_x).max(12.0);
    let footer_h = 34.0 * xf.scale;
    let footer_y = win[1] + win[3] - footer_h;
    let active_box_h = 34.0 * xf.scale;
    let active_box_y = win[1] + header_h + 10.0 * xf.scale;
    let list_y = active_box_y + active_box_h + 10.0 * xf.scale;
    let list_h = (footer_y - list_y - 8.0 * xf.scale).max(16.0);

    let row_h = (26.0 * xf.scale).max(12.0);
    let visible_rows = ((list_h / row_h).floor() as usize).max(1);
    let selected = selected_index.min(total_rows.saturating_sub(1));
    let scroll_start = compute_scroll_window(selected, total_rows, visible_rows);
    let scrollable = total_rows > visible_rows;
    let sb_w = if scrollable {
        MENU_SCROLLBAR_WIDTH * xf.scale
    } else {
        0.0
    };
    let row_w = (inner_w - sb_w - if scrollable { 4.0 * xf.scale } else { 0.0 }).max(12.0);

    for vis_idx in 0..visible_rows {
        let row_idx = scroll_start + vis_idx;
        if row_idx >= total_rows {
            break;
        }
        let ry = list_y + vis_idx as f32 * row_h;
        if point_in_rect(cursor_pos, [win[0] + pad_x, ry, row_w, row_h]) {
            return Some(ProfileModalHit::Row(row_idx));
        }
    }
    None
}

/// Hit-test an 800x600 design-space cursor coordinate against the centered
/// Scene Selector modal (`widgets_modals::modal_menu_geometry` on `800x600`).
#[must_use]
pub fn hit_test_scene_selector_row(
    total_items: usize,
    selected_index: usize,
    design_pos: [f32; 2],
) -> Option<usize> {
    if total_items == 0 || !design_pos.into_iter().all(f32::is_finite) {
        return None;
    }
    const W: f32 = MENU_DESIGN_WIDTH;
    const H: f32 = MENU_DESIGN_HEIGHT;
    const MAX_VISIBLE: usize = 10;
    let msc = (W / 640.0).min(H / 360.0).clamp(0.25, 1.35);
    let pad_x = (20.0 * msc.clamp(0.6, 1.2)).max(4.0);
    let header_h = (26.0 * msc.clamp(0.75, 1.15)).clamp(14.0, H * 0.24);
    let footer_h = (26.0 * msc.clamp(0.75, 1.15)).clamp(12.0, H * 0.18);
    let list_pad_y = (10.0 * msc.clamp(0.6, 1.15)).max(3.0);
    let row_h = (20.0 * msc.clamp(0.75, 1.15)).max(11.0);
    let max_panel_h = (H * 0.88).max(24.0);
    let avail_list_h = (max_panel_h - header_h - footer_h - 2.0 * list_pad_y).max(row_h);
    let max_rows_by_h = (avail_list_h / row_h).floor().max(1.0) as usize;
    let visible_rows = total_items.min(MAX_VISIBLE).min(max_rows_by_h);
    if visible_rows == 0 {
        return None;
    }
    let selected = selected_index.min(total_items - 1);
    let scroll_start = compute_scroll_window(selected, total_items, visible_rows);

    let max_panel_w = (W * 0.86).clamp(24.0, 760.0);
    let min_panel_w = (300.0 * msc.clamp(0.75, 1.2)).min(max_panel_w);
    // Scene selector labels are ~46..56 chars; clamp cleanly within panel bounds.
    let panel_w = (460.0f32).clamp(min_panel_w, max_panel_w);
    let panel_h = (header_h + 2.0 * list_pad_y + (visible_rows as f32) * row_h + footer_h)
        .min(max_panel_h);
    let x = ((W - panel_w) * 0.5).clamp(0.0, (W - panel_w).max(0.0));
    let y = ((H - panel_h) * 0.5).clamp(0.0, (H - panel_h).max(0.0));
    let list_y = y + header_h + list_pad_y;
    let row_w = (panel_w - 2.0 * pad_x).max(8.0);

    for vis_idx in 0..visible_rows {
        let row_idx = scroll_start + vis_idx;
        if row_idx >= total_items {
            break;
        }
        let ry = list_y + vis_idx as f32 * row_h;
        if point_in_rect(design_pos, [x + pad_x, ry, row_w, row_h]) {
            return Some(row_idx);
        }
    }
    None
}

/// Hit-test a physical cursor coordinate against the active Options, Controls, or
/// Conflict confirmation modal (`optionsa.mnu` / `optionsc1.mnu` / `setcontroltovid.mnu`).
#[must_use]
pub fn hit_test_options_modal(
    state: &OptionsModalState,
    catalog: &RetailMenuCatalog,
    cursor_pos: [f32; 2],
    viewport: [u32; 2],
) -> Option<OptionsModalHit> {
    if !state.open || state.is_capturing() {
        return None;
    }
    let xf = ModalDesignTransform::new(viewport)?;

    if state.pending_conflict.is_some() {
        let retail = find_window_rect(
            catalog.setcontroltovid.as_ref(),
            Some(1),
            [220.0, 195.0, 360.0, 195.0],
        );
        let mw = retail[2].max(380.0);
        let mh = retail[3].max(198.0);
        let mx = ((MENU_DESIGN_WIDTH - mw) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - mw - 20.0);
        let my = ((MENU_DESIGN_HEIGHT - mh) * 0.5).clamp(20.0, MENU_DESIGN_HEIGHT - mh - 20.0);
        let win = xf.rect([mx, my, mw, mh]);
        let hdr_h = modal_header_height(win[3], xf.scale);
        let pad_x = 18.0 * xf.scale;
        let inner_w = (win[2] - 2.0 * pad_x).max(20.0);
        let cy = win[1] + hdr_h;
        let btn_y = cy + 104.0 * xf.scale;
        let btn_h = (28.0 * xf.scale).max(14.0);
        let half_w = (inner_w * 0.5 - 8.0 * xf.scale).max(16.0);

        // Retail `setcontroltovid.mnu` places No on left, Yes on right.
        if point_in_rect(cursor_pos, [win[0] + pad_x, btn_y, half_w, btn_h]) {
            return Some(OptionsModalHit::ConflictButton { confirm_yes: false });
        }
        if point_in_rect(
            cursor_pos,
            [
                win[0] + pad_x + half_w + 16.0 * xf.scale,
                btn_y,
                half_w,
                btn_h,
            ],
        ) {
            return Some(OptionsModalHit::ConflictButton { confirm_yes: true });
        }
        return None;
    }

    if state.controls_open {
        let retail_win = find_window_rect(
            catalog.optionsc1.as_ref(),
            Some(2),
            [125.0, 20.0, 550.0, 550.0],
        );
        let win = xf.rect(retail_win);
        let header_h = modal_header_height(win[3], xf.scale);
        let pad_x = 18.0 * xf.scale;
        let inner_x = win[0] + pad_x;
        let inner_w = (win[2] - 2.0 * pad_x).max(24.0);
        let col_hdr_y = win[1] + header_h + 8.0 * xf.scale;
        let col_hdr_h = 20.0 * xf.scale;
        let sb_reserve = (MENU_SCROLLBAR_WIDTH + 6.0) * xf.scale;
        let table_w = (inner_w - sb_reserve).max(24.0);
        let rule_y = col_hdr_y + col_hdr_h + 2.0 * xf.scale;
        let footer_bar_h = 56.0 * xf.scale;
        let footer_bar_y = win[1] + win[3] - footer_bar_h;
        let list_y = rule_y + 6.0 * xf.scale;
        let list_h = (footer_bar_y - list_y - 8.0 * xf.scale).max(20.0);

        let total_rows = BindableAction::ALL.len();
        let row_h = (22.0 * xf.scale).max(12.0);
        let visible_rows = ((list_h / row_h).floor() as usize).max(1);
        let selected = state
            .controls_selected_index
            .min(total_rows.saturating_sub(1));
        let scroll_start = compute_scroll_window(selected, total_rows, visible_rows);

        for vis_idx in 0..visible_rows {
            let row_idx = scroll_start + vis_idx;
            if row_idx >= total_rows {
                break;
            }
            let ry = list_y + vis_idx as f32 * row_h;
            if point_in_rect(cursor_pos, [inner_x, ry, table_w, row_h]) {
                return Some(OptionsModalHit::ControlsRow(row_idx));
            }
        }

        let btn_y = footer_bar_y + 4.0 * xf.scale;
        let btn_h = 22.0 * xf.scale;
        let action_w = (inner_w * 0.20).max(48.0);
        let back_x = inner_x + inner_w - action_w;
        let reset_x = back_x - action_w - 8.0 * xf.scale;
        if point_in_rect(cursor_pos, [reset_x, btn_y, action_w, btn_h]) {
            return Some(OptionsModalHit::ControlsRow(CONTROLS_ROW_RESET_DEFAULTS));
        }
        if point_in_rect(cursor_pos, [back_x, btn_y, action_w, btn_h]) {
            return Some(OptionsModalHit::ControlsRow(CONTROLS_ROW_BACK));
        }
        return None;
    }

    // Root Options screen (21 rows).
    let retail_win = find_window_rect(
        catalog.optionsa.as_ref().or(catalog.optionsb.as_ref()),
        Some(2),
        [170.0, 20.0, 460.0, 540.0],
    );
    let win_w = retail_win[2].clamp(520.0, MENU_DESIGN_WIDTH - 40.0);
    let win_h = retail_win[3].clamp(500.0, MENU_DESIGN_HEIGHT - 30.0);
    let win_x = ((MENU_DESIGN_WIDTH - win_w) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - win_w - 20.0);
    let win_y = ((MENU_DESIGN_HEIGHT - win_h) * 0.5).clamp(15.0, MENU_DESIGN_HEIGHT - win_h - 15.0);
    let win = xf.rect([win_x, win_y, win_w, win_h]);
    let header_h = modal_header_height(win[3], xf.scale);

    let pad_x = 18.0 * xf.scale;
    let footer_h = 34.0 * xf.scale;
    let footer_y = win[1] + win[3] - footer_h;
    let list_y = win[1] + header_h + 10.0 * xf.scale;
    let list_h = (footer_y - list_y - 10.0 * xf.scale).max(20.0);

    let total_rows = OPTIONS_MENU_EXTENDED_ITEM_COUNT;
    let row_h = (26.0 * xf.scale).max(13.0);
    let visible_rows = ((list_h / row_h).floor() as usize).max(1);
    let selected = state.selected_index.min(total_rows.saturating_sub(1));
    let scroll_start = compute_scroll_window(selected, total_rows, visible_rows);
    let scrollable = total_rows > visible_rows;
    let sb_w = if scrollable {
        MENU_SCROLLBAR_WIDTH * xf.scale
    } else {
        0.0
    };
    let row_w =
        (win[2] - 2.0 * pad_x - sb_w - if scrollable { 6.0 * xf.scale } else { 0.0 }).max(24.0);
    let row_x = win[0] + pad_x;

    for vis_idx in 0..visible_rows {
        let row_idx = scroll_start + vis_idx;
        if row_idx >= total_rows {
            break;
        }
        let ry = list_y + vis_idx as f32 * row_h;
        if point_in_rect(cursor_pos, [row_x, ry, row_w, row_h]) {
            return Some(OptionsModalHit::OptionsRow(row_idx));
        }
    }
    None
}

/// Update Options / Controls / Conflict hover selection from cursor position.
/// Returns `true` when the highlighted row/button changed.
pub fn handle_options_modal_hover(
    state: &mut OptionsModalState,
    catalog: &RetailMenuCatalog,
    cursor_pos: [f32; 2],
    viewport: [u32; 2],
) -> bool {
    let Some(hit) = hit_test_options_modal(state, catalog, cursor_pos, viewport) else {
        return false;
    };
    match hit {
        OptionsModalHit::ConflictButton { confirm_yes } => {
            if let Some(conflict) = state.pending_conflict.as_mut() {
                if conflict.confirm_yes != confirm_yes {
                    conflict.confirm_yes = confirm_yes;
                    return true;
                }
            }
            false
        }
        OptionsModalHit::ControlsRow(row) => {
            if state.controls_selected_index != row {
                state.controls_selected_index = row;
                state.status_message = None;
                return true;
            }
            false
        }
        OptionsModalHit::OptionsRow(row) => {
            if state.selected_index != row {
                state.selected_index = row;
                state.status_message = None;
                return true;
            }
            false
        }
    }
}

/// Cursor-aware mouse click handler for the Options / Controls / Conflict modal.
/// Preserves `awaiting_rebind` mouse capture, activates hovered rows on left-click
/// (same action as `Enter`), and acts as `Esc`/Back on right-click.
pub fn handle_options_modal_click(
    state: &mut OptionsModalState,
    options: &mut GameOptions,
    catalog: &RetailMenuCatalog,
    button: MouseButton,
    cursor_pos: Option<[f32; 2]>,
    viewport: [u32; 2],
) -> OptionsMenuKeyOutcome {
    if !state.open {
        return OptionsMenuKeyOutcome::Ignored;
    }
    if state.awaiting_rebind.is_some() {
        return handle_options_modal_mouse(state, options, button);
    }
    match button {
        MouseButton::Right => {
            handle_options_modal_key_inner(state, options, KeyCode::Escape, false, false)
        }
        MouseButton::Left => {
            let Some(pos) = cursor_pos else {
                return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
            };
            match hit_test_options_modal(state, catalog, pos, viewport) {
                Some(OptionsModalHit::ConflictButton { confirm_yes }) => {
                    if let Some(conflict) = state.pending_conflict.as_mut() {
                        conflict.confirm_yes = confirm_yes;
                    }
                    handle_options_modal_key_inner(state, options, KeyCode::Enter, false, false)
                }
                Some(OptionsModalHit::ControlsRow(row)) => {
                    state.controls_selected_index = row.min(CONTROLS_ROW_COUNT - 1);
                    handle_options_modal_key_inner(state, options, KeyCode::Enter, false, false)
                }
                Some(OptionsModalHit::OptionsRow(row)) => {
                    let row = row.min(OPTIONS_MENU_EXTENDED_ITEM_COUNT - 1);
                    state.selected_index = row;
                    if row < OPTIONS_ROW_CONTROLS_SUBMENU {
                        let _ = options.adjust_item(row, 1);
                        OptionsMenuKeyOutcome::RefreshOverlay { save: true }
                    } else {
                        handle_options_modal_key_inner(state, options, KeyCode::Enter, false, false)
                    }
                }
                None => OptionsMenuKeyOutcome::RefreshOverlay { save: false },
            }
        }
        _ => OptionsMenuKeyOutcome::RefreshOverlay { save: false },
    }
}

/// Navigate Options / Controls lists with the mouse wheel.
pub fn handle_options_modal_wheel(
    state: &mut OptionsModalState,
    delta_y: f32,
) -> OptionsMenuKeyOutcome {
    if !state.open
        || state.is_capturing()
        || state.pending_conflict.is_some()
        || !delta_y.is_finite()
        || delta_y == 0.0
    {
        return OptionsMenuKeyOutcome::Ignored;
    }
    let step_up = delta_y > 0.0;
    if state.controls_open {
        state.controls_selected_index = if step_up {
            (state.controls_selected_index + CONTROLS_ROW_COUNT - 1) % CONTROLS_ROW_COUNT
        } else {
            (state.controls_selected_index + 1) % CONTROLS_ROW_COUNT
        };
    } else {
        let count = OPTIONS_MENU_EXTENDED_ITEM_COUNT;
        state.selected_index = if step_up {
            (state.selected_index + count - 1) % count
        } else {
            (state.selected_index + 1) % count
        };
    }
    state.status_message = None;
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

/// Confine and hide the OS cursor when `capture` is `true` (falling back from
/// `CursorGrabMode::Confined` to `CursorGrabMode::Locked` if unsupported), or
/// cleanly release grab and restore cursor visibility when `capture` is `false`.
pub fn apply_window_cursor_capture(window: &Window, capture: bool) {
    if capture {
        if window.set_cursor_grab(CursorGrabMode::Confined).is_err() {
            let _ = window.set_cursor_grab(CursorGrabMode::Locked);
        }
        window.set_cursor_visible(false);
    } else {
        let _ = window.set_cursor_grab(CursorGrabMode::None);
        window.set_cursor_visible(true);
    }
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
    cursor_pos: Option<[f32; 2]>,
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
            cursor_pos: None,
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
        if let Some(window) = window {
            controller.sync_cursor_capture(window);
        }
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
                if focused {
                    controller.on_focus_gained();
                } else {
                    controller.on_focus_lost();
                }
                controller.sync_cursor_capture(window);
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if !controller.fmv.is_active() {
                    let viewport = [
                        controller.surface_config.width,
                        controller.surface_config.height,
                    ];
                    if controller.options_state.open {
                        if state == ElementState::Pressed {
                            if let OptionsMenuKeyOutcome::RefreshOverlay { save } =
                                handle_options_modal_click(
                                    &mut controller.options_state,
                                    &mut controller.options,
                                    &controller.retail_menus,
                                    button,
                                    self.cursor_pos,
                                    viewport,
                                )
                            {
                                if save {
                                    controller.apply_and_save_options();
                                    WindowDisplaySync::sync_display_options(
                                        controller,
                                        window,
                                        swapchain,
                                        surface_config,
                                    )?;
                                }
                            }
                        } else {
                            controller.handle_mouse_button(button, state);
                        }
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                    if controller.save_slot_picker.is_some() {
                        if state == ElementState::Pressed {
                            let synth_key = match button {
                                MouseButton::Left => self
                                    .cursor_pos
                                    .and_then(|pos| {
                                        hit_test_load_game_row(
                                            &controller.retail_menus,
                                            controller.save_slot_entries.len(),
                                            true,
                                            controller.save_slot_picker_selected,
                                            pos,
                                            viewport,
                                        )
                                    })
                                    .map(|row| {
                                        controller.save_slot_picker_selected = row;
                                        KeyCode::Enter
                                    }),
                                MouseButton::Right => Some(KeyCode::Escape),
                                _ => None,
                            };
                            if let Some(code) = synth_key {
                                return match self.forward_key_event(
                                    controller,
                                    Some(window),
                                    Some(swapchain),
                                    surface_config,
                                    code,
                                    ElementState::Pressed,
                                    false,
                                    false,
                                )? {
                                    Some(action) => {
                                        Ok(BridgedWindowEventOutcome::PauseAction(action))
                                    }
                                    None => Ok(BridgedWindowEventOutcome::Handled),
                                };
                            }
                        } else {
                            controller.handle_mouse_button(button, state);
                        }
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                    if controller.pause_menu_open {
                        if state == ElementState::Pressed {
                            let synth_key = match button {
                                MouseButton::Left => self
                                    .cursor_pos
                                    .and_then(|pos| {
                                        hit_test_pause_menu_row(
                                            &controller.retail_menus,
                                            super::key_dispatch::PAUSE_MENU_ITEM_COUNT,
                                            pos,
                                            viewport,
                                        )
                                    })
                                    .map(|row| {
                                        controller.pause_selected = row;
                                        KeyCode::Enter
                                    }),
                                MouseButton::Right => Some(KeyCode::Escape),
                                _ => None,
                            };
                            if let Some(code) = synth_key {
                                return match self.forward_key_event(
                                    controller,
                                    Some(window),
                                    Some(swapchain),
                                    surface_config,
                                    code,
                                    ElementState::Pressed,
                                    false,
                                    false,
                                )? {
                                    Some(action) => {
                                        Ok(BridgedWindowEventOutcome::PauseAction(action))
                                    }
                                    None => Ok(BridgedWindowEventOutcome::Handled),
                                };
                            }
                        } else {
                            controller.handle_mouse_button(button, state);
                        }
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                }
                controller.handle_mouse_button(button, state);
                controller.sync_cursor_capture(window);
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if !controller.fmv.is_active() {
                    let delta_y = mouse_wheel_delta_y(delta);
                    if controller.options_state.open {
                        let _ = handle_options_modal_wheel(&mut controller.options_state, delta_y);
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                    if controller.save_slot_picker.is_some()
                        && delta_y.is_finite()
                        && delta_y != 0.0
                    {
                        let total = controller.save_slot_entries.len() + 1;
                        if total > 0 {
                            controller.save_slot_picker_selected = if delta_y > 0.0 {
                                (controller.save_slot_picker_selected + total - 1) % total
                            } else {
                                (controller.save_slot_picker_selected + 1) % total
                            };
                        }
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                    if controller.pause_menu_open && delta_y.is_finite() && delta_y != 0.0 {
                        let total = super::key_dispatch::PAUSE_MENU_ITEM_COUNT;
                        controller.pause_selected = if delta_y > 0.0 {
                            (controller.pause_selected + total - 1) % total
                        } else {
                            (controller.pause_selected + 1) % total
                        };
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                }
                controller.handle_mouse_wheel(delta);
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::CursorMoved { position, .. } => {
                let pos = [position.x as f32, position.y as f32];
                self.cursor_pos = Some(pos);
                if !controller.fmv.is_active() {
                    let viewport = [
                        controller.surface_config.width,
                        controller.surface_config.height,
                    ];
                    if controller.options_state.open {
                        let _ = handle_options_modal_hover(
                            &mut controller.options_state,
                            &controller.retail_menus,
                            pos,
                            viewport,
                        );
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                    if controller.save_slot_picker.is_some() {
                        if let Some(row) = hit_test_load_game_row(
                            &controller.retail_menus,
                            controller.save_slot_entries.len(),
                            true,
                            controller.save_slot_picker_selected,
                            pos,
                            viewport,
                        ) {
                            controller.save_slot_picker_selected = row;
                        }
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                    if controller.pause_menu_open {
                        if let Some(row) = hit_test_pause_menu_row(
                            &controller.retail_menus,
                            super::key_dispatch::PAUSE_MENU_ITEM_COUNT,
                            pos,
                            viewport,
                        ) {
                            controller.pause_selected = row;
                        }
                        return Ok(BridgedWindowEventOutcome::Handled);
                    }
                }
                if self.should_forward_cursor_moved() {
                    controller.handle_cursor_moved(position.x, position.y);
                }
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor_pos = None;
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

        // Toggle row 17 ("Zvuk") and row 18 ("Pozastavit na pozadí") via keyboard.
        state.selected_index = 17;
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::Enter, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!options.audio_enabled);
        state.selected_index = 18;
        assert_eq!(
            handle_options_modal_key(&mut state, &mut options, KeyCode::ArrowRight, false),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!options.suspend_when_inactive);

        // Navigate to row 19 ("Nastavení kláves...") and open Controls sub-screen.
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

    #[test]
    fn modal_hit_testing_covers_pause_options_controls_load_profile_and_scene_selector() {
        let catalog = RetailMenuCatalog::fallback();
        let viewport = [800, 600];

        // 1. Pause menu: default window is [55, 60, 270, 294]; list starts at y = 60 + 40 + 10 = 110, row_h = 28.
        assert_eq!(
            hit_test_pause_menu_row(&catalog, 7, [150.0, 115.0], viewport),
            Some(0)
        );
        assert_eq!(
            hit_test_pause_menu_row(&catalog, 7, [150.0, 115.0 + 6.0 * 28.0], viewport),
            Some(6)
        );
        assert_eq!(
            hit_test_pause_menu_row(&catalog, 7, [10.0, 10.0], viewport),
            None
        );

        // 2. Options root -> hover, left-click toggle, wheel scroll, right-click close.
        let mut options = GameOptions::default();
        let mut state = OptionsModalState::default();
        state.open_root();
        let prev_music = options.music_volume;
        // Options window centered 520x540 -> x=140, y=30, list_y = 30+40+10 = 80, row_h = 26.
        assert!(handle_options_modal_hover(
            &mut state,
            &catalog,
            [350.0, 80.0 + 2.0 * 26.0 + 5.0],
            viewport
        ));
        assert_eq!(state.selected_index, 2);
        // Click row 0 (music slider) -> activates row 0 and saves.
        assert_eq!(
            handle_options_modal_click(
                &mut state,
                &mut options,
                &catalog,
                MouseButton::Left,
                Some([350.0, 85.0]),
                viewport,
            ),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert_eq!(state.selected_index, 0);
        assert_ne!(options.music_volume, prev_music);

        // Wheel navigates down then up.
        assert_eq!(
            handle_options_modal_wheel(&mut state, -1.0),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(state.selected_index, 1);
        assert_eq!(
            handle_options_modal_wheel(&mut state, 1.0),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(state.selected_index, 0);

        // Controls sub-screen: clicking row 0 starts rebind, awaiting_rebind still captures MouseRight.
        state.controls_open = true;
        state.controls_selected_index = 0;
        // Controls window [125, 20, 550, 550]: header=40, col_hdr=20+8+2, list_y=20+40+8+20+2+6=96.
        assert_eq!(
            handle_options_modal_click(
                &mut state,
                &mut options,
                &catalog,
                MouseButton::Left,
                Some([250.0, 100.0]),
                viewport,
            ),
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        );
        assert_eq!(state.awaiting_rebind, Some(BindableAction::MoveForward));
        // Right-click while awaiting_rebind captures MouseRight (opens conflict or binds), NOT Esc!
        let _ = handle_options_modal_click(
            &mut state,
            &mut options,
            &catalog,
            MouseButton::Right,
            Some([250.0, 100.0]),
            viewport,
        );
        assert!(state.awaiting_rebind.is_none());
        assert!(state.controls_open);
        // Right-click outside rebind cancels conflict -> closes controls -> closes options.
        if state.pending_conflict.is_some() {
            let _ = handle_options_modal_click(
                &mut state,
                &mut options,
                &catalog,
                MouseButton::Right,
                None,
                viewport,
            );
            assert!(state.pending_conflict.is_none());
        }
        let _ = handle_options_modal_click(
            &mut state,
            &mut options,
            &catalog,
            MouseButton::Right,
            None,
            viewport,
        );
        assert!(!state.controls_open);
        assert!(state.open);
        assert_eq!(
            handle_options_modal_click(
                &mut state,
                &mut options,
                &catalog,
                MouseButton::Right,
                None,
                viewport,
            ),
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        );
        assert!(!state.open);

        // 3. Load Game: main window [307, 40, 450, 519], list_x=317, list_y=40+40+17=97, row_h=28.
        assert_eq!(
            hit_test_load_game_row(&catalog, 6, true, 0, [400.0, 105.0], viewport),
            Some(0)
        );
        assert_eq!(
            hit_test_load_game_row(&catalog, 6, true, 0, [400.0, 105.0 + 6.0 * 28.0], viewport),
            Some(6)
        );

        // 4. Profile Select: centered 380x340 -> x=210, y=130, list_y=130+40+10+34+10=224, row_h=26.
        assert_eq!(
            hit_test_profile_select(&catalog, 3, true, 0, false, false, [400.0, 230.0], viewport),
            Some(ProfileModalHit::Row(0))
        );
        assert_eq!(
            hit_test_profile_select(
                &catalog,
                3,
                true,
                0,
                false,
                false,
                [400.0, 230.0 + 3.0 * 26.0],
                viewport
            ),
            Some(ProfileModalHit::Row(3))
        );

        // 5. Scene Selector: centered 800x600 design space.
        assert_eq!(hit_test_scene_selector_row(79, 0, [400.0, 200.0]), Some(0));
        assert_eq!(hit_test_scene_selector_row(79, 0, [10.0, 10.0]), None);

        // 6. Freeride Setup: centered [170, 80, 460, 440], list_y=80+40+14=134, row_h=34, action_gap=12.
        assert_eq!(
            hit_test_freeride_setup_row(&catalog, [400.0, 140.0], viewport),
            Some(0)
        );
        assert_eq!(
            hit_test_freeride_setup_row(&catalog, [400.0, 134.0 + 5.0 * 34.0 + 5.0], viewport),
            Some(5)
        );
        assert_eq!(
            hit_test_freeride_setup_row(
                &catalog,
                [400.0, 134.0 + 6.0 * 34.0 + 12.0 + 5.0],
                viewport
            ),
            Some(6)
        );
        assert_eq!(
            hit_test_freeride_setup_row(
                &catalog,
                [400.0, 134.0 + 7.0 * 34.0 + 12.0 + 5.0],
                viewport
            ),
            Some(7)
        );
        assert_eq!(
            hit_test_freeride_setup_row(&catalog, [10.0, 10.0], viewport),
            None
        );
    }
}
